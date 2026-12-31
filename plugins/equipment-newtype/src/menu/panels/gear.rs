//! Read the local GU sheet or a weapon plugin's own TEX on the game thread.
//! Cache untinted pixels by icon slot. Two models of one weapon can have
//! different rarities, and neither uses the equipped skin to choose the tint.
use super::{Category, Slot, host};
use crate::menu::widgets::UNAVAILABLE;
use alloc::{collections::BTreeMap, vec::Vec};
use core::{cell::RefCell, ffi::CStr};
use equipment_newtype_core::content::Equipment;
use mhgu_ui::canvas::{Canvas, Color, Rect};

#[derive(Default)]
pub(super) struct Icons(RefCell<Cache>);

#[derive(Default)]
struct Cache {
    sheet: Option<Vec<u8>>,
    sprites: BTreeMap<u8, Option<Sprite>>,
}

fn part_kind(slot: Slot) -> u16 {
    match slot {
        Slot::Weapon => 0,
        Slot::Head => 1,
        Slot::Chest => 2,
        Slot::Arms => 3,
        Slot::Waist => 4,
        Slot::Legs => 5,
        Slot::Charm => 6,
    }
}

impl Icons {
    pub(super) fn item(
        &self,
        c: &mut Canvas,
        piece: &Equipment,
        rect: Rect,
        focus: bool,
        ready: bool,
    ) {
        self.draw(c, piece.slot, Some(piece), rect, focus);
        if !ready {
            let Rect(x, y, w, h) = rect;
            c.fill(Rect(x + 2, y + 2, w - 4, h - 4), UNAVAILABLE);
        }
    }

    pub(super) fn draw(
        &self,
        c: &mut Canvas,
        slot: Slot,
        piece: Option<&Equipment>,
        rect: Rect,
        focus: bool,
    ) {
        let model = piece.and_then(|p| p.model);
        let kind = if slot == Slot::Weapon {
            model.map_or(0, |m| m.kind)
        } else {
            part_kind(slot)
        };
        let part = host::Part {
            kind,
            row: model
                .filter(|m| !m.registered || m.resource == 0)
                .map_or(0, |m| m.row),
        };
        let icon = host::equipment_icon(
            part,
            model.is_some_and(|m| m.registered),
            piece.and_then(|p| p.rarity),
        );
        self.paint(c, rect, focus, icon, piece.is_none());
    }

    pub(super) fn category(&self, c: &mut Canvas, category: Category, rect: Rect, focus: bool) {
        let (kind, registered) = match category {
            Category::Weapon { kind, registered } => (kind, registered),
            Category::Part(slot) => (part_kind(slot), false),
        };
        let icon = host::equipment_icon(host::Part { kind, row: 0 }, registered, None);
        self.paint(c, rect, focus, icon, false);
    }

    fn paint(
        &self,
        c: &mut Canvas,
        rect: Rect,
        focus: bool,
        icon: Option<host::EquipmentIcon>,
        empty: bool,
    ) {
        let Rect(x, y, w, h) = rect;
        c.fill(rect, 0xf211100c);
        if w > 6 && h > 6 {
            c.fill(Rect(x + 1, y + 1, w - 2, 1), 0x26ffffff);
            c.fill(Rect(x + 1, y + h - 2, w - 2, 1), 0x50000000);
        }
        let Some(icon) = icon else {
            c.border(
                rect,
                if focus { 0xfff3ff89 } else { 0xff8a7f67 },
                if focus { 2. } else { 1. },
            );
            return;
        };
        if !empty && w > 8 && h > 8 {
            let accent = (icon.tint & 0x00ff_ffff) | 0x9000_0000;
            c.fill(Rect(x + 2, y + h - 3, w - 4, 2), accent);
        }
        c.border(
            rect,
            if focus { 0xfff3ff89 } else { 0xff92856a },
            if focus { 2. } else { 1. },
        );
        let Cache { sheet, sprites } = &mut *self.0.borrow_mut();
        let sprite = sprites.entry(icon.slot).or_insert_with(|| {
            let path = CStr::from_bytes_until_nul(&icon.texture).ok()?;
            let bytes;
            let tex = if icon.slot < 128 {
                sheet
                    .get_or_insert_with(|| {
                        host::read_resource(path, 512 * 1024 * 4 + 24)
                            .ok()
                            .flatten()
                            .unwrap_or_default()
                    })
                    .as_slice()
            } else {
                bytes = host::read_resource(path, 64 * 64 * 4 + 24).ok()??;
                bytes.as_slice()
            };
            Sprite::decode(tex, icon.crop)
        });
        if let Some(sprite) = sprite {
            let tint = if !empty { icon.tint } else { 0x78888888 };
            sprite.draw(c, rect, tint);
        }
    }
}

// GU's unmipped RGBA8 icons are tiled in Tegra block-linear GOB order.
// The original atlas doubles each source pixel. Average a 2x2 footprint
// with alpha weighting for the antialiased 64 px extension icons as well.
struct Sprite {
    side: i32,
    runs: Vec<(Rect, Color)>,
}
impl Sprite {
    fn decode(tex: &[u8], [left, top, right, bottom]: [u16; 4]) -> Option<Self> {
        let header = tex.get(..24)?;
        if &header[..4] != b"TEX\0" || header[12..16] != [1, 7, 1, 0] {
            return None;
        }
        let size = u32::from_le_bytes(header[8..12].try_into().ok()?);
        let w = (size >> 6 & 8191) as usize;
        let h = (size >> 19) as usize;
        let width = right.checked_sub(left)?;
        if !matches!((w, h, width), (512, 1024, 48) | (64, 64, 64))
            || size & 63 != 1
            || header[20..24] != [0; 4]
            || tex.len() != 24 + w * h * 4
            || bottom.checked_sub(top)? != width
            || right as usize > w
            || bottom as usize > h
        {
            return None;
        }
        let data = &tex[24..];
        let block = (h / 8).min(16);
        let pixel = |x: usize, y: usize| {
            let x = 4 * (left as usize + x);
            let y = top as usize + y;
            let gob = (y / (block * 8) * (w / 16) + x / 64) * block + (y / 8) % block;
            let i = gob * 512
                + (x % 64 / 32) * 256
                + (y % 8 / 2) * 64
                + (x % 32 / 16) * 32
                + (y % 2) * 16
                + x % 16;
            &data[i..i + 4]
        };
        let side = width as usize / 2;
        let mut runs: Vec<(Rect, Color)> = Vec::new();
        let mut above = [usize::MAX; 32];
        for y in 0..side {
            let mut line = [0; 32];
            for (x, sample) in line[..side].iter_mut().enumerate() {
                let mut sums = [0u32; 3];
                let mut a = 0;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let p = pixel(2 * x + dx, 2 * y + dy);
                        a += u32::from(p[3]);
                        for i in 0..3 {
                            sums[i] += u32::from(p[i]) * u32::from(p[3]);
                        }
                    }
                }
                if a != 0 {
                    let [r, g, b] = sums.map(|v| (v + a / 2) / a);
                    *sample = ((a + 2) / 4) << 24 | r << 16 | g << 8 | b;
                }
            }
            // Merge equal runs in both directions before sending to ImGui.
            let mut x = 0;
            while x < side {
                let color = line[x];
                let start = x;
                x += 1;
                while x < side && line[x] == color {
                    x += 1;
                }
                if color >> 24 == 0 {
                    continue;
                }
                let width = (x - start) as i32;
                if let Some((rect, prev)) = runs.get_mut(above[start])
                    && rect.1 + rect.3 == y as i32
                    && rect.2 == width
                    && *prev == color
                {
                    rect.3 += 1;
                } else {
                    above[start] = runs.len();
                    runs.push((Rect(start as i32, y as i32, width, 1), color));
                }
            }
        }
        Some(Self {
            side: side as i32,
            runs,
        })
    }

    fn draw(&self, c: &mut Canvas, Rect(x, y, w, _): Rect, tint: Color) {
        let scale = |p| (p * (w - 4) + self.side / 2) / self.side;
        for &(Rect(u, v, r, h), color) in &self.runs {
            let left = scale(u);
            let top = scale(v);
            let dest = Rect(
                x + 2 + left,
                y + 2 + top,
                scale(u + r) - left,
                scale(v + h) - top,
            );
            let mut rgba = color.to_be_bytes();
            for (a, b) in rgba.iter_mut().zip(tint.to_be_bytes()) {
                *a = ((u16::from(*a) * u16::from(b) + 127) / 255) as u8;
            }
            c.fill(dest, u32::from_be_bytes(rgba));
        }
    }
}
