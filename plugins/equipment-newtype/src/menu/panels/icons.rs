//! Vector outlines in design coordinates from docs/design/newtype-ui/jewels.js.
//! The socket recess, inventory jewel and mounted jewel use the same cut.
use crate::menu::widgets::UNAVAILABLE;
use equipment_newtype_core::{
    content::Decoration,
    stat::{Ailment, Element},
};
use mhgu_ui::canvas::{Canvas, Color, Point, Rect};
type Shape = &'static [(u8, u8)];
#[rustfmt::skip]
const HOLDERS:[Shape;4]=[
    &[(15,4),(41,4),(47,12),(39,26),(47,40),(45,48),(11,48),(9,40),(17,26),(9,12)],
    &[(11,4),(45,4),(53,12),(44,26),(53,39),(50,48),(6,48),(3,39),(12,26),(3,12)],
    &[(10,4),(46,4),(54,12),(47,26),(54,39),(51,48),(5,48),(2,39),(9,26),(2,12)],
    &[(9,4),(47,4),(54,11),(50,26),(54,39),(52,48),(4,48),(2,39),(6,26),(2,11)],
];
#[rustfmt::skip]
const STONES:[&[(Shape,Color)];4]=[
    &[
        (&[(32,5),(43,13),(40,24),(32,33),(24,24),(21,13)], 0),
        (&[(32,5),(43,13),(38,14)], 0x890f0a26),
        (&[(38,14),(43,13),(40,24),(32,33)], 0x890f0a26),
        (&[(26,14),(32,33),(24,24)], 0x890f0a26),
        (&[(21,13),(32,5),(26,14)], 0x38ffffff),
        (&[(26,14),(38,14),(32,24)], 0x38ffffff),
        (&[(26,14),(32,5),(38,14),(32,10)], 0x72f1ffff),
        (&[(21,13),(26,14),(24,24)], 0x72f1ffff),
        (&[(23,12),(31,7),(27,12),(32,14),(25,14)], 0xedffffff),
    ],
    &[
        (&[(24,4),(40,4),(49,14),(41,26),(32,34),(23,26),(15,14)], 0),
        (&[(40,4),(49,14),(40,13)], 0x890f0a26),
        (&[(40,13),(49,14),(41,26),(32,34)], 0x890f0a26),
        (&[(24,13),(32,34),(23,26)], 0x890f0a26),
        (&[(24,13),(32,7),(40,13),(32,24)], 0x38ffffff),
        (&[(15,14),(24,4),(24,13)], 0x38ffffff),
        (&[(24,4),(40,4),(32,8),(24,13)], 0x72f1ffff),
        (&[(15,14),(24,13),(23,26)], 0x72f1ffff),
        (&[(18,13),(24,6),(23,12),(30,14),(23,14)], 0xedffffff),
    ],
    &[
        (&[(20,4),(44,4),(54,14),(44,28),(36,34),(28,34),(20,28),(10,14)], 0),
        (&[(44,4),(54,14),(43,14)], 0x890f0a26),
        (&[(54,14),(44,28),(36,34),(43,14)], 0x890f0a26),
        (&[(21,14),(28,34),(20,28)], 0x890f0a26),
        (&[(32,24),(43,14),(36,34)], 0x890f0a26),
        (&[(10,14),(20,4),(21,14)], 0x38ffffff),
        (&[(21,14),(32,7),(43,14),(32,24)], 0x38ffffff),
        (&[(28,34),(32,24),(36,34)], 0x38ffffff),
        (&[(20,4),(44,4),(32,8),(21,14)], 0x72f1ffff),
        (&[(10,14),(21,14),(20,28)], 0x72f1ffff),
        (&[(21,14),(32,24),(28,34)], 0x72f1ffff),
        (&[(13,13),(20,6),(19,12),(31,14),(18,14)], 0xedffffff),
    ],
    &[
        (&[(16,4),(48,4),(57,12),(54,21),(42,34),(22,34),(10,21),(7,12)], 0),
        (&[(48,4),(57,12),(46,13)], 0x890f0a26),
        (&[(46,13),(57,12),(54,21),(42,34)], 0x890f0a26),
        (&[(18,13),(22,34),(10,21)], 0x890f0a26),
        (&[(32,25),(46,13),(42,34)], 0x890f0a26),
        (&[(7,12),(16,4),(18,13)], 0x38ffffff),
        (&[(18,13),(25,8),(39,8),(46,13),(32,25)], 0x38ffffff),
        (&[(22,34),(32,25),(42,34)], 0x38ffffff),
        (&[(16,4),(48,4),(39,8),(25,8),(18,13)], 0x72f1ffff),
        (&[(7,12),(18,13),(10,21)], 0x72f1ffff),
        (&[(18,13),(32,25),(22,34)], 0x72f1ffff),
        (&[(10,12),(16,6),(18,11),(30,13),(17,13)], 0xedffffff),
        (&[(24,5),(40,5),(26,7)], 0xedffffff),
    ],
];
fn tint(jewel: &Decoration) -> Color {
    if let Some([r, g, b]) = jewel.color {
        u32::from_be_bytes([255, r, g, b])
    } else {
        [0xff99c782, 0xFF7DCBFF, 0xfff4cf78, 0xffeb98c9][grade(jewel.level)]
    }
}
fn grade(n: u16) -> usize {
    n.clamp(1, 4) as usize - 1
}

struct Glyph<'a> {
    c: &'a mut Canvas,
    x: f32,
    y: f32,
    unit: f32,
}
impl Glyph<'_> {
    fn map(&self, x: f32, y: f32) -> Point {
        [self.x + x * self.unit, self.y + y * self.unit]
    }
    fn shape(&mut self, path: &[(u8, u8)], fill: Color, edge: Color, thickness: f32) {
        let mut points = [[0.; 2]; 32];
        let out = &mut points[..path.len()];
        for (pt, &(x, y)) in out.iter_mut().zip(path) {
            *pt = self.map(x as f32, y as f32);
        }
        if fill != 0 {
            self.c.path(out, fill, 0., true);
        }
        if edge != 0 {
            self.c
                .path(out, edge, (self.unit * thickness).max(0.8), out.len() > 2);
        }
    }
}

pub(super) fn loose_jewel(
    c: &mut Canvas,
    x: i32,
    y: i32,
    width: i32,
    jewel: &Decoration,
    ready: bool,
) {
    jewel_icon(c, x, y, width, None, Some(jewel), ready);
}

pub(super) fn socket(
    c: &mut Canvas,
    x: i32,
    y: i32,
    width: i32,
    level: u16,
    jewel: Option<&Decoration>,
) {
    jewel_icon(c, x, y, width, Some(level), jewel, true);
}

fn jewel_icon(
    c: &mut Canvas,
    x: i32,
    y: i32,
    width: i32,
    hole: Option<u16>,
    jewel: Option<&Decoration>,
    ready: bool,
) {
    let scale = width as f32 / 64.;
    let mut g = Glyph {
        c,
        x: x as f32 - 28. * scale,
        y: y as f32 - 26. * scale,
        unit: scale,
    };
    let tint = jewel.map_or(0, tint);
    let level = jewel.map_or(0, |j| j.level.min(4));
    let cap = hole.unwrap_or(level).min(4);
    if cap == 0 {
        return;
    }
    if hole.is_some() {
        let holder = HOLDERS[grade(cap)];
        g.shape(holder, 0xff6f6d61, 0xff100f0b, 2.8);
        g.shape(holder, 0, 0xffaaa495, 1.);
    }
    // Mounting a jewel never scales it to the hole. The two contours share
    // their origin but are indexed by different levels.
    let center = g.map(28., 19.);
    let mut cut = Glyph {
        c: g.c,
        x: center[0] - 32. * scale * 0.74,
        y: center[1] - 19. * scale * 0.74,
        unit: scale * 0.74,
    };
    if hole.is_some() {
        cut.shape(STONES[grade(cap)][0].0, 0xff12110d, 0xff100e0b, 2.6);
    }
    if level > 0 {
        let faces = STONES[grade(level)];
        cut.shape(faces[0].0, tint, 0xff100c0c, 2.5);
        for &(path, col) in &faces[1..] {
            cut.shape(path, col, 0, 0.);
        }
        if !ready {
            cut.shape(faces[0].0, UNAVAILABLE, 0, 0.);
        }
    }
    let (pitch, w, h, top) = if hole.is_some() {
        (
            [0., 22., 14., 11.75][grade(cap)],
            if cap < 4 { 5.6 } else { 4.75 },
            9.,
            34.,
        )
    } else {
        (8.8, 3.68, 7., 33.)
    };
    for i in 0..cap {
        let x = 28. + (i as f32 - (cap - 1) as f32 * 0.5) * pitch;
        let tri = [g.map(x, top), g.map(x + w, top + h), g.map(x - w, top + h)];
        g.c.path(&tri, if i < level { tint } else { 0xff15120e }, 0., true);
        if !ready {
            g.c.path(&tri, UNAVAILABLE, 0., true);
        }
        g.c.path(&tri, 0xff11100e, scale.max(0.68), true);
    }
}

fn symbol(c: &mut Canvas, x: i32, y: i32, size: i32) -> Glyph<'_> {
    Glyph {
        c,
        x: x as f32,
        y: y as f32,
        unit: size as f32 / 24.,
    }
}

pub(crate) fn element(c: &mut Canvas, element: Element, x: i32, y: i32, size: i32) {
    use Element::*;
    let (color, path): (Color, Shape) = match element {
        Fire => (
            0xfffc9470,
            &[
                (12, 1),
                (18, 9),
                (18, 13),
                (21, 10),
                (22, 17),
                (19, 21),
                (12, 23),
                (6, 21),
                (3, 17),
                (5, 9),
                (7, 13),
                (8, 6),
            ],
        ),
        Water => (
            0xff7fc5f3,
            &[
                (12, 1),
                (19, 11),
                (21, 15),
                (20, 19),
                (16, 22),
                (11, 23),
                (6, 21),
                (3, 16),
                (4, 12),
            ],
        ),
        Thunder => (
            0xffffe076,
            &[
                (13, 1),
                (22, 1),
                (14, 10),
                (20, 10),
                (5, 24),
                (9, 14),
                (3, 14),
            ],
        ),
        Ice => (
            0xff95e7ec,
            &[
                (12, 0),
                (15, 5),
                (13, 9),
                (18, 6),
                (23, 6),
                (20, 11),
                (16, 12),
                (20, 13),
                (23, 18),
                (17, 18),
                (13, 15),
                (15, 20),
                (12, 24),
                (9, 20),
                (11, 15),
                (7, 18),
                (1, 18),
                (4, 13),
                (8, 12),
                (4, 11),
                (1, 6),
                (7, 6),
                (11, 9),
                (9, 5),
            ],
        ),
        Dragon => (
            0xffd7a6e8,
            &[
                (3, 1),
                (10, 6),
                (17, 3),
                (12, 9),
                (22, 7),
                (18, 14),
                (9, 17),
                (17, 17),
                (12, 23),
                (1, 21),
                (7, 15),
                (15, 12),
                (7, 12),
            ],
        ),
    };
    let mut g = symbol(c, x, y, size);
    g.shape(path, color, 0xff211c16, 0.9);
    if matches!(element, Fire | Water) {
        g.shape(&[(9, 13), (14, 19), (10, 19), (8, 17)], 0xff35221a, 0, 0.);
    }
}

// Keep each filled piece convex for the Forge draw list.
pub(super) fn ailment(c: &mut Canvas, status: Ailment, x: i32, y: i32, size: i32) {
    let mut g = symbol(c, x, y, size);
    let dark = 0xff211c16;
    match status {
        Ailment::Poison => {
            let purple = 0xffd993ff;
            g.shape(
                &[
                    (8, 1),
                    (16, 1),
                    (21, 5),
                    (23, 11),
                    (21, 16),
                    (16, 18),
                    (8, 18),
                    (3, 16),
                    (1, 11),
                    (3, 5),
                ],
                purple,
                dark,
                0.9,
            );
            g.shape(&[(6, 15), (18, 15), (17, 22), (7, 22)], purple, 0, 0.);
            g.shape(&[(5, 8), (10, 10), (10, 13), (6, 13)], dark, 0, 0.);
            g.shape(&[(14, 10), (19, 8), (18, 13), (14, 13)], dark, 0, 0.);
            g.shape(&[(12, 13), (14, 17), (10, 17)], dark, 0, 0.);
            for x in [10, 14] {
                g.shape(&[(x, 19), (x, 22)], 0, dark, 1.3);
            }
        }
        Ailment::Paralysis => {
            let gold = 0xfff4e457;
            for x in [0, 10] {
                g.shape(
                    &[(x + 8, 2), (x + 14, 2), (x + 6, 13), (x + 1, 13)],
                    gold,
                    0,
                    0.,
                );
                g.shape(&[(x + 6, 10), (x + 12, 10), (x + 1, 23)], gold, 0, 0.);
            }
        }
        Ailment::Sleep => {
            let blue = 0xff99b8ff;
            for (x, y, w, t) in [(1, 9, 13, 3), (13, 1, 9, 2)] {
                g.shape(
                    &[(x, y), (x + w, y), (x + w, y + t), (x, y + t)],
                    blue,
                    0,
                    0.,
                );
                g.shape(
                    &[
                        (x + w - t - 1, y + t),
                        (x + w, y + t),
                        (x + t + 1, y + w - t),
                        (x, y + w - t),
                    ],
                    blue,
                    0,
                    0.,
                );
                g.shape(
                    &[
                        (x, y + w - t),
                        (x + w, y + w - t),
                        (x + w, y + w),
                        (x, y + w),
                    ],
                    blue,
                    0,
                    0.,
                );
            }
        }
        Ailment::Blast => {
            let orange = 0xffff874d;
            g.shape(&[(12, 0), (18, 12), (12, 24), (6, 12)], orange, 0, 0.);
            g.shape(&[(0, 12), (12, 6), (24, 12), (12, 18)], orange, 0, 0.);
            g.shape(&[(3, 3), (16, 8), (21, 21), (8, 16)], orange, 0, 0.);
            g.shape(&[(21, 3), (16, 16), (3, 21), (8, 8)], orange, 0, 0.);
            g.shape(&[(12, 5), (17, 12), (12, 19), (7, 12)], 0xffffec99, 0, 0.);
        }
    }
}

pub(crate) fn rounds(c: &mut Canvas, x: i32, y: i32, w: i32, before: usize, after: usize) {
    let n = before.max(after);
    // Keep the numbers for large magazines without squeezing dozens of icons.
    if n == 0 || n > 18 {
        return;
    }
    let pitch = (w / (n as i32)).min(43);
    for i in 0..n {
        let x = x + (w - pitch * n as i32) / 2 + i as i32 * pitch + (pitch - 12) / 2;
        let tint = if i >= before {
            0xff87e0c2
        } else if i >= after {
            0xff905941
        } else {
            0xffd2a258
        };
        let mut g = Glyph {
            c,
            x: x as f32,
            y: y as f32,
            unit: 1.,
        };
        g.shape(
            &[(0, 30), (0, 11), (3, 5), (6, 1), (9, 5), (12, 11), (12, 30)],
            tint,
            0xff120e09,
            1.,
        );
        g.c.fill(Rect(x + 3, y + 9, 2, 18), 0x76ffffff);
        g.c.fill(Rect(x, y + 26, 12, 2), 0x9954452d);
    }
}

/// MHW-style direct-craft forge hammer emblem placed in the corner of craftable tree nodes.
pub(crate) fn forge_hammer(c: &mut Canvas, x: i32, y: i32, size: i32, ready: bool) {
    let mut g = symbol(c, x, y, size);
    let head = if ready { 0xfff6d378 } else { 0xff948464 };
    let handle = if ready { 0xffcf9a54 } else { 0xff756244 };
    let dark = 0xff0d0b08;
    // Framed dark square backing so the hammer reads crisply over any weapon icon.
    g.shape(
        &[(1, 1), (23, 1), (23, 23), (1, 23)],
        0xe614100a,
        0xff5a4a30,
        0.9,
    );
    // Bold vertical-ish handle
    g.shape(&[(10, 10), (14, 10), (14, 21), (10, 21)], handle, dark, 0.7);
    // Chunky horizontal smithy mallet head across top
    g.shape(&[(4, 4), (20, 4), (20, 11), (4, 11)], head, dark, 0.9);
}

/// MHW-style equipped (`E`) or owned badge in the corner of armor/tree tiles.
pub(crate) fn status_badge(c: &mut Canvas, x: i32, y: i32, equipped: bool) {
    let r = Rect(x - 8, y - 8, 16, 16);
    if equipped {
        c.fill(r, 0xf0241d0c);
        c.border(r, 0xffeccb8d, 1.3);
        c.label(r, 13, 0xfff5ffa0, mhgu_ui::canvas::Align::Center, "E");
    } else {
        crate::menu::widgets::marker(c, x, y, 0xff91f1d8);
    }
}
