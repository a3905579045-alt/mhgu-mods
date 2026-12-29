//! Vertex declarations from the Switch AppShaderPackage input layouts.
//! A stride alone is ambiguous (e.g. 24 can be rigid, paired or static).

use super::{Mesh, short, word};
use anyhow::{Result, bail, ensure};
use glam::{Mat4, Vec3};
use half::f16;

#[derive(Clone, Copy)]
enum Format {
    Rigid,
    Pair,
    LayeredPair,
    Four,
    Eight,
    Static,
    Packed,
}

struct Layout {
    format: Format,
    uv: usize,
    color: Option<usize>,
}

impl Layout {
    fn new(key: u32, stride: usize) -> Result<Self> {
        use Format::*;
        // The C variants carry a four-byte vertex color. Extra UV channels
        // are skipped explicitly, including those that follow the color.
        let (format, size, color) = match key {
            0xa8fa_b018 => (Rigid, 20, None),
            0x667b_1019 => (Rigid, 24, None),
            0xcbf6_c01a => (Rigid, 24, Some(20)),
            0xd877_801b => (Rigid, 32, None),
            0x707f_b01c => (Rigid, 36, Some(32)),
            0xc31f_201d => (Pair, 24, None),
            0x0d9e_801e => (Pair, 28, None),
            0xa013_501f => (Pair, 28, Some(24)),
            0xb392_1020 => (LayeredPair, 36, None),
            0x1b9a_2021 => (LayeredPair, 40, Some(36)),
            0x14d4_0022 => (Four, 28, None),
            0xda55_a023 => (Four, 32, None),
            0x77d8_7024 => (Four, 32, Some(28)),
            0x6459_3025 => (Four, 40, None),
            0xcc51_0026 => (Four, 44, Some(40)),
            0xbb42_4027 => (Eight, 36, None),
            0x75c3_e028 => (Eight, 40, None),
            0xd84e_3029 => (Eight, 40, Some(36)),
            0xcbcf_702a => (Eight, 48, None),
            0x63c7_402b => (Eight, 52, Some(48)),
            0xd829_702c => (Static, 24, None),
            0x49b4_f02d => (Static, 28, Some(24)),
            0xb86d_e02e | 0xd450_402f => (Static, 32, None),
            0x5e7f_2030 | 0xafa6_3031 => (Static, 28, None),
            0x926f_d032 | 0x9399_c037 => (Static, 32, Some(28)),
            0x63b6_c033 | 0x5402_f034 | 0x1255_3036 | 0x37a4_e039 => (Static, 36, None),
            0x747d_1035 => (Static, 32, None),
            0xb668_1038 => (Static, 36, Some(28)),
            0xa7d7_d03a => (Packed, 20, None),
            0x207d_603b => (Packed, 24, Some(20)),
            0xd1a4_703c | 0x8a61_803d | 0xc66f_a03e => (Packed, 24, None),
            0x2082_f03f => (Packed, 28, None),
            0xa14e_0040 => (Packed, 28, Some(24)),
            _ => bail!("unsupported vertex layout (stride {stride})"),
        };
        ensure!(stride == size, "expected stride {size}, got {stride}");
        let uv = match format {
            Rigid | Pair | Packed => 16,
            LayeredPair | Four | Static => 20,
            Eight => 24,
        };
        Ok(Self { format, uv, color })
    }
}

fn half(row: &[u8], offset: usize) -> f32 {
    f16::from_bits(short(row, offset)).to_f32()
}

fn snorm(row: &[u8], offset: usize) -> f32 {
    (f32::from(short(row, offset) as i16) / 32767.).max(-1.)
}

fn signed_normal(row: &[u8], offset: usize) -> Vec3 {
    Vec3::from_array([0, 1, 2].map(|i| f32::from(row[offset + i] as i8)))
}

fn packed_normal(bits: u32) -> Vec3 {
    Vec3::from_array([0, 10, 20].map(|shift| ((bits >> shift) & 1023u32) as f32 / 511.5 - 1.))
}

/// Return true if some positive influences did not fit the four WebGL slots.
fn skin(mesh: &mut Mesh, row: &[u8], format: Format, bones: usize) -> Result<bool> {
    let mut joints = [0u16; 4];
    let mut weights = [0.; 4];
    let mut reduced = false;
    match format {
        Format::Rigid => {
            joints[0] = short(row, 6);
            weights[0] = 1.;
        }
        Format::Pair | Format::LayeredPair => {
            // IASkinTBNLA2wt and IASkinTBCNLA2wt swap Joint and UV_Primary.
            let at = if matches!(format, Format::Pair) {
                20
            } else {
                16
            };
            for (i, slot) in joints[..2].iter_mut().enumerate() {
                let joint = half(row, at + 2 * i);
                ensure!(
                    joint >= 0. && joint.fract() == 0.,
                    "invalid half-float joint"
                );
                *slot = joint as u16;
            }
            weights[0] = snorm(row, 6);
            weights[1] = 1. - weights[0];
        }
        Format::Four => {
            joints = std::array::from_fn(|i| row[16 + i].into());
            weights = [snorm(row, 6), half(row, 24), half(row, 26), 0.];
            weights[3] = 1. - weights[..3].iter().sum::<f32>();
        }
        Format::Eight => {
            let mut all = [0.; 8];
            all[0] = snorm(row, 6);
            for i in 0..4 {
                all[i + 1] = f32::from(row[12 + i]) / 255.;
            }
            all[5] = half(row, 28);
            all[6] = half(row, 30);
            all[7] = 1. - all[..7].iter().sum::<f32>();
            ensure!(all.iter().all(|w| w.is_finite()), "invalid skin weight");
            let mut order = [0, 1, 2, 3, 4, 5, 6, 7];
            order.sort_by(|&a, &b| all[b].total_cmp(&all[a]));
            reduced = all[order[4]] > 0.;
            joints = std::array::from_fn(|i| row[16 + order[i]].into());
            weights = std::array::from_fn(|i| all[order[i]]);
        }
        Format::Static | Format::Packed => return Ok(false),
    }
    // Rounding of the explicit weights can make the implicit last one
    // slightly negative. Unused slots must still be safe to index in GLSL.
    for (joint, weight) in joints.iter_mut().zip(&mut weights) {
        ensure!(weight.is_finite(), "invalid skin weight");
        if *weight <= 0. {
            *weight = 0.;
            *joint = 0;
        } else {
            ensure!((*joint as usize) < bones, "joint {joint} outside skeleton");
        }
    }
    let sum = weights.iter().sum::<f32>();
    ensure!(sum > 0. && sum.is_finite(), "empty skin weights");
    mesh.joints.extend(joints);
    mesh.weights.extend(weights.map(|w| w / sum));
    Ok(reduced)
}

pub(super) fn decode(
    mesh: &mut Mesh,
    rows: &[u8],
    key: u32,
    stride: usize,
    dequant: Mat4,
    bones: usize,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let layout = Layout::new(key, stride)?;
    // Converted models may share a whole object stream among many materials.
    // Preserve file order, but send each draw only the vertices it references.
    // triangles() has already checked all the source indices against this range.
    let mut remap = vec![u32::MAX; rows.len() / stride];
    for &index in &mesh.indices {
        remap[index as usize] = 0;
    }
    let count = remap.iter().filter(|&&i| i == 0).count();
    mesh.positions.reserve(count * 3);
    mesh.normals.reserve(count * 3);
    mesh.uvs.reserve(count * 2);
    if layout.color.is_some() {
        mesh.colors.reserve(count * 4);
    }
    if !matches!(layout.format, Format::Static | Format::Packed) {
        mesh.joints.reserve(count * 4);
        mesh.weights.reserve(count * 4);
    }
    let mut reduced = 0;
    for (row, dest) in rows.chunks_exact(stride).zip(&mut remap) {
        if *dest == u32::MAX {
            continue;
        }
        *dest = (mesh.positions.len() / 3) as u32;
        let (position, normal) = match layout.format {
            Format::Static | Format::Packed => {
                let p = Vec3::from_array([0, 4, 8].map(|i| f32::from_bits(word(row, i))));
                let n = if matches!(layout.format, Format::Packed) {
                    packed_normal(word(row, 12))
                } else {
                    signed_normal(row, 12)
                };
                (p, n)
            }
            _ => {
                let q = Vec3::from_array([0, 2, 4].map(|i| snorm(row, i)));
                reduced += usize::from(skin(mesh, row, layout.format, bones)?);
                (dequant.transform_point3(q), signed_normal(row, 8))
            }
        };
        let uv = [half(row, layout.uv), half(row, layout.uv + 2)];
        ensure!(
            position.is_finite() && uv.iter().all(|x| x.is_finite()),
            "non-finite position or UV"
        );
        mesh.positions.extend(position.to_array());
        mesh.normals.extend(normal.normalize_or(Vec3::Y).to_array());
        mesh.uvs.extend(uv);
        if let Some(at) = layout.color {
            mesh.colors.extend_from_slice(&row[at..at + 4]);
        }
    }
    for index in &mut mesh.indices {
        *index = remap[*index as usize];
    }
    if reduced > 0 {
        warnings.push(format!(
            "{}: kept four strongest influences (affected vertices: {reduced})",
            mesh.material
        ));
    }
    Ok(())
}
