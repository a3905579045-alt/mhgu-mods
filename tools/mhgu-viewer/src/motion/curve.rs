//! Native sparse curves and the dense subset produced by the port tools.

use super::{Bank, Track};
use anyhow::{Context, Result, bail, ensure};
use binrw::BinRead;
use glam::Vec4;
use mhgu_resource::lmt::baked::{Bounds, TrackHeader};
use std::io::Cursor;

impl Track {
    fn new(row: &TrackHeader, keys: usize) -> Result<Self> {
        ensure!(row.usage <= 5, "unsupported channel");
        let width = if matches!(row.usage, 0 | 3) { 4 } else { 3 };
        Ok(Self {
            bone: row.bone,
            channel: row.usage,
            times: Vec::with_capacity(keys),
            values: Vec::with_capacity(keys * width),
        })
    }

    fn push(&mut self, frame: u32, value: Vec4) -> Result<()> {
        if matches!(self.channel, 0 | 3) {
            let length = value.length_squared();
            ensure!(
                length.is_finite() && length > 1e-10,
                "invalid quaternion at frame {frame}"
            );
            let mut q = value / length.sqrt();
            if let Some(prev) = self.values.last_chunk::<4>()
                && q.dot(Vec4::from_array(*prev)) < 0.
            {
                q = -q;
            }
            self.values.extend(q.to_array());
        } else {
            let xyz = value.truncate();
            ensure!(xyz.is_finite(), "invalid vector at frame {frame}");
            self.values.extend(xyz.to_array());
        }
        self.times.push(frame as f32);
        Ok(())
    }
}

pub(super) fn constant(row: &TrackHeader) -> Result<Track> {
    let mut track = Track::new(row, 1)?;
    track.push(0, Vec4::from_array(row.reference))?;
    Ok(track)
}

pub(super) fn decode(
    bank: &Bank<'_>,
    row: &TrackHeader,
    frames: u32,
    remaining: &mut usize,
) -> Result<Track> {
    let rotation = matches!(row.usage, 0 | 3);
    let kind = row.kind;
    ensure!(
        rotation == matches!(kind, 2 | 6 | 7 | 11..=15),
        "codec/channel mismatch"
    );
    let stride = match kind {
        1 | 2 => {
            ensure!(row.data_size == 0, "unexpected constant payload");
            return constant(row);
        }
        3 => 16,
        4 | 6 => 8,
        5 | 7 | 11..=13 => 4,
        14 => 6,
        15 => 5,
        _ => bail!("unsupported curve codec"),
    };
    let size = row.data_size as usize;
    ensure!(
        size != 0 && size.is_multiple_of(stride),
        "invalid key buffer size {size}"
    );
    let data = bank
        .tail(row.data_offset)?
        .get(..size)
        .context("truncated key buffer")?;
    let count = size / stride;
    ensure!(count <= frames as usize, "more keys than frames");
    let bounds = if matches!(kind, 3 | 6) {
        None
    } else {
        let mut reader = Cursor::new(bank.tail(row.bounds_offset)?);
        let bounds = Bounds::read_le(&mut reader).context("truncated curve bounds")?;
        Some((
            Vec4::from_array(bounds.minimum),
            Vec4::from_array(bounds.range),
        ))
    };

    // Charge before iterating, including curves that later fail validation.
    *remaining = remaining
        .checked_sub(count)
        .context("clip key limit exceeded")?;
    let mut track = Track::new(row, count)?;

    // Retail Linear16 uses codes 8..=65528, even for some dense curves.
    // The GU writer maps a varying component's maximum to 65535 instead.
    // Detect this per track, since a mod can replace a single native slot.
    let full_range = kind == 4
        && count == frames as usize
        && data
            .as_chunks::<8>()
            .0
            .iter()
            .any(|key| key[..6].as_chunks::<2>().0.contains(&[0xff; 2]));

    // The buffer includes frame zero. With a lead-in, the native reference
    // can describe the loop point. Prepending it would replace the intro.
    let mut frame = 0u32;
    for (index, key) in data.chunks_exact(stride).enumerate() {
        let (mut value, delta) = unpack(kind, key, full_range);
        if let Some((minimum, range)) = bounds {
            value = minimum + value * range;
        }
        track.push(frame, value)?;
        if index + 1 != count {
            ensure!(
                delta > 0 && delta < frames - frame,
                "invalid frame delta {delta} at {frame}"
            );
            frame += delta;
        }
    }
    Ok(track)
}

// The caller has checked the exact stride for each codec. For bounded
// curves return normalized components before applying the per-track bounds.
fn unpack(kind: u8, key: &[u8], full_range: bool) -> (Vec4, u32) {
    let half = |i| u32::from(u16::from_le_bytes([key[i], key[i + 1]]));
    let word = |i: usize| u32::from_le_bytes(key[i..i + 4].try_into().unwrap());
    let quantized = |codes: [u32; 4], bits: u32| {
        let scale = ((1 << bits) - 16) as f32;
        Vec4::from_array(codes.map(|c| (c as f32 - 8.) / scale))
    };
    match kind {
        3 => {
            let [x, y, z] = [0, 4, 8].map(|i| f32::from_bits(word(i)));
            (Vec4::new(x, y, z, 0.), word(12))
        }
        4 => {
            let codes = [half(0), half(2), half(4), 8];
            let value = if full_range {
                Vec4::from_array(codes.map(|c| c as f32 / 65535.))
            } else {
                quantized(codes, 16)
            };
            (value, half(6))
        }
        5 => {
            let [x, y, z, delta] = key.first_chunk::<4>().unwrap().map(u32::from);
            (quantized([x, y, z, 8], 8), delta)
        }
        6 => {
            let packed = u64::from_le_bytes(key.try_into().unwrap());
            let components = [42, 28, 14, 0].map(|shift| {
                let n = ((packed >> shift) & 0x3fffu64) as i32;
                let signed = if n & 0x2000 != 0 { n - 0x3fff } else { n };
                signed as f32 / 4095.75
            });
            (Vec4::from_array(components), (packed >> 56) as u32)
        }
        7 => {
            let bits = word(0);
            let codes = [21, 14, 7, 0].map(|shift| (bits >> shift) & 0x7f);
            (quantized(codes, 7), bits >> 28)
        }
        11..=13 => {
            // Only one axis and w vary. The other two use the bounds minima.
            let bits = word(0);
            let mut codes = [8; 4];
            codes[usize::from(kind - 11)] = bits & 0x3fff;
            codes[3] = (bits >> 14) & 0x3fff;
            (quantized(codes, 14), bits >> 28)
        }
        // A component that straddles two words (14) or bytes (15) stores
        // its high fragment first, despite little-endian word storage.
        14 => {
            let [a, b, c] = [0, 2, 4].map(half);
            let codes = [
                a & 0x7ff,
                (a >> 11) << 6 | (b & 63),
                (b >> 6) << 1 | (c & 1),
                (c >> 1) & 0x7ff,
            ];
            (quantized(codes, 11), c >> 12)
        }
        15 => {
            let [a, b, c, d, e] = key.first_chunk::<5>().unwrap().map(u32::from);
            let codes = [
                a << 1 | (b & 1),
                (b >> 1) << 2 | (c & 3),
                (c >> 2) << 3 | (d & 7),
                (d >> 3) << 4 | (e & 15),
            ];
            (quantized(codes, 9), e >> 4)
        }
        _ => unreachable!("validated LMT codec"),
    }
}
