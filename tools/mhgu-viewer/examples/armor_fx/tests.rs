use super::*;
use mhgu_viewer::{model, motion, particle as preview, texture};
use std::collections::BTreeSet;

#[test]
fn travel_changes_direction_on_the_authored_frame() {
    let point = |time, p| key(time, p, Vec3::ZERO, Vec3::ONE, 0xffffff, 1.);
    let turn = vec3(0., 48., 0.);
    let keys = bake_keys(&[
        point(0, Vec3::ZERO),
        point(12, turn),
        point(28, turn + Vec3::X * 32.),
    ]);
    assert_eq!(keys.len(), 57);
    assert_eq!(keys[23].position, [0., 46., 0.]);
    assert_eq!(keys[24].position, [0., 48., 0.]);
    assert_eq!(keys[55].position, [31., 48., 0.]);
}

#[test]
fn light_cues_land_on_visible_bursts_that_fade_out() {
    for spec in scenes::LIGHT {
        let mut fx = Fx::default();
        (spec.make)(&mut fx);
        let mut live = [false; 90];
        for g in &fx.groups {
            let trigger = spec.trigger(g.anchor);
            for particle in &g.particles {
                let keys = &particle.keys;
                assert_eq!(keys.last().unwrap().color[3], 0, "{}", spec.id);
                for pair in keys.windows(2) {
                    let [a, b] = [pair[0], pair[1]];
                    let start = (particle.start + trigger) as usize;
                    for tick in a.frame..b.frame {
                        if tick % 2 == 0 {
                            let weight = (tick - a.frame) as f32 / (b.frame - a.frame) as f32;
                            let alpha =
                                a.color[3] as f32 * (1. - weight) + b.color[3] as f32 * weight;
                            live[start + tick as usize / 2] |= alpha > 0.;
                        }
                    }
                }
            }
        }
        assert!(!live[0] && !live[89], "{}", spec.id);
        for &(frame, name) in spec.cues {
            assert!(live[frame as usize], "{} {name} at {frame}", spec.id);
        }
    }
}

#[test]
fn comparison_reuses_the_same_tracks_without_weapon_or_monster_parents() {
    use serde_json::Value;
    let mut seen = BTreeSet::new();
    for (dir, frames, spec) in scenes::studies() {
        let mut fx = Fx::default();
        (spec.make)(&mut fx);
        let (solo, Some(comparison)) = scenes::build(dir, frames, spec, &fx) else {
            continue;
        };
        seen.insert(spec.id);
        let mut reference = Vec::new();
        for (scene, count) in [(&solo, 1), (&comparison, 3)] {
            let layers = scene["layers"].as_array().unwrap();
            assert!(layers.len() <= 64);
            let mut actors = Vec::new();
            let mut tracks = Vec::new();
            for (i, layer) in layers.iter().enumerate() {
                assert_eq!(layer["id"], i + 1);
                if layer["set"] == true {
                    actors.push(&layer["id"]);
                }
                let key = layer["key"].as_str().unwrap();
                if !key.ends_with(".efl") && !key.ends_with(".pel") {
                    continue;
                }
                let group = &fx.groups[tracks.len() % fx.groups.len()];
                if group.anchor == Impact {
                    assert_eq!(layer["parent"], Value::Null);
                    assert_eq!(layer["bone"], Value::Null);
                    assert!(key.ends_with(".efl"));
                } else {
                    assert_eq!(Some(&layer["parent"]), actors.last().copied());
                    assert!(matches!(layer["bone"].as_u64(), Some(2 | 7 | 8 | 11 | 12)));
                    if matches!(group.anchor, Back | LeftArm | RightArm) {
                        assert!(key.ends_with(".efl"));
                        assert_eq!(
                            layer["rot"][1],
                            if group.anchor == RightArm { 180 } else { 0 }
                        );
                    }
                }
                tracks.push(
                    ["key", "slot", "label", "bone", "rot", "start"].map(|field| &layer[field]),
                );
            }
            assert_eq!(actors.len(), count);
            assert_eq!(tracks.len(), count * fx.groups.len());
            if count == 1 {
                reference = tracks;
            } else {
                assert_eq!(tracks, reference.repeat(count));
            }
        }
    }
    assert_eq!(
        seen,
        BTreeSet::from(["feather", "kirin", "charge", "cinder", "hone"])
    );
}

#[test]
#[ignore = "requires local GU hunter motion and model particle templates"]
fn all_shots_round_trip_with_their_own_geometry_and_cues() -> Result<()> {
    let romfs = std::env::var_os("MHGU_ROMFS")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game_resources/mhgu"));
    let template = template(&romfs)?;
    let cuts = action::cuts(&romfs)?;
    for slot in [1, 2] {
        let clip = motion::decode(&cuts.data, slot)?;
        assert_eq!(clip.frames, 120);
        assert_eq!(clip.tracks.len(), 20);
        assert!(clip.warnings.is_empty());
    }
    let common = paint::common();
    let shared = common.assets("common")?;
    let mut names = BTreeSet::new();
    for (dir, frames, spec) in scenes::studies() {
        assert!(names.insert(spec.id));
        let mut fx = Fx::default();
        (spec.make)(&mut fx);
        let assets = fx.pack(spec.id, &common, &template)?;
        let (shot, _) = scenes::build(dir, frames, spec, &fx);
        let layers = shot["layers"].as_array().unwrap();
        assert!(layers.len() <= 64);
        let first = shot["active"].as_u64().unwrap() as usize - 1;
        let refs = preview::references(
            &assets
                .iter()
                .find(|a| a.kind == particle::PEL)
                .unwrap()
                .data,
        )?;
        assert_eq!(refs.len(), fx.groups.len());
        let mut live = vec![false; frames as usize];
        for (i, r) in refs.iter().enumerate() {
            let state = &layers[first + i];
            assert_eq!(state["label"], fx.groups[i].name);
            let efl = assets
                .iter()
                .find(|a| a.kind == particle::EFL && a.name == r.path)
                .unwrap();
            let effect = preview::decode_for(&efl.data, r)?;
            assert!(
                effect.warnings.is_empty(),
                "{} {:?}",
                spec.id,
                effect.warnings
            );
            assert_eq!(effect.layers.len(), fx.groups[i].particles.len());
            let offset = state["start"].as_u64().unwrap() as usize;
            for (e, src) in effect.layers.iter().zip(&fx.groups[i].particles) {
                assert!(
                    assets
                        .iter()
                        .chain(&shared)
                        .any(|m| m.name == e.model && m.kind == arc::MODEL)
                );
                let end = offset + ((e.start + e.duration) / 2.) as usize;
                assert!(end <= live.len());
                live[offset + (e.start / 2.) as usize..end].fill(true);
                for k in &src.keys {
                    let delta = Vec3::from_array(k.position)
                        - Vec3::from_array(e.keys[k.frame as usize].position);
                    assert!(
                        delta.length() < 0.05,
                        "{} {} {} {delta}",
                        spec.id,
                        r.path,
                        k.frame
                    );
                }
            }
        }
        for cue in shot["cues"].as_array().unwrap() {
            assert!(
                live[cue[0].as_u64().unwrap() as usize],
                "no active tracks at {cue}"
            );
        }
        for a in &assets {
            if a.kind != arc::MODEL {
                continue;
            }
            let mesh = model::decode(&a.data)?;
            let file = |kind| {
                &assets
                    .iter()
                    .find(|item| item.kind == kind && item.name == a.name)
                    .unwrap()
                    .data
            };
            let surface = texture::materials(file(arc::MATERIAL))?;
            assert_eq!(surface[0].texture.as_deref(), Some(a.name.as_str()));
            assert_eq!(
                surface[0].hash,
                texture::material_hash(&mesh.meshes[0].material)
            );
            assert!(mesh.warnings.is_empty() && surface[0].warnings.is_empty());
            texture::png(file(arc::TEXTURE))?;
        }
    }
    assert_eq!(names.len(), 26);
    Ok(())
}
