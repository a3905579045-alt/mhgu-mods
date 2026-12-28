//! Switch GU rModel (MOD D4). Positions and bind matrices are in the same GU
//! model space as LMT translations. The renderer can use world * inverse_bind
//! directly, without applying MOD position decompression a second time.

use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec4};
use mhgu_resource::model::skeleton::Skeleton;

#[cfg(test)]
mod tests;
mod vertex;

#[derive(Debug, serde::Serialize)]
pub struct Model {
    pub bones: Vec<Bone>,
    pub meshes: Vec<Mesh>,
    pub warnings: Vec<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct Bone {
    /// Logical ID used by motion tracks. The parent and mesh joints instead
    /// index the physical order of this array.
    pub id: u8,
    /// A sub-skeleton may have several roots (-1), each with its own transform.
    pub parent: i16,
    /// Both matrices use column-major storage.
    pub local: [f32; 16],
    pub inverse_bind: [f32; 16],
}

#[derive(Debug, serde::Serialize, Default)]
pub struct Mesh {
    pub material: String,
    pub group: u32,
    /// Auxiliary silhouette passes in the sampled GU draws. Group IDs
    /// alone are ambiguous (the same group can also have regular draws).
    pub auxiliary: bool,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub uvs: Vec<f32>,
    /// Original RGBA bytes. EFL and terrain shaders interpret RGB differently.
    pub colors: Vec<u8>,
    pub joints: Vec<u16>,
    pub weights: Vec<f32>,
    pub indices: Vec<u32>,
}

const HEADER_SIZE: usize = 0x84;
const DRAW_SIZE: usize = 48;
// Charge each draw separately, even if many reference the same small stream.
const MAX_DRAWS: usize = 4096;
const MAX_VERTICES: usize = 1_000_000;
const MAX_STRIP_INDICES: usize = 4_000_000;

// All offsets here are fixed fields of previously size-checked records.
fn short(row: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(row[offset..offset + 2].try_into().unwrap())
}

fn word(row: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(row[offset..offset + 4].try_into().unwrap())
}

fn skeleton(data: &[u8]) -> Result<(Vec<Bone>, Mat4)> {
    let count = short(data, 6) as usize;
    // Static MODs (including model particles) have a null bones offset and
    // no remap table. Skeleton::parse expects both fields to be present.
    if count == 0 {
        return Ok((vec![], Mat4::IDENTITY));
    }
    ensure!(count <= 255, "invalid MOD bone count {count}");
    // Bound the two optional padding buffers allocated by Skeleton::parse.
    ensure!(word(data, 0x28) <= 0x10000, "oversized MOD skeleton");
    let skel = Skeleton::parse(data).context("invalid MOD skeleton")?;
    // File inverse binds include a common position scale and translation.
    // The model AABB is for culling and can differ from these coefficients.
    let dequant =
        Mat4::from_cols_array(&skel.local[0]) * Mat4::from_cols_array(&skel.inverse_bind[0]);
    ensure!(
        dequant.is_finite() && dequant.row(3).abs_diff_eq(Vec4::W, 1e-6),
        "invalid root bind"
    );
    let unscale = dequant.try_inverse().context("singular root bind")?;
    let mut bones = Vec::with_capacity(count);
    for (i, joint) in skel.joints.iter().enumerate() {
        let parent = if joint.parent == 255 {
            -1
        } else {
            i16::from(joint.parent)
        };
        ensure!(parent < i as i16, "invalid parent of bone {i}");
        let local = skel.local[i];
        let bind = Mat4::from_cols_array(&skel.inverse_bind[i]) * unscale;
        ensure!(
            local.iter().all(|v| v.is_finite()) && bind.is_finite(),
            "invalid matrix of bone {i}"
        );
        bones.push(Bone {
            id: joint.logical_id,
            parent,
            local,
            inverse_bind: bind.to_cols_array(),
        });
    }
    Ok((bones, dequant))
}

/// Expand a triangle strip to draw-local indices. Degenerate connectors still
/// change parity, while a primitive restart resets it.
fn triangles(bytes: &[u8], start: u32, count: usize) -> Result<Vec<u32>> {
    let mut indices = Vec::with_capacity(bytes.len() / 2);
    let mut prev = [0, 0];
    let mut len = 0;
    for &pair in bytes.as_chunks::<2>().0 {
        let raw = u16::from_le_bytes(pair);
        if raw == u16::MAX {
            len = 0;
            continue;
        }
        let index = u32::from(raw)
            .checked_sub(start)
            .context("index before draw")?;
        ensure!((index as usize) < count, "index {raw} outside draw");
        let [a, b] = prev;
        if len >= 2 && a != b && a != index && b != index {
            indices.extend(if len % 2 == 0 {
                [a, b, index]
            } else {
                [b, a, index]
            });
        }
        prev = [b, index];
        len += 1;
    }
    Ok(indices)
}

struct Streams<'a> {
    materials: &'a [u8],
    vertices: &'a [u8],
    indices: &'a [u8],
    dequant: Mat4,
    bone_count: usize,
}

impl Streams<'_> {
    fn mesh(&self, draw: &[u8], warnings: &mut Vec<String>) -> Result<Mesh> {
        let layout = word(draw, 20);
        let stride = draw[10] as usize;
        let count = short(draw, 2) as usize;
        let start = word(draw, 12);
        // Vertex starts and indices are relative to the current stream.
        // Several materials may share the same vertices and have distinct strips.
        let offset = word(draw, 16) as usize;
        let rows = self
            .vertices
            .get(offset..)
            .and_then(|s| s.get((start as usize).checked_mul(stride)?..))
            .and_then(|s| s.get(..count * stride))
            .context("vertex range outside stream")?;
        let first = word(draw, 24) as usize;
        let n = word(draw, 28) as usize;
        let strip = self
            .indices
            .get(first.checked_mul(2).context("index offset overflow")?..)
            .and_then(|s| s.get(..n * 2))
            .context("index range outside stream")?;
        let indices = triangles(strip, start, count)?;
        ensure!(!indices.is_empty(), "empty triangle strip");

        let binding = word(draw, 4);
        let slot = ((binding >> 12) & 0xfff) as usize;
        let material = self
            .materials
            .as_chunks::<128>()
            .0
            .get(slot)
            .and_then(|field| field.split(|&b| b == 0).next())
            .filter(|name| !name.is_empty());
        let mut mesh = Mesh {
            group: binding & 0xfff,
            auxiliary: matches!(short(draw, 0), 0xe4c0 | 0xe6c8),
            material: match material {
                Some(name) => String::from_utf8_lossy(name).into_owned(),
                None => {
                    warnings.push(format!("missing MOD material {slot}"));
                    format!("material_{slot}")
                }
            },
            indices,
            ..Mesh::default()
        };
        vertex::decode(
            &mut mesh,
            rows,
            layout,
            stride,
            self.dequant,
            self.bone_count,
            warnings,
        )?;
        Ok(mesh)
    }
}

/// Decode an unpacked MOD. A bad or unsupported draw must not hide the
/// remaining materials, e.g. when inspecting an effect with multiple groups.
pub fn decode(data: &[u8]) -> Result<Model> {
    let h = data
        .first_chunk::<HEADER_SIZE>()
        .context("truncated MOD header")?;
    ensure!(h.starts_with(b"MOD\0\xd4\0"), "expected Switch MOD D4");
    let draw_count = short(h, 8) as usize;
    ensure!(draw_count <= MAX_DRAWS, "too many MOD draws ({draw_count})");
    let (bones, dequant) = skeleton(data)?;
    let mut model = Model {
        bones,
        meshes: vec![],
        warnings: vec![],
    };

    // D4 stores the four offsets consecutively, followed by the data end.
    // Keep a corrupt count from consuming the next section. A truncated
    // index tail can still leave complete earlier draws.
    let block = |field, length: usize| -> Result<&[u8]> {
        if length == 0 {
            return Ok(&[]);
        }
        let start = word(h, field) as usize;
        let end = word(h, field + 4) as usize;
        ensure!(
            start >= HEADER_SIZE && end >= start,
            "invalid MOD section at {start:#x}"
        );
        let limit = end.min(data.len()).min(start.saturating_add(length));
        data.get(start..limit).context("MOD section outside file")
    };
    let draws = block(0x30, draw_count * DRAW_SIZE)?;
    let streams = Streams {
        materials: block(0x2c, short(h, 10) as usize * 128)?,
        vertices: block(0x34, word(h, 0x18) as usize)?,
        indices: block(0x38, (word(h, 0x10) as usize).saturating_mul(2))?,
        dequant,
        bone_count: model.bones.len(),
    };
    let mut vertices_left = MAX_VERTICES;
    let mut indices_left = MAX_STRIP_INDICES;
    for (i, draw) in draws.as_chunks::<DRAW_SIZE>().0.iter().enumerate() {
        // Bridge draws are duplicate shadow geometry without a material UV.
        if draw[11] & 0x80 != 0 {
            continue;
        }
        let vertices = short(draw, 2) as usize;
        let indices = word(draw, 28) as usize;
        if vertices > vertices_left || indices > indices_left {
            model
                .warnings
                .push(format!("draw {i} exceeds MOD preview budget"));
            continue;
        }
        vertices_left -= vertices;
        indices_left -= indices;
        match streams.mesh(draw, &mut model.warnings) {
            Ok(mesh) => model.meshes.push(mesh),
            Err(err) => model
                .warnings
                .push(format!("draw {i} ({:#010x}): {err}", word(draw, 20))),
        }
    }
    if draws.len() < draw_count * DRAW_SIZE {
        model.warnings.push("truncated MOD draw table".into());
    }
    ensure!(
        !model.meshes.is_empty() || !model.bones.is_empty(),
        "no previewable MOD geometry: {}",
        model.warnings.first().map_or("empty model", String::as_str)
    );
    Ok(model)
}
