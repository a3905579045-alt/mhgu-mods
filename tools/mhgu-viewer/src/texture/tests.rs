use super::*;
use std::io::Cursor;

fn decode(tex: &[u8]) -> Result<(usize, usize, Vec<u8>)> {
    let mut reader = png::Decoder::new(Cursor::new(png(tex)?)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels)?;
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    Ok((info.width as usize, info.height as usize, pixels))
}

#[test]
fn rgba8_round_trip() -> Result<()> {
    for (w, h) in [(1, 1), (63, 29), (133, 257)] {
        let rgba: Vec<_> = (0..w * h * 4).map(|i| (i ^ (i >> 9)) as u8).collect();
        let tex = mhgu_resource::tex::rgba8(w, h, &rgba)?;
        assert_eq!(decode(&tex)?, (w as usize, h as usize, rgba));
    }
    Ok(())
}

fn set(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn surface(format: u8, width: u32, height: u32, bytes: u32) -> Vec<u8> {
    let mut tex = vec![0; 24 + bytes as usize];
    tex[..4].copy_from_slice(b"TEX\0");
    set(&mut tex, 4, 0x2000_80a0);
    set(&mut tex, 8, (height << 19) | (width << 6) | 1);
    tex[12..16].copy_from_slice(&[1, format, 1, 0]);
    set(&mut tex, 16, bytes);
    tex
}

#[test]
fn compressed_channels_and_alpha() -> Result<()> {
    let mut tex = surface(0x13, 4, 4, 512);
    // In BC1 selector 3 means transparent when the blue endpoint precedes red.
    tex[24..32].copy_from_slice(&[31, 0, 0, 248, 0xe4, 0, 0, 0]);
    let (_, _, rgba) = decode(&tex)?;
    assert_eq!(&rgba[..8], &[0, 0, 255, 255, 255, 0, 0, 255]);
    assert_eq!(&rgba[12..16], &[0; 4]);

    tex.copy_within(24..32, 32);
    tex[24..32].fill(0x77);
    tex[13] = 0x15;
    assert_eq!(&decode(&tex)?.2[8..16], &[85, 0, 170, 119, 170, 0, 85, 119]);
    tex[13] = 0x17;
    tex[24..32].fill(0);
    tex[24] = 129;
    assert_eq!(&decode(&tex)?.2[8..16], &[85, 0, 170, 129, 170, 0, 85, 129]);
    tex[32..36].copy_from_slice(&[0, 248, 0, 248]);
    assert_eq!(&decode(&tex)?.2[12..16], &[255, 0, 0, 129]);

    tex[13] = 0x19;
    assert_eq!(decode(&tex)?.2, [129, 129, 129, 255].repeat(16));
    tex[13] = 0x1f;
    tex[32..40].fill(0);
    tex[32] = 73;
    assert_eq!(decode(&tex)?.2, [129, 73, 0, 255].repeat(16));
    Ok(())
}

#[test]
fn bc_blocks_across_gobs_and_partial_edges() -> Result<()> {
    // 9x9 BC4 blocks, two GOB columns and two GOBs high. Offset 8
    // deliberately leaves a gap between the table and the base mip.
    let mut tex = surface(0x19, 33, 35, 2048 + 8);
    set(&mut tex, 20, 8);
    for (offset, value) in [
        (0, 11),
        (8, 22),
        (16, 33),
        (512, 44),
        (1024, 55),
        (1536, 66),
    ] {
        tex[32 + offset] = value;
    }
    let (w, h, rgba) = decode(&tex)?;
    assert_eq!((w, h), (33, 35));
    for (x, y, value) in [
        (0, 0, 11),
        (7, 3, 22),
        (0, 4, 33),
        (2, 34, 44),
        (32, 1, 55),
        (32, 34, 66),
    ] {
        assert_eq!(rgba[(y * w + x) * 4], value);
    }
    Ok(())
}

#[test]
fn first_volume_slice_skips_other_depths() -> Result<()> {
    let mut volume = surface(0x07, 17, 8, 4 * 512);
    volume[7] = 0x30;
    volume[14] = 2;
    volume[24 + 512..24 + 516].copy_from_slice(&[1, 1, 1, 1]);
    volume[24 + 1024..24 + 1028].copy_from_slice(&[2, 3, 4, 0]);
    let (w, h, rgba) = decode(&volume)?;
    assert_eq!((w, h), (17, 8));
    assert_eq!(&rgba[64..68], &[2, 3, 4, 0]);
    volume[14] = 0;
    assert!(png(&volume).is_err());
    Ok(())
}

#[test]
fn cube_face_and_invalid_mips() -> Result<()> {
    let mut cube = surface(0x13, 4, 4, 6 * 512);
    cube[7] = 0x60;
    cube[12] = 6;
    cube.splice(16..16, [0; 108]);
    cube.splice(132..132, 512u32.to_le_bytes());
    cube[136..138].copy_from_slice(&0xf800u16.to_le_bytes());
    assert_eq!(decode(&cube)?.2, [255, 0, 0, 255].repeat(16));

    let mut tex = surface(7, 4, 4, 512);
    for end in 0..tex.len() {
        assert!(png(&tex[..end]).is_err());
    }
    for (at, value) in [
        (0, 0),
        (4, 0),
        (8, 1),
        (8, u32::MAX - 62),
        (8, 4 << 19 | 4 << 6),
        (12, 0x1ff01),
        (16, 511),
        (16, u32::MAX),
        (20, u32::MAX),
    ] {
        let mut bad = tex.clone();
        set(&mut bad, at, value);
        assert!(png(&bad).is_err(), "accepted {value:#x} at {at}");
    }
    // Mip 0 must never consume part of mip 1.
    tex[8] += 1;
    tex.splice(24..24, 256u32.to_le_bytes());
    assert!(png(&tex).is_err());
    Ok(())
}

fn effects() -> Result<Vec<u8>> {
    use mhgu_resource::mrl::{EffectCull, EffectMaterial, encode_effects};
    encode_effects(&["dust", "spark"].map(|name| EffectMaterial {
        name,
        atlas: format!(r"effect\{name}"),
        wrap: false,
        cull: EffectCull::None,
        color: [1.; 4],
        emission: [0.; 3],
    }))
}

#[test]
fn primary_binding_beats_normal_and_secondary_maps() -> Result<()> {
    let mut mrl = effects()?;
    let rows = word(&mrl, 24) as usize;
    let at = word(&mrl, rows + 52) as usize;
    let entries = materials(&mrl)?;
    assert_eq!(material_hash("dust"), 0x6bbf_751c);
    assert_ne!(material_hash("Dust"), entries[0].hash);
    assert_eq!(entries[0].hash, material_hash("dust"));
    assert_eq!(entries[0].blend, "alpha");
    assert_eq!(entries[1].texture.as_deref(), Some(r"effect\spark"));
    for (k, key) in [0x2266_0374, ALBEDO2, ALBEDO].into_iter().enumerate() {
        let cmd = at + 12 * k;
        set(&mut mrl, cmd, 3);
        set(&mut mrl, cmd + 4, if k == 2 { 1 } else { 2 });
        set(&mut mrl, cmd + 8, key);
    }
    set(&mut mrl, rows + 24, 0x4000_0003);
    for (state, flags, mode) in [
        (0x62b2_d186, 0x8c00_0000, "opaque"),
        (0x62b2_d186, 0x8d00_0000, "mask"),
        (0x23ba_f188, 0x9100_0000, "alpha"),
        (0xd3b1_d18e, 0x9100_0000, "add"),
        (0x04f9_218c, 0x8f00_0000, "add"),
        (0x6a58_31a4, 0x8f00_0000, "subtract"),
        (0xc406_419f, 0x9100_0000, "subtract"),
        (0xb293_5210, 0x8f00_0000, "multiply"),
    ] {
        set(&mut mrl, rows + 12, state);
        set(&mut mrl, rows + 28, flags);
        let entry = &materials(&mrl)?[0];
        assert_eq!(entry.blend, mode);
        assert_eq!(entry.texture.as_deref(), Some(r"effect\dust"));
        assert!(entry.warnings.is_empty());
    }
    set(&mut mrl, at + 28, 0);
    assert_eq!(
        materials(&mrl)?[0].texture.as_deref(),
        Some(r"effect\spark")
    );
    set(&mut mrl, at + 16, 0);
    assert_eq!(materials(&mrl)?[0].texture, None);
    Ok(())
}

#[test]
fn broken_material_is_local() -> Result<()> {
    let mrl = effects()?;
    let start = word(&mrl, 24) as usize;
    for at in [8, 12, 24] {
        let mut bad = mrl.clone();
        set(&mut bad, at, u32::MAX);
        assert!(materials(&bad).is_err());
    }
    let block = word(&mrl, start + 52) as usize;
    let binding = mrl[block..]
        .as_chunks::<12>()
        .0
        .iter()
        .position(|cmd| word(cmd, 8) == ALBEDO)
        .unwrap();
    for at in [
        start + 52,
        start + 24,
        start + 8,
        block + 12 * binding + 4,
        28 + 12,
    ] {
        let mut bad = mrl.clone();
        set(&mut bad, at, u32::MAX);
        let entries = materials(&bad)?;
        assert!(entries[0].texture.is_none() && !entries[0].warnings.is_empty());
        assert_eq!(entries[1].texture.as_deref(), Some(r"effect\spark"));
        assert!(entries[1].warnings.is_empty());
    }
    let mut unknown = mrl;
    set(&mut unknown, start + 12, u32::MAX);
    let rows = materials(&unknown)?;
    assert_eq!(rows[0].texture.as_deref(), Some(r"effect\dust"));
    assert!(!rows[0].warnings.is_empty() && rows[1].warnings.is_empty());
    Ok(())
}

/// Test actual MOD names rather than assuming the two tables have the same
/// order or length. For example lan127's first name is the third MRL row.
fn check_draw(
    archive: &[u8],
    model: &str,
    expected_blend: &str,
    expected_path: &str,
    dimensions: (usize, usize),
) -> Result<()> {
    use mhgu_resource::arc;
    let entries = arc::entries(archive)?;
    let read = |kind, path: &str| {
        entries
            .iter()
            .find(|e| e.kind == kind && e.name == path)
            .with_context(|| format!("missing {path}"))?
            .unpack()
    };
    let meshes = crate::model::decode(&read(arc::MODEL, model)?)?.meshes;
    let rows = materials(&read(arc::MATERIAL, model)?)?;
    let mut found = false;
    for mesh in meshes {
        let hash = material_hash(&mesh.material);
        let row = rows
            .iter()
            .find(|row| row.hash == hash)
            .context("missing material")?;
        assert!(row.warnings.is_empty());
        if row.blend == expected_blend {
            assert_eq!(row.texture.as_deref(), Some(expected_path));
            found = true;
        }
    }
    assert!(found, "no {expected_blend} draw in {model}");
    let (width, height, pixels) = decode(&read(arc::TEXTURE, expected_path)?)?;
    assert_eq!((width, height), dimensions);
    let pixels = pixels.as_chunks::<4>().0;
    assert!(pixels.iter().any(|p| p[3] != 0));
    assert!(pixels.iter().any(|p| p[3] != 255));
    Ok(())
}

#[test]
#[ignore = "requires MHGU_ROMFS pointing at a local Switch RomFS"]
fn retail_mask_and_additive_materials() -> Result<()> {
    let romfs = std::env::var_os("MHGU_ROMFS").context("set MHGU_ROMFS")?;
    let root = std::path::Path::new(&romfs).join("nativeNX/arc");
    check_draw(
        &std::fs::read(root.join("enemy/em001_00.arc"))?,
        r"enemy\em001\em001_00\mod\em001_00",
        "mask",
        r"enemy\em001\em001_00\mod\em001_00_BM",
        (1024, 1024),
    )?;
    check_draw(
        &std::fs::read(root.join("weapon/w03/127.arc"))?,
        r"weapon\w03\lan127\lan127",
        "add",
        r"weapon\w03\lan127\lan127_BM",
        (256, 128),
    )
}

#[test]
#[ignore = "requires a local dist/mods/8-er-weapons package"]
fn ported_particle_atlas() -> Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    check_draw(
        &std::fs::read(root.join("dist/mods/8-er-weapons/romfs/nativeNX/arc/er/tarnished.arc"))?,
        r"er\tarnished_fx_sc\fx0",
        "alpha",
        r"er\tarnished_fx_sc\t0",
        (512, 512),
    )
}

#[test]
fn autoplay_only_overrides_the_bound_channels() -> Result<()> {
    use mhgu_resource::mrl::animation::{
        Animation, Channel, Interpolation, Texture, Track, attach,
    };
    let mut mrl = effects()?;
    let clip = |name, auto_play, tracks| Animation {
        name,
        duration: 30,
        looping: true,
        auto_play,
        tracks,
    };
    let color = |channel, rgba| Track::Color(channel, Interpolation::Linear, vec![(0, rgba)]);
    attach(
        &mut mrl,
        0,
        5,
        &[
            clip(
                1,
                true,
                vec![
                    Track::Transparency(Interpolation::Linear, vec![(0, 0.25), (15, 1.)]),
                    color(Channel::Diffuse, [0.5, 0.5, 0.5, 0.]),
                    color(Channel::Albedo, [1., 0.5, 0.25, 1.]),
                    Track::Texture(Texture::Albedo, vec![(0, 2), (10, 1)]),
                ],
            ),
            clip(2, false, vec![color(Channel::Diffuse, [1.; 4])]),
        ],
    )?;
    let rows = materials(&mrl)?;
    assert_eq!(rows[0].color, [0.5, 0.25, 0.125, 0.25]);
    assert_eq!(rows[0].texture.as_deref(), Some(r"effect\spark"));
    assert_eq!(rows[0].wrap, "clamp");
    assert_eq!(rows[1].color, [1.; 4]);
    assert!(rows[0].warnings.is_empty());

    // Corrupt a key without losing the atlas or the other material.
    let first = word(&mrl, 24) as usize;
    let anim = word(&mrl, first + 56) as usize;
    let clip = anim + word(&mrl, anim + 4) as usize;
    let key = anim + word(&mrl, clip + 16) as usize;
    set(&mut mrl, key + 16, f32::NAN.to_bits());
    let rows = materials(&mrl)?;
    assert_eq!(rows[0].texture.as_deref(), Some(r"effect\dust"));
    assert_eq!(rows[0].color, [1.; 4]);
    assert!(!rows[0].warnings.is_empty() && rows[1].warnings.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires MHGU_ROMFS pointing at a local Switch RomFS"]
fn retail_zinogre_and_hunter_materials() -> Result<()> {
    use mhgu_resource::arc;
    let romfs = std::env::var_os("MHGU_ROMFS").context("set MHGU_ROMFS")?;
    let root = std::path::Path::new(&romfs).join("nativeNX/arc");
    let read = |file: &str, name: &str| -> Result<Vec<Material>> {
        let bytes = std::fs::read(root.join(file))?;
        let entry = arc::entries(&bytes)?
            .into_iter()
            .find(|e| e.kind == arc::MATERIAL && e.name == name)
            .context("missing MRL")?;
        materials(&entry.unpack()?)
    };
    let rows = read("enemy/em057_00.arc", r"enemy\em057\em057_00\mod\em057_00")?;
    assert!(
        rows.iter()
            .all(|m| m.warnings.is_empty() && m.wrap == "repeat")
    );
    assert_eq!(rows[0].blend, "mask");
    assert_eq!(rows[0].color, [0.9, 0.9, 0.9, 1.0]);
    assert_eq!(rows[0].alpha_cutoff, 10. / 255.);
    assert_eq!(rows[2].texture, rows[0].texture);
    assert_eq!(rows[2].blend, "opaque");
    for (i, opacity) in [(3, 0.3), (4, 0.157)] {
        assert_eq!(rows[i].blend, "add");
        assert_eq!(rows[i].color[3], opacity);
    }
    for piece in ["helm", "arm", "leg"] {
        let name = format!(r"player\mod\m\pl008\m_{piece}008");
        let rows = read(&format!("player/com/m/008/{piece}.arc"), &name)?;
        for row in &rows {
            assert_eq!(row.color, [1.; 4]);
            assert_eq!(row.wrap, "repeat");
            if let Some(path) = &row.texture {
                assert_eq!(path, &format!("{name}_BM"))
            }
        }
        if piece == "arm" {
            assert_eq!(rows[0].alpha_cutoff, 127. / 255.);
        }
    }
    Ok(())
}
