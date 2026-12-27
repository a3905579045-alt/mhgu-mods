//! Shared primitives for the equipment menus and built-in weapon panels.
use mhgu_ui::canvas::{
    Align::{Left, Right},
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

pub(crate) fn header(c: &mut Canvas, r: Rect, title: &str, right: &str) {
    let Rect(x, y, w, _) = r;
    let reserved = if right.is_empty() { 0 } else { 80 };
    c.label(
        Rect(x + 22, y + 8, w - 34 - reserved, 36),
        22,
        GOLD,
        Left,
        title,
    );
    c.label(Rect(x + w - 94, y + 8, 77, 36), 17, PALE, Right, right);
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

pub(crate) fn heading(c: &mut Canvas, x: i32, y: i32, w: i32, label: &str) {
    let (cx, cy) = ((x + 7) as f32, (y + 15) as f32);
    c.path(
        &[[cx, cy - 7.], [cx + 7., cy], [cx, cy + 7.], [cx - 7., cy]],
        GOLD,
        1.4,
        true,
    );
    c.label(Rect(x + 21, y, w - 21, 30), 18, GOLD, Left, label);
}
