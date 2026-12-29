//! Switch GU material bindings and base-level texture previews.

use anyhow::{Context, Result, ensure};

mod parameters;
mod tex;
pub use tex::png;

#[cfg(test)]
mod tests;

#[derive(Debug)]
pub struct Material {
    pub hash: u32,
    pub color_group: u8,
    /// ARC resource path as stored in the MRL, without a file extension.
    pub texture: Option<String>,
    /// Static draw state. A model particle's EFL can override this per emitter.
    pub blend: String,
    /// RGBA modulation after applying frame-zero keys of auto-playing clips.
    pub color: [f32; 4],
    /// Normalized MRL alpha reference. Only `mask` performs alpha testing.
    pub alpha_cutoff: f32,
    /// Albedo sampler address mode, either `repeat` or `clamp`.
    pub wrap: String,
    pub warnings: Vec<String>,
}

/// GU hashes the original, case-sensitive MOD name without the NUL terminator.
pub fn material_hash(name: &str) -> u32 {
    !crc32fast::hash(name.as_bytes())
}

// Only used on fixed fields of records already checked for length.
fn word(row: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(row[at..at + 4].try_into().unwrap())
}

const MATERIAL_SIZE: usize = 60;
const TEXTURE_SIZE: usize = 76;
const ALBEDO: u32 = 0xcd06_f371;
const ALBEDO2: u32 = 0xff5b_e372;
const SAMPLER_ALBEDO: u32 = 0xcaa7_9222;
const CB_MATERIAL: u32 = 0x6c80_1214;
const GLOBALS: u32 = 0x7b2c_216d;

/// Read MRL v0x22 in file order. A bad command block or path only affects
/// its own material, so the other meshes can still be textured.
pub fn materials(data: &[u8]) -> Result<Vec<Material>> {
    ensure!(
        data.len() >= 28 && data.starts_with(b"MRL\0\x22\0\0\0"),
        "expected GU MRL v0x22"
    );
    let count = word(data, 8) as usize;
    let textures = word(data, 12) as usize;
    ensure!(count <= 4096, "too many MRL materials ({count})");
    ensure!(textures <= 65536, "too many MRL textures ({textures})");
    let texture_start = word(data, 20) as usize;
    let start = word(data, 24) as usize;
    ensure!(count == 0 || start >= 28, "invalid MRL material offset");
    let rows = data
        .get(start..)
        .and_then(|tail| tail.get(..count * MATERIAL_SIZE))
        .context("short MRL material table")?;
    let mut result = Vec::with_capacity(count);
    for row in rows.as_chunks::<MATERIAL_SIZE>().0 {
        let hash = word(row, 4);
        let mut warnings = Vec::new();
        // AppShaderPackage.mfx state keys contain a name hash and a 12-bit
        // descriptor index. The alpha-test flag also occurs on blends. Only
        // interpret it as cutout for BSSolid (e.g. em001_00 wings).
        let blend = match word(row, 12) {
            0x62b2_d186 if word(row, 28) & 0x0100_0000 != 0 => "mask",
            0x62b2_d186 => "opaque",
            0x23ba_f188 => "alpha",
            0xd3b1_d18e | 0x04f9_218c => "add", // BSAddAlpha, BSAdd
            0xc406_419f | 0x6a58_31a4 => "subtract", // BSRevSubAlpha, BSRevSub
            0x81dd_418d | 0xb293_5210 => "multiply",
            0xeb00_e18a => {
                warnings.push(format!(
                    "MRL {hash:08x}: approximating BSInvComposite as additive"
                ));
                "add"
            }
            state => {
                warnings.push(format!(
                    "MRL {hash:08x}: unknown blend {state:#010x}, using opaque"
                ));
                "opaque"
            }
        };
        let mut material = Material {
            hash,
            color_group: (word(row, 24) >> 21) as u8,
            texture: None,
            blend: blend.into(),
            color: [1.; 4],
            alpha_cutoff: if blend == "mask" {
                f32::from(row[29]) / 255.
            } else {
                0.
            },
            wrap: "repeat".into(),
            warnings,
        };
        if let Err(error) = bind(data, row, texture_start, textures, &mut material) {
            material.warnings.push(format!("MRL {hash:08x}: {error}"));
        }
        result.push(material);
    }
    Ok(result)
}

fn bind(
    data: &[u8],
    row: &[u8],
    texture_start: usize,
    textures: usize,
    mat: &mut Material,
) -> Result<()> {
    let offset = word(row, 52) as usize;
    let size = word(row, 8) as usize;
    let count = (word(row, 24) & 0xfff) as usize;
    let block = data
        .get(offset..)
        .and_then(|tail| tail.get(..size))
        .context("invalid parameter block")?;
    let commands = block.get(..count * 12).context("invalid command count")?;
    // GU texture commands use one-based indices. Zero is a real null binding.
    // In particular, a sphere map or a specular mask can be the only texture.
    let mut index = 0;
    let mut cb = None;
    let mut globals = None;
    for cmd in commands.as_chunks::<12>().0 {
        let value = word(cmd, 4);
        match (cmd[0] & 15, word(cmd, 8)) {
            (1, CB_MATERIAL) => cb = Some(value as usize),
            (1, GLOBALS) => globals = Some(value as usize),
            (2, SAMPLER_ALBEDO) => match value {
                // SSAlbedoMapClamp, SSClampLinear, SSClampPoint.
                0x9238_8223 | 0x11da_e184 | 0xd6fa_6183 => mat.wrap = "clamp".into(),
                SAMPLER_ALBEDO | 0x7100_317e | 0x4138_217d | 0x99e5_f17f => (),
                _ => mat.warnings.push(format!(
                    "MRL {:08x}: unknown sampler {value:#010x}, using repeat",
                    mat.hash
                )),
            },
            (3, ALBEDO) if value != 0 => index = value,
            (3, ALBEDO2) if index == 0 => index = value,
            _ => (),
        }
    }
    let path = |index| texture_path(data, texture_start, textures, index);
    match parameters::apply(data, row, block, cb, globals, &mut mat.color) {
        Ok(Some(animated)) => match path(animated) {
            Ok(texture) => {
                mat.texture = texture;
                return Ok(());
            }
            Err(error) => mat.warnings.push(format!("MRL {:08x}: {error}", mat.hash)),
        },
        Ok(None) => (),
        Err(error) => mat.warnings.push(format!("MRL {:08x}: {error}", mat.hash)),
    }
    mat.texture = path(index)?;
    Ok(())
}

fn texture_path(
    data: &[u8],
    texture_start: usize,
    textures: usize,
    index: u32,
) -> Result<Option<String>> {
    if index == 0 {
        return Ok(None);
    }
    ensure!(
        index as usize <= textures,
        "invalid albedo index {index}/{textures}"
    );
    let start = (index as usize - 1) * TEXTURE_SIZE;
    let entry = data
        .get(texture_start..)
        .and_then(|table| table.get(start..start + TEXTURE_SIZE))
        .context("short MRL texture entry")?;
    ensure!(
        word(entry, 0) == mhgu_resource::arc::TEXTURE,
        "albedo is not a TEX"
    );
    let bytes = entry[12..].split(|&b| b == 0).next().unwrap();
    ensure!(!bytes.is_empty(), "empty albedo path");
    Ok(Some(
        std::str::from_utf8(bytes)
            .context("invalid albedo path")?
            .to_owned(),
    ))
}
