//! MHW-style Equipment Box icon grid with category filter, live fitting, and item actions.
use super::*;

const BOX_ROWS: usize = 6;

impl Model {
    pub(super) fn equipment_box(&self, c: &mut Canvas, d: &Data) {
        let Some(save) = d.save() else { return };
        let menu = self.view() == BoxMenu;
        let sort = self.active_sort(Box);
        let items;
        let (rows, selected) = if menu {
            items = self.box_rows_with(save, d.catalog, |id| d.panel(id));
            (&items, self.parent(Box).min(items.len().saturating_sub(1)))
        } else {
            (&self.rows, self.current.index)
        };
        let left = Rect(24, 74, 480, 570);
        panel(c, left);
        let badge = match self.sort_label_for(Box) {
            Some(label) => format!("{label} · {} 件", rows.len()),
            None => format!("{} 件", rows.len()),
        };
        header(c, left, "装备箱", &badge);
        if !menu {
            c.hits.add(
                Rect(left.0 + left.2 - 170, left.1 + 6, 160, 42),
                Target::Button(Y),
            );
        }

        // Category filter pills (ZL / ZR or click to switch).
        let pill_y = 131;
        let pill_h = 28;
        let pill_w = 54;
        for (i, label) in BOX_FILTERS.iter().enumerate() {
            let px = 38 + i as i32 * 56;
            let active_cat = i == usize::from(self.box_filter);
            let r = Rect(px, pill_y, pill_w, pill_h);
            if !menu {
                c.hits.add(r, Target::Button(BOX_FILTER_BASE + i as u32));
            }
            let short = match i {
                0 => "全部",
                1 => "武器",
                7 => "护石",
                _ => &label[..label.chars().next().map_or(0, char::len_utf8)],
            };
            pill(
                c,
                r,
                short,
                if active_cat { LIME } else { PALE },
                if active_cat { 0xee4c4e20 } else { WELL },
                if active_cat { LIME } else { WELL_BORDER },
            );
        }
        rule(c, 36, 165, 456);

        if rows.is_empty() {
            c.label(
                Rect(40, 210, 448, 56),
                20,
                PALE,
                Center,
                "此分类暂无持有装备",
            );
            return;
        }

        let total_rows = rows.len().div_ceil(BOX_COLS);
        let cur_row = selected / BOX_COLS;
        let first_row = cur_row
            .saturating_sub(BOX_ROWS / 2)
            .min(total_rows.saturating_sub(BOX_ROWS));
        let cell_w = 62;
        let cell_h = 74;
        let gap_x = 3;
        let gap_y = 3;
        let grid_x = 36;
        let grid_y = 172;

        for r_off in 0..BOX_ROWS {
            let row_idx = first_row + r_off;
            if row_idx >= total_rows {
                break;
            }
            for col in 0..BOX_COLS {
                let idx = row_idx * BOX_COLS + col;
                let Some(entry) = rows.get(idx) else {
                    break;
                };
                let cx = grid_x + col as i32 * (cell_w + gap_x);
                let cy = grid_y + r_off as i32 * (cell_h + gap_y);
                let tile = Rect(cx, cy, cell_w, cell_h);
                if !menu {
                    c.hits.add(tile, Target::Row(idx));
                }
                let is_sel = idx == selected;
                if is_sel && !menu {
                    active(c, tile);
                    c.border(tile, LIME, 2.);
                } else if is_sel {
                    c.fill(tile, 0x665d5530);
                    c.border(tile, GOLD, 1.5);
                } else {
                    well(c, tile);
                }
                if let Some(id) = entry.gear
                    && let Some(piece) = d.equipment(id)
                {
                    self.icons.item(
                        c,
                        piece,
                        Rect(cx + 10, cy + 7, 42, 42),
                        is_sel && !menu,
                        !entry.disabled,
                    );
                    if entry.current {
                        icons::status_badge(c, cx + cell_w - 11, cy + 11, true);
                    }
                    if save
                        .instances
                        .get(&id)
                        .is_some_and(|it| !it.sockets.is_empty())
                    {
                        marker(c, cx + 11, cy + 11, MINT);
                    }
                    let foot = if sort != 0 {
                        entry.badge.clone()
                    } else if piece.slot == Slot::Weapon {
                        format!("#{id:02}")
                    } else if !entry.badge.is_empty() {
                        entry.badge.clone()
                    } else {
                        format!("#{id:02}")
                    };
                    c.label(
                        Rect(cx + 2, cy + 51, cell_w - 4, 20),
                        14,
                        if is_sel { LIME } else { PALE },
                        Center,
                        &foot,
                    );
                }
            }
        }
        if total_rows > BOX_ROWS {
            scrollbar(
                c,
                Rect(
                    left.0 + left.2 - 10,
                    grid_y,
                    3,
                    BOX_ROWS as i32 * (cell_h + gap_y),
                ),
                first_row,
                BOX_ROWS,
                total_rows,
            );
        }

        // Right detail card for the selected box item with an integrated bottom status & price strip.
        let right = Rect(845, 74, 411, 570);
        if let Some(id) = rows.get(selected).and_then(|r| r.gear)
            && let Some(item) = save.instances.get(&id)
        {
            let slot = d.equipment(id).map(|def| def.slot);
            let compare = slot
                .and_then(|s| save.outfit.equipped.get(&s).copied())
                .filter(|&worn| worn != id)
                .and_then(|worn| d.panel(worn));
            if self.removing() == Some(id) {
                self.removal_detail(c, d, id, right);
            } else {
                self.detail(c, d, id, None, compare, right);
            }
            let strip = Rect(855, 586, 391, 48);
            c.fill(strip, 0xe8100f0b);
            c.gradient(Rect(855, 586, 391, 1), 0xb8c5a866, 0x48887448);
            let price = d.catalog.equipment_sell_price(&item.equipment);
            let used = save
                .loadouts
                .iter()
                .filter(|p| p.outfit.equipped.values().any(|&v| v == id))
                .count();
            let (status_text, fg, bg, bd) = if rows[selected].current {
                ("正在穿戴".into(), GOLD_MAX, 0xd02b2412, GOLD)
            } else if used > 0 {
                (format!("组合引用 ×{used}"), MINT, 0xd0142a24, 0x906ed6bc)
            } else {
                ("未装备".into(), PALE, WELL, WELL_BORDER)
            };
            pill(c, Rect(866, 597, 122, 26), &status_text, fg, bg, bd);
            let price_text = format!("卖价  {price} z");
            let price_w = (price_text.chars().count() as i32 * 11).clamp(112, 180);
            zenny_coin(c, 1234 - price_w - 14, 610, 8);
            c.label(
                Rect(1234 - price_w, 590, price_w, 40),
                18,
                if rows[selected].current { DIM } else { GOLD },
                Right,
                &price_text,
            );
        } else {
            panel(c, right);
            header(c, right, "装备详情", "");
        }

        if menu {
            self.box_popover(c);
        }
    }

    fn box_popover(&self, c: &mut Canvas) {
        let rows = &self.rows;
        let first = self.current.index / PAGE * PAGE;
        let h = 50;
        let height = h * rows.len().clamp(1, PAGE) as i32 + 64;
        let x = 516;
        let y = (720 - height) / 2;
        let w = 316;
        let r = Rect(x, y, w, height);
        panel(c, r);
        header(c, r, "装备操作", &page(self.current.index, rows.len()));
        if rows.len() > PAGE {
            key_target(c, Rect(x + w - 110, y + 7, 94, 40), PAGE_KEYS);
        }
        for (i, row) in rows.iter().enumerate().skip(first).take(PAGE) {
            let yy = y + 56 + (i - first) as i32 * h;
            let r = Rect(x + 12, yy, w - 24, h - 1);
            c.hits.add(r, Target::Row(i));
            let selected = i == self.current.index;
            if selected {
                active(c, r);
            }
            let is_sell = matches!(row.intent, Intent::Commit(Command::SellEquipment(_)));
            let is_equip = matches!(row.intent, Intent::Commit(Command::Equip(_)));
            let color = if row.disabled {
                DIM
            } else if selected {
                LIME
            } else if is_sell {
                RED
            } else if is_equip {
                MINT
            } else {
                WHITE
            };
            let gap = if row.badge.is_empty() { 0 } else { 96 };
            marker(
                c,
                x + 24,
                yy + h / 2,
                if row.disabled {
                    DIM
                } else if selected {
                    LIME
                } else if is_sell {
                    RED
                } else if is_equip {
                    MINT
                } else {
                    GOLD
                },
            );
            c.label(
                Rect(x + 38, yy, w - 62 - gap, h - 1),
                19,
                color,
                Left,
                &row.label,
            );
            if gap > 0 {
                c.label(
                    Rect(x + w - 24 - gap, yy, gap, h - 1),
                    17,
                    if row.disabled { DIM } else { GOLD },
                    Right,
                    &row.badge,
                );
            }
            rule(c, x + 14, yy + h - 1, w - 28);
        }
    }
}
