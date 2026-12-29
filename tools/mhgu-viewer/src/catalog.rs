//! A refresh replaces the catalog in one operation. Scene files use relative
//! keys so adding a new pack does not change the meaning of an old scene.
use anyhow::{Context, Result, bail, ensure};
use mhgu_resource::{arc, particle};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};
#[cfg(test)]
mod tests;

const TYPES: &[(u32, &str)] = &[
    (arc::MODEL, "mod"),
    (arc::MATERIAL, "mrl"),
    (arc::TEXTURE, "tex"),
    (arc::MOTION, "lmt"),
    (particle::EFL, "efl"),
    (particle::PEL, "pel"),
    (mhgu_viewer::particle::EAN, "ean"),
    (mhgu_viewer::helmet::PARTS_DISP, "parts_disp"),
];
const MAX_BYTES: usize = 64 * 1024 * 1024;

fn browsable(kind: &str) -> bool {
    matches!(kind, "mod" | "lmt" | "efl" | "pel" | "tex" | "scene")
}

#[derive(Default)]
pub struct Catalog {
    pub items: Vec<Asset>,
    pub order: Vec<usize>,
    by_key: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
    pub sources: BTreeMap<String, usize>,
    pub warnings: Vec<String>,
}

#[derive(Serialize)]
pub struct Asset {
    pub key: String,
    pub source: String,
    pub pack: String,
    pub name: String,
    pub kind: &'static str,
    pub size: usize,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip)]
    file: Arc<PathBuf>,
    #[serde(skip)]
    range: Range<usize>,
    #[serde(skip)]
    filter: String,
}

fn normalized(name: &str) -> String {
    name.trim_start_matches(['/', '\\'])
        .replace('\\', "/")
        .to_ascii_lowercase()
}

impl Asset {
    pub fn read(&self) -> Result<Vec<u8>> {
        ensure!(
            self.size <= MAX_BYTES && self.range.len() <= MAX_BYTES,
            "资源超过 64 MiB"
        );
        let mut file = File::open(&*self.file)?;
        file.seek(SeekFrom::Start(self.range.start as u64))?;
        let mut data = vec![0; self.range.len()];
        file.read_exact(&mut data)?;
        if self.pack.is_empty() {
            return Ok(data);
        }
        arc::Entry {
            name: &self.name,
            kind: 0,
            size: self.size,
            compressed: &data,
        }
        .unpack()
    }

    fn set_label(&mut self, label: &str) {
        self.label = label.to_owned();
        self.filter.push(' ');
        self.filter.push_str(&label.to_ascii_lowercase());
    }

    pub fn matches(&self, terms: &[&str]) -> bool {
        terms.iter().all(|term| self.filter.contains(term))
    }
}

fn children(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for file in fs::read_dir(dir)? {
        let file = file?;
        if !file.file_type()?.is_symlink() && !file.file_name().to_string_lossy().starts_with('.') {
            paths.push(file.path());
        }
    }
    paths.sort();
    Ok(paths)
}

fn resources(path: &Path) -> PathBuf {
    for sub in ["romfs/nativeNX/arc", "nativeNX/arc"] {
        let child = path.join(sub);
        if child.is_dir() {
            return child;
        }
    }
    if path.ends_with("nativeNX") && path.join("arc").is_dir() {
        return path.join("arc");
    }
    path.to_owned()
}

fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn roots(paths: &[PathBuf]) -> Result<Vec<(String, PathBuf)>> {
    let mut roots = Vec::new();
    if !paths.is_empty() {
        for path in paths {
            let path = path
                .canonicalize()
                .with_context(|| format!("找不到 {}", path.display()))?;
            let normalized = resources(&path);
            let mut source = label(&path);
            if normalized.ends_with("nativeNX/arc") {
                // A plugin may also ship a nativeNX/table directory. Its
                // resource key must match the normal plugin scan.
                if normalized
                    .with_file_name("table")
                    .join("armorSeriesData.asd")
                    .is_file()
                {
                    source = "MHGU".into();
                } else if normalized.ends_with("romfs/nativeNX/arc")
                    && let Some(build) = normalized.ancestors().nth(3)
                {
                    source = label(build);
                }
            }
            if roots.iter().any(|(s, _)| *s == source) {
                source = format!("{}-{}", source, roots.len() + 1);
            }
            roots.push((source, normalized));
        }
        return Ok(roots);
    }
    // A release binary may be copied into dist/ or started from Finder.
    let cwd = std::env::current_dir()?;
    let exe = std::env::current_exe()?;
    let repo = exe
        .ancestors()
        .skip(1)
        .chain(cwd.ancestors())
        .find(|p| p.join("tools/mhgu-viewer/Cargo.toml").is_file())
        .unwrap_or(&cwd);
    let gu = std::env::var_os("MHGU_ROMFS")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("game_resources/mhgu"));
    if gu.is_dir() {
        roots.push(("MHGU".into(), resources(&gu)));
    }
    let scenes = repo.join("dist/mhgu-viewer/scenes");
    if scenes.is_dir() {
        roots.push(("scenes".into(), scenes));
    }
    if let Ok(plugins) = children(&repo.join("plugins")) {
        for plugin in plugins {
            for build in children(&plugin.join("dist")).unwrap_or_default() {
                let dir = build.join("romfs/nativeNX/arc");
                if dir.is_dir() {
                    roots.push((label(&build), dir));
                }
            }
        }
    }
    Ok(roots)
}

impl Catalog {
    pub fn scan(paths: &[PathBuf]) -> Result<Self> {
        let mut cat = Self::default();
        for (source, path) in roots(paths)? {
            let first = cat.items.len();
            let root = if path.is_file() {
                path.parent().unwrap_or(&path)
            } else {
                &path
            };
            cat.visit(&source, root, &path)
                .with_context(|| format!("无法扫描 {source}"))?;
            if root.ends_with("nativeNX/arc")
                && let Some(romfs) = root.ancestors().nth(2)
            {
                let labels = mhgu_viewer::names::labels(romfs);
                for item in &mut cat.items[first..] {
                    if let Some(text) = labels.get(&item.pack) {
                        item.set_label(text);
                    }
                }
            }
        }
        // Keep insertion order for reference resolution. Browsing puts
        // actors and player resources ahead of particle meshes.
        cat.order = (0..cat.items.len())
            .filter(|i| browsable(cat.items[*i].kind))
            .collect();
        cat.order.sort_by_key(|i| {
            let a = &cat.items[*i];
            let priority = if a.name.starts_with("player/") || a.pack.starts_with("player/quest/") {
                0
            } else if a.name.starts_with("weapon/") || a.name.starts_with("enemy/") {
                1
            } else if a.name.starts_with("effect/") || a.pack.starts_with("debug/") {
                3
            } else {
                2
            };
            (priority, a.kind == "tex")
        });
        Ok(cat)
    }

    fn visit(&mut self, source: &str, root: &Path, path: &Path) -> Result<()> {
        if path.is_dir() {
            for child in children(path)? {
                if let Err(err) = self.visit(source, root, &child) {
                    let name = child.strip_prefix(root).unwrap_or(&child);
                    self.warnings
                        .push(format!("{source}/{} · {err}", name.display()));
                }
            }
            return Ok(());
        }
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let rel = path
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        let file = Arc::new(path.to_owned());
        if ext == "arc" {
            let mut input = File::open(path)?;
            let len = input.metadata()?.len().try_into()?;
            let mut header = vec![0; 12];
            input.read_exact(&mut header)?;
            header.resize(arc::directory_size(&header)?, 0);
            input.read_exact(&mut header[12..])?;
            for row in arc::directory(&header, len)? {
                let row = row?;
                if let Some(&(_, kind)) = TYPES.iter().find(|(k, _)| *k == row.kind) {
                    self.add(source, &rel, &file, (row.name, kind), row.range, row.size);
                }
            }
        } else if let Some(name) = rel.strip_suffix(".scene.json") {
            // Only explicitly named scene files are indexed. An ordinary
            // JSON document in a resource directory stays inaccessible.
            let mut bytes = Vec::new();
            File::open(path)?.take(1_048_577).read_to_end(&mut bytes)?;
            ensure!(bytes.len() <= 1_048_576, "场景预设超过 1 MiB");
            let scene: serde_json::Value = serde_json::from_slice(&bytes)?;
            ensure!(
                scene["version"] == 1 && scene["layers"].is_array(),
                "无效场景预设"
            );
            let len = bytes.len();
            if let Some(asset) = self.add(source, "", &file, (name, "scene"), 0..len, len) {
                asset.set_label(scene["title"].as_str().unwrap_or(name));
            }
        } else if let Some(&(_, kind)) = TYPES.iter().find(|(_, k)| *k == ext) {
            let len = path.metadata()?.len().try_into()?;
            let name = &rel[..rel.len() - 1 - ext.len()];
            self.add(source, "", &file, (name, kind), 0..len, len);
        }
        Ok(())
    }

    fn add(
        &mut self,
        source: &str,
        pack: &str,
        file: &Arc<PathBuf>,
        (name, kind): (&str, &'static str),
        range: Range<usize>,
        size: usize,
    ) -> Option<&mut Asset> {
        let name = name.replace('\\', "/");
        let short = if kind == "scene" {
            format!("{name}.scene.json")
        } else {
            format!("{name}.{kind}")
        };
        let key = format!("{source}|{pack}|{short}");
        if self.by_key.contains_key(&key) {
            return None;
        }
        let index = self.items.len();
        self.by_key.insert(key.clone(), index);
        self.by_name
            .entry(normalized(&short))
            .or_default()
            .push(index);
        if browsable(kind) {
            *self.sources.entry(source.to_owned()).or_default() += 1;
        }
        self.items.push(Asset {
            filter: key.to_ascii_lowercase(),
            label: String::new(),
            key,
            source: source.into(),
            pack: pack.into(),
            name,
            kind,
            size,
            file: file.clone(),
            range,
        });
        self.items.last_mut()
    }

    pub fn get(&self, key: &str) -> Result<&Asset> {
        let id = self
            .by_key
            .get(key)
            .context("索引中没有此资源，请检查来源并刷新")?;
        Ok(&self.items[*id])
    }

    /// Match the full resource path, never a basename from an unrelated pack.
    pub fn resolve(&self, owner: &Asset, path: &str, kind: &str) -> Option<&Asset> {
        let mut path = normalized(path);
        if !path.ends_with(&format!(".{kind}")) {
            path.push('.');
            path.push_str(kind);
        }
        self.by_name
            .get(&path)?
            .iter()
            .map(|&i| &self.items[i])
            .min_by_key(|a| {
                if a.source == owner.source && a.pack == owner.pack {
                    0
                } else if a.source == owner.source {
                    1
                } else if a.source == "MHGU" {
                    2
                } else {
                    3
                }
            })
    }

    pub fn require(&self, owner: &Asset, path: &str, kind: &str) -> Result<&Asset> {
        if let Some(asset) = self.resolve(owner, path, kind) {
            return Ok(asset);
        }
        bail!("未找到 {path}.{kind}")
    }
}
