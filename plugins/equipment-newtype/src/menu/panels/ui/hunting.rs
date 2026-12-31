//! Shared read-only style and Hunter Arts summary and the equipment-box editor.
use super::*;

fn art_row(
    c: &mut Canvas,
    Rect(x, y, w, h): Rect,
    index: usize,
    art: &str,
    tint: Color,
    label: Color,
    sp: bool,
) {
    c.label(
        Rect(x, y, 90, h),
        18,
        label,
        Left,
        &format!("狩技 {}", index + 1),
    );
    c.label(Rect(x + 100, y, w - 144, h), 20, tint, Left, art);
    if sp {
        let r = Rect(x + w - 42, y + (h - 26) / 2, 42, 26);
        pill(c, r, "SP", MINT, 0xe01c3a30, MINT);
    }
}

pub(super) fn summary(
    c: &mut Canvas,
    Rect(x, y, w, h): Rect,
    style: &str,
    slots: u8,
    arts: &[u16],
    sp: u8,
) {
    let line = 38;
    let y = y + h - 4 * line;
    c.gradient(Rect(x - 2, y, w + 4, line), 0x483f321a, 0x0a14110b);
    c.fill(Rect(x - 2, y, 3, line), GOLD);
    c.label(Rect(x + 8, y, 86, line), 18, GOLD, Left, "狩猎风格");
    c.label(Rect(x + 100, y, w - 100, line), 20, WHITE, Left, style);
    rule(c, x, y + line, w);
    // An outfit may omit trailing empty slots. GU always supplies three IDs.
    for i in 0..usize::from(slots) {
        let id = arts.get(i).copied().unwrap_or_default();
        let name = if id == 0 {
            "空".into()
        } else {
            host::art_name(id)
        };
        let top = y + (i as i32 + 1) * line;
        if i % 2 == 1 {
            c.fill(Rect(x - 2, top, w + 4, line - 1), ROW_ALT);
        }
        art_row(
            c,
            Rect(x, top, w, line),
            i,
            &name,
            if id == 0 { DIM } else { WHITE },
            GOLD,
            id != 0 && sp & (1 << i) != 0,
        );
        rule(c, x, top + line, w);
    }
}

impl Model {
    pub(super) fn hunting(&self, c: &mut Canvas, d: &Data) {
        let overview = self.setup.overview();
        let left = self.view() == Style;
        let focused = self.parent(Style);
        let (current, _, limit) = self.setup.info(None);
        let box_rect = Rect(24, 74, 438, 570);
        panel(c, box_rect);
        header(c, box_rect, "风格与狩技", "");
        let weapon = d.worn(Slot::Weapon);
        self.icons
            .draw(c, Slot::Weapon, weapon, Rect(50, 138, 42, 42), false);
        c.label(
            Rect(107, 130, 330, 56),
            22,
            WHITE,
            Left,
            d.snapshot
                .and_then(|s| s.name(d.catalog, Slot::Weapon))
                .unwrap_or_default(),
        );
        let candidate = (self.view() == PickStyle).then_some(self.current.index);
        let (name, description, next) = self.setup.info(candidate);
        let mut section = |r: Rect, index: usize| {
            let selected = index == focused;
            c.hits.add(r, Target::Row(index));
            let Rect(x, y, w, h) = r;
            if selected && left {
                active(c, r);
            } else if selected {
                c.fill(r, 0x663e381d);
                c.border(r, GOLD, 1.);
            } else {
                c.fill(r, 0x770e0b07);
            }
            if selected {
                let cy = (y + h / 2) as f32;
                let tip = (x + w - 10) as f32;
                c.path(
                    &[[tip - 6., cy - 6.], [tip, cy], [tip - 6., cy + 6.]],
                    if left { LIME } else { GOLD },
                    2.,
                    false,
                );
            }
        };
        section(Rect(39, 191, 408, 55), 0);
        for i in 0..usize::from(limit.slots) {
            section(Rect(39, 257 + i as i32 * 52, 408, 49), i + 1);
        }
        let tone = |i: usize| if focused == i && left { LIME } else { WHITE };
        c.label(Rect(54, 191, 90, 55), 18, GOLD, Left, "狩猎风格");
        c.label(Rect(154, 191, 260, 55), 22, tone(0), Left, current);
        for i in 0..usize::from(limit.slots) {
            let row = i + 1;
            let y = 257 + i as i32 * 52;
            let art = &overview[row].label;
            let removed = i >= usize::from(next.slots);
            let tint = if removed { DIM } else { tone(row) };
            art_row(
                c,
                Rect(54, y, 363, 49),
                i,
                art,
                if self.setup.empty(i) && tint == WHITE {
                    DIM
                } else {
                    tint
                },
                if removed { DIM } else { GOLD },
                self.setup.sp(i),
            );
        }
        let picker = match overview.get(focused).map(|r| &r.intent) {
            Some(Intent::Go(view)) => *view,
            _ => Style,
        };
        let options = self.setup.choices(picker);
        let index = if left {
            self.current
                .candidate
                .or_else(|| options.iter().position(|r| r.current))
                .unwrap_or_default()
        } else {
            self.current.index
        };
        let y = 270 + i32::from(limit.slots) * 52;
        rule(c, 40, y, 406);
        let art = options
            .get(index)
            .filter(|row| !left || row.current)
            .and_then(|row| Some((row.name, host::art_description(row.art?)?)));
        let (name, description) = art
            .as_ref()
            .map_or((name, description), |(label, text)| (*label, text.as_str()));
        heading(c, 49, y + 12, if art.is_some() { 390 } else { 248 }, name);
        if art.is_none() {
            let lost = (usize::from(next.slots)..usize::from(limit.slots))
                .filter(|&i| !self.setup.empty(i))
                .count();
            if lost > 0 {
                pill(
                    c,
                    Rect(306, y + 14, 132, 24),
                    &format!("将卸下 {lost} 项狩技"),
                    RED,
                    0xd02a100c,
                    RED,
                );
            } else {
                c.label(
                    Rect(290, y + 12, 146, 30),
                    17,
                    PALE,
                    Right,
                    &format!("{} 槽    SP ×{}", next.slots, next.sp),
                );
            }
        }
        for (line, text) in Canvas::lines(description, 390, 18)
            .into_iter()
            .take(((630 - y - 51) / 26) as usize)
            .enumerate()
        {
            c.label(
                Rect(49, y + 51 + line as i32 * 26, 390, 26),
                18,
                WHITE,
                Left,
                text,
            );
        }
        self.hunting_choices(c, picker, &options, index);
    }

    fn hunting_choices(
        &self,
        c: &mut Canvas,
        picker: View,
        options: &[styles::Choice<'_>],
        index: usize,
    ) {
        let left = self.view() == Style;
        let title = match picker {
            PickStyle => "选择风格".into(),
            Arts(i) => format!("选择狩技  {}", i + 1),
            _ => return,
        };
        let r = Rect(838, 74, 418, 570);
        panel(c, r);
        header(c, r, &title, &page(index, options.len()));
        if !left && options.len() > PAGE {
            key_target(c, Rect(1162, 81, 78, 40), PAGE_KEYS);
        }
        if options.is_empty() {
            c.label(Rect(853, 155, 388, 48), 20, PALE, Center, "没有可用狩技");
        }
        let first = index / PAGE * PAGE;
        for (j, choice) in options.iter().enumerate().skip(first).take(PAGE) {
            let (name, equipped) = (choice.name, choice.current);
            let y = 130 + (j - first) as i32 * 72;
            let row = Rect(852, y, 390, 71);
            c.hits.add(row, Target::Secondary(j));
            let focus = !left && index == j;
            if focus {
                active(c, row);
            } else if (j - first) % 2 == 1 {
                c.fill(row, ROW_ALT);
            }
            rule(c, 852, y + 71, 390);
            let tint = if focus {
                LIME
            } else if equipped {
                MINT
            } else {
                WHITE
            };
            let style = picker == PickStyle;
            let width = if style {
                213
            } else if equipped {
                300
            } else {
                354
            };
            c.label(Rect(869, y, width, 71), 22, tint, Left, name);
            if equipped {
                c.label(
                    Rect(if style { 1086 } else { 1166 }, y, 58, 71),
                    17,
                    MINT,
                    Right,
                    "当前",
                );
            }
            if style {
                let slots = self.setup.info(Some(j)).2.slots;
                for n in 0..3 {
                    marker(
                        c,
                        1171 + 21 * n,
                        y + 35,
                        if n < i32::from(slots) {
                            GOLD
                        } else {
                            0xff514b3e
                        },
                    );
                }
            }
        }
    }
}
