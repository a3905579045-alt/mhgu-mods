//! GU 1.4 reads the mip offsets in B51464. B0AE10 maps the TEX format
//! byte to an NVN format, including several aliases for normal and light maps.

use super::word;
use anyhow::{Context, Result, bail, ensure};
use texture2ddecoder as bc;

const MAX_PIXELS: usize = 4096 * 4096;

/// Decode the largest stored mip of a Switch TEX. For a cube map or
/// volume texture the preview is the first face or first depth slice.
/// Preserve straight alpha and the source channel encoding. Single-channel
/// masks display as grayscale and two-channel normals retain their raw RG.
pub fn png(data: &[u8]) -> Result<Vec<u8>> {
    let (width, height, rgba) = rgba(data)?;
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba)?;
    writer.finish()?;
    Ok(bytes)
}

fn rgba(data: &[u8]) -> Result<(usize, usize, Vec<u8>)> {
    ensure!(
        data.len() >= 16 && data.starts_with(b"TEX\0"),
        "expected GU TEX"
    );
    let flags = word(data, 4);
    ensure!(
        matches!(flags as u16, 0x80a0 | 0xa0),
        "unsupported TEX version {:#06x}",
        flags as u16
    );
    let dimensions = word(data, 8) as usize;
    let levels = dimensions & 63;
    let width = (dimensions >> 6) & 8191;
    let height = dimensions >> 19;
    ensure!(
        width * height > 0 && width * height <= MAX_PIXELS,
        "invalid or oversized TEX {width}x{height}"
    );
    ensure!((1..=16).contains(&levels), "invalid TEX mip count {levels}");

    // A cube has 27 extra floats before the size and a per-face stride at
    // the end of the mip offsets. Offsets are relative to the pixel payload.
    let (cube, depth) = match (flags >> 28, data[12]) {
        (1 | 2, 1) => (false, 1),
        (3, 1) => (false, (word(data, 12) as usize >> 16) & 8191),
        (6, 6) => (true, 1),
        (kind, faces) => bail!("unsupported TEX dimension {kind}, {faces} faces"),
    };
    ensure!(depth != 0, "invalid TEX depth");
    let start = if cube { 16 + 108 } else { 16 };
    let table_size = 4 * (1 + levels + usize::from(cube));
    let table = data
        .get(start..start + table_size)
        .context("short TEX mip table")?;
    let size = word(table, 0) as usize;
    let first = word(table, 4) as usize;
    let end = if levels > 1 || cube {
        word(table, 8) as usize
    } else {
        size
    };
    ensure!(
        first < end && end <= size,
        "invalid TEX base mip range {first}..{end}/{size}"
    );
    let source = data[start + table_size..]
        .get(first..end)
        .context("short TEX base mip")?;
    let format = data[13];
    let pixels = match format {
        0x07 | 0x09 | 0x2d => {
            let tiled = Tiled::new(source, width * 4, height, depth)?;
            let mut rgba = vec![0; width * height * 4];
            for (y, row) in rgba.chunks_exact_mut(width * 4).enumerate() {
                for (i, run) in row.chunks_mut(16).enumerate() {
                    run.copy_from_slice(tiled.run(i * 16, y, run.len()));
                }
            }
            rgba
        }
        _ => decode_blocks(source, width, height, depth, format)?,
    };
    Ok((width, height, pixels))
}

// A Tegra GOB holds 64 bytes across eight rows. For compressed textures
// each row is a row of 4x4 blocks. Only the final GOB column / group of
// rows needs padding, which must never be passed to the image decoder.
struct Tiled<'a> {
    data: &'a [u8],
    columns: usize,
    gob_height: usize,
    gobs_per_block: usize,
}

impl<'a> Tiled<'a> {
    fn new(data: &'a [u8], pitch: usize, rows: usize, depth: usize) -> Result<Self> {
        let columns = pitch.div_ceil(64);
        let gob_height = rows.div_ceil(8).next_power_of_two().min(16);
        // In 3D, consecutive GOB columns have up to 32 slices interleaved.
        let gob_depth = depth.next_power_of_two().min(32);
        let slice_size = columns * rows.div_ceil(8 * gob_height) * gob_height * 512;
        let size = slice_size
            .checked_mul(depth.next_multiple_of(gob_depth))
            .context("TEX volume too large")?;
        ensure!(
            data.len() >= size,
            "short tiled TEX mip ({} < {size})",
            data.len()
        );
        Ok(Self {
            data,
            columns,
            gob_height,
            gobs_per_block: gob_height * gob_depth,
        })
    }

    // The caller never crosses a 16-byte sector. The padded storage was
    // checked as a whole, so every addressed sector fits in the base mip.
    fn run(&self, x: usize, y: usize, len: usize) -> &[u8] {
        debug_assert!(x % 16 + len <= 16);
        let h = self.gob_height;
        let gob = (y / (8 * h) * self.columns + x / 64) * self.gobs_per_block + y / 8 % h;
        let offset =
            gob * 512 + (x & 32) * 8 + (y & 6) * 32 + (x & 16) * 2 + (y & 1) * 16 + (x & 15);
        &self.data[offset..offset + len]
    }
}

type Decoder = fn(&[u8], &mut [u32]);

// texture2ddecoder 0.1.2 reuses BC1's three-color mode for BC2/3 when
// c0 <= c1. These formats always interpolate four colors, even when their
// alpha is zero. Swapping endpoints exchanges selectors 0/1 and 2/3.
fn four_colors(block: &[u8], pixels: &mut [u32], decode: Decoder) {
    let c0 = u16::from_le_bytes([block[8], block[9]]);
    let c1 = u16::from_le_bytes([block[10], block[11]]);
    if c0 > c1 {
        return decode(block, pixels);
    }
    let mut adjusted: [u8; 16] = block.try_into().unwrap();
    if c0 == c1 {
        adjusted[12..].fill(0);
    } else {
        adjusted[8..12].rotate_left(2);
        for selectors in &mut adjusted[12..] {
            *selectors ^= 0x55;
        }
    }
    decode(&adjusted, pixels);
}

fn decode_blocks(
    source: &[u8],
    width: usize,
    height: usize,
    depth: usize,
    format: u8,
) -> Result<Vec<u8>> {
    let (bytes, decode): (usize, Decoder) = match format {
        0x13 | 0x14 | 0x1e | 0x29 => (8, bc::decode_bc1a_block),
        0x15 | 0x16 => (16, |b, p| four_colors(b, p, bc::decode_bc2_block)),
        0x17 | 0x18 | 0x20 | 0x21 | 0x23..=0x25 | 0x2a | 0x2b | 0x2f => {
            (16, |b, p| four_colors(b, p, bc::decode_bc3_block))
        }
        0x19 => (8, bc::decode_bc4_block),
        0x1f => (16, bc::decode_bc5_block),
        0x30 | 0x31 => (16, bc::decode_bc7_block),
        _ => bail!("unsupported GU TEX format {format:#04x}"),
    };
    let tiled = Tiled::new(source, width.div_ceil(4) * bytes, height.div_ceil(4), depth)?;
    let mut rgba = vec![0; width * height * 4];
    for y in (0..height).step_by(4) {
        for x in (0..width).step_by(4) {
            let block = tiled.run(x / 4 * bytes, y / 4, bytes);
            // BC4/5 write only R or RG. Initialize A to fully opaque.
            let mut pixels = [0xff00_0000; 16];
            decode(block, &mut pixels);
            for dy in 0..(height - y).min(4) {
                let at = ((y + dy) * width + x) * 4;
                for dx in 0..(width - x).min(4) {
                    let [b, g, r, a] = pixels[4 * dy + dx].to_le_bytes();
                    let color = if format == 0x19 {
                        [r, r, r, a]
                    } else {
                        [r, g, b, a]
                    };
                    rgba[at + 4 * dx..at + 4 * dx + 4].copy_from_slice(&color);
                }
            }
        }
    }
    Ok(rgba)
}
