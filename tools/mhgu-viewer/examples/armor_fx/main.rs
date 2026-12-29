//! Bake the viewer scenes, or only the game assets with `--game <output.arc>`.
use Anchor::*;
use Blend::{Add, Alpha};
use anyhow::{Context, Result, ensure};
use glam::{Vec2, Vec3, vec2, vec3};
use mhgu_resource::{
    arc,
    particle::{self, Blend, Emitter, Key, Orientation, Template},
};
use std::{
    collections::BTreeMap,
    f32::consts::{PI, TAU},
    fs,
    path::{Path, PathBuf},
};

mod action;
mod aura;
mod breeze;
#[path = "../../../../plugins/equipment-newtype/src/series/fx/clips.rs"]
mod clips;
mod counter;
mod crystal;
mod flashes;
mod flurry;
mod game;
mod impact;
mod ore;
mod paint;
mod scenes;
mod storm;
mod surge;
#[cfg(test)]
mod tests;
use paint::{card, grid, radial, rgba, ridge, spot};

use clips::Anchor;

struct Fx {
    texture_size: u32,
    shapes: BTreeMap<String, paint::Surface>,
    groups: Vec<Group>,
}

struct Group {
    name: String,
    anchor: Anchor,
    particles: Vec<Particle>,
}

impl Group {
    fn start(&self) -> u32 {
        self.particles.iter().map(|p| p.start).min().unwrap()
    }
}

fn effect_path(id: &str) -> String {
    format!("effect/armor/{id}/{id}")
}

struct Particle {
    mesh: String,
    blend: Blend,
    orientation: Orientation,
    start: u32,
    keys: Vec<Key>,
}

fn smooth(t: f32) -> f32 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn rand(mut seed: u32) -> f32 {
    seed = seed.wrapping_add(0x9e3779b9);
    seed = (seed ^ (seed >> 16)).wrapping_mul(0x7feb352d);
    seed = (seed ^ (seed >> 15)).wrapping_mul(0x846ca68b);
    ((seed ^ (seed >> 16)) >> 8) as f32 / 16777216.
}

fn unorm(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}

fn key(frame: u32, pos: Vec3, rotation: Vec3, scale: Vec3, rgb: u32, alpha: f32) -> Key {
    assert!(pos.is_finite() && rotation.is_finite() && scale.is_finite() && alpha.is_finite());
    let [_, r, g, b] = rgb.to_be_bytes();
    Key {
        frame,
        position: pos.to_array(),
        rotation: rotation.to_array(),
        scale: scale.to_array(),
        color: [r, g, b, unorm(alpha)],
        uv: [0.; 2],
    }
}

fn interpolate(a: Key, b: Key, frame: u32, t: f32) -> Key {
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    let vec = |x: [f32; 3], y: [f32; 3]| std::array::from_fn(|i| lerp(x[i], y[i]));
    Key {
        frame,
        position: vec(a.position, b.position),
        rotation: vec(a.rotation, b.rotation),
        scale: vec(a.scale, b.scale),
        color: std::array::from_fn(|i| lerp(a.color[i] as f32, b.color[i] as f32).round() as u8),
        uv: a.uv,
    }
}

// A four-second shot fits in EFL's 255 keys. Resample moving tracks at
// every 60 Hz tick: GU interpolates polar velocity, so even a straight
// segment can make a full turn when its direction crosses ±π.
fn bake_keys(keys: &[Key]) -> Vec<Key> {
    let last = *keys.last().unwrap();
    if keys.iter().all(|k| k.position == last.position) {
        return keys
            .iter()
            .map(|k| Key {
                frame: 2 * k.frame,
                ..*k
            })
            .collect();
    }
    let mut result = Vec::with_capacity(2 * last.frame as usize + 1);
    for pair in keys.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        assert!(a.frame < b.frame);
        for frame in 2 * a.frame..2 * b.frame {
            let t = (frame - 2 * a.frame) as f32 / (2 * (b.frame - a.frame)) as f32;
            result.push(interpolate(a, b, frame, t));
        }
    }
    result.push(Key {
        frame: 2 * last.frame,
        ..last
    });
    result
}

impl Fx {
    fn new(texture_size: u32) -> Self {
        Self {
            texture_size,
            shapes: BTreeMap::new(),
            groups: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit(
        &mut self,
        group: &str,
        anchor: Anchor,
        mesh: &str,
        blend: Blend,
        billboard: bool,
        start: u32,
        keys: Vec<Key>,
    ) {
        assert!(
            keys.len() >= 2 && keys[0].frame == 0 && start + keys.last().unwrap().frame <= 120,
            "{group} {mesh}: invalid timing"
        );
        let index = self
            .groups
            .iter()
            .position(|g| g.name == group && g.anchor == anchor)
            .unwrap_or_else(|| {
                self.groups.push(Group {
                    name: group.to_owned(),
                    anchor,
                    particles: Vec::new(),
                });
                self.groups.len() - 1
            });
        self.groups[index].particles.push(Particle {
            mesh: mesh.to_owned(),
            start,
            blend,
            orientation: if billboard {
                Orientation::Camera
            } else {
                Orientation::World
            },
            keys: bake_keys(&keys),
        });
    }

    fn assets(&self, id: &str) -> Result<Vec<arc::Asset>> {
        self.surfaces(&format!(r"effect\armor\{id}"))
    }

    fn surfaces(&self, prefix: &str) -> Result<Vec<arc::Asset>> {
        let mut assets = Vec::new();
        for (name, shape) in &self.shapes {
            shape.write(&format!(r"{prefix}\{name}"), self.texture_size, &mut assets)?;
        }
        Ok(assets)
    }

    // EFL timing is relative to each group. Actors, motion slots, poses and
    // event times only enter the scene, never the effect archive.
    fn pack(&self, id: &str, common: &Fx, template: &Template) -> Result<Vec<arc::Asset>> {
        let mut assets = self.assets(id)?;
        let mut paths = Vec::new();
        let pel = effect_path(id);
        for group in &self.groups {
            let name = format!("{pel}_{:02}", paths.len());
            let start = group.start();
            let meshes = group
                .particles
                .iter()
                .map(|p| {
                    let owner = if self.shapes.contains_key(&p.mesh) {
                        id
                    } else {
                        "common"
                    };
                    ensure!(
                        owner == id || common.shapes.contains_key(&p.mesh),
                        "未知粒子模型 {}",
                        p.mesh
                    );
                    Ok(format!(r"effect\armor\{owner}\{}", p.mesh))
                })
                .collect::<Result<Vec<_>>>()?;
            let emitters = group
                .particles
                .iter()
                .zip(&meshes)
                .map(|(p, mesh)| Emitter {
                    mesh,
                    count: 1,
                    delay: (p.start - start) * 2,
                    orientation: p.orientation,
                    blend: p.blend,
                    keys: &p.keys,
                })
                .collect::<Vec<_>>();
            let path = name.replace('/', "\\");
            assets.push(arc::Asset {
                name: path.clone(),
                kind: particle::EFL,
                data: template.emit_group(&emitters)?,
            });
            paths.push(path);
        }
        assets.push(arc::Asset {
            name: pel.replace('/', "\\"),
            kind: particle::PEL,
            data: template.list(&paths)?,
        });
        Ok(assets)
    }
}

fn template(romfs: &Path) -> Result<Template> {
    let src = fs::read(romfs.join("nativeNX/arc/player/quest/w00.arc"))
        .context("请将 MHGU_ROMFS 指向本地 GU RomFS")?;
    let entries = arc::entries(&src)?;
    let get = |key: &str, kind: u32| {
        entries
            .iter()
            .find(|e| e.name == key && e.kind == kind)
            .with_context(|| format!("缺少 GU 粒子模板 {key}"))?
            .unpack()
    };
    let name = r"effect\pl\w00\w00_000";
    Ok(Template::read(
        &get(r"effect\pel\pl\w00_000", particle::PEL)?,
        name,
        &get(name, particle::EFL)?,
    )?)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let romfs = std::env::var_os("MHGU_ROMFS")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo.join("game_resources/mhgu"));
    let template = template(&romfs)?;
    if let [command, output] = args.as_slice()
        && command == "--game"
    {
        return game::write(Path::new(output), &template);
    }
    for id in &args {
        ensure!(
            scenes::studies().any(|(_, _, s)| s.id == id),
            "未知场景 {id}"
        );
    }
    let root = repo.join("dist/mhgu-viewer/scenes/armor");
    fs::create_dir_all(&root)?;
    let common = paint::common(256);
    let mut shared = common.assets("common")?;
    shared.push(action::cuts(&romfs)?);
    fs::write(root.join("common.arc"), arc::encode(&shared)?)?;
    for (dir, frames, spec) in scenes::studies() {
        if !args.is_empty() && !args.iter().any(|id| id == spec.id) {
            continue;
        }
        let mut fx = Fx::new(256);
        (spec.make)(&mut fx);
        let assets = fx.pack(spec.id, &common, &template)?;
        let (scene, compare) = scenes::build(dir, frames, spec, &fx);
        let write = |dir: &str, data| -> Result<()> {
            let dest = root.join(dir);
            fs::create_dir_all(&dest)?;
            fs::write(
                dest.join(format!("{}.scene.json", spec.id)),
                serde_json::to_vec_pretty(&data)?,
            )?;
            Ok(())
        };
        write(dir, scene)?;
        fs::write(
            root.join(dir).join(format!("{}.arc", spec.id)),
            arc::encode(&assets)?,
        )?;
        if let Some(compare) = compare {
            write("compare", compare)?;
        }
        println!(
            "{} · {}  {} 层  {} 个发生器",
            spec.id,
            spec.title,
            fx.groups.len(),
            fx.groups.iter().map(|g| g.particles.len()).sum::<usize>()
        );
    }
    Ok(())
}
