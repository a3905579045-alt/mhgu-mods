//! Armor production keeps the middle of the screen clear for the fitting.
use super::*;

const LINE: i32 = 66;
const STEP: i32 = 61;
const FIRST: i32 = 212;

impl Panels {
    pub(super) fn armor_smithy(&self, c: &mut Canvas, d: &Data) {
        let r = Rect(24, 74, 480, 570);
        panel(c, r);
        header(c, r, "生产防具", "");
        ownership_legend(c, r);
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
        c.label(Rect(52, 126, 126, 40), 18, GOLD, Left, "系列");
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
        let n = grid.lines.len();
        let first = selected
            .saturating_sub(PAGE / 2)
            .min(n.saturating_sub(PAGE));
        let mut ready = affordability();
        for (i, line) in grid.lines.iter().enumerate().skip(first).take(PAGE) {
            let y = 166 + (i - first) as i32 * LINE;
            if selected == i {
                active(c, Rect(38, y, r.2 - 28, LINE));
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
                }
                self.icons.draw(c, piece.slot, Some(piece), icon, focus);
                if !ready(recipe) {
                    c.fill(Rect(x - 21, y + 12, 42, 42), 0xa0050403);
                }
                if cell.owned {
                    marker(c, x + 20, y + 12, if cell.equipped { GOLD } else { MINT });
                }
            }
            rule(c, 38, y + LINE - 1, r.2 - 28);
        }
        if n > PAGE {
            let track = PAGE * LINE as usize;
            c.fill(
                Rect(
                    r.0 + r.2 - 10,
                    166 + (track * first / n) as i32,
                    3,
                    (track * PAGE / n).max(6) as i32,
                ),
                GOLD,
            );
        }
        self.armor_detail(c, d, Rect(845, 74, 411, 570));
    }

    pub(super) fn armor_detail(&self, c: &mut Canvas, d: &Data, r: Rect) {
        let Some((recipe, key, piece)) = self.selected().and_then(|row| craft(row, d.catalog))
        else {
            return;
        };
        panel(c, r);
        header(c, r, &piece.name, "Lv.1");
        let x = r.0 + 19;
        let w = r.2 - 38;
        let stats = &piece.stats;
        field(
            c,
            Rect(x, 133, w, 34),
            "防御力",
            &details::value(stats, Stat::Defense),
            WHITE,
        );
        for (i, e) in RESISTS.into_iter().enumerate() {
            let n = stats.get(&Stat::Resistance(e)).copied().unwrap_or_default();
            let xx = x + i as i32 * (w / 5);
            icons::element(c, e, xx + 3, 176, 24);
            let tint = if n > 0 {
                MINT
            } else if n < 0 {
                RED
            } else {
                WHITE
            };
            c.label(
                Rect(xx + 29, 169, w / 5 - 29, 38),
                18,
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
                icons::jewel(
                    c,
                    x + w - 22 - (count - 1 - i as i32) * 50,
                    y + 24,
                    48,
                    Some(cap),
                    None,
                );
            }
            y += 48;
            rule(c, x, y, w);
        }
        let space = if self.problem.is_some() { 140 } else { 104 };
        let price_top = (r.1 + r.3 - space - 30 * recipe.cost.materials.len() as i32).min(476);
        let mut skills = stats
            .iter()
            .filter_map(|(stat, &n)| match stat {
                Stat::Skill(id) if n > 0 => Some((id, n)),
                _ => None,
            })
            .peekable();
        if skills.peek().is_some() {
            heading(c, x, y + 9, w, "装备技能");
            y += 42;
            for (id, n) in skills {
                if y + 29 > price_top {
                    break;
                }
                c.label(
                    Rect(x, y, w - 70, 28),
                    18,
                    WHITE,
                    Left,
                    skill_name(d.catalog, id),
                );
                c.label(
                    Rect(x + w - 70, y, 70, 28),
                    18,
                    MINT,
                    Right,
                    &format!("+{n}"),
                );
                y += 29;
                if let Some((_, reward)) = d
                    .catalog
                    .skills
                    .get(id)
                    .and_then(|s| s.levels.range(..=n as u16).next_back())
                {
                    for text in Canvas::lines(&reward.description, w, 17) {
                        if y + 23 > price_top {
                            break;
                        }
                        c.label(Rect(x, y, w, 22), 17, PALE, Left, text);
                        y += 23;
                    }
                }
            }
        }
        Self::series_detail(c, d, key, Rect(x, y, w, price_top - y));
        self.price(c, x, price_top, w, recipe);
    }
}
