//! Bake event-local PEL selectors without constructing a scene or reading an LMT.
use super::*;
use binrw::{BinRead, BinWrite};
use clips::{Clip, TRACKS, Track};
use std::io::Cursor;

const COMMON: &str = r"effect\nt_armor\common";

fn sample(keys: &[Key], at: u32) -> Key {
    match keys.binary_search_by_key(&at, |k| k.frame) {
        Ok(i) => keys[i],
        Err(i) => {
            let (a, b) = (keys[i - 1], keys[i]);
            interpolate(a, b, at, (at - a.frame) as f32 / (b.frame - a.frame) as f32)
        }
    }
}

// Include particles born in an earlier phase if they are still visible at
// the cut. Rebase the travel origin as well as the 60 Hz curve times.
fn slice(p: &Particle, clip: Clip) -> Option<(u32, Vec<Key>)> {
    let start = p.start * 2;
    let end = start + p.keys.last()?.frame;
    let from = u32::from(clip.from) * 2;
    let to = u32::from(clip.to) * 2;
    if from == to {
        if !(start..end).contains(&from) {
            return None;
        }
        let pose = sample(&p.keys, from - start);
        return Some((
            0,
            vec![
                Key { frame: 0, ..pose },
                Key {
                    frame: clip.ticks(),
                    ..pose
                },
            ],
        ));
    }
    if end <= from || start >= to {
        return None;
    }
    let a = from.saturating_sub(start);
    let b = to.min(end) - start;
    let mut keys = vec![sample(&p.keys, a)];
    keys.extend(p.keys.iter().filter(|k| a < k.frame && k.frame < b));
    keys.push(sample(&p.keys, b));
    for key in &mut keys {
        key.frame -= a;
    }
    keys.iter()
        .any(|k| k.color[3] != 0)
        .then_some((start.saturating_sub(from), keys))
}

// Keep the GU template's generator mask. 31CC6C merges the live proof
// (parent, joint, eye offset) with the PEL's local rotation. 31D92C uses
// orientation 1 for a level chest effect that turns with the hunter.
fn list(template: &Template, paths: &[String], track: &Track) -> Result<Vec<u8>> {
    let mut pel = Cursor::new(template.list(paths)?);
    pel.set_position(16); // v15, empty group 0, group 1 count
    for anchor in track.clips.iter().flat_map(|c| c.anchors.iter().copied()) {
        let pos = pel.position();
        let mut entry = particle::Entry::read(&mut pel)?;
        entry.body[50..52].copy_from_slice(&anchor.joint().unwrap_or(-1).to_le_bytes());
        entry.body[56] = match anchor {
            Chest => 1,
            a if a.follows_pose() => 0,
            _ => 2,
        };
        entry.body[57] = 0;
        if anchor == RightArm {
            entry.body[20..24].copy_from_slice(&180f32.to_le_bytes());
        }
        pel.set_position(pos);
        entry.write(&mut pel)?;
    }
    ensure!(
        pel.position() as usize + 4 == pel.get_ref().len(),
        "PEL selector count"
    );
    Ok(pel.into_inner())
}

pub(super) fn pack(
    fx: &Fx,
    common: &Fx,
    track: &Track,
    template: &Template,
) -> Result<Vec<arc::Asset>> {
    let base = track.path.to_str()?;
    let mut assets = fx.surfaces(base)?;
    let mut paths = Vec::new();
    for &clip in track.clips {
        for &anchor in clip.anchors {
            let mut layers = Vec::new();
            for group in fx.groups.iter().filter(|g| g.anchor == anchor) {
                for p in &group.particles {
                    let Some((delay, keys)) = slice(p, clip) else {
                        continue;
                    };
                    let owner = if fx.shapes.contains_key(&p.mesh) {
                        base
                    } else {
                        ensure!(
                            common.shapes.contains_key(&p.mesh),
                            "unresolved {base} model {}",
                            p.mesh
                        );
                        COMMON
                    };
                    layers.push((p, format!(r"{owner}\{}", p.mesh), delay, keys));
                }
            }
            let emitters = layers
                .iter()
                .map(|(p, mesh, delay, keys)| Emitter {
                    mesh,
                    blend: p.blend,
                    orientation: p.orientation,
                    count: 1,
                    delay: *delay,
                    keys,
                })
                .collect::<Vec<_>>();
            let name = format!(r"{base}\p{:02}", paths.len());
            let mut data = template.emit_group(&emitters).with_context(|| {
                format!("{name}, {anchor:?}, frames {}..{}", clip.from, clip.to)
            })?;
            if anchor.joint().is_some() {
                // GU A5F9E8: travel flag 8 keeps the joint delta enabled
                // after birth (A64DD8). Stationary particles already follow
                // the full transform in A64A04. Leave world hits alone.
                let body = &mut data[48..];
                for i in 0..emitters.len() {
                    let slot = i * 16 + 12;
                    let travel = u32::from_le_bytes(body[slot..slot + 4].try_into()?);
                    if travel as u8 == 1 {
                        body[(travel >> 8) as usize] |= 8;
                    }
                }
            }
            assets.push(arc::Asset {
                name: name.clone(),
                kind: particle::EFL,
                data,
            });
            paths.push(name);
        }
    }
    ensure!(paths.len() <= 32, "selector mask overflow in {base}");
    assets.push(arc::Asset {
        name: base.into(),
        kind: particle::PEL,
        data: list(template, &paths, track)?,
    });
    Ok(assets)
}

pub(super) fn write(path: &Path, template: &Template) -> Result<()> {
    // At 128 px the largest individual TEX is below 90 KiB including mips.
    let common = paint::common(128);
    let mut assets = common.surfaces(COMMON)?;
    ensure!(
        scenes::studies().count() == TRACKS.len(),
        "missing game tracks"
    );
    for track in TRACKS {
        let id = track.path.to_str()?.rsplit('\\').next().unwrap();
        let (_, _, spec) = scenes::studies()
            .find(|(_, _, s)| s.id == id)
            .context("missing FX study")?;
        let mut fx = Fx::new(common.texture_size);
        (spec.make)(&mut fx);
        assets.extend(pack(&fx, &common, track, template)?);
    }
    fs::write(path, arc::encode(&assets)?)?;
    Ok(())
}
