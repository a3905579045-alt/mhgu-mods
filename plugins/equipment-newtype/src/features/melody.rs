use super::*;
use mhgu_sdk::weapon::native::{HornMelody, horn_notes};
use weapon::melody::Melody;

const PER_PAGE: usize = 8;

pub(super) fn project(melody: &Melody, w: &mut host::WeaponData) {
    w.level.element_value2_or_extra = i16::from(melody.song);
}

// GU 560F94 indexes the note palette initialized by 562060.
fn note(id: u8) -> (&'static str, u32) {
    match id {
        1 => ("白", 0xfffaf6ea),
        2 => ("紫", 0xffe593ff),
        3 => ("红", 0xffff8075),
        4 => ("蓝", 0xff739fff),
        5 => ("绿", 0xff86e992),
        6 => ("黄", 0xffffe267),
        7 => ("青", 0xff80eaff),
        8 => ("橙", 0xffffa953),
        _ => ("?", 0xff928c7c),
    }
}

fn name(song: u8) -> String {
    horn_notes(song)
        .map(|notes| notes.map(|id| note(id).0).join(" · "))
        .unwrap_or_else(|| song.to_string())
}

pub(super) fn rows(out: &mut Vec<Row>, melody: &Melody, old: Option<&WeaponKind>) {
    let old = match old {
        Some(WeaponKind::Melody(prev)) => Some(prev.song),
        _ => None,
    };
    formatted(out, "音色", melody.song, old, name);
}

pub(super) fn summary(c: &mut Canvas, r: Rect, melody: &Melody) -> i32 {
    if let Some(notes) = horn_notes(melody.song) {
        tones(c, r, notes);
    } else {
        field(c, r, "旋律组", &format!("#{}", melody.song), WHITE);
    }
    r.1 + r.3
}

fn note_badge(c: &mut Canvas, r: Rect, id: u8, font: i32) {
    let (text, color) = note(id);
    c.fill(r, 0xd812100c);
    c.fill(Rect(r.0 + 1, r.1 + 1, r.2 - 2, 2), (color & 0x00ff_ffff) | 0x4400_0000);
    c.border(r, color, 1.3);
    c.label(r, font, color, Center, text);
}

fn tones(c: &mut Canvas, Rect(x, y, w, h): Rect, notes: [u8; 3]) {
    c.label(Rect(x, y, 64, h), 19, PALE, Left, "音色");
    let bh = (h - 6).clamp(22, 30);
    let by = y + (h - bh) / 2;
    for (i, id) in notes.into_iter().enumerate() {
        let left = x + w - 114 + i as i32 * 40;
        note_badge(c, Rect(left, by, 34, bh), id, 17);
    }
    rule(c, x, y + h, w);
}

pub(crate) struct Score {
    song: u8,
    rows: Vec<HornMelody>,
}

impl Score {
    pub(super) fn new(melody: &Melody) -> Self {
        Self {
            song: melody.song,
            rows: HornMelody::for_song(melody.song),
        }
    }

    pub(super) fn pages(&self) -> usize {
        self.rows.len().div_ceil(PER_PAGE)
    }

    pub(super) fn draw(&self, c: &mut Canvas, r: Rect, page: usize, counter: &str) {
        let Rect(x, y, w, h) = page_body(c, r, "旋律表", counter);
        let rows = &self.rows[page * PER_PAGE..];
        if let Some(notes) = horn_notes(self.song) {
            tones(c, Rect(x, y, w, 40), notes);
        }
        c.label(Rect(x, y + 44, 230, 36), 17, GOLD, Left, "吹奏顺序");
        c.label(
            Rect(x + 230, y + 44, w - 230, 36),
            17,
            GOLD,
            Right,
            "旋律效果",
        );
        let height = (h - 82) / PER_PAGE as i32;
        for (i, row) in rows.iter().take(PER_PAGE).enumerate() {
            let top = y + 82 + i as i32 * height;
            if i % 2 == 1 {
                c.fill(Rect(x - 4, top, w + 8, height - 1), ROW_ALT);
            }
            let bh = (height - 10).clamp(24, 32);
            let by = top + (height - bh) / 2;
            for (j, &id) in row.notes.iter().filter(|&&v| v != 0).enumerate() {
                let left = x + j as i32 * 56;
                if j != 0 {
                    c.label(Rect(left - 24, top, 22, height), 15, DIM, Center, "→");
                }
                note_badge(c, Rect(left, by, 30, bh), id, 18);
            }
            let name = row
                .name()
                .unwrap_or_else(|| format!("旋律 #{}", row.effect));
            c.label(Rect(x + 230, top, w - 230, height), 20, WHITE, Right, &name);
            rule(c, x, top + height, w);
        }
    }
}
