use crate::catalog::{Asset, Catalog};
use anyhow::{Context, Result, bail};
use axum::{
    Json,
    extract::{Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use mhgu_viewer::{model, motion, particle, texture};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, RwLock},
};
use tokio::{sync::Semaphore, task::spawn_blocking};
#[cfg(test)]
mod tests;

pub struct Library {
    pub catalog: RwLock<Arc<Catalog>>,
    pub paths: Vec<PathBuf>,
    pub workers: Semaphore,
}

type Shared = State<Arc<Library>>;

pub async fn info(State(lib): Shared) -> Response {
    let cat = lib.catalog.read().unwrap();
    let find = |path: &str, kind: &str| cat.items.iter().find(|a| a.name == path && a.kind == kind);
    let hunter = find("player/mod/m/pl100/m_body100", "mod")
        .or_else(|| find("player/mod/m/pl008/m_body008", "mod"));
    let monster = find("enemy/em057/em057_00/mod/em057_00", "mod");
    let first = ["mod", "efl", "pel", "tex", "lmt"]
        .into_iter()
        .find_map(|kind| {
            cat.order
                .iter()
                .map(|&id| &cat.items[id])
                .find(|a| a.kind == kind)
        });
    Json(json!({
        "sources": cat.sources, "warnings": cat.warnings,
        "scenes": cat.items.iter().filter(|a| a.kind == "scene").collect::<Vec<_>>(),
        "hunter": hunter, "monster": monster,
        "spark": find("effect/em/em057/em057_00_004", "efl"),
        "flare": find("effect/cm/cm103_002", "efl"),
        "first": first,
        "idle": find("player/mot/co/co_0", "lmt"),
    }))
    .into_response()
}

fn error(e: anyhow::Error) -> Response {
    (StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")).into_response()
}

pub async fn reload(State(lib): Shared) -> Response {
    let _permit = lib.workers.acquire().await.unwrap();
    let paths = lib.paths.clone();
    match spawn_blocking(move || Catalog::scan(&paths)).await {
        Ok(Ok(cat)) => {
            *lib.catalog.write().unwrap() = Arc::new(cat);
            info(State(lib.clone())).await
        }
        Ok(Err(e)) => error(e),
        Err(e) => error(e.into()),
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Search {
    source: String,
    q: String,
    kind: String,
    offset: usize,
}

pub async fn assets(State(lib): Shared, Query(query): Query<Search>) -> Response {
    let cat = lib.catalog.read().unwrap().clone();
    let q = query.q.replace('\\', "/").to_ascii_lowercase();
    let terms: Vec<_> = q.split_whitespace().collect();
    let mut items = Vec::new();
    let mut total = 0;
    for &id in &cat.order {
        let asset = &cat.items[id];
        if !query.source.is_empty() && asset.source != query.source {
            continue;
        }
        let matches = match query.kind.as_str() {
            "" | "all" => true,
            "effect" => matches!(asset.kind, "pel" | "efl"),
            kind => asset.kind == kind,
        };
        if matches && asset.matches(&terms) {
            if total >= query.offset && items.len() < 100 {
                items.push(asset);
            }
            total += 1;
        }
    }
    Json(json!({"items":items,"total":total})).into_response()
}

#[derive(Deserialize)]
pub struct Resource {
    key: String,
    slot: Option<usize>,
}

pub async fn data(State(lib): Shared, Query(query): Query<Resource>) -> Response {
    let cat = lib.catalog.read().unwrap().clone();
    let permit = lib.workers.acquire().await.unwrap();
    let result = spawn_blocking(move || decode(&cat, query)).await;
    drop(permit);
    result
        .map_err(anyhow::Error::from)
        .and_then(|r| r)
        .unwrap_or_else(error)
}

fn decode(cat: &Catalog, query: Resource) -> Result<Response> {
    let asset = cat.get(&query.key)?;
    let bytes = asset.read()?;
    Ok(match (asset.kind, query.slot) {
        ("scene", None) => {
            Json(serde_json::from_slice::<serde_json::Value>(&bytes)?).into_response()
        }
        ("mod", _) => model_response(cat, asset, &bytes)?,
        ("tex", _) => {
            ([(header::CONTENT_TYPE, "image/png")], texture::png(&bytes)?).into_response()
        }
        ("lmt", None) => Json(motion::slots(&bytes)?).into_response(),
        ("lmt", Some(slot)) => Json(motion::decode(&bytes, slot)?).into_response(),
        ("pel", None) => Json(particle::references(&bytes)?).into_response(),
        ("pel", Some(slot)) => {
            let refs = particle::references(&bytes)?;
            let reference = refs.get(slot).context("PEL 条目不存在")?;
            let file = cat.require(asset, &reference.path, "efl")?;
            effect_response(cat, file, particle::decode_for(&file.read()?, reference)?)
        }
        ("efl", _) => effect_response(cat, asset, particle::decode(&bytes)?),
        _ => bail!("不支持单独打开此类资源"),
    })
}

fn effect_response(cat: &Catalog, asset: &Asset, mut effect: particle::Effect) -> Response {
    #[derive(Serialize)]
    struct Preview<'a> {
        effect: particle::Effect,
        models: BTreeMap<String, &'a Asset>,
        textures: BTreeMap<String, &'a Asset>,
    }
    particle::resolve_animations(&mut effect, |path| cat.require(asset, path, "ean")?.read());
    let mut models = BTreeMap::new();
    let mut textures = BTreeMap::new();
    for layer in &effect.layers {
        let (path, kind, bindings) = if let Some(path) = &layer.texture {
            (path, "tex", &mut textures)
        } else {
            (&layer.model, "mod", &mut models)
        };
        if let Some(binding) = cat.resolve(asset, path, kind) {
            bindings.insert(path.clone(), binding);
        } else {
            let warning = format!("未找到 {path}.{kind}");
            if !effect.warnings.contains(&warning) {
                effect.warnings.push(warning);
            }
        }
    }
    Json(Preview {
        effect,
        models,
        textures,
    })
    .into_response()
}

#[derive(Serialize)]
struct Surface<'a> {
    texture: Option<&'a Asset>,
    blend: String,
    color: [f32; 4],
    alpha_cutoff: f32,
    wrap: String,
}

// Face and hair are separate resources. The equipped helmet chooses their
// visible draw groups. Read this tiny table only while inspecting the helm.
#[derive(Serialize)]
struct Part<'a> {
    key: &'a str,
    groups: Vec<u32>,
}

fn head_parts<'a>(cat: &'a Catalog, asset: &Asset) -> Vec<Part<'a>> {
    let Some((sex, _)) = asset
        .name
        .strip_prefix("player/mod/")
        .and_then(|s| s.split_once('/'))
    else {
        return vec![];
    };
    let Some(visible) = cat
        .resolve(asset, &asset.name, "parts_disp")
        .and_then(|a| a.read().ok())
        .and_then(|data| mhgu_viewer::helmet::parse(&data, sex))
    else {
        return vec![];
    };
    [("face", visible.face), ("hair", visible.hair)]
        .into_iter()
        .filter(|(_, groups)| !groups.is_empty())
        .filter_map(|(name, groups)| {
            let path = format!("player/mod/{sex}/{name}000/{sex}_{name}000");
            cat.resolve(asset, &path, "mod").map(|part| Part {
                key: &part.key,
                groups,
            })
        })
        .collect()
}

fn surface_color(asset: &Asset, mat: &texture::Material) -> [f32; 4] {
    let mut color = mat.color;
    if asset.name.starts_with("player/mod/") {
        // Default hunter hair and skin in GU 0x28A668, assigned at 0x28799C.
        let rgb = match mat.color_group {
            1 => [0x39, 0x1e, 0x0e],
            2 => [0xe9, 0xd6, 0xcc],
            _ => return color,
        };
        for (channel, value) in color.iter_mut().zip(rgb) {
            *channel *= value as f32 / 255.;
        }
    }
    color
}

fn model_response(cat: &Catalog, asset: &Asset, bytes: &[u8]) -> Result<Response> {
    #[derive(Serialize)]
    struct Preview<'a> {
        model: model::Model,
        label: &'a str,
        head: Vec<Part<'a>>,
        materials: BTreeMap<String, Surface<'a>>,
        motions: Vec<&'a Asset>,
        parts: Vec<&'a Asset>,
    }
    let mut model = model::decode(bytes)?;
    let mut materials = BTreeMap::new();
    match cat
        .require(asset, &asset.name, "mrl")
        .and_then(|mrl| Ok((mrl, texture::materials(&mrl.read()?)?)))
    {
        Ok((mrl, list)) => {
            for mesh in &model.meshes {
                if materials.contains_key(&mesh.material) {
                    continue;
                }
                let hash = texture::material_hash(&mesh.material);
                let Some(mat) = list.iter().find(|m| m.hash == hash) else {
                    model.warnings.push(format!("未匹配材质 {}", mesh.material));
                    continue;
                };
                model.warnings.extend(mat.warnings.iter().cloned());
                let texture = mat.texture.as_deref().and_then(|path| {
                    let binding = cat.resolve(mrl, path, "tex");
                    if binding.is_none() {
                        model.warnings.push(format!("未找到 {path}.tex"));
                    }
                    binding
                });
                materials.insert(
                    mesh.material.clone(),
                    Surface {
                        texture,
                        blend: mat.blend.clone(),
                        color: surface_color(asset, mat),
                        alpha_cutoff: mat.alpha_cutoff,
                        wrap: mat.wrap.clone(),
                    },
                );
            }
        }
        Err(e) => model.warnings.push(format!("{e:#}")),
    }
    let mut motions = Vec::new();
    let mut parts = Vec::new();
    let parent = asset.name.rsplit_once('/').map(|(p, _)| p);
    let hunter = asset.name.starts_with("player/mod/");
    if !model.bones.is_empty() {
        for related in &cat.items {
            let same_source = related.source == asset.source;
            if related.kind == "lmt"
                && (same_source && related.pack == asset.pack
                    || hunter
                        && related.name.starts_with("player/mot/")
                        && !related.pack.starts_with("player/lobby/"))
            {
                motions.push(related);
            }
            if related.kind == "mod"
                && same_source
                && hunter
                && parent.is_some()
                && related.name.rsplit_once('/').map(|(p, _)| p) == parent
            {
                parts.push(related);
            }
        }
    }
    Ok(Json(Preview {
        model,
        label: &asset.label,
        head: head_parts(cat, asset),
        materials,
        motions,
        parts,
    })
    .into_response())
}
