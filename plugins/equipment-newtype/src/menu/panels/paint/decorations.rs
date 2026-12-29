use super::*;

pub(in crate::menu::panels) const STOCK_COLS: usize = 6;
pub(in crate::menu::panels) const STOCK_ROWS: usize = 6;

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
    for (i, ((stat, &points), label)) in jewel.stats.iter().zip(stats).enumerate() {
        let r = Rect(x, y + i as i32 * line, w, line);
        if let Stat::Skill(key) = stat
            && let Some(index) = levels.iter().position(|s| s.key == *key && s.active)
        {
            c.hits.add(r, Target::Secondary(index));
        }
        c.label(Rect(x, r.1, w - 120, line), 19, LIME, Left, &label);
        if let Stat::Skill(key) = stat {
            let max_lv = skills::skill_max_level(catalog, key, points.max(1) as u16);
            skill_pips(
                c,
                x + w - 116,
                r.1 + (line - 9) / 2,
                116,
                points.max(0) as u16,
                points.max(0) as u16,
                max_lv,
            );
        }
    }
}

impl Panels {
    pub(super) fn bag(&self, c: &mut Canvas, d: &Data) {
        let selling = self.view() == Sale;
        let sort = self.active_sort(Stock);
        let left = Rect(24, 74, 480, 570);
        let stock;
        let (rows, selected, focused) = if selling {
            stock = self.stock_rows(d.session, d.catalog).unwrap_or_default();
            (
                &stock,
                self.parent(Stock).min(stock.len().saturating_sub(1)),
                false,
            )
        } else {
            (&self.rows, self.current.index, !self.current.on_right)
        };
        panel(c, left);
        let badge = match self.sort_label_for(Stock) {
            Some(tag) => format!("{tag} · {} 种", rows.len()),
            None => format!("{} 种", rows.len()),
        };
        header(c, left, "装饰品", &badge);
        if !selling {
            c.hits.add(
                Rect(left.0 + left.2 - 170, left.1 + 6, 160, 42),
                Target::Button(Y),
            );
        }

        // Compact MHW level/sort indicator pills across top of the jewel grid.
        let filters = [
            (0u8, "全部"),
            (3, "4级"),
            (4, "3级"),
            (5, "2级"),
            (6, "1级"),
        ];
        for (i, (mode, label)) in filters.iter().enumerate() {
            let px = 38 + i as i32 * 90;
            let active_f = if *mode == 0 { sort < 3 } else { sort == *mode };
            let r = Rect(px, 131, 84, 27);
            if !selling {
                c.hits
                    .add(r, Target::Button(STOCK_FILTER_BASE + u32::from(*mode)));
            }
            pill(
                c,
                r,
                label,
                if active_f { LIME } else { PALE },
                if active_f { 0xee4c4e20 } else { WELL },
                if active_f { LIME } else { WELL_BORDER },
            );
        }
        rule(c, 36, 165, 456);

        if rows.is_empty() {
            c.label(
                Rect(40, 210, 448, 56),
                20,
                PALE,
                Center,
                if sort >= 3 {
                    "此孔级暂无剩余装饰品"
                } else {
                    "暂无剩余装饰品"
                },
            );
            return;
        }

        let total_rows = rows.len().div_ceil(STOCK_COLS);
        let cur_row = selected / STOCK_COLS;
        let first_row = cur_row
            .saturating_sub(STOCK_ROWS / 2)
            .min(total_rows.saturating_sub(STOCK_ROWS));
        let cell_w = 72;
        let cell_h = 74;
        let gap_x = 3;
        let gap_y = 3;
        let grid_x = 36;
        let grid_y = 172;
        for r_off in 0..STOCK_ROWS {
            let row_idx = first_row + r_off;
            if row_idx >= total_rows {
                break;
            }
            for col in 0..STOCK_COLS {
                let idx = row_idx * STOCK_COLS + col;
                let Some(row) = rows.get(idx) else {
                    break;
                };
                let cx = grid_x + col as i32 * (cell_w + gap_x);
                let cy = grid_y + r_off as i32 * (cell_h + gap_y);
                let tile = Rect(cx, cy, cell_w, cell_h);
                if !selling {
                    c.hits.add(tile, Target::Row(idx));
                }
                let is_sel = idx == selected;
                if is_sel && focused {
                    active(c, tile);
                    c.border(tile, LIME, 2.);
                } else if is_sel {
                    c.fill(tile, 0x665d5530);
                    c.border(tile, GOLD, 1.5);
                } else {
                    well(c, tile);
                }
                if let Some(key) = row.jewel.as_deref()
                    && let Some(j) = d.jewel(key)
                {
                    icons::loose_jewel(c, cx + cell_w / 2, cy + 31, 56, j, !row.disabled);
                    let mounted = d.save().map_or(0, |save| mounted_jewel_count(save, key));
                    if mounted > 0 {
                        marker(c, cx + cell_w - 11, cy + 11, MINT);
                    }
                    c.label(
                        Rect(cx + 4, cy + 51, cell_w - 8, 20),
                        15,
                        if row.disabled {
                            DIM
                        } else if is_sel && focused {
                            LIME
                        } else {
                            WHITE
                        },
                        Right,
                        &row.badge,
                    );
                }
            }
        }
        if total_rows > STOCK_ROWS {
            scrollbar(
                c,
                Rect(
                    left.0 + left.2 - 10,
                    grid_y,
                    3,
                    STOCK_ROWS as i32 * (cell_h + gap_y),
                ),
                first_row,
                STOCK_ROWS,
                total_rows,
            );
        }

        let Some((id, count)) = self.sale_info(d.session).ok() else {
            return;
        };
        let Some(j) = d.jewel(id) else { return };
        let mounted = d.save().map_or(0, |save| mounted_jewel_count(save, id));
        let right = Rect(845, 74, 411, 570);
        panel(c, right);
        header(c, right, "装饰品详情", &format!("{} 级孔", j.level));
        let pedestal = Rect(868, 136, 80, 76);
        well(c, pedestal);
        c.border(pedestal, 0x90a88f5a, 1.);
        icons::loose_jewel(c, 908, 174, 88, j, true);
        c.label(
            Rect(962, 144, 274, 62),
            24,
            WHITE,
            Left,
            jewel_name(d.catalog, id),
        );
        field(
            c,
            Rect(871, 224, 363, 38),
            "空闲库存",
            &count.to_string(),
            WHITE,
        );
        field(
            c,
            Rect(871, 262, 363, 38),
            "已镶嵌",
            &mounted.to_string(),
            if mounted > 0 { MINT } else { DIM },
        );
        field(
            c,
            Rect(871, 300, 363, 38),
            "卖价",
            &format!("{} z", j.sell_price),
            GOLD,
        );
        heading(c, 871, 348, 363, "装备技能");
        effects(c, Rect(871, 380, 363, 54), d.catalog, j, &self.skill_rows);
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
                        c.label(Rect(871, y, 350, 26), 18, PALE, Left, line);
                        y += 26;
                    }
                }
            }
        }
        if selling {
            c.fill(Rect(0, 60, 1280, 602), 0x86070604);
            let r = Rect(504, 198, 342, 316);
            panel(c, r);
            header(c, r, "出售装饰品", &format!("{} z/颗", j.sell_price));
            let qty_r = Rect(522, 266, 306, 56);
            key_target(c, qty_r, PAGE_KEYS);
            active(c, qty_r);
            c.label(
                qty_r,
                24,
                LIME,
                Center,
                &format!("<   {} / {count}   >", self.quantity),
            );
            // Clickable MHW quick-step quantity buttons.
            for (i, label) in ["-10", "-1", "+1", "+10"].into_iter().enumerate() {
                let br = Rect(522 + i as i32 * 78, 330, 72, 28);
                c.hits.add(br, Target::Button(SALE_STEP_BASE + i as u32));
                pill(c, br, label, PALE, WELL, WELL_BORDER);
            }
            c.label(
                Rect(522, 362, 306, 22),
                14,
                DIM,
                Center,
                "←→ ±1 颗    ↑↓ ±10 颗",
            );
            if let Some(p) = &self.preview {
                let proceeds = format!("+{} z", p.proceeds());
                let after = format!("{} z", host::balance().saturating_add(p.proceeds()));
                let pw = (proceeds.chars().count() as i32 * 11).clamp(52, 118);
                field(c, Rect(524, 392, 302, 42), "合计收入", &proceeds, GOLD);
                zenny_coin(c, 826 - pw - 14, 413, 8);
                field(c, Rect(524, 438, 302, 42), "售后余额", &after, MINT);
            } else if let Some(reason) = &self.problem {
                c.label(Rect(524, 404, 302, 46), 17, RED, Center, reason);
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
            let r = Rect(871 + 73 * (i - start) as i32, 442, 67, 38);
            c.hits.add(r, Target::Secondary(i));
            let focused = self.current.on_right && selected == i;
            if focused {
                active(c, r);
            } else {
                well(c, r);
            }
            if level.active {
                c.fill(Rect(r.0 + 5, r.1 + 35, 57, 2), MINT);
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
        let card = Rect(871, 490, 363, 136);
        well(c, card);
        let mut y = 498;
        if first != 0 || end != rows.len() {
            c.label(Rect(883, y, 340, 26), 17, GOLD, Left, &row.title);
            y += 28;
        }
        for line in Canvas::lines(&row.description, 340, 17).into_iter().take(4) {
            c.label(Rect(883, y, 340, 24), 17, WHITE, Left, line);
            y += 24;
        }
    }
}
