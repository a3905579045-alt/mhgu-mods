//! Shared primitives for the equipment menus and built-in weapon panels.
use alloc::format;
use mhgu_ui::canvas::{
    Align::{Center, Left, Right},
    Canvas, Color, Rect,
};

pub(crate) const WHITE: Color = 0xfffaf6ea;
pub(crate) const GOLD: Color = 0xffeccb8d;
pub(crate) const PALE: Color = 0xffd6cdb9;
pub(crate) const DIM: Color = 0xff928c7c;
pub(crate) const UNAVAILABLE: Color = 0xa0050403;
pub(crate) const LIME: Color = 0xfff5ffa0;
pub(crate) const MINT: Color = 0xff91f1d8;
pub(crate) const RED: Color = 0xffffaf93;
pub(crate) const HAIR: Color = 0x80ae965a;
pub(crate) const AMBER: Color = 0xfff0be5e;
pub(crate) const PIP_EMPTY: Color = 0xd81b1710;
pub(crate) const PIP_EDGE: Color = 0xff6e5e40;
pub(crate) const PIP_LOST: Color = 0xffd1604a;
pub(crate) const WELL: Color = 0xc20e0b08;
pub(crate) const WELL_BORDER: Color = 0x805d4e32;

pub(crate) fn marker(c: &mut Canvas, x: i32, y: i32, color: Color) {
    let (x, y) = (x as f32, y as f32);
    c.path(
        &[[x - 7., y], [x, y - 7.], [x + 7., y], [x, y + 7.]],
        0xff080704,
        0.,
        true,
    );
    c.path(
        &[[x - 5., y], [x, y - 5.], [x + 5., y], [x, y + 5.]],
        color,
        0.,
        true,
    );
}

pub(crate) fn rule(c: &mut Canvas, x: i32, y: i32, w: i32) {
    c.fill(Rect(x, y, w, 1), HAIR);
}

pub(crate) fn well(c: &mut Canvas, r: Rect) {
    c.fill(r, WELL);
    c.border(r, WELL_BORDER, 1.);
}

pub(crate) fn scrollbar(c: &mut Canvas, track: Rect, first: usize, visible: usize, total: usize) {
    if total <= visible || visible == 0 {
        return;
    }
    let Rect(x, y, w, h) = track;
    c.fill(track, 0x55120e08);
    let thumb = ((h as usize * visible) / total).max(16).min(h as usize) as i32;
    let max_first = total.saturating_sub(visible);
    let offset = if max_first == 0 {
        0
    } else {
        ((h - thumb) as usize * first.min(max_first) / max_first) as i32
    };
    c.fill(Rect(x, y + offset, w, thumb), GOLD);
}

pub(crate) fn header(c: &mut Canvas, r: Rect, title: &str, right: &str) {
    let Rect(x, y, w, _) = r;
    c.gradient(Rect(x + 6, y + 6, w - 12, 42), 0x463a2e18, 0x101c160d);
    let reserved = if right.is_empty() {
        0
    } else {
        (right.chars().count() as i32 * 13).clamp(80, 150)
    };
    c.label(
        Rect(x + 22, y + 8, w - 34 - reserved, 36),
        22,
        GOLD,
        Left,
        title,
    );
    if reserved > 0 {
        c.label(
            Rect(x + w - reserved - 17, y + 8, reserved, 36),
            17,
            PALE,
            Right,
            right,
        );
    }
    rule(c, x + 15, y + 51, w - 30);
}

pub(crate) fn page_body(c: &mut Canvas, r: Rect, title: &str, counter: &str) -> Rect {
    header(c, r, title, counter);
    let Rect(x, y, w, h) = r;
    Rect(x + 24, y + 65, w - 48, h - 86)
}

pub(crate) fn field(c: &mut Canvas, r: Rect, key: &str, value: &str, color: Color) {
    let Rect(x, y, w, h) = r;
    c.label(Rect(x, y, w * 55 / 100, h), 19, PALE, Left, key);
    c.label(
        Rect(x + w * 55 / 100, y, w * 45 / 100, h),
        19,
        color,
        Right,
        value,
    );
    rule(c, x, y + h, w);
}

/// MHW-style numeric comparison row: shows `old → new` in mint/red when changed.
pub(crate) fn diff_field(
    c: &mut Canvas,
    r: Rect,
    key: &str,
    before: Option<i32>,
    after: i32,
    suffix: &str,
) {
    let Some(old) = before.filter(|&v| v != after) else {
        field(c, r, key, &format!("{after}{suffix}"), WHITE);
        return;
    };
    let Rect(x, y, w, h) = r;
    let tint = if after > old { MINT } else { RED };
    let old_s = format!("{old}{suffix}");
    let new_s = format!("{after}{suffix}");
    let new_w = (new_s.chars().count() as i32 * 12).clamp(38, 66);
    let arrow_w = 24;
    let old_w = (old_s.chars().count() as i32 * 11).clamp(32, 62);
    let val_w = old_w + arrow_w + new_w;
    let key_w = (w - val_w - 6).max(60);
    let val_x = x + w - val_w;
    c.label(Rect(x, y, key_w, h), 19, PALE, Left, key);
    c.label(Rect(val_x, y, old_w, h), 18, DIM, Right, &old_s);
    c.label(Rect(val_x + old_w, y, arrow_w, h), 17, GOLD, Center, "→");
    c.label(
        Rect(val_x + old_w + arrow_w, y, new_w, h),
        19,
        tint,
        Right,
        &new_s,
    );
    rule(c, x, y + h, w);
}

pub(crate) fn heading(c: &mut Canvas, x: i32, y: i32, w: i32, label: &str) {
    c.gradient(Rect(x - 2, y + 1, w + 4, 28), 0x483f321a, 0x0819140c);
    let (cx, cy) = ((x + 7) as f32, (y + 15) as f32);
    c.path(
        &[[cx, cy - 6.], [cx + 6., cy], [cx, cy + 6.], [cx - 6., cy]],
        GOLD,
        1.2,
        true,
    );
    c.label(Rect(x + 20, y, w - 20, 30), 18, GOLD, Left, label);
}

/// MHW-style segmented skill level blocks: gold for active, mint for gained,
/// red for lost during preview, and dark framed squares up to the skill cap.
pub(crate) fn skill_pips(c: &mut Canvas, x: i32, y: i32, w: i32, active: u16, prev: u16, max: u16) {
    let cap = max.max(active).max(prev).max(1).min(10) as i32;
    let gap = 4;
    let pip_w = ((w - (cap - 1) * gap) / cap).clamp(10, 18);
    let pip_h = 9;
    let keep = active.min(prev) as i32;
    let cur = active as i32;
    let old = prev as i32;
    for i in 0..cap {
        let px = x + i * (pip_w + gap);
        let rect = Rect(px, y, pip_w, pip_h);
        if i < keep {
            c.fill(rect, AMBER);
            c.fill(Rect(px + 1, y + 1, pip_w - 2, 2), 0x60ffffff);
            c.border(rect, 0xff16120b, 1.);
        } else if cur > old && i < cur {
            c.fill(rect, MINT);
            c.fill(Rect(px + 1, y + 1, pip_w - 2, 2), 0x70ffffff);
            c.border(rect, 0xff112822, 1.);
        } else if cur < old && i < old {
            c.fill(rect, PIP_LOST);
            c.border(rect, 0xff2a100c, 1.);
        } else {
            c.fill(rect, PIP_EMPTY);
            c.border(rect, PIP_EDGE, 1.);
        }
    }
}

/// Compact pill badge (e.g. sort mode, armor level, or status tag).
pub(crate) fn pill(c: &mut Canvas, r: Rect, text: &str, fg: Color, bg: Color, border: Color) {
    c.fill(r, bg);
    c.border(r, border, 1.);
    c.label(r, 15, fg, Center, text);
}
