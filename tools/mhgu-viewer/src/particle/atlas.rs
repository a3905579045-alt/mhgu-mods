//! GU CE461C loads an EAN directory relative to byte 16. A69D00 and CAD7EC
//! select the sequence and starting frame; A6A004 advances it per EFL tick.
use super::{Effect, curves::Curve, half, number, word};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::collections::BTreeMap;

pub const EAN: u32 = 0x4e39_7417;

#[derive(Debug, Serialize)]
pub struct Atlas {
    /// Flat (u, v, width, height) in normalized texture coordinates.
    pub frames: Vec<f32>,
    pub sequence: u8,
    pub flags: u16,
    pub first: u16,
    pub span: u16,
    pub speed: f32,
    /// Explicit frame numbers, or accumulated frame deltas when driven by a rate track.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub track: Vec<f32>,
}

impl Atlas {
    pub(super) fn read(m: &[u8], min: usize, duration: u32, effect: &mut Effect) -> Result<Self> {
        let speed = number(m, 88);
        ensure!(speed.is_finite(), "invalid EAN speed");
        let mut flags = half(m, 80);
        let mut track = Vec::new();
        let curve = Curve::<1>::field(m, 68, min, effect);
        if curve.active() {
            let rate = m[65] & 1 != 0;
            let mut sum = 0.;
            let max = number(m, 92).max(0.);
            for age in 0..=duration {
                let value = curve.at(age, [0.])[0].max(0.);
                if rate {
                    if age != 0 {
                        sum += value;
                    }
                    ensure!(sum.is_finite(), "invalid EAN rate track");
                    track.push(sum);
                } else {
                    track.push(value.min(max));
                }
            }
            flags |= 1;
            if !rate {
                flags |= 0x8000;
            }
        }
        if m[83] != 0 {
            effect.warn("Random EAN sequence selection fixed to the first sequence");
        }
        Ok(Self {
            frames: Vec::new(),
            sequence: m[82],
            flags,
            first: half(m, 84),
            span: half(m, 86),
            speed,
            track,
        })
    }
}

struct Sequence {
    frames: Vec<f32>,
    size: [f32; 2],
}

fn sequence(data: &[u8], index: u8) -> Result<Sequence> {
    ensure!(
        data.len() >= 16 && data.starts_with(b"EAN\0\x24\x02\x12\x20"),
        "expected GU EAN 0x20120224"
    );
    let size = word(data, 8) as usize;
    ensure!(size <= 4 * 1024 * 1024, "oversize EAN payload");
    let payload = data.get(16..16 + size).context("short EAN payload")?;
    let count = (word(data, 12) & 0x00ff_ffff) as usize;
    ensure!(
        usize::from(index) < count && count <= payload.len() / 32,
        "invalid EAN sequence {index}"
    );
    let entry = &payload[usize::from(index) * 32..];
    let offset = word(entry, 0) as usize;
    let frames = usize::from(half(entry, 4));
    ensure!(
        (1..=4096).contains(&frames) && offset >= 32 * count,
        "invalid EAN frame table"
    );
    let table = payload
        .get(offset..)
        .and_then(|t| t.get(..24 * frames))
        .context("short EAN frames")?;
    let dimensions = [half(table, 4), half(table, 6)];
    ensure!(!dimensions.contains(&0), "empty EAN rectangle");
    let mut result = Vec::with_capacity(4 * frames);
    for row in table.as_chunks::<24>().0 {
        ensure!(
            [half(row, 4), half(row, 6)] == dimensions,
            "variable EAN frame dimensions"
        );
        let u = number(row, 8);
        let v = number(row, 12);
        let right = number(row, 16);
        let bottom = number(row, 20);
        ensure!(
            [u, v, right, bottom].iter().all(|x| (0.0..=1.).contains(x)) && u < right && v < bottom,
            "invalid EAN UV rectangle"
        );
        result.extend([u, v, right - u, bottom - v]);
    }
    Ok(Sequence {
        frames: result,
        size: dimensions.map(f32::from),
    })
}

/// Resolve EAN paths relative to the EFL's ARC. Already bound layers are unchanged.
/// A missing or invalid EAN suppresses only its sprites. One read per path.
pub fn resolve_animations(effect: &mut Effect, mut load: impl FnMut(&str) -> Result<Vec<u8>>) {
    let mut cache = BTreeMap::new();
    let mut bytes_left = 16 * 1024 * 1024;
    let mut frames_left = 131_072;
    'layers: for mut layer in std::mem::take(&mut effect.layers) {
        if let (Some(name), Some(atlas)) = (&layer.animation, &mut layer.atlas)
            && atlas.frames.is_empty()
        {
            let file = cache.entry(name.clone()).or_insert_with(|| {
                ensure!(bytes_left > 0, "EAN file budget exceeded");
                let data = load(name)?;
                ensure!(data.len() <= bytes_left, "EAN file budget exceeded");
                bytes_left -= data.len();
                Ok(data)
            });
            let seq = match file
                .as_ref()
                .map_err(|e| anyhow::anyhow!("{e}"))
                .and_then(|data| sequence(data, atlas.sequence))
            {
                Ok(seq) => seq,
                Err(e) => {
                    effect.warn(&format!("Skipped sprite {name}.ean ({e})"));
                    continue;
                }
            };
            if seq.frames.len() / 4 > frames_left {
                effect.warn("EAN preview frame budget reached");
                continue;
            }
            // A7E768 packs +/- (frame pixels >> 3) for the GPU. The
            // viewer uses a centered unit quad, with pixel dimensions as
            // the size baseline. Shader quantization is not reproduced.
            if layer.kind == 0 {
                for key in &mut layer.keys {
                    key.scale[0] *= seq.size[0];
                    key.scale[1] *= seq.size[1];
                    if !key.scale.iter().all(|s| s.is_finite()) {
                        effect.warn("Skipped sprite with overflowing EAN dimensions");
                        continue 'layers;
                    }
                }
            }
            frames_left -= seq.frames.len() / 4;
            atlas.frames = seq.frames;
        }
        effect.layers.push(layer);
    }
}
