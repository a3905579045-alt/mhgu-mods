use super::*;
use mhgu_resource::{arc, particle as gu};
use std::path::Path;

#[test]
fn rejects_bad_headers_and_counts() {
    assert!(decode(b"EFL\0").is_err());
    assert!(list(b"PEL\0\x0f\0\0\0\xff\xff\xff\xff").is_err());
    assert!(list(b"PEL\0\x0f\0\0\0\x01\0\0\0\xff").is_err());
}

fn put(b: &mut [u8], at: usize, value: u32) {
    b[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

// Minimal synthetic input for the repository's GU writer.
fn template() -> Result<gu::Template> {
    let mut pel = b"PEL\0\x0f\0\0\0\0\0\0\0\x01\0\0\0\x01x\0".to_vec();
    let mut proof = [0; 160];
    put(&mut proof, 72, 4);
    put(&mut proof, 76, u32::MAX);
    pel.extend(proof);
    pel.extend([0; 4]);
    let mut efl = vec![0; 48 + 656];
    efl[..8].copy_from_slice(b"EFL\0\x06\x03\x12\x20");
    put(&mut efl, 8, 656);
    put(&mut efl, 16, 0x10001);
    let data = &mut efl[48..];
    put(data, 0, 32 << 8);
    put(data, 4, (224 << 8) | 5);
    put(data, 16, 544);
    put(data, 32, 4);
    put(data, 36, u32::MAX);
    for at in [8, 16, 24, 60] {
        put(data, 544 + at, 1f32.to_bits());
    }
    Ok(gu::Template::read(&pel, "x", &efl)?)
}

fn emitted() -> Result<Vec<u8>> {
    let first = gu::Key {
        frame: 0,
        position: [1., 2., 3.],
        rotation: [0.; 3],
        scale: [1.; 3],
        color: [255, 100, 0, 255],
        uv: [0.; 2],
    };
    let mid = gu::Key {
        frame: 1,
        position: [4., 6., 3.],
        ..first
    };
    let last = gu::Key {
        frame: 2,
        position: [4., 6., -2.],
        rotation: [1., 2., 3.],
        scale: [2., 3., 4.],
        color: [2, 5, 10, 0],
        uv: [0.5, 0.25],
    };
    Ok(template()?.emit(
        r"test\mod",
        gu::Blend::ReverseSubtract,
        3,
        9,
        &[first, mid, last],
    )?)
}

#[test]
fn model_writer_round_trip_and_local_clock() -> Result<()> {
    let efl = emitted()?;
    let effect = decode(&efl)?;
    assert!(effect.warnings.is_empty(), "{:?}", effect.warnings);
    let l = &effect.layers[0];
    assert_eq!(l.model, r"test\mod");
    assert_eq!(
        (effect.fps, l.start, l.duration, l.count, l.repeats),
        (60., 9., 2., 3, 1)
    );
    assert_eq!(l.joint, None);
    assert!(l.billboard);
    assert_eq!(l.blend, "subtract");
    assert_eq!(l.uv_step, [true, true]);
    assert_eq!(l.keys[0].position, [1., 2., 3.]);
    let k = &l.keys[2];
    assert_eq!(k.frame, 2.);
    assert!((glam::Vec3::from(k.position) - glam::Vec3::new(4., 6., -2.)).length() < 1e-5);
    assert_eq!(k.rotation, [1., 2., 3.]);
    assert_eq!(k.scale, [2., 3., 4.]);
    assert_eq!(k.color, [2, 5, 10, 0]);
    assert_eq!(k.uv, [0.5, 0.25]);
    assert_eq!(
        serde_json::to_value(&effect)?["layers"][0]["group_range"],
        0
    );
    Ok(())
}

#[test]
fn grouped_model_emitters_preserve_order_and_each_joint_clock() -> Result<()> {
    use gu::{Blend, Emitter, Orientation};
    let template = template()?;
    let key = gu::Key {
        frame: 0,
        position: [2., 4., -1.],
        rotation: [0.; 3],
        scale: [1.; 3],
        color: [255; 4],
        uv: [0.; 2],
    };
    let keys = [key, gu::Key { frame: 8, ..key }];
    let emitter = Emitter {
        mesh: "iris",
        blend: Blend::Add,
        orientation: Orientation::Camera,
        delay: 5,
        count: 1,
        keys: &keys,
    };
    assert!(template.emit_group(&[]).is_err());
    assert!(template.emit_group(&[emitter; 257]).is_err());
    let mut group = [emitter; 256];
    let end = gu::Key {
        position: [1., -2., 9.],
        ..key
    };
    let second = [end, gu::Key { frame: 17, ..end }];
    group[255] = Emitter {
        mesh: "shell",
        blend: Blend::Alpha,
        orientation: Orientation::World,
        count: 2,
        delay: 32,
        keys: &second,
    };
    let effect = decode(&template.emit_group(&group)?)?;
    assert!(effect.warnings.is_empty(), "{:?}", effect.warnings);
    assert_eq!(effect.layers.len(), 256);
    for (i, e) in effect.layers.iter().enumerate() {
        let src = group[i];
        assert_eq!(e.emitter_joint as usize, i);
        assert_eq!(e.model, src.mesh);
        assert_eq!(
            (e.start, e.duration, e.count),
            (src.delay as f32, src.keys[1].frame as f32, src.count)
        );
        assert_eq!(e.billboard, src.orientation == Orientation::Camera);
        assert_eq!(e.keys[0].position, src.keys[0].position);
    }
    assert_eq!(effect.layers[255].blend, "alpha");
    Ok(())
}

#[test]
fn grouped_selectors_filter_both_masks_and_keep_parent_separate() -> Result<()> {
    let mut pel = template()?.list(&["same".into(), "same".into()])?;
    let row = 16 + 1 + 4 + 1;
    put(&mut pel, row, 20f32.to_bits());
    put(&mut pel, row + 16, 90f32.to_bits());
    put(&mut pel, row + 48, 0x4000_0007);
    // Move both records into group 2.
    put(&mut pel, 12, 0);
    pel.truncate(pel.len() - 4);
    pel.splice(16..16, 2u32.to_le_bytes());
    assert_eq!(list(&pel)?, ["same", "same"]);
    let mut refs = references(&pel)?;
    let r = &mut refs[0];
    assert_eq!((r.group, r.selector, r.joint), (2, 7, Some(0x4000)));
    assert_eq!(r.rotation[0], std::f32::consts::FRAC_PI_2);
    let efl = emitted()?;
    let effect = decode_for(&efl, r)?;
    assert_eq!(effect.layers[0].joint, r.joint);
    assert_eq!(effect.layers[0].keys[0].position, [1., 2., 3.]);
    r.mask = 2;
    assert!(decode_for(&efl, r)?.layers.is_empty());
    r.mask = 4;
    r.surface_mask = 0;
    assert!(decode_for(&efl, r)?.layers.is_empty());
    Ok(())
}

#[test]
fn direct_model_proofs_do_not_become_efl_references() -> Result<()> {
    let mut pel = template()?.list(&["mod".into(), "efl".into()])?;
    pel[16 + 1 + 3 + 1 + 61] = 1;
    assert_eq!(list(&pel)?, ["efl"]);
    assert_eq!(references(&pel)?[0].selector, 1);
    Ok(())
}

#[test]
fn long_periodic_layers_keep_full_lifetime_with_bounded_keys() -> Result<()> {
    let mut data = emitted()?;
    let model = 48 + (word(&data, 52) >> 8) as usize;
    let life = 48 + (word(&data, 56) >> 8) as usize;
    put(&mut data, life + 4, 65535);
    for at in [306, 66] {
        let curve = model + usize::from(half(&data, model + at));
        let flags = word(&data, curve);
        put(&mut data, curve, flags | 0x4000_0000);
    }
    let effect = decode(&data)?;
    let layer = &effect.layers[0];
    assert!(effect.warnings.is_empty());
    assert_eq!(layer.duration, 65535.);
    assert_eq!(layer.keys.len(), 4);
    assert_eq!(layer.keys[3].frame, 65535.);
    let periods = layer.periods.as_ref().unwrap();
    assert_eq!((periods.scale, periods.color, periods.uv), (2, 2, [0, 0]));

    // An unbounded acceleration needs one integration step per tick.
    let movement = 48 + (word(&data, 60) >> 8) as usize;
    put(&mut data, movement + 48, 1f32.to_bits());
    let effect = decode(&data)?;
    assert_eq!(effect.layers[0].keys.len(), 4097);
    assert!(effect.warnings.iter().any(|s| s.contains("budget")));
    put(&mut data, 8, u32::MAX);
    assert!(decode(&data).is_err());
    Ok(())
}

#[test]
fn animated_emitter_translation_is_baked_without_a_parent_bone() -> Result<()> {
    let mut data = emitted()?;
    let joint = 48 + word(&data, 64) as usize;
    data[joint + 106..joint + 108].copy_from_slice(&112u16.to_le_bytes());
    data.extend(2u32.to_le_bytes());
    for (age, y) in [(0u32, 20f32), (2, 40.)] {
        data.extend(age.to_le_bytes());
        data.extend(
            [0., 0., y, 0., 0., 0.]
                .into_iter()
                .flat_map(f32::to_le_bytes),
        );
    }
    let size = data.len() as u32 - 48;
    put(&mut data, 8, size);
    let effect = decode(&data)?;
    assert!(effect.warnings.is_empty());
    let l = &effect.layers[0];
    assert_eq!(l.joint, None);
    assert_eq!(l.keys[0].position, [0., 20., 0.]);
    assert!((l.keys[1].position[1] - 34.).abs() < 1e-5);
    Ok(())
}

#[test]
fn damaged_tracks_and_generators_leave_siblings_visible() -> Result<()> {
    let mut data = emitted()?;
    let m = 48 + (word(&data, 52) >> 8) as usize;
    let color = m + half(&data, m + 66) as usize;
    data[color] = 255;
    let uv = m + half(&data, m + 308) as usize;
    put(&mut data, uv + 48, u32::MAX);
    put(&mut data, 12, f32::NAN.to_bits());
    let len = data.len();
    // Add a second generator sharing the same blocks. Move only the directory.
    let joint = word(&data, 64);
    let mut row = data[48..64].to_vec();
    row[4] = 1;
    data.splice(64..64, row);
    put(&mut data, 8, (len - 48 + 16) as u32);
    put(&mut data, 16, 0x10002);
    put(&mut data, 80, joint + 16);
    for i in (48..80).step_by(4) {
        let value = word(&data, i);
        put(&mut data, i, value + (16 << 8));
    }
    let effect = decode(&data)?;
    assert_eq!(effect.fps, 60.);
    assert_eq!(effect.layers.len(), 1);
    assert!(effect.warnings.len() >= 4, "{:?}", effect.warnings);
    assert_eq!(effect.layers[0].keys[2].uv, [0., 0.25]);
    put(&mut data, 68, 0xffff_ff05);
    assert_eq!(decode(&data)?.layers.len(), 1);
    for i in 0..data.len() {
        assert!(decode(&data[..i]).is_err());
    }
    Ok(())
}

#[test]
fn loops_hold_atlas_tiles_and_interpolate_linear_channels() -> Result<()> {
    let mut b = vec![0; 44];
    put(&mut b, 4, 0x4000_0003);
    for (i, (frame, value)) in [(0, 0f32), (2, 6.), (4, 9.)].into_iter().enumerate() {
        put(&mut b, 8 + i * 12, frame);
        put(&mut b, 12 + i * 12, value.to_bits());
    }
    let curve = curves::Curve::floats(&b, 4)?;
    assert_eq!(
        [1, 2, 3, 4, 5].map(|t| curve.at(t, [0.])[0]),
        [3., 6., 3., 0., 3.]
    );
    put(&mut b, 4, 0x1800_0003);
    let curve = curves::Curve::floats(&b, 4)?;
    assert_eq!(
        [1, 2, 3, 4, 5].map(|t| curve.at(t, [0.])[0]),
        [0., 6., 6., 9., 9.]
    );
    put(&mut b, 12, f32::NAN.to_bits());
    assert!(curves::Curve::<1>::floats(&b, 4).is_err());
    put(&mut b, 4, 3);
    put(&mut b, 12, 1f32.to_bits());
    put(&mut b, 8, 2);
    let duplicate = curves::Curve::floats(&b, 4)?;
    assert_eq!(duplicate.at(2, [0.]), [1.]);
    assert_eq!(duplicate.at(3, [0.]), [7.5]);
    Ok(())
}

fn billboard() -> Result<Effect> {
    let mut efl = vec![0; 48 + 256 + 416];
    efl[..8].copy_from_slice(b"EFL\0\x06\x03\x12\x20");
    put(&mut efl, 8, 256 + 416);
    put(&mut efl, 12, 60f32.to_bits());
    put(&mut efl, 16, 0x10001);
    let b = &mut efl[48..];
    put(b, 0, 32 << 8);
    put(b, 4, 256 << 8);
    put(b, 8, 128 << 8);
    put(b, 16, 144);
    put(b, 32 + 72, 1);
    put(b, 32 + 76, 1);
    put(b, 128 + 4, 8);
    for i in [8, 16, 24, 60] {
        put(b, 144 + i, 1f32.to_bits());
    }
    let m = &mut b[256..];
    for i in [28, 40, 384, 400] {
        put(m, i, 1f32.to_bits());
    }
    put(m, 72, u32::MAX);
    put(m, 76, u32::MAX);
    put(m, 80, 3);
    put(m, 88, 0.5f32.to_bits());
    m[112..115].copy_from_slice(b"tex");
    m[304..307].copy_from_slice(b"ean");
    put(m, 376, 0.25f32.to_bits());
    decode(&efl)
}

fn two_tiles() -> Vec<u8> {
    let mut data = vec![0; 96];
    data[..8].copy_from_slice(b"EAN\0\x24\x02\x12\x20");
    put(&mut data, 8, 80);
    put(&mut data, 12, 0x0100_0001);
    put(&mut data, 16, 32);
    put(&mut data, 20, 2);
    for i in 0..2 {
        let row = &mut data[48 + i * 24..];
        put(row, 0, 32 * i as u32);
        put(row, 4, (64 << 16) | 32);
        put(row, 8, (i as f32 * 0.25).to_bits());
        put(row, 16, ((i + 1) as f32 * 0.25).to_bits());
        put(row, 20, 0.5f32.to_bits());
    }
    data
}

#[test]
fn ean_uses_explicit_rectangles_and_binds_once_per_path() -> Result<()> {
    let mut effect = billboard()?;
    effect.layers.extend(billboard()?.layers);
    let mut reads = 0;
    resolve_animations(&mut effect, |name| {
        reads += 1;
        assert_eq!(name, "ean");
        Ok(two_tiles())
    });
    resolve_animations(&mut effect, |_| panic!("already resolved"));
    assert_eq!(reads, 1);
    assert!(effect.warnings.is_empty(), "{:?}", effect.warnings);
    assert_eq!(effect.layers.len(), 2);
    for layer in effect.layers {
        assert!(layer.billboard && layer.model.is_empty());
        assert_eq!(layer.texture.as_deref(), Some("tex"));
        assert_eq!(layer.keys[2].rotation, [0., 0., 0.5]);
        assert_eq!(layer.keys[2].scale, [32., 64., 1.]);
        assert_eq!(
            layer.atlas.unwrap().frames,
            [0., 0., 0.25, 0.5, 0.25, 0., 0.25, 0.5]
        );
    }
    Ok(())
}

#[test]
fn corrupt_or_unavailable_ean_never_draws_the_whole_sheet() -> Result<()> {
    for at in [8, 12, 16, 20, 56, 64] {
        let mut bytes = two_tiles();
        put(&mut bytes, at, u32::MAX);
        let mut effect = billboard()?;
        effect.layers.extend(decode(&emitted()?)?.layers);
        resolve_animations(&mut effect, |_| Ok(bytes.clone()));
        assert_eq!(effect.layers.len(), 1);
        assert!(effect.layers[0].texture.is_none());
        assert!(effect.warnings.iter().any(|s| s.contains(".ean")));
    }
    let mut oversize = billboard()?;
    oversize.layers[0].keys[0].scale[0] = f32::MAX;
    resolve_animations(&mut oversize, |_| Ok(two_tiles()));
    assert!(oversize.layers.is_empty() && !oversize.warnings.is_empty());
    let mut effect = billboard()?;
    resolve_animations(&mut effect, |_| anyhow::bail!("missing EAN"));
    assert!(effect.layers.is_empty());
    assert!(effect.warnings.iter().any(|s| s.contains("missing EAN")));
    Ok(())
}

/// Optional local regression. Reads archived members in memory only.
#[test]
#[ignore = "requires local GU, Frontier, Accel Axe and Tarnished ARCs"]
fn local_particle_archives() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let romfs = std::env::var_os("MHGU_ROMFS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("game_resources/mhgu"));
    for path in [
        romfs.join("nativeNX/arc/player/quest/w00.arc"),
        romfs.join("nativeNX/arc/enemy/em030_00.arc"),
        root.join("dist/mods/1-frontier-weapons/romfs/nativeNX/arc/frontier/tonfa.arc"),
        root.join("dist/mods/1-frontier-weapons/romfs/nativeNX/arc/frontier/relics.arc"),
        root.join("plugins/accel-axe/dist/accel-axe/romfs/nativeNX/arc/xr/accel_axe.arc"),
        root.join("dist/mods/8-er-weapons/romfs/nativeNX/arc/er/tarnished.arc"),
    ] {
        let archive = std::fs::read(&path).with_context(|| path.display().to_string())?;
        let entries = arc::entries(&archive)?;
        let read_ean = |name: &str| -> Result<Vec<u8>> {
            entries
                .iter()
                .find(|e| e.kind == EAN && e.name == name)
                .context("missing GU EAN")?
                .unpack()
        };
        let mut sprites = 0;
        let mut refs = Vec::new();
        let mut files = 0;
        let mut layers = 0;
        for entry in &entries {
            if entry.kind == gu::PEL {
                let data = entry.unpack()?;
                let rows = references(&data)?;
                assert_eq!(
                    list(&data)?,
                    rows.iter().map(|r| r.path.as_str()).collect::<Vec<_>>()
                );
                // The same numeric selector addresses two different EFLs.
                // The second selects just two layers and follows bone 2.
                if entry.name == r"effect\pel\pl\w00_800" {
                    let same: Vec<_> = rows.iter().filter(|r| r.selector == 903).collect();
                    assert_eq!(same.len(), 2);
                    assert_ne!(same[0].path, same[1].path);
                    let r = same[1];
                    assert_eq!(
                        (r.group, r.joint, r.attachment, r.orientation),
                        (2, Some(2), 0, 1)
                    );
                    let efl = entries
                        .iter()
                        .find(|e| e.name == r.path && e.kind == gu::EFL)
                        .context("missing GU actor EFL")?
                        .unpack()?;
                    let visible = decode_for(&efl, r)?;
                    assert_eq!(visible.layers.len(), 2);
                    assert!(
                        visible
                            .layers
                            .iter()
                            .all(|l| l.joint == Some(2) && l.duration == 14.)
                    );
                }
                refs.extend(rows);
            }
            if entry.kind != gu::EFL {
                continue;
            }
            let data = entry.unpack()?;
            let mut effect = decode(&data).with_context(|| entry.name.to_owned())?;
            resolve_animations(&mut effect, read_ean);
            let quads = (0..usize::from(half(&data, 16)))
                .filter(|i| matches!(data[52 + 16 * i], 0 | 2))
                .count();
            sprites += quads;
            let models = (0..usize::from(half(&data, 16)))
                .filter(|i| data[52 + 16 * i] == 5)
                .count();
            assert_eq!(
                effect.layers.len(),
                models + quads,
                "{} {:?}",
                entry.name,
                effect.warnings
            );
            for l in &effect.layers {
                assert!(l.joint.is_none() && l.duration > 0.);
                if let Some(tex) = &l.texture {
                    assert!(
                        entries
                            .iter()
                            .any(|e| e.kind == arc::TEXTURE && e.name == tex)
                    );
                    assert!(l.model.is_empty());
                    let atlas = l.atlas.as_ref().context("no sprite atlas")?;
                    assert!(!atlas.frames.is_empty());
                } else {
                    assert!(!l.model.is_empty());
                }
                assert_eq!(l.keys.first().unwrap().frame, 0.);
                assert_eq!(l.keys.last().unwrap().frame, l.duration);
                assert!(l.keys.windows(2).all(|k| k[0].frame < k[1].frame));
            }
            if entry.name == r"effect\xr_ax\e14" {
                // ARM replay of A6C268 / AA0CDC at tick 2. The first two
                // corners are (-110, 15, 330) and (270, 15, 330).
                let quad = effect
                    .layers
                    .iter()
                    .find(|l| l.texture.as_deref() == Some(r"effect\xr_ax\t6"))
                    .context("missing oriented plane")?;
                assert_eq!((quad.start, quad.kind, quad.billboard), (2., 2, false));
                let k = quad.keys[1];
                assert_eq!(k.position, [80., 15., 140.]);
                assert_eq!(k.color, [254, 194, 150, 128]);
                assert_eq!(k.scale[..2], [380., 380.]);
                assert!((k.rotation[0] - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
            }
            if entry.name == r"er\tarnished_fx_ruins\e6" {
                let l = &effect.layers[0];
                assert_eq!(l.duration, 150.);
                let p = glam::Vec3::from(l.keys[1].position);
                assert!((p.length() - 10.88417).abs() < 0.001 && p.y > 10.);
            }
            // GU A94C10 / A956D8 offline draw samples, including a pair of
            // color keys sharing age 1 in the tonfa archive.
            if entry.name == r"effect\frontier_tf\e42" {
                let keys = &effect.layers[0].keys;
                assert_eq!([keys[1].color[3], keys[2].color[3]], [255, 29]);
            }
            if entry.name == r"effect\frontier_relics\e3" {
                let l = &effect.layers[0];
                let periods = l.periods.as_ref().context("missing aura periods")?;
                assert_eq!((l.duration, periods.scale, periods.color), (65535., 10, 40));
                assert!(l.keys.len() < 256);
            }
            files += 1;
            layers += models;
        }
        assert!(files > 0 && layers > 0 && !refs.is_empty());
        if path.ends_with("accel_axe.arc") {
            let selected = |selector| -> Result<Effect> {
                let r = refs
                    .iter()
                    .find(|r| r.selector == selector)
                    .context("missing selector")?;
                let e = entries
                    .iter()
                    .find(|e| e.kind == gu::EFL && e.name == r.path)
                    .context("missing EFL")?;
                decode_for(&e.unpack()?, r)
            };
            assert_eq!(refs[0].path, refs[1].path);
            assert_ne!(refs[0].mask, refs[1].mask);
            let mut burner = selected(0)?;
            resolve_animations(&mut burner, read_ean);
            assert_eq!(burner.layers.len(), 1, "{:?}", burner.warnings);
            let smoke = &burner.layers[0];
            assert_eq!(smoke.texture.as_deref(), Some(r"effect\xr_ax\t0"));
            assert_eq!(smoke.animation.as_deref(), Some(r"effect\xr_ax\a0"));
            let atlas = smoke.atlas.as_ref().unwrap();
            assert_eq!(
                (atlas.first, atlas.span, atlas.flags, atlas.speed),
                (0, 15, 0xc03, 0.3)
            );
            assert_eq!(atlas.frames.len(), 64);
            assert_eq!(atlas.frames[60..], [0.75, 0.75, 0.25, 0.25]);
            assert!(smoke.billboard);
            assert_eq!(smoke.duration, 24.);
            assert_eq!(smoke.keys[1].color, [72, 58, 52, 19]);
            assert!((smoke.keys[1].scale[0] - 30.24).abs() < 1e-4);
            assert!(
                burner
                    .warnings
                    .iter()
                    .any(|w| w.contains(r"EAN effect\xr_ax\a1"))
            );
            for (selector, delay) in [(8, 30.), (31, 10.)] {
                let effect = selected(selector)?;
                let l = &effect.layers[0];
                assert_eq!((l.start, l.group, l.duration), (delay, 2, 14.));
                assert_eq!(effect.layers[1].start, delay + 4.);
                let first = &l.keys[usize::from(l.first_age)];
                assert!((first.scale[0] - 94.8).abs() < 0.001);
                assert!((first.position[1] - 108.).abs() < 0.001);
            }
            let wake = selected(6)?;
            let l = &wake.layers[0];
            assert_eq!((l.repeats, l.interval, l.duration), (0, 7., 14.));
            assert!((l.keys[0].scale[0] - 12.54).abs() < 0.001);
            assert_eq!(l.keys[1].color, [238, 238, 238, 169]);
            assert!((l.keys[1].scale[0] - 13.794).abs() < 0.001);
        }
        println!(
            "{}: {} PEL entries, {files} EFL, {layers} model layers, {sprites} sprites",
            path.file_name().unwrap().to_string_lossy(),
            refs.len()
        );
    }
    Ok(())
}
