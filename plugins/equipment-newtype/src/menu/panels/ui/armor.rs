//! Armor production keeps the middle of the screen clear for the fitting.
use super::*;

const LINE: i32 = 66;
const STEP: i32 = 61;
const FIRST: i32 = 212;

impl Model {
    pub(super) fn armor_smithy(&self, c: &mut Canvas, d: &Data) {
        let r = Rect(24, 74, 480, 570);
        panel(c, r);
        header(c, r, "生产防具", "");
        ownership_legend(c, r, false);
        let grid = &self.armor_grid;
        let Some((selected, part)) = grid.position(self.current.index) else {
            c.label(
                Rect(40, 136, r.2 - 32, 60),
                20,
                PALE,
                Center,
                "暂无可选项目",
            );
            return;
        };
        c.label(Rect(52, 126, 62, 40), 18, GOLD, Left, "分组");
        if self.armor_set_tryon {
            pill(
                c,
                Rect(104, 133, 72, 24),
                "整套试穿",
                MINT,
                0xd0182b24,
                MINT,
            );
        }
        // Match list_step's page boundaries so a full pass shows every group,
        // including the last few rows of a partial page.
        let page = selected / PAGE;
        let pages = grid.lines.len().div_ceil(PAGE);
        let first = page * PAGE;
        let visible_rows = grid.lines.len().saturating_sub(first).min(PAGE) as i32;
        // Subtle vertical column guide highlighting the selected armor slot column.
        let active_col_x = FIRST + part as i32 * STEP;
        c.fill(
            Rect(active_col_x - STEP / 2, 126, STEP, 40 + visible_rows * LINE),
            0x18e0d878,
        );
        for (i, label) in PARTS[1..=5].iter().enumerate() {
            let x = FIRST + i as i32 * STEP;
            if part == i {
                c.fill(Rect(x - 28, 162, 56, 2), LIME);
            }
            c.label(
                Rect(x - STEP / 2, 126, STEP, 40),
                17,
                if part == i { LIME } else { PALE },
                Center,
                label,
            );
        }
        rule(c, 38, 165, r.2 - 28);
        if pages > 1 {
            let px = 152;
            let pw = 76;
            keycap(c, px, 87, ZL);
            c.label(
                Rect(px + 34, 87, pw, 27),
                17,
                PALE,
                Center,
                &format!("{}/{}", page + 1, pages),
            );
            keycap(c, px + 36 + pw, 87, ZR);
        }
        let mut ready = workshop::affordability(&self.game, d.session);
        for (i, line) in grid.lines.iter().enumerate().skip(first).take(PAGE) {
            let y = 166 + (i - first) as i32 * LINE;
            if selected == i {
                active(c, Rect(38, y, r.2 - 28, LINE));
            } else if (i - first) % 2 == 1 {
                c.fill(Rect(38, y, r.2 - 28, LINE), ROW_ALT);
            }
            c.label(
                Rect(52, y, 124, LINE),
                20,
                if selected == i { LIME } else { WHITE },
                Left,
                &line.label,
            );
            for (j, cell) in line.cells.iter().enumerate() {
                let x = FIRST + j as i32 * STEP;
                let Some(cell) = cell else { continue };
                let Some((recipe, _, piece)) = craft(&self.rows[cell.index], d.catalog) else {
                    continue;
                };
                let focus = cell.index == self.current.index;
                c.hits
                    .add(Rect(x - STEP / 2, y, STEP, LINE), Target::Row(cell.index));
                let icon = Rect(x - 23, y + 10, 46, 46);
                if focus {
                    c.fill(Rect(x - 28, y + 5, 56, 56), 0x72b5c850);
                    c.border(Rect(x - 27, y + 6, 54, 54), LIME, 2.);
                } else if self.armor_set_tryon && selected == i {
                    c.border(Rect(x - 26, y + 7, 52, 52), MINT, 1.4);
                }
                self.icons.item(c, piece, icon, focus, ready(recipe));
                if cell.owned {
                    icons::status_badge(c, x + 19, y + 13, cell.equipped);
                }
            }
            rule(c, 38, y + LINE - 1, r.2 - 28);
        }
        if pages > 1 {
            let track = PAGE * LINE as usize;
            let thumb = (track / pages).max(6);
            c.fill(
                Rect(
                    r.0 + r.2 - 10,
                    166 + ((track - thumb) * page / (pages - 1)) as i32,
                    3,
                    thumb as i32,
                ),
                GOLD,
            );
        }
        self.armor_detail(c, d, Rect(845, 74, 411, 570));
    }

    pub(super) fn armor_detail(&self, c: &mut Canvas, d: &Data, r: Rect) {
        let Some((_, key, piece)) = self.selected().and_then(|row| craft(row, d.catalog)) else {
            return;
        };
        panel(c, r);
        header(
            c,
            r,
            &piece.name,
            if self.armor_set_tryon {
                "整套试穿"
            } else {
                "Lv.1"
            },
        );
        let x = r.0 + 19;
        let w = r.2 - 38;
        let stats = &piece.stats;
        let worn_stats = d
            .save()
            .and_then(|s| s.outfit.equipped.get(&piece.slot))
            .and_then(|&id| d.panel(id))
            .map(|p| &p.stats);
        let def_val = stats.get(&Stat::Defense).copied().unwrap_or_default();
        let old_def = worn_stats.map(|ws| ws.get(&Stat::Defense).copied().unwrap_or_default());
        diff_field(c, Rect(x, 133, w, 34), "防御力", old_def, def_val, "");
        let gap = 4;
        let cell_w = (w - gap * 4) / 5;
        for (i, e) in RESISTS.into_iter().enumerate() {
            let stat = Stat::Resistance(e);
            let n = stats.get(&stat).copied().unwrap_or_default();
            let old = worn_stats.map(|ws| ws.get(&stat).copied().unwrap_or_default());
            let xx = x + i as i32 * (cell_w + gap);
            well(c, Rect(xx, 171, cell_w, 32));
            icons::element(c, e, xx + 5, 177, 20);
            let tint = match old {
                Some(o) if n > o => MINT,
                Some(o) if n < o => RED,
                _ if n > 0 => MINT,
                _ if n < 0 => RED,
                _ => WHITE,
            };
            c.label(
                Rect(xx + 26, 171, cell_w - 28, 32),
                17,
                tint,
                Center,
                &n.to_string(),
            );
        }
        rule(c, x, 208, w);
        let mut y = 210;
        let holes = stats
            .iter()
            .filter_map(|(stat, &n)| match stat {
                Stat::SocketLevel(_) if n > 0 => Some(n as u16),
                _ => None,
            })
            .take(5);
        let count = holes.clone().count() as i32;
        if count > 0 {
            c.label(Rect(x, y, 110, 48), 19, PALE, Left, "镶嵌槽");
            for (i, cap) in holes.enumerate() {
                icons::socket(
                    c,
                    x + w - 22 - (count - 1 - i as i32) * 50,
                    y + 24,
                    48,
                    cap,
                    None,
                );
            }
            y += 48;
            rule(c, x, y, w);
        }
        // Price heading, fee and margin, plus an optional 34 px warning.
        let space = if self.problem.is_some() { 114 } else { 80 };
        let Some(cost) = d.cost else { return };
        let price_top = (r.1 + r.3 - space - 30 * cost.materials.len() as i32).min(476);
        let reserved = d
            .catalog
            .series
            .values()
            .filter(|s| s.members.contains(key))
            .map(|s| 44 + 28 * s.bonuses.len() as i32)
            .sum::<i32>();
        let end = smithy_skills(c, d, stats, None, Rect(x, y, w, price_top - y - reserved));
        if reserved > 0 {
            Self::series_detail(c, d, key, Rect(x, end, w, price_top - end));
        }
        self.price(c, x, price_top, w, d);
    }
}
