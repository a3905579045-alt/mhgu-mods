use super::*;

pub(super) fn effects(
    c: &mut Canvas,
    rect: Rect,
    catalog: &Catalog,
    jewel: &Decoration,
    levels: &[skills::SkillRow],
) {
    let Rect(x, y, w, h) = rect;
    let stats = jewel_stats(catalog, jewel);
    let line = h / stats.len().max(1) as i32;
    for (i, (stat, label)) in jewel.stats.keys().zip(stats).enumerate() {
        let r = Rect(x, y + i as i32 * line, w, line);
        if let Stat::Skill(key) = stat
            && let Some(index) = levels.iter().position(|s| s.key == *key && s.active)
        {
            c.hits.add(r, Target::Secondary(index));
        }
        c.label(r, 20, LIME, Left, &label);
    }
}

impl Panels {
    pub(super) fn bag(&self, c: &mut Canvas, d: &Data) {
        let selling = self.view() == Sale;
        let r = Rect(24, 74, 398, 570);
        if selling {
            let stock = self.stock_rows(d.session, d.catalog).unwrap_or_default();
            self.list(c, d, r, "装饰品", &stock, self.parent(Stock), List::Context);
        } else {
            self.list(
                c,
                d,
                r,
                "装饰品",
                &self.rows,
                self.current.index,
                List::Main,
            );
        }
        let Some((id, count)) = self.sale_info(d.session).ok() else {
            return;
        };
        let Some(j) = d.jewel(id) else { return };
        let right = Rect(849, 74, 407, 570);
        panel(c, right);
        header(c, right, "装饰品详情", &format!("{} 级孔", j.level));
        icons::jewel(c, 908, 179, 96, None, Some(j));
        c.label(
            Rect(975, 146, 256, 68),
            24,
            WHITE,
            Left,
            jewel_name(d.catalog, id),
        );
        field(
            c,
            Rect(873, 241, 359, 47),
            "持有数",
            &count.to_string(),
            WHITE,
        );
        field(
            c,
            Rect(873, 288, 359, 47),
            "卖价",
            &format!("{} z", j.sell_price),
            GOLD,
        );
        heading(c, 873, 353, 359, "装备技能");
        effects(c, Rect(873, 383, 359, 54), d.catalog, j, &self.skill_rows);
        if !self.skill_rows.is_empty() && !selling {
            self.jewel_levels(c);
        } else {
            let mut y = 441;
            for (s, n) in &j.stats {
                if let Stat::Skill(key) = s
                    && let Some(skill) = d.catalog.skills.get(key)
                    && let Some(v) = skill.levels.get(&(*n as u16))
                {
                    for line in Canvas::lines(&v.description, 350, 18).into_iter().take(3) {
                        if y > 607 {
                            break;
                        }
                        c.label(Rect(873, y, 350, 26), 18, PALE, Left, line);
                        y += 26;
                    }
                }
            }
        }
        if selling {
            let r = Rect(438, 235, 392, 242);
            panel(c, r);
            header(c, r, "出售装饰品", "");
            key_target(c, Rect(457, 304, 354, 62), PAGE_KEYS);
            active(c, Rect(457, 304, 354, 62));
            c.label(
                Rect(458, 303, 352, 62),
                24,
                LIME,
                Center,
                &format!("<    {} / {count}    >", self.quantity),
            );
            if let Some(p) = &self.preview {
                field(
                    c,
                    Rect(458, 386, 352, 46),
                    "合计",
                    &format!("{} z", p.proceeds()),
                    GOLD,
                );
            } else if let Some(reason) = &self.problem {
                c.label(Rect(458, 386, 352, 46), 17, RED, Center, reason);
            }
        }
    }

    fn jewel_levels(&self, c: &mut Canvas) {
        let selected = self.current.right_index;
        let rows = &self.skill_rows;
        let row = &rows[selected];
        // The input cursor traverses all rewards in skill-key order. Keep
        // the visible strip within one skill when a jewel provides several.
        let first = rows.partition_point(|r| r.key < row.key);
        let end = rows.partition_point(|r| r.key <= row.key);
        let start = selected
            .saturating_sub(2)
            .min(end.saturating_sub(5))
            .max(first);
        for (i, level) in rows[..end].iter().enumerate().skip(start).take(5) {
            let r = Rect(873 + 73 * (i - start) as i32, 445, 67, 39);
            c.hits.add(r, Target::Secondary(i));
            let focused = self.current.on_right && selected == i;
            if focused {
                active(c, r);
            } else {
                c.fill(r, 0xbb100e0a);
            }
            if level.active {
                c.fill(Rect(r.0 + 5, r.1 + 36, 57, 2), MINT);
            }
            let tint = if focused {
                LIME
            } else if level.active {
                MINT
            } else {
                PALE
            };
            c.label(r, 17, tint, Center, &level.value);
        }
        let mut y = 497;
        if first != 0 || end != rows.len() {
            c.label(Rect(873, y, 350, 28), 18, GOLD, Left, &row.title);
            y += 29;
        }
        for line in Canvas::lines(&row.description, 350, 18).into_iter().take(4) {
            c.label(Rect(873, y, 350, 26), 18, WHITE, Left, line);
            y += 26;
        }
    }
}
