use super::*;
use glam::Vec4;
use mhgu_resource::lmt::{Track as Source, Usage, Writer};

fn put(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

// Start with a v67 directory, event tables and one constant track. Replace
// the track with hand-packed native keys and unit bounds.
fn native(kind: u8, channel: u8, frames: u32, keys: &[u8]) -> Result<Vec<u8>> {
    let mut writer = Writer::new(1)?;
    let source = Source {
        bone: if channel >= 3 { 255 } else { 7 },
        usage: Usage::Rotation,
        samples: vec![Vec4::W],
    };
    writer.clip_with_loop(0, frames, &[source], Some(frames - 1))?;
    let mut data = writer.finish();
    let table = Bank::new(&data)?.header(0)?.tracks_offset as usize;
    data[table] = kind;
    data[table + 1] = channel;
    let offset = data.len() as u32;
    put(&mut data, table + 32, offset);
    data.extend(
        [1f32, 1., 1., 1., 0., 0., 0., 0.]
            .into_iter()
            .flat_map(f32::to_le_bytes),
    );
    put(&mut data, table + 8, keys.len() as u32);
    put(&mut data, table + 12, offset + 32);
    data.extend(keys);
    Ok(data)
}

fn curve(kind: u8, channel: u8, frames: u32, keys: &[u8]) -> Result<Track> {
    let mut clip = decode(&native(kind, channel, frames, keys)?, 0)?;
    assert!(clip.warnings.is_empty(), "{:?}", clip.warnings);
    Ok(clip.tracks.remove(0))
}

#[test]
fn sparse_directory_and_ported_curves() -> Result<()> {
    let mut writer = Writer::new(5)?;
    let tracks = [
        Source {
            bone: 255,
            usage: Usage::RootTranslation,
            samples: vec![Vec4::ZERO, Vec4::X, Vec4::X * 2.],
        },
        Source {
            bone: 20,
            usage: Usage::Rotation,
            samples: vec![Vec4::W, -Vec4::W, Vec4::X],
        },
        Source {
            bone: 0,
            usage: Usage::Scale,
            samples: vec![Vec4::ONE],
        },
    ];
    writer.clip_with_loop(3, 3, &tracks, Some(1))?;
    let data = writer.finish();
    let list = slots(&data)?;
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].slot, list[0].tracks, list[0].frames), (3, 3, 3));
    assert_eq!(list[0].loop_frame, Some(1));
    assert!(decode(&data, 0).is_err());
    assert!(decode(&data, usize::MAX).is_err());
    let clip = decode(&data, 3)?;
    assert!(clip.warnings.is_empty(), "{:?}", clip.warnings);
    assert!(clip.events.is_empty());
    assert_eq!(clip.loop_frame, Some(1));
    let root = &clip.tracks[0];
    assert_eq!((root.bone, root.channel), (255, 4));
    assert_eq!(root.times, [0., 1., 2.]);
    assert_eq!(root.values[0], 0.);
    assert_eq!(root.values[6], 2.);
    assert_eq!(
        clip.tracks[1].values,
        [0., 0., 0., 1., 0., 0., 0., 1., 1., 0., 0., 0.]
    );
    assert_eq!(clip.tracks[2].times, [0.]);
    assert_eq!(clip.tracks[2].values, [1., 1., 1.]);
    Ok(())
}

#[test]
fn native_vectors_preserve_margins_and_sparse_times() -> Result<()> {
    let mut keys = Vec::new();
    for (x, dt) in [(-42.5_f32, 300_u32), (9., 0)] {
        keys.extend(x.to_le_bytes());
        keys.extend([0; 8]);
        keys.extend(dt.to_le_bytes());
    }
    let path = curve(3, 4, 301, &keys)?;
    assert_eq!(path.times, [0., 300.]);
    assert_eq!(path.values, [-42.5, 0., 0., 9., 0., 0.]);

    // Even at one key per frame, a retail Linear16 may use the margin.
    let keys = [8u16, 32768, 65528, 1, 65528, 8, 8, 0]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    let dense = curve(4, 1, 2, &keys)?;
    assert_eq!(dense.values, [0., 0.5, 1., 1., 0., 0.]);
    let sparse = curve(5, 5, 8, &[8, 128, 248, 7, 248, 8, 8, 0])?;
    assert_eq!(sparse.times, [0., 7.]);
    assert_eq!(sparse.values, dense.values);
    Ok(())
}

#[test]
fn native_rotation_starts_with_buffer_even_when_reference_is_loop_pose() -> Result<()> {
    let first = 6u32 << 28 | 120 << 21 | 8 << 14 | 8 << 7 | 8;
    let last = 8u32 << 21 | 8 << 14 | 8 << 7 | 120;
    let keys = [first.to_le_bytes(), last.to_le_bytes()].concat();
    let track = curve(7, 3, 7, &keys)?;
    assert_eq!(track.times, [0., 6.]);
    assert_eq!(track.values, [1., 0., 0., 0., 0., 0., 0., 1.]);
    for kind in 11..=13 {
        let bits = 8192u32 << 14 | 16376;
        let track = curve(kind, 0, 1, &bits.to_le_bytes())?;
        let mut expected = Vec4::W * 0.5;
        expected[usize::from(kind - 11)] = 1.;
        assert!(Vec4::from_slice(&track.values).abs_diff_eq(expected.normalize(), 1e-6));
    }
    Ok(())
}

#[test]
fn split_components_cross_word_and_byte_boundaries() -> Result<()> {
    for (kind, mut key, expected) in [
        (14, vec![8, 128, 0, 255, 0, 8], Vec4::new(0., 1., 2., 1.)),
        (15, vec![4, 5, 6, 7, 11], Vec4::new(1., 2., 7., 3.)),
    ] {
        let last = key.clone();
        *key.last_mut().unwrap() |= 9 << 4;
        key.extend(last);
        let track = curve(kind, 0, 10, &key)?;
        assert_eq!(track.times, [0., 9.]);
        for &sample in track.values.as_chunks::<4>().0 {
            assert!(Vec4::from_array(sample).abs_diff_eq(expected.normalize(), 1e-6));
        }
    }
    Ok(())
}

#[test]
fn events_emit_only_on_rising_edges_and_survive_a_bad_group() -> Result<()> {
    let mut writer = Writer::new(1)?;
    writer.clip(0, 10, &[])?;
    writer.equipment_timeline(0, &[0, 71], &[(1, 2), (3, 3), (2, 2), (1, 0)])?;
    let mut data = writer.finish();
    let groups = Bank::new(&data)?.header(0)?.events_offset as usize;
    put(&mut data, groups + 72 + 64, u32::MAX);
    let group = groups + 3 * 72;
    data[group + 62..group + 64].copy_from_slice(&790u16.to_le_bytes());
    let runs = data.len() as u32;
    put(&mut data, group + 64, 2);
    put(&mut data, group + 68, runs);
    data.extend([0u32, 1, 1 << 31, 9].into_iter().flat_map(u32::to_le_bytes));
    let clip = decode(&data, 0)?;
    assert_eq!(clip.warnings.len(), 1);
    let events = clip
        .events
        .iter()
        .map(|e| (e.frame, e.group, e.kind))
        .collect::<Vec<_>>();
    assert_eq!(events, [(0, 0, 0), (1, 3, 790), (2, 0, 71), (7, 0, 0)]);
    Ok(())
}

#[test]
fn corrupt_data_is_bounded_and_does_not_poison_sibling_tracks() -> Result<()> {
    let mut writer = Writer::new(2)?;
    let tracks = [Vec4::ZERO, Vec4::W, -Vec4::W].map(|value| Source {
        bone: 1,
        usage: Usage::Rotation,
        samples: vec![value],
    });
    writer.clip(1, 4, &tracks)?;
    let mut data = writer.finish();
    put(&mut data, 8, u32::MAX);
    assert_eq!(slots(&data)?[0].slot, 1);
    assert!(decode(&data, 0).is_err());
    let bank = Bank::new(&data)?;
    let header = bank.directory.offsets[1] as usize;
    let table = bank.header(1)?.tracks_offset as usize;
    data[table + 36] = 99;
    put(&mut data, header + 12, 10);
    let clip = decode(&data, 1)?;
    assert_eq!(clip.loop_frame, None);
    assert_eq!(clip.warnings.len(), 3);
    assert_eq!(clip.tracks.len(), 2);
    assert_eq!(clip.tracks[0].values, Vec4::W.to_array());
    assert_eq!(clip.tracks[1].values, (-Vec4::W).to_array());
    assert!(!serde_json::to_string(&clip.tracks)?.contains("null"));
    put(&mut data, header + 4, u32::MAX);
    assert!(decode(&data, 1).is_err());
    put(&mut data, header + 4, 1);
    put(&mut data, header + 8, u32::MAX);
    assert!(decode(&data, 1).is_err());
    assert!(slots(&data[..15]).is_err());
    data[4] = 66;
    assert!(slots(&data).is_err());
    Ok(())
}

#[test]
fn invalid_keys_use_a_finite_reference_instead() -> Result<()> {
    for (kind, keys) in [
        (
            3,
            [f32::INFINITY, 0., 0., 0.]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect(),
        ),
        (5, vec![8, 8, 8, 0, 8, 8, 8, 0]),
        (5, vec![8, 8, 8, 20, 8, 8, 8, 0]),
        (5, vec![8, 8, 8]),
    ] {
        let clip = decode(&native(kind, 1, 5, &keys)?, 0)?;
        assert_eq!(clip.warnings.len(), 1);
        assert_eq!(clip.tracks[0].times, [0.]);
        assert_eq!(clip.tracks[0].values, [0.; 3]);
    }
    let mut data = native(5, 1, 2, &[8, 8, 8, 1, 8, 8, 8, 0])?;
    data.pop();
    assert_eq!(decode(&data, 0)?.warnings.len(), 1);
    Ok(())
}

#[test]
#[ignore = "requires GU RomFS and dist/mods/1-frontier-weapons"]
fn local_retail_and_ported_great_sword() -> Result<()> {
    use mhgu_resource::{arc, lmt::baked};
    use std::path::{Path, PathBuf};

    fn bank(path: PathBuf, name: &str) -> Result<Vec<u8>> {
        let archive = std::fs::read(&path).with_context(|| path.display().to_string())?;
        arc::entries(&archive)?
            .into_iter()
            .find(|entry| entry.kind == arc::MOTION && entry.name == name)
            .with_context(|| format!("missing LMT {name}"))?
            .unpack()
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let romfs = std::env::var_os("MHGU_ROMFS")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("game_resources/mhgu"));
    let retail = bank(
        romfs.join("nativeNX/arc/player/quest/w00.arc"),
        r"player\mot\w00\w00",
    )?;
    let clip = decode(&retail, 51)?;
    assert_eq!(
        (clip.frames, clip.loop_frame, clip.tracks.len()),
        (129, Some(76), 21)
    );
    assert!(clip.warnings.is_empty());
    let path = clip
        .tracks
        .iter()
        .find(|t| t.bone == 255 && t.channel == 4)
        .unwrap();
    assert_eq!(path.times, [0., 8., 14., 19., 23., 27., 128.]);
    assert!((path.values[2] - 1.390044).abs() < 1e-5);
    assert!((path.values[17] - 13.).abs() < 1e-5);
    assert_eq!(
        (
            clip.events[0].frame,
            clip.events[0].group,
            clip.events[0].kind
        ),
        (0, 0, 3)
    );

    let ported = bank(
        root.join("dist/mods/1-frontier-weapons/romfs/nativeNX/arc/frontier/gs.arc"),
        r"player\mot\frontier_gs\4",
    )?;
    let clip = decode(&ported, 1)?;
    let raw = baked::Clip::at(&ported, Bank::new(&ported)?.directory.offsets[1])?;
    assert!(clip.warnings.is_empty());
    assert_eq!(clip.tracks.len(), raw.tracks.len());
    for (track, row) in clip.tracks.iter().zip(raw.tracks) {
        let samples = row.samples(&ported, clip.frames)?;
        assert_eq!(track.times.len(), samples.len());
        for (i, sample) in samples.iter().enumerate() {
            assert_eq!(track.times[i], i as f32);
            if track.channel == 0 {
                let q = Vec4::from_slice(&track.values[4 * i..]);
                assert!(q.dot(sample.normalize()).abs() > 0.999999);
            } else {
                assert_eq!(track.values[3 * i..3 * i + 3], sample.truncate().to_array());
            }
        }
    }
    Ok(())
}
