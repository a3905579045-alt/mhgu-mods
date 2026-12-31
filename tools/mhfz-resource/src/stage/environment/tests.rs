use super::*;
use crate::stage::StagePac;

const FOG: usize = 16;
const GRADIENT: usize = FOG + 2 * 24;
const EVENTS: usize = GRADIENT + 32;
const LIGHT: usize = EVENTS + 8 * 4 + 32;

fn sample() -> NsoBundle {
    // Two events share the gradient and lights. Fog keys are in reverse event order.
    let mut bytes = vec![0; LIGHT + 68 + 16];
    let header = [1, 2, 1, 8, 1, 1, 1, 30].map(u16::to_le_bytes);
    bytes[..16].copy_from_slice(header.as_flattened());
    for (pos, id, start) in [(FOG, 42, 10f32), (FOG + 24, 41, 0f32)] {
        bytes[pos + 4..pos + 8].copy_from_slice(&start.to_le_bytes());
        bytes[pos + 8..pos + 12].copy_from_slice(&750f32.to_le_bytes());
        bytes[pos + 12..pos + 16].copy_from_slice(&1f32.to_le_bytes());
        bytes[pos + 16..pos + 24].copy_from_slice(&[3, 5, 7, 11, 1, 0, id, 1]);
    }
    let g = &mut bytes[GRADIENT..EVENTS];
    g[4..8].copy_from_slice(&1f32.to_le_bytes());
    g[8..24].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);
    g[24..29].copy_from_slice(&[51, 0, 1, 0, 1]);
    let events = bytes[EVENTS..EVENTS + 32].as_chunks_mut::<16>().0;
    for (slot, event) in [1, 2].into_iter().zip(events) {
        let commands = [(3, 40 + slot), (2, 51), (1, 61), (7, 0)];
        let rows = commands.map(|(op, id)| [slot, op, id, 0]);
        event.copy_from_slice(rows.as_flattened());
    }
    let l = &mut bytes[LIGHT..LIGHT + 68];
    l[4..8].copy_from_slice(&1f32.to_le_bytes());
    let directions = [-1., 2., 3., 4., 5., -6., 0., 0., 0.].map(f32::to_le_bytes);
    l[8..44].copy_from_slice(directions.as_flattened());
    l[44..63].copy_from_slice(&[
        61, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 14, 15, 16, 17, 18, 19,
    ]);
    l[64..68].copy_from_slice(&[1, 0, 1, 0]);
    NsoBundle {
        stage_slot: 30,
        placements: vec![],
        environment: bytes,
        nsos: Default::default(),
    }
}

#[test]
fn resolves_event_operands_and_preserves_source_channels() -> Result<()> {
    let bundle = sample();
    let env = bundle.environment_for_slot(2)?;
    assert_eq!(bundle.environment_for_slot(1)?.fog_start, 0.);
    assert_eq!((env.fog_start, env.fog_end), (10., 750.));
    assert_eq!(env.fog_rgba, [3, 5, 7, 11]);
    assert_eq!(
        env.gradient_rgba,
        [
            [1, 2, 3, 4],
            [5, 6, 7, 8],
            [9, 10, 11, 12],
            [13, 14, 15, 16]
        ]
    );
    assert_eq!(
        env.lights.map(|l| l.direction),
        [[-1., 2., 3.], [4., 5., -6.], [0.; 3]]
    );
    assert_eq!(
        env.lights.map(|l| l.diffuse),
        [[1, 2, 3], [4, 5, 6], [7, 8, 9]]
    );
    assert_eq!(
        env.lights.map(|l| l.ambient),
        [[11, 12, 13], [14, 15, 16], [17, 18, 19]]
    );
    Ok(())
}

#[test]
fn rejects_every_truncation_and_unknown_versions() {
    let mut bundle = sample();
    bundle.environment[0] = 2;
    assert!(bundle.environment_for_slot(1).is_err());
    bundle.environment[0] = 1;
    while bundle.environment.pop().is_some() {
        assert!(
            bundle.environment_for_slot(1).is_err(),
            "length {}",
            bundle.environment.len()
        );
    }
}

#[test]
fn rejects_missing_or_unsupported_events_and_tracks() {
    assert!(sample().environment_for_slot(3).is_err());
    for (at, value) in [
        (EVENTS + 1, 5),    // delay
        (EVENTS + 3, 1),    // u16 operand must not alias the low byte
        (EVENTS + 5, 3),    // repeated command
        (EVENTS + 9, 7),    // missing lights
        (EVENTS + 12, 2),   // missing terminator before the next event
        (FOG + 22, 41),     // two keys for one track
        (FOG + 24, 10),     // nonzero key time
        (FOG + 24 + 20, 3), // fade across multiple updates
        (GRADIENT + 25, 1), // not a screen gradient
        (GRADIENT + 28, 0), // transient
        (LIGHT + 7, 0),     // partial weight
        (LIGHT + 44, 60),   // missing light track
    ] {
        let mut bundle = sample();
        bundle.environment[at] = value;
        assert!(bundle.environment_for_slot(1).is_err(), "offset {at:#x}");
    }
}

#[test]
fn rejects_invalid_distances_and_nonfinite_directions() {
    for (pos, value) in [
        (FOG + 4, 800f32),
        (FOG + 8, f32::NAN),
        (LIGHT + 40, f32::INFINITY),
    ] {
        let mut bundle = sample();
        bundle.environment[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
        assert!(bundle.environment_for_slot(2).is_err());
    }
}

#[test]
#[ignore = "requires MHFZ_DAT"]
fn local_ancient_ruins_environments() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("MHFZ_DAT")?).join("stage");
    for (stage, main, fill) in [
        (460, [220; 3], [175, 182, 182]),
        (461, [245, 250, 255], [10, 20, 20]),
    ] {
        let pac = StagePac::parse(std::fs::read(dir.join(format!("st{stage}.pac")))?)?;
        let bundle = pac.nso_bundle.unwrap();
        let bytes = &bundle.environment;
        assert_eq!(bytes.len(), 0x368);
        for i in 0..6 {
            let env = bundle.environment_for_slot(i as u8 + 1)?;
            let fog = 0x10 + i * 24;
            let gradient = 0xa0 + i * 32;
            let light = 0x1c0 + i * 68;
            assert_eq!(env.fog_start.to_le_bytes(), bytes[fog + 4..fog + 8]);
            assert_eq!(env.fog_end.to_le_bytes(), bytes[fog + 8..fog + 12]);
            assert_eq!(env.fog_rgba, bytes[fog + 16..fog + 20]);
            assert_eq!(
                env.gradient_rgba.as_flattened(),
                &bytes[gradient + 8..gradient + 24]
            );
            assert_eq!(
                env.lights.map(|l| l.diffuse).as_flattened(),
                &bytes[light + 45..light + 54]
            );
            assert_eq!(
                env.lights.map(|l| l.ambient).as_flattened(),
                &bytes[light + 54..light + 63]
            );
            let directions = env.lights.map(|l| l.direction);
            for (j, component) in directions.as_flattened().iter().enumerate() {
                let pos = light + 8 + j * 4;
                assert_eq!(component.to_le_bytes(), bytes[pos..pos + 4]);
            }
        }
        let day = bundle.environment_for_slot(1)?;
        assert_eq!((day.fog_start, day.fog_end), (50., 70000.));
        assert_eq!(day.fog_rgba, [238, 238, 255, 255]);
        assert_eq!(
            day.gradient_rgba,
            [[228, 242, 255, 37], [228, 242, 255, 37], [0; 4], [0; 4]]
        );
        assert_eq!(day.lights.map(|l| l.diffuse), [main, fill, [102, 102, 107]]);
        assert!(bundle.environment_for_slot(0).is_err());
        assert!(bundle.environment_for_slot(7).is_err());
    }
    Ok(())
}
