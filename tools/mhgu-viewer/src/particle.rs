//! GU PEL v15 selectors and EFL 0x20120306 particles.
//!
//! Paths are ARC names (backslashes, no extension). A PEL can select several
//! different subsets of the same EFL. Its parent bone is independent of the
//! EFL's internal emitter joint. Key times are ages in the layer's own clock.
//! PEL pose and parent matrices are left to the caller, even in `decode_for`.
use anyhow::{Context, Result, ensure};
use binrw::BinRead;
use mhgu_resource::particle::{Entry, Header};
use serde::Serialize;
use std::{collections::BTreeMap, io::Cursor};

mod atlas;
pub use atlas::{Atlas, EAN, resolve_animations};
mod curves;
mod generator;
#[cfg(test)]
mod tests;

#[derive(Debug, Serialize)]
pub struct Effect {
    pub fps: f32,
    pub layers: Vec<Layer>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Layer {
    /// EFL renderer kind. 5 uses MOD, quads have a TEX and an empty MOD path.
    pub kind: u8,
    pub model: String,
    pub texture: Option<String>,
    pub animation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atlas: Option<Atlas>,
    /// Parent skeleton bone, only known with a PEL or an external binding.
    pub joint: Option<u16>,
    pub start: f32,
    pub duration: f32,
    /// Age 0 is the birth pose. A94C10 first draws at age 1.
    pub first_age: u8,
    pub blend: String,
    pub billboard: bool,
    pub keys: Vec<Key>,
    /// Internal EFL joint slot, already baked into the keys.
    pub emitter_joint: u8,
    pub mask: u32,
    pub surface_mask: u32,
    /// MOD draw group and inclusive random span (GU A99A38).
    pub group: u16,
    pub group_range: u16,
    /// GU model facing mode. 0 = local, 1 = camera, 3 = yaw, 13 = eye.
    pub facing: u8,
    /// Particles per burst, total bursts (0 = continuous), frames between bursts.
    pub count: u16,
    pub repeats: u16,
    pub interval: f32,
    /// Maximum concurrent particles in this generator.
    pub capacity: u16,
    /// Half-widths of a box emitter, in the emitter's local axes.
    pub spread: [f32; 3],
    /// An atlas tile change must hold its previous UV until the next key.
    pub uv_step: [bool; 2],
    /// Mode 2 transforms the origin but keeps particle axes independent.
    pub joint_mode: u8,
    /// Long-lived auras store each short periodic channel only once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub periods: Option<Periods>,
}

/// Per-channel periods in frames, with zero denoting an unwrapped channel.
#[derive(Debug, Serialize)]
pub struct Periods {
    pub scale: u32,
    pub color: u32,
    pub uv: [u32; 2],
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Key {
    pub frame: f32,
    pub position: [f32; 3],
    /// Local XYZ Euler angles in radians.
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
    pub color: [u8; 4],
    pub uv: [f32; 2],
}

/// Per-selector overrides. A caller can also supply the bone at spawn time.
#[derive(Debug, Serialize)]
pub struct Reference {
    pub path: String,
    pub group: u8,
    pub selector: u16,
    pub joint: Option<u16>,
    pub mask: u32,
    pub surface_mask: u32,
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
    /// 32A548 / 327948: 0 updates from the live parent, 1 samples at spawn.
    /// 2/3 are unparented modes. 4 uses an external scene target.
    pub attachment: u8,
    pub rotation_order: u8,
    /// 31D92C: 0 inherits bone rotation, 1 uses the parent object's rotation,
    /// 2 keeps world axes. PEL Euler offsets above are converted to radians.
    pub orientation: u8,
    /// 31D92C, attachment 0/1 and orientation 1: exactly position_mode == 1
    /// requests parent root (-1). Otherwise use the signed bone ID (negative
    /// also means root). Orientation 2 with position_mode == 1 skips this lookup.
    pub position_mode: u8,
}

/// Return paths in file order. Duplicates are meaningful, even across groups.
pub fn list(data: &[u8]) -> Result<Vec<String>> {
    Ok(references(data)?.into_iter().map(|r| r.path).collect())
}

pub fn references(data: &[u8]) -> Result<Vec<Reference>> {
    ensure!(data.starts_with(b"PEL\0\x0f\0\0\0"), "expected GU PEL v15");
    let mut reader = Cursor::new(&data[8..]);
    let mut refs = Vec::new();
    let mut remaining = 65_536;
    for group in 0..3 {
        let count = u32::read_le(&mut reader).context("short PEL group header")?;
        ensure!(count <= remaining, "too many PEL entries");
        remaining -= count;
        for index in 0..count {
            let entry = Entry::read(&mut reader)
                .with_context(|| format!("short PEL group {group} entry {index}"))?;
            // GU w10_000 / w04_000 also contain direct MOD rows (type 1).
            // These have no EFL and must not be passed to an EFL resolver.
            if entry.body[61] != 0 {
                continue;
            }
            let path = path(&entry.name)?;
            if path.is_empty() {
                continue;
            }
            let b = &entry.body;
            let vector = |offset, default| {
                std::array::from_fn(|i| {
                    let value = number(b, offset + i * 4);
                    if value.is_finite() { value } else { default }
                })
            };
            let joint = half(b, 50);
            refs.push(Reference {
                path,
                group,
                selector: half(b, 48),
                joint: (joint != u16::MAX).then_some(joint),
                mask: word(b, 72),
                surface_mask: word(b, 76),
                position: vector(0, 0.),
                rotation: vector(16, 0.).map(f32::to_radians),
                scale: vector(32, 1.),
                attachment: b[54],
                rotation_order: b[55],
                orientation: b[56],
                position_mode: b[57],
            });
        }
    }
    Ok(refs)
}

fn path(field: &[u8]) -> Result<String> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    Ok(std::str::from_utf8(&field[..end])
        .context("invalid particle path")?
        .to_owned())
}

// All fixed fields are read only after validating their enclosing record.
// Variable offsets (including curve offsets) are relative to their own block.
fn half(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn number(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(word(bytes, at))
}

/// Decode supported generators for standalone playback. Call
/// [resolve_animations] to bind sprite sizes and UVs from external EANs.
pub fn decode(data: &[u8]) -> Result<Effect> {
    decode_inner(data, None)
}

/// Decode only generators enabled by this PEL record (GU 9BE8C4).
pub fn decode_for(data: &[u8], reference: &Reference) -> Result<Effect> {
    decode_inner(data, Some(reference))
}

/// GU shares definition blocks between generators. Bound each block at the
/// next distinct payload offset, so a corrupt track cannot read a neighbour.
struct Blocks<'a> {
    data: &'a [u8],
    offsets: Vec<usize>,
    joints: &'a [u8],
}

impl<'a> Blocks<'a> {
    fn get(&self, offset: usize, minimum: usize) -> Result<&'a [u8]> {
        let index = self.offsets.binary_search(&offset).ok();
        let end = index
            .and_then(|i| self.offsets.get(i + 1))
            .context("bad block offset")?;
        ensure!(end - offset >= minimum, "short block at {offset:#x}");
        Ok(&self.data[offset..*end])
    }

    fn joint(&self, slot: u8) -> Result<&'a [u8]> {
        let at = usize::from(slot) * 4;
        ensure!(at < self.joints.len(), "missing emitter joint {slot}");
        self.get(word(self.joints, at) as usize, 112)
    }
}

impl Effect {
    fn warn(&mut self, text: &str) {
        if self.warnings.len() < 32 && !self.warnings.iter().any(|s| s == text) {
            self.warnings.push(text.to_owned());
        }
    }
}

fn decode_inner(data: &[u8], reference: Option<&Reference>) -> Result<Effect> {
    let header = Header::read(&mut Cursor::new(data)).context("invalid GU EFL header")?;
    let size = header.payload_size as usize;
    ensure!(size <= 32 * 1024 * 1024, "oversize EFL payload");
    let data = data.get(48..48 + size).context("short EFL payload")?;
    let count = usize::from(header.generators);
    let joints = usize::from(header.joints);
    ensure!(count <= 4096 && joints <= 4096, "oversize EFL directory");
    let table_end = 16 * count + 4 * joints;
    let table = data.get(..table_end).context("short EFL directory")?;
    let (rows, joints) = table.split_at(16 * count);
    let mut offsets = table
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .map(|(i, bytes)| {
            let value = word(bytes, 0);
            if i < 4 * count {
                (value >> 8) as usize
            } else {
                value as usize
            }
        })
        .filter(|&v| v >= table_end && v < size)
        .collect::<Vec<_>>();
    offsets.sort_unstable();
    offsets.dedup();
    offsets.push(size);
    let blocks = Blocks {
        data,
        offsets,
        joints,
    };
    let mut effect = Effect {
        fps: header.fps,
        layers: Vec::new(),
        warnings: Vec::new(),
    };
    if !(1.0..=480.).contains(&effect.fps) {
        effect.fps = 60.;
        effect.warn("Invalid EFL frame rate, using 60 fps");
    }
    let mut remaining = 131_072;
    let mut skipped = BTreeMap::new();
    for (i, row) in rows.as_chunks::<16>().0.iter().enumerate() {
        if remaining < 2 {
            effect.warn("EFL preview key limit reached");
            break;
        }
        let common = blocks.get((word(row, 0) >> 8) as usize, 88);
        if let (Some(r), Ok(c)) = (reference, &common)
            && (word(c, 0) & r.mask == 0 || word(c, 4) & r.surface_mask == 0)
        {
            continue;
        }
        if !matches!(row[4], 0 | 2 | 5) {
            // GU sprites / trails use a separate TEX and optional EAN. Keep
            // one example per type in the warning rather than invent a MOD.
            let (count, example) = skipped.entry(row[4]).or_insert((0, String::new()));
            *count += 1;
            if example.is_empty()
                && matches!(row[4], 1 | 20)
                && let Ok(b) = blocks.get((word(row, 4) >> 8) as usize, 176)
            {
                for (at, kind) in [(112, "TEX"), (304, "EAN")] {
                    if let Some(bytes) = b.get(at..at + 64)
                        && let Ok(name) = path(bytes)
                        && !name.is_empty()
                    {
                        example.push_str(&format!(" {kind} {name}"));
                    }
                }
            }
            continue;
        }
        match common.and_then(|common| {
            generator::layer(&blocks, row, common, reference, &mut effect, remaining)
        }) {
            Ok(layer) => {
                remaining -= layer.keys.len();
                effect.layers.push(layer);
            }
            Err(e) => effect.warn(&format!("EFL generator {i}: {e:#}")),
        }
    }
    for (kind, (n, example)) in skipped {
        effect.warn(&format!(
            "Skipped {n} specialized EFL generators of type {kind}{example}"
        ));
    }
    Ok(effect)
}
