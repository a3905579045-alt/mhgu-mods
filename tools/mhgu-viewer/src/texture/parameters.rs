//! Initial MRL tint and albedo. Only the active material's auto-playing
//! frame-zero keys apply. Named state changes need a game controller.

use super::{ALBEDO, CB_MATERIAL, GLOBALS, word};
use anyhow::{Context, Result, ensure};

fn floats<const N: usize>(data: &[u8], offset: usize) -> Result<[f32; N]> {
    let bytes = data
        .get(offset..)
        .and_then(|tail| tail.get(..4 * N))
        .context("truncated material color")?;
    let color = std::array::from_fn(|i| f32::from_bits(word(bytes, 4 * i)));
    ensure!(
        color.iter().all(|x| x.is_finite()),
        "non-finite material color"
    );
    Ok(color)
}

struct Tint {
    diffuse: [f32; 4],
    albedo: [f32; 3],
    constant: [f32; 4],
}

/// Populate the tint and return any texture override from an auto-play key.
pub(super) fn apply(
    data: &[u8],
    row: &[u8],
    block: &[u8],
    cb: Option<usize>,
    globals: Option<usize>,
    color: &mut [f32; 4],
) -> Result<Option<u32>> {
    // CBMaterial packs fTransparency directly after fDiffuseColor.
    let mut tint = Tint {
        diffuse: [1.; 4],
        albedo: [1.; 3],
        constant: [1.; 4],
    };
    if let Some(offset) = cb {
        tint.diffuse = floats(block, offset)?;
    }
    let constant = matches!(word(row, 0), 0x2382_3d1b | 0x3c89_94e1);
    if let Some(offset) = globals {
        let globals = block.get(offset..).context("invalid $Globals offset")?;
        tint.albedo = floats(globals, 4)?;
        if constant {
            tint.constant = floats(globals, 208)?;
        }
    }
    // A malformed animation should still leave a usable static tint.
    *color = tint.color(constant)?;
    let size = word(row, 48) as usize;
    if size != 0 {
        let anim = data
            .get(word(row, 56) as usize..)
            .and_then(|tail| tail.get(..size))
            .context("invalid MRL animation block")?;
        let texture = tint.autoplay(anim)?;
        *color = tint.color(constant)?;
        return Ok(texture);
    }
    Ok(None)
}

impl Tint {
    fn color(&self, constant: bool) -> Result<[f32; 4]> {
        // MaterialConstant/Fog uses fConstantColor in place of lighting.
        let mut color = if constant {
            self.constant
        } else {
            self.diffuse
        };
        for (channel, factor) in color.iter_mut().zip(self.albedo) {
            *channel *= factor;
        }
        ensure!(
            color.iter().all(|x| x.is_finite()),
            "material color overflow"
        );
        color[3] = color[3].clamp(0., 1.);
        Ok(color)
    }

    fn autoplay(&mut self, anim: &[u8]) -> Result<Option<u32>> {
        ensure!(anim.len() >= 4, "short animation header");
        let count = word(anim, 0) as usize;
        ensure!(
            count <= 256 && anim.len() >= 4 + count * 4,
            "invalid material clip count"
        );
        let mut playing = 0;
        let mut texture = None;
        for i in 0..count {
            let clip = anim
                .get(word(anim, 4 + i * 4) as usize..)
                .filter(|c| c.len() >= 16)
                .context("invalid material clip offset")?;
            let flags = word(clip, 4);
            if flags & 2 == 0 {
                continue;
            }
            playing += 1;
            ensure!(playing <= 4, "too many auto-playing MRL clips");
            let tracks = ((flags >> 2) & 0xffff) as usize;
            ensure!(
                tracks <= 64 && clip.len() >= 16 + tracks * 4,
                "invalid material track count"
            );
            for j in 0..tracks {
                // Track offsets are relative to the animation block, not the clip.
                let track = anim
                    .get(word(clip, 16 + j * 4) as usize..)
                    .filter(|t| t.len() >= 8)
                    .context("invalid material track offset")?;
                let descriptor = word(track, 4);
                let kind = descriptor & 15;
                if !matches!(kind, 0 | 1 | 3) || descriptor & 0xff00 == 0 {
                    continue;
                }
                ensure!(track.len() >= 16, "truncated material key");
                // Texture tracks omit the variable descriptor. In em056_00
                // the first albedo key selects a map different from the row.
                if kind == 3 {
                    if word(track, 0) == ALBEDO && word(track, 8) == 0 {
                        texture = Some(word(track, 12));
                    }
                    continue;
                }
                if word(track, 12) != 0 {
                    continue;
                }
                match (word(track, 0), word(track, 8), kind) {
                    // fDiffuseColor is float3. Its padding must not overwrite
                    // the independent fTransparency track (e.g. em049_00).
                    (CB_MATERIAL, 0x8500_0801, 1) => {
                        self.diffuse[..3].copy_from_slice(&floats::<3>(track, 16)?);
                    }
                    (CB_MATERIAL, 0x8500_3001, 0) => self.diffuse[3] = floats::<1>(track, 16)?[0],
                    (GLOBALS, 0x5b43_4c01, 1) => self.constant = floats(track, 16)?,
                    (GLOBALS, 0x5b40_1801, 1) => self.albedo = floats(track, 16)?,
                    _ => (),
                }
            }
        }
        Ok(texture)
    }
}
