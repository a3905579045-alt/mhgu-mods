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
pub(crate) const HAIR: Color = 0x72b69e64;
pub(crate) const AMBER: Color = 0xfff0be5e;
pub(crate) const GOLD_MAX: Color = 0xfff9d86a;
pub(crate) const PIP_EMPTY: Color = 0xe015130e;
pub(crate) const PIP_EDGE: Color = 0xff6b5d42;
pub(crate) const PIP_LOST: Color = 0xffd1604a;
pub(crate) const WELL: Color = 0xd00d0c09;
pub(crate) const WELL_BORDER: Color = 0x906c5b3b;
pub(crate) const ROW_ALT: Color = 0x18d8c490;

pub(crate) fn marker(c: &mut Canvas, x: i32, y: i32, color: Color) {
    let (x, y) = (x as f32, y as f32);
    c.path(
        &[[x - 7., y], [x, y - 7.], [x + 7., y], [x, y + 7.]],
        0xff080705,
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
    let Rect(x, y, w, h) = r;
    c.fill(r, WELL);
    if w > 4 && h > 4 {
        c.fill(Rect(x + 1, y + 1, w - 2, 2), 0x44000000);
    }
    c.border(r, WELL_BORDER, 1.);
}

pub(crate) fn scrollbar(c: &mut Canvas, track: Rect, first: usize, visible: usize, total: usize) {
    if total <= visible || visible == 0 {
        return;
    }
    let Rect(x, y, w, h) = track;
    c.fill(track, 0x700c0a07);
    c.border(track, 0x446e5e40, 0.8);
    let thumb = ((h as usize * visible) / total).max(18).min(h as usize) as i32;
    let max_first = total.saturating_sub(visible);
    let offset = if max_first == 0 {
        0
    } else {
        ((h - thumb) as usize * first.min(max_first) / max_first) as i32
    };
    c.fill(Rect(x, y + offset, w, thumb), GOLD);
    if thumb > 4 {
        c.fill(Rect(x, y + offset, w, 2), LIME);
    }
}

/// MHW-style panel title header with left gold accent bar and ornamental divider.
pub(crate) fn header(c: &mut Canvas, r: Rect, title: &str, right: &str) {
    let Rect(x, y, w, _) = r;
    c.gradient(Rect(x + 6, y + 6, w - 12, 43), 0x5c46361b, 0x1614110b);
    c.fill(Rect(x + 6, y + 6, 3, 43), GOLD);
    c.fill(Rect(x + 9, y + 6, w - 18, 1), 0x38ffe8ad);
    let reserved = if right.is_empty() {
        0
    } else {
        (right.chars().count() as i32 * 13).clamp(80, 160)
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
    c.gradient(Rect(x + 14, y + 50, w - 28, 1), 0xc8c5a866, 0x48887448);
    c.fill(Rect(x + 14, y + 51, w - 28, 1), 0x40050403);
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

/// MHW-style section sub-heading with nested brass diamond crest.
pub(crate) fn heading(c: &mut Canvas, x: i32, y: i32, w: i32, label: &str) {
    c.gradient(Rect(x - 2, y + 1, w + 4, 28), 0x5444351c, 0x0a14110b);
    c.fill(Rect(x - 2, y + 28, w + 4, 1), 0x48ae965a);
    let (cx, cy) = ((x + 8) as f32, (y + 15) as f32);
    c.path(
        &[[cx, cy - 6.], [cx + 6., cy], [cx, cy + 6.], [cx - 6., cy]],
        GOLD,
        1.2,
        true,
    );
    c.path(
        &[[cx, cy - 3.], [cx + 3., cy], [cx, cy + 3.], [cx - 3., cy]],
        GOLD,
        0.,
        true,
    );
    c.label(Rect(x + 21, y, w - 21, 30), 18, GOLD, Left, label);
}

/// MHW-style segmented skill level blocks: radiant gold when maxed, warm amber
/// for active, mint for gained, red for lost during preview, and dark framed
/// squares up to the skill cap.
pub(crate) fn skill_pips(c: &mut Canvas, x: i32, y: i32, w: i32, active: u16, prev: u16, max: u16) {
    let cap = max.max(active).max(prev).max(1).min(10) as i32;
    let gap = 4;
    let pip_w = ((w - (cap - 1) * gap) / cap).clamp(10, 18);
    let pip_h = 10;
    let keep = active.min(prev) as i32;
    let cur = active as i32;
    let old = prev as i32;
    let maxed = active >= max && active > 0 && active == prev;
    for i in 0..cap {
        let px = x + i * (pip_w + gap);
        let rect = Rect(px, y, pip_w, pip_h);
        if i < keep {
            c.fill(rect, if maxed { GOLD_MAX } else { AMBER });
            c.fill(
                Rect(px + 1, y + 1, pip_w - 2, 2),
                if maxed { 0x88ffffff } else { 0x62ffffff },
            );
            c.fill(Rect(px + 1, y + pip_h - 2, pip_w - 2, 1), 0x38000000);
            c.border(rect, if maxed { 0xffb89238 } else { 0xff16120b }, 1.);
        } else if cur > old && i < cur {
            c.fill(rect, MINT);
            c.fill(Rect(px + 1, y + 1, pip_w - 2, 2), 0x80ffffff);
            c.border(rect, 0xff14332a, 1.);
        } else if cur < old && i < old {
            c.fill(rect, PIP_LOST);
            c.fill(Rect(px + 2, y + pip_h / 2, pip_w - 4, 1), 0x701e0a08);
            c.border(rect, 0xff2a100c, 1.);
        } else {
            c.fill(rect, PIP_EMPTY);
            c.border(rect, PIP_EDGE, 1.);
        }
    }
}

/// Distinct MHW-style milestone blocks for Armor Series Set Bonuses.
pub(crate) fn series_pips(
    c: &mut Canvas,
    x: i32,
    y: i32,
    w: i32,
    active: u16,
    prev: u16,
    max: u16,
    met: bool,
) {
    let cap = max.max(active).max(prev).max(1).min(5) as i32;
    let gap = 5;
    let pip_w = ((w - (cap - 1) * gap) / cap).clamp(16, 26);
    let pip_h = 10;
    let keep = active.min(prev) as i32;
    let cur = active as i32;
    let old = prev as i32;
    for i in 0..cap {
        let px = x + i * (pip_w + gap);
        let rect = Rect(px, y, pip_w, pip_h);
        if i < keep {
            let fill = if met { GOLD_MAX } else { 0xff7a6c4c };
            c.fill(rect, fill);
            c.fill(Rect(px + 1, y + 1, pip_w - 2, 2), 0x60ffffff);
            c.border(rect, if met { 0xffcca652 } else { PIP_EDGE }, 1.);
        } else if cur > old && i < cur {
            c.fill(rect, MINT);
            c.fill(Rect(px + 1, y + 1, pip_w - 2, 2), 0x78ffffff);
            c.border(rect, 0xff14332a, 1.);
        } else if cur < old && i < old {
            c.fill(rect, PIP_LOST);
            c.border(rect, 0xff2a100c, 1.);
        } else {
            c.fill(rect, PIP_EMPTY);
            c.border(rect, PIP_EDGE, 1.);
        }
    }
}

/// MHW-style Zenny gold coin emblem drawn next to prices and wallet balance.
pub(crate) fn zenny_coin(c: &mut Canvas, cx: i32, cy: i32, radius: i32) {
    let (x, y, r) = (cx as f32, cy as f32, radius as f32);
    let d = r * 0.72;
    let outer = [
        [x - d, y - r],
        [x + d, y - r],
        [x + r, y - d],
        [x + r, y + d],
        [x + d, y + r],
        [x - d, y + r],
        [x - r, y + d],
        [x - r, y - d],
    ];
    c.path(&outer, 0xff5a3c16, 0., true);
    c.path(&outer, 0xffe9c264, 1.3, true);
    let ri = r * 0.65;
    let di = ri * 0.72;
    let inner = [
        [x - di, y - ri],
        [x + di, y - ri],
        [x + ri, y - di],
        [x + ri, y + di],
        [x + di, y + ri],
        [x - di, y + ri],
        [x - ri, y + di],
        [x - ri, y - di],
    ];
    c.path(&inner, 0xffc6963a, 0., true);
    c.label(
        Rect(cx - radius, cy - radius, radius * 2, radius * 2),
        (radius * 3 / 2).max(11),
        0xfffff4c8,
        Center,
        "z",
    );
}

/// Compact beveled pill badge (e.g. sort mode, filter, armor level, or status tag).
pub(crate) fn pill(c: &mut Canvas, r: Rect, text: &str, fg: Color, bg: Color, border: Color) {
    let Rect(x, y, w, h) = r;
    c.fill(r, bg);
    if w > 4 && h > 4 {
        c.fill(Rect(x + 1, y + 1, w - 2, 1), 0x30ffffff);
    }
    c.border(r, border, 1.);
    c.label(r, 15, fg, Center, text);
}
