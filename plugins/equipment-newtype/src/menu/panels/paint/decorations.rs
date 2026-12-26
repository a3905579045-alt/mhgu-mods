use super::*;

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
        header(c, right, "装饰品详情", "");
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
        c.label(
            Rect(873, 392, 359, 36),
            21,
            LIME,
            Left,
            &jewel_skill(d.catalog, j),
        );
        if !self.skill_rows.is_empty() && !selling {
            self.jewel_levels(c);
        } else {
            let mut y = 441;
            for (s, n) in &j.stats {
                if let Stat::Skill(key) = s
                    && let Some(skill) = d.catalog.skills.get(key)
                    && let Some((_, v)) = skill.levels.range(..=(*n as u16)).next_back()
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
            key_target(c, Rect(457, 304, 354, 62), "←→");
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
                c.label(Rect(458, 386, 352, 46), 17, RED, Center, error_text(reason));
            }
        }
    }

    fn jewel_levels(&self, c: &mut Canvas) {
        let selected = self.current.right_index;
        let rows = &self.skill_rows;
        let row = &rows[selected];
        let start = selected.saturating_sub(2).min(rows.len().saturating_sub(5));
        for (i, level) in rows.iter().enumerate().skip(start).take(5) {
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
        if rows.iter().any(|item| item.title != row.title) {
            c.label(Rect(873, y, 350, 28), 18, GOLD, Left, &row.title);
            y += 29;
        }
        for line in Canvas::lines(&row.description, 350, 18).into_iter().take(4) {
            c.label(Rect(873, y, 350, 26), 18, WHITE, Left, line);
            y += 26;
        }
    }
}
