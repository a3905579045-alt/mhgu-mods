use super::*;

struct PieceSkill<'a> {
    key: &'a str,
    points: i32,
    origins: Vec<(Option<&'a str>, usize)>,
}

// Keep the first source's position as we visit the item, then each socket.
fn add_piece_skills<'a>(rows: &mut Vec<PieceSkill<'a>>, stats: &'a Stats, origin: Option<&'a str>) {
    for (stat, &points) in stats {
        let Stat::Skill(key) = stat else { continue };
        if points == 0 {
            continue;
        }
        if let Some(row) = rows.iter_mut().find(|row| row.key == key) {
            row.points += points;
            if let Some((_, count)) = row.origins.iter_mut().find(|(source, _)| *source == origin) {
                *count += 1;
            } else {
                row.origins.push((origin, 1));
            }
        } else {
            rows.push(PieceSkill {
                key,
                points,
                origins: vec![(origin, 1)],
            });
        }
    }
}

impl Model {
    pub(super) fn skills(&self, c: &mut Canvas, d: &Data) {
        if d.snapshot.is_none() {
            return;
        }
        let rows = &self.skill_rows;
        let inspecting = self.current.on_right;
        let part = match self.view() {
            Status | Equipment | Replace | Jewels | Slots if !inspecting => Some(self.part_index()),
            _ => None,
        };
        let focus = if inspecting {
            self.current.right_index
        } else if matches!(self.view(), Jewels | Replace) || self.removing().is_some() {
            rows.iter()
                .position(|r| r.changed)
                .unwrap_or(self.current.right_index)
        } else {
            part.and_then(|index| rows.iter().position(|r| r.contributed_by(index)))
                .unwrap_or_default()
        };
        Self::skill_list(c, rows, focus, part, inspecting, Some(self));
    }

    pub(super) fn skill_list(
        c: &mut Canvas,
        rows: &[skills::SkillRow],
        focus: usize,
        part: Option<usize>,
        inspecting: bool,
        controls: Option<&Self>,
    ) {
        let Rect(x, y, w, h) = SKILLS;
        panel(c, SKILLS);
        if rows.is_empty() {
            header(c, SKILLS, "发动技能", "");
            c.label(
                Rect(x + 16, y + 77, w - 32, 38),
                18,
                DIM,
                Center,
                "暂无发动技能",
            );
            return;
        }
        let focus = focus.min(rows.len() - 1);
        let show_sources = inspecting && controls.is_some_and(|p| p.current.sources);
        let row_h = 40;
        let block = |i: usize| {
            row_h
                + if rows[i].series && (i == 0 || !rows[i - 1].series) {
                    28
                } else {
                    0
                }
        };
        let list_top = y + 56;
        let card_h = 122;
        let list_bottom = y + h - card_h - 14;
        let available = list_bottom - list_top;
        let total_h: i32 = (0..rows.len()).map(block).sum();
        let counter = if total_h > available {
            format!("{}/{}", focus + 1, rows.len())
        } else {
            format!("{} 项", rows.len())
        };
        header(c, SKILLS, "发动技能", &counter);
        let mut start = 0;
        let mut used = 0;
        for i in 0..=focus {
            used += block(i);
            while used > available && start < i {
                used -= block(start);
                start += 1;
            }
        }
        let mut y0 = list_top;
        let mut visible = 0;
        for (i, row) in rows.iter().enumerate().skip(start) {
            if y0 + block(i) > list_bottom {
                break;
            }
            visible += 1;
            if block(i) > row_h {
                heading(c, x + 14, y0, w - 32, "系列效果");
                y0 += 28;
            }
            let selected = inspecting && i == focus;
            let preview_focus = !inspecting && i == focus;
            let row_rect = Rect(x + 12, y0, w - 26, row_h - 1);
            if selected {
                active(c, row_rect);
            } else if preview_focus && row.changed {
                c.fill(row_rect, 0x484d4822);
                c.fill(Rect(x + 12, y0, 3, row_h - 1), GOLD);
            } else if visible % 2 == 0 {
                c.fill(row_rect, ROW_ALT);
            }
            if part.is_some_and(|n| row.contributed_by(n)) {
                marker(c, x + 12, y0 + 19, MINT);
            }
            if controls.is_some_and(|p| p.pane_labels().is_some()) {
                c.hits.add(row_rect, Target::Secondary(i));
            }
            let maxed = !row.series && !row.changed && row.active && row.level >= row.max_level;
            let color = if !row.active {
                DIM
            } else if selected {
                LIME
            } else {
                WHITE
            };
            let val_tint = if !row.active {
                if row.changed { RED } else { DIM }
            } else if row.changed {
                if row.level < row.previous { RED } else { MINT }
            } else if maxed {
                GOLD_MAX
            } else {
                color
            };
            let gap = if row.series || row.changed { 110 } else { 64 };
            c.label(
                Rect(x + 22, y0 + 2, w - 46 - gap, 21),
                18,
                color,
                Left,
                &row.title,
            );
            c.label(
                Rect(x + w - 24 - gap, y0 + 2, gap, 21),
                16,
                val_tint,
                Right,
                &row.value,
            );
            let pip_w = if row.overflow > 0 { w - 82 } else { w - 50 };
            if row.series {
                series_pips(
                    c,
                    x + 22,
                    y0 + 25,
                    pip_w,
                    row.level,
                    row.previous,
                    row.max_level,
                    row.active,
                );
            } else {
                skill_pips(
                    c,
                    x + 22,
                    y0 + 25,
                    pip_w,
                    row.level,
                    row.previous,
                    row.max_level,
                );
            }
            if row.overflow > 0 {
                c.label(
                    Rect(x + w - 56, y0 + 22, 32, 16),
                    14,
                    GOLD,
                    Right,
                    &format!("+{}", row.overflow),
                );
            }
            y0 += row_h;
            rule(c, x + 14, y0 - 1, w - 30);
        }
        scrollbar(
            c,
            Rect(x + w - 9, list_top, 3, available),
            start,
            visible,
            rows.len(),
        );

        // MHW-style Skill Detail Card pinned at bottom of the Skills panel.
        let card = Rect(x + 12, list_bottom + 6, w - 24, card_h);
        well(c, card);
        c.gradient(
            Rect(card.0 + 1, card.1 + 1, card.2 - 2, 29),
            0x463d3018,
            0x1014110b,
        );
        let row = &rows[focus];
        let badge = if row.series || row.changed {
            row.value.clone()
        } else {
            format!("Lv.{}/{}", row.level, row.max_level)
        };
        let badge_w = (badge.chars().count() as i32 * 11).clamp(62, 118);
        c.label(
            Rect(card.0 + 10, card.1 + 4, card.2 - 20 - badge_w, 24),
            18,
            if inspecting { LIME } else { GOLD },
            Left,
            &row.title,
        );
        c.label(
            Rect(card.0 + card.2 - 10 - badge_w, card.1 + 4, badge_w, 24),
            16,
            if row.changed && row.active {
                if row.level < row.previous { RED } else { MINT }
            } else if !row.series && row.active && row.level >= row.max_level {
                GOLD_MAX
            } else if row.active {
                MINT
            } else {
                DIM
            },
            Right,
            &badge,
        );
        rule(c, card.0 + 8, card.1 + 30, card.2 - 16);
        let mut cy = card.1 + 34;
        let desc_lines = if show_sources && !row.source.is_empty() {
            2
        } else {
            4
        };
        let desc = if row.description.is_empty() {
            if !row.active {
                "技能效果已解除。"
            } else {
                "—"
            }
        } else {
            row.description.as_str()
        };
        for line in Canvas::lines(desc, card.2 - 20, 16)
            .into_iter()
            .take(desc_lines)
        {
            c.label(
                Rect(card.0 + 10, cy, card.2 - 20, 20),
                16,
                if row.active { WHITE } else { DIM },
                Left,
                line,
            );
            cy += 20;
        }
        if show_sources && !row.source.is_empty() {
            rule(c, card.0 + 8, card.1 + 77, card.2 - 16);
            let mut sy = card.1 + 80;
            for line in Canvas::lines(&row.source, card.2 - 20, 15)
                .into_iter()
                .take(2)
            {
                c.label(Rect(card.0 + 10, sy, card.2 - 20, 19), 15, MINT, Left, line);
                sy += 19;
            }
        }
    }

    pub(super) fn equipment(&self, c: &mut Canvas, d: &Data) {
        let Some(save) = d.save() else {
            return;
        };
        let Rect(x, y, w, _) = LEFT_BOX;
        let part = self.part_index();
        let overview = self.status_overview();
        let active_socket = match self.selected().map(|r| (r.gear, &r.intent)) {
            Some((gear, Intent::Hole(n))) => Some((gear, *n)),
            _ if self.view() == Jewels => Some((self.active_gear(save), self.socket)),
            _ => None,
        };
        panel(c, LEFT_BOX);
        for (i, slot) in SLOTS.iter().enumerate() {
            let y = y + 5 + i as i32 * CELL;
            let selected = i == part && !overview;
            let selectable = self.view() == Equipment
                || self.view() == Status && save.outfit.equipped.contains_key(slot);
            let focused = selectable && selected && !self.current.on_right;
            if selectable {
                c.hits.add(Rect(x + 10, y, w - 20, CELL), Target::Row(i));
            }
            if focused {
                active(c, Rect(x + 10, y, w - 20, CELL));
            } else if selected {
                c.gradient(Rect(x + 10, y, w - 20, CELL), 0x6c544a24, 0x2c282212);
                c.fill(Rect(x + 10, y, 3, CELL), GOLD);
            } else if i % 2 == 1 {
                c.fill(Rect(x + 10, y, w - 20, CELL), ROW_ALT);
            }
            // A replacement is shown in the candidate list, not on the worn item.
            if self.shows_source(i) && !(self.view() == Replace && selected) {
                marker(c, x + 11, y + CELL / 2, MINT);
            }
            self.icons.draw(
                c,
                *slot,
                d.worn(*slot),
                Rect(x + 24, y + 19, 42, 42),
                focused,
            );
            let Some(&id) = save.outfit.equipped.get(slot) else {
                c.label(
                    Rect(x + 85, y, w - 136, CELL),
                    20,
                    if selected { LIME } else { DIM },
                    Left,
                    PARTS[i],
                );
                c.label(Rect(x + w - 106, y, 82, CELL), 17, DIM, Right, "未装备");
                rule(c, x + 12, y + CELL, w - 24);
                continue;
            };
            let Some(gear) = save.instances.get(&id) else {
                continue;
            };
            let mut name = d.catalog.name(gear).to_string();
            let mut title = Rect(x + 80, y, w - 144, CELL);
            let subtitle = if *slot == Slot::Weapon {
                name.push_str(&format!(" #{id:02}"));
                if !overview && !self.stats {
                    d.session.snapshot().and_then(styles::equipped_name)
                } else {
                    None
                }
            } else {
                gear.armor_level.map(|lv| format!("{}  Lv.{lv}", PARTS[i]))
            };
            let has_layered = if *slot == Slot::Weapon {
                gear.weapon_appearance.is_some()
            } else if slot.is_armor() {
                save.armor_appearances.contains_key(slot)
            } else {
                false
            };
            if let Some(sub) = subtitle {
                title = Rect(x + 80, y + 8, w - 144, 34);
                let sub_w = if has_layered { w - 188 } else { w - 144 };
                c.label(
                    Rect(x + 80, y + 43, sub_w, 28),
                    16,
                    if *slot == Slot::Weapon { GOLD } else { PALE },
                    Left,
                    &sub,
                );
                if has_layered {
                    pill(
                        c,
                        Rect(x + w - 106, y + 46, 40, 21),
                        "幻化",
                        MINT,
                        0xb0152a24,
                        0x906ed6bc,
                    );
                }
            }
            c.label(title, 20, if selected { LIME } else { WHITE }, Left, &name);
            if let Some(p) = d.panel(id) {
                let slot_holes: Vec<(u16, u16)> = sockets(p).take(3).collect();
                if slot_holes.is_empty() {
                    c.label(
                        Rect(x + w - 60, y + CELL / 2 - 12, 42, 24),
                        16,
                        0x66928c7c,
                        Center,
                        "—",
                    );
                } else {
                    for j in 0..3 {
                        let sy = y + j * 25 + 15;
                        let r = Rect(x + w - 60, sy - 12, 42, 24);
                        let Some(&(n, cap)) = slot_holes.get(j as usize) else {
                            c.label(r, 15, 0x55928c7c, Center, "·");
                            continue;
                        };
                        if self.view() == Slots
                            && let Some(row_idx) = self.rows.iter().position(|entry| {
                                entry.gear == Some(id)
                                    && matches!(entry.intent, Intent::Hole(h) if h == n)
                            })
                        {
                            c.hits.add(r, Target::Row(row_idx));
                        } else if self.view() == Equipment && n < 16 {
                            c.hits.add(
                                r,
                                Target::Button(
                                    DIRECT_SOCKET_BASE + ((i as u32) << 4) + u32::from(n),
                                ),
                            );
                        }
                        let is_active_hole = active_socket
                            .is_some_and(|(gear_id, hole)| gear_id == Some(id) && hole == n);
                        if is_active_hole {
                            c.fill(r, 0xff4e4b22);
                            c.border(r, self.row_tint(), 2.);
                            let (ax, ay) = ((r.0 - 4) as f32, sy as f32);
                            c.path(
                                &[[ax - 6., ay - 5.], [ax, ay], [ax - 6., ay + 5.]],
                                self.row_tint(),
                                0.,
                                true,
                            );
                        } else {
                            c.fill(r, 0xd90e0c08);
                            c.border(r, 0x446c5b3b, 0.8);
                        }
                        let stone = gear.sockets.get(&n).and_then(|k| d.jewel(k));
                        icons::socket(c, x + w - 39, sy, 30, cap, stone);
                    }
                }
            }
            rule(c, x + 12, y + CELL, w - 24);
        }
        if self.stats {
            return;
        }
        if overview {
            panel(c, CENTER);
            self.status(c, d, CENTER, "");
            return;
        }
        let id = if self.view() == Replace {
            self.selected().and_then(|r| r.gear)
        } else {
            self.active_gear(save)
        };
        let compare = if self.view() == Replace {
            self.worn(save)
                .filter(|&worn_id| Some(worn_id) != id)
                .and_then(|worn_id| d.panel(worn_id))
        } else {
            None
        };
        let hole = active_socket.and_then(|(gear_id, n)| (gear_id == id).then_some(n));
        if let Some(removed) = self.removing() {
            self.removal_detail(c, d, removed, DETAIL);
        } else if let Some(id) = id {
            self.detail(c, d, id, hole, compare, DETAIL);
        }
        match self.view() {
            Actions | Jewels => self.popover(c, d, part),
            Replace => self.replace_list(c, d, Rect(354, 74, 292, 570)),
            _ => {}
        }
    }

    pub(super) fn removal_detail(&self, c: &mut Canvas, d: &Data, id: Id, r: Rect) {
        let Some(item) = d.save().and_then(|save| save.instances.get(&id)) else {
            return;
        };
        let Ok(piece) = d.catalog.definition(item) else {
            return;
        };
        let Rect(x, y, w, _) = r;
        panel(c, r);
        header(c, r, "卸下预览", PARTS[piece.slot as usize]);
        let (x, w) = (x + 17, w - 34);
        self.icons.item(
            c,
            piece,
            Rect(x + (w - 56) / 2, y + 76, 56, 56),
            false,
            true,
        );
        let name = d.catalog.name(item);
        c.label(Rect(x, y + 141, w, 34), 20, WHITE, Center, name);
        c.label(
            Rect(x, y + 177, w, 30),
            17,
            PALE,
            Center,
            &format!("#{id:02}  →  未装备"),
        );
        rule(c, x, y + 222, w);
        let mut top = y + 234;
        if let (Some(old), Some(next)) = (d.session.snapshot(), d.snapshot) {
            for stat in [Stat::Defense, Stat::Attack, Stat::Affinity] {
                let before = old.stats.get(&stat).copied().unwrap_or_default();
                let after = next.stats.get(&stat).copied().unwrap_or_default();
                if before != after {
                    let unit = if stat == Stat::Affinity { "%" } else { "" };
                    diff_field(
                        c,
                        Rect(x, top, w, 38),
                        &stat_name(&stat),
                        Some(before),
                        after,
                        unit,
                    );
                    top += 38;
                }
            }
        }
    }

    fn replace_list(&self, c: &mut Canvas, d: &Data, r: Rect) {
        let Rect(x, y, w, h) = r;
        let modes = self.sort_modes();
        let active_sort = usize::from(self.active_sort(Replace));
        let focused = !self.current.on_right;
        let title = match self.sort_label() {
            Some(tag) => format!("更换 · {tag}"),
            None => "更换装备".into(),
        };
        panel(c, r);
        header(c, r, &title, &page(self.current.index, self.rows.len()));
        if focused && self.rows.len() > PAGE {
            key_target(c, Rect(x + w - 94, y + 7, 78, 40), PAGE_KEYS);
        }
        // Clickable MHW sort/filter pill strip below header.
        let pill_y = y + 56;
        let pill_h = 26;
        let count_m = modes.len().max(1) as i32;
        let gap = 4;
        let pill_w = (w - 24 - (count_m - 1) * gap) / count_m;
        for (i, label) in modes.iter().enumerate() {
            let px = x + 12 + i as i32 * (pill_w + gap);
            let pr = Rect(px, pill_y, pill_w, pill_h);
            c.hits.add(pr, Target::Button(REPLACE_SORT_BASE + i as u32));
            let short = label.strip_prefix('按').unwrap_or(label);
            let is_on = i == active_sort;
            pill(
                c,
                pr,
                short,
                if is_on { LIME } else { PALE },
                if is_on { 0xee4c4e20 } else { WELL },
                if is_on { LIME } else { WELL_BORDER },
            );
        }
        rule(c, x + 12, pill_y + pill_h + 4, w - 24);
        let list_top = pill_y + pill_h + 7;
        let list_h = y + h - list_top - 8;
        if self.rows.is_empty() {
            c.label(
                Rect(x + 10, list_top + 20, w - 20, 55),
                20,
                PALE,
                Center,
                "没有可更换的装备",
            );
            return;
        }
        let line = list_h / PAGE as i32;
        let first = self.current.index / PAGE * PAGE;
        let scrollable = self.rows.len() > PAGE;
        let inset_r = if scrollable { 28 } else { 24 };
        for (j, row) in self.rows.iter().enumerate().skip(first).take(PAGE) {
            let ry = list_top + (j - first) as i32 * line;
            let selected = j == self.current.index;
            let row_r = Rect(x + 12, ry, w - inset_r, line - 1);
            c.hits.add(row_r, Target::Row(j));
            if selected {
                self.row_highlight(c, row_r);
                if self.shows_source(self.part_index()) {
                    marker(c, x + 12, ry + line / 2, MINT);
                }
            } else if (j - first) % 2 == 1 {
                c.fill(row_r, ROW_ALT);
            }
            let color = if row.disabled {
                DIM
            } else if selected {
                if focused { LIME } else { GOLD }
            } else {
                WHITE
            };
            let mut tx = x + 22;
            if let Some(piece) = row.gear.and_then(|id| d.equipment(id)) {
                self.icons.item(
                    c,
                    piece,
                    Rect(tx, ry + (line - 40) / 2, 40, 40),
                    selected && focused,
                    !row.disabled,
                );
                tx += 48;
            }
            if let Some(id) = row.gear {
                let number = format!("#{id:02}");
                let width = (number.len() as i32 * 11).max(48);
                let right = x + w - 20 - width;
                c.label(
                    Rect(tx, ry, right - tx - 4, line),
                    19,
                    color,
                    Left,
                    &row.label,
                );
                c.label(Rect(right, ry + 5, width, 26), 17, color, Right, &number);
                let (badge, tint) = if row.current {
                    ("当前", MINT)
                } else {
                    (row.badge.as_str(), PALE)
                };
                c.label(Rect(right, ry + 32, width, 26), 15, tint, Right, badge);
            }
            rule(c, x + 12, ry + line - 1, w - inset_r);
        }
        if scrollable {
            scrollbar(
                c,
                Rect(x + w - 10, list_top, 3, line * PAGE as i32),
                first,
                PAGE,
                self.rows.len(),
            );
        }
    }

    pub(super) fn popover(&self, c: &mut Canvas, d: &Data, anchor: usize) {
        let rows = &self.rows;
        let first = self.current.index / PAGE * PAGE;
        let count = (rows.len().saturating_sub(first)).clamp(1, PAGE);
        let paged = rows.len() > PAGE;
        let is_jewels = self.view() == Jewels;
        let show_filter = is_jewels && self.socket_cap > 1;
        let header_h = if !is_jewels {
            46
        } else if show_filter {
            38
        } else {
            0
        };
        let h = if is_jewels { 54 } else { 50 };
        let height = header_h + h * count as i32 + 18 + if paged { 33 } else { 0 };
        let x = 354;
        let y = (LEFT_BOX.1 + 5 + anchor as i32 * CELL).min(644 - height);
        let w = 292;
        panel(c, Rect(x, y, w, height));
        if !is_jewels {
            let title = if self.view() == SetMenu {
                "组合操作".into()
            } else {
                format!("{}操作", PARTS[anchor.min(PARTS.len() - 1)])
            };
            c.gradient(Rect(x + 6, y + 6, w - 12, 36), 0x5646361b, 0x1614110b);
            c.fill(Rect(x + 6, y + 6, 3, 36), GOLD);
            c.label(Rect(x + 18, y + 6, w - 30, 36), 19, GOLD, Left, &title);
            rule(c, x + 12, y + 44, w - 24);
        } else if show_filter {
            let cap = self.socket_cap.min(4) as usize;
            let count_f = cap + 1;
            let gap = 4;
            let pw = (w - 24 - (count_f as i32 - 1) * gap) / count_f as i32;
            let py = y + 9;
            for idx in 0..count_f {
                let lv = if idx == 0 { 0u8 } else { (cap + 1 - idx) as u8 };
                let lbl = match lv {
                    0 => "全部",
                    4 => "4级",
                    3 => "3级",
                    2 => "2级",
                    _ => "1级",
                };
                let pr = Rect(x + 12 + idx as i32 * (pw + gap), py, pw, 24);
                c.hits
                    .add(pr, Target::Button(JEWEL_FILTER_BASE + u32::from(lv)));
                let on = self.jewel_filter == lv;
                pill(
                    c,
                    pr,
                    lbl,
                    if on { LIME } else { PALE },
                    if on { 0xee4c4e20 } else { WELL },
                    if on { LIME } else { WELL_BORDER },
                );
            }
            rule(c, x + 12, y + header_h, w - 24);
        }
        let body_y = y + header_h + 8;
        if rows.is_empty() {
            c.label(
                Rect(x + 17, body_y, w - 34, h),
                18,
                PALE,
                Center,
                if self.jewel_filter != 0 {
                    "此孔级暂无可用珠子"
                } else {
                    "暂无可用珠子"
                },
            );
        }
        for (i, row) in rows.iter().enumerate().skip(first).take(PAGE) {
            let yy = body_y + (i - first) as i32 * h;
            let row_r = Rect(x + 10, yy, w - 20, h);
            c.hits.add(row_r, Target::Row(i));
            let selected = i == self.current.index;
            if selected {
                self.row_highlight(c, row_r);
            } else if (i - first) % 2 == 1 {
                c.fill(row_r, ROW_ALT);
            }
            let is_clear = matches!(row.intent, Intent::Commit(Command::ClearSockets(_)));
            let color = if row.disabled {
                DIM
            } else if selected {
                self.row_tint()
            } else if is_clear {
                RED
            } else {
                WHITE
            };
            if let Some(j) = row.jewel.as_ref().and_then(|k| d.jewel(k)) {
                icons::loose_jewel(c, x + 36, yy + h / 2, 54, j, true);
                let qty = d
                    .save()
                    .and_then(|s| s.decorations.get(row.jewel.as_deref()?))
                    .copied()
                    .unwrap_or(0);
                c.label(Rect(x + 60, yy + 4, 128, 25), 18, color, Left, &row.label);
                if qty > 0 {
                    c.label(
                        Rect(x + 190, yy + 4, w - 210, 25),
                        16,
                        PALE,
                        Right,
                        &format!("×{qty}"),
                    );
                } else if row.current {
                    c.label(
                        Rect(x + 190, yy + 4, w - 210, 25),
                        15,
                        MINT,
                        Right,
                        "已镶嵌",
                    );
                }
                c.label(
                    Rect(x + 60, yy + 28, w - 80, 22),
                    15,
                    if selected { LIME } else { PALE },
                    Left,
                    &row.badge,
                );
                if row.current {
                    c.fill(Rect(x + 11, yy + 5, 3, h - 10), MINT);
                }
            } else {
                if !is_jewels {
                    let dot = match &row.intent {
                        Intent::Go(Style | Slots) => MINT,
                        Intent::Commit(Command::ClearSockets(_)) => RED,
                        _ => GOLD,
                    };
                    marker(c, x + 23, yy + h / 2, if selected { LIME } else { dot });
                    c.label(Rect(x + 38, yy, w - 60, h), 19, color, Left, &row.label);
                } else {
                    c.label(Rect(x + 26, yy, w - 52, h), 19, color, Left, &row.label);
                }
            }
            rule(c, x + 14, yy + h, w - 28);
        }
        if paged {
            scrollbar(
                c,
                Rect(x + w - 9, body_y, 3, h * count as i32),
                first,
                PAGE,
                rows.len(),
            );
            key_target(c, Rect(x + w / 2 - 50, y + height - 37, 100, 29), PAGE_KEYS);
            c.label(
                Rect(x, y + height - 37, w, 29),
                17,
                GOLD,
                Center,
                &page(self.current.index, rows.len()),
            );
        }
    }

    pub(super) fn detail(
        &self,
        c: &mut Canvas,
        d: &Data,
        id: Id,
        socket: Option<u16>,
        compare: Option<&Panel>,
        r: Rect,
    ) {
        let Some(gear) = d.save().and_then(|s| s.instances.get(&id)) else {
            return;
        };
        let Some(p) = d.panel(id) else {
            return;
        };
        let Ok(def) = d.catalog.definition(gear) else {
            return;
        };
        let Rect(x, y, w, h) = r;
        let weapon = def.slot == Slot::Weapon;
        let mut title = d.catalog.name(gear).to_string();
        if weapon {
            title.push_str(&format!(" #{id:02}"));
        }
        panel(c, r);
        let category = self.equipment_details.then(|| Category::of(def).label());
        let right_badge = match (armor_badge(gear), def.rarity) {
            (badge, _) if !badge.is_empty() => badge,
            (_, Some(rare)) if rare > 0 => format!("RARE {rare}"),
            _ => String::new(),
        };
        header(
            c,
            r,
            category.as_deref().unwrap_or("装备详情"),
            &right_badge,
        );
        c.label(Rect(x + 16, y + 57, w - 32, 34), 21, WHITE, Left, &title);
        let x = x + 17;
        let w = w - 34;
        let mut ly = y + 92;
        if weapon {
            let offhand = p.weapon.as_ref().and_then(|weapon| weapon.offhand.as_ref());
            ly = attack_compare(
                c,
                &p.stats,
                compare.map(|old| &old.stats),
                offhand,
                Rect(x, ly, w, 30),
            );
            if let Some(s) = d
                .snapshot
                .filter(|s| s.outfit.equipped.get(&Slot::Weapon) == Some(&id))
            {
                ly = sharpness::draw(c, s, Rect(x, ly, w, 31));
                ly = self.weapon_summary(
                    c,
                    d,
                    s,
                    equipment_newtype_api::panel::DETAIL,
                    Rect(x, ly, w, 30),
                );
            }
        } else if def.slot.is_armor() {
            let def_val = p.stats.get(&Stat::Defense).copied().unwrap_or_default();
            let old_def =
                compare.map(|old| old.stats.get(&Stat::Defense).copied().unwrap_or_default());
            diff_field(c, Rect(x, ly, w, 31), "防御力", old_def, def_val, "");
            ly += 33;
            // MHW-style compact 5-element resistance mini-cards right below defense.
            let gap = 3;
            let cell_w = (w - gap * 4) / 5;
            for (i, e) in RESISTS.into_iter().enumerate() {
                let stat = Stat::Resistance(e);
                let n = p.stats.get(&stat).copied().unwrap_or_default();
                let old = compare.map(|c_p| c_p.stats.get(&stat).copied().unwrap_or_default());
                let xx = x + i as i32 * (cell_w + gap);
                well(c, Rect(xx, ly + 1, cell_w, 27));
                icons::element(c, e, xx + 3, ly + 6, 17);
                let tint = match old {
                    Some(o) if n > o => MINT,
                    Some(o) if n < o => RED,
                    _ if n > 0 => MINT,
                    _ if n < 0 => RED,
                    _ => WHITE,
                };
                c.label(
                    Rect(xx + 20, ly + 1, cell_w - 22, 27),
                    15,
                    tint,
                    Center,
                    &n.to_string(),
                );
            }
            ly += 31;
            rule(c, x, ly, w);
            ly += 2;
        }
        let mut skills = Vec::new();
        add_piece_skills(&mut skills, &p.stats, None);
        let mut holes = sockets(p).peekable();
        if holes.peek().is_some() {
            heading(c, x, ly + 8, w, "镶嵌槽");
            ly += 42;
            let space = (w - 16) / 3;
            let mut count = 0;
            for (i, (number, cap)) in holes.enumerate() {
                count += 1;
                let jewel =
                    if self.view() == Jewels && socket == Some(number) && self.selected().is_some()
                    {
                        self.selected().and_then(|row| row.jewel.as_ref())
                    } else {
                        gear.sockets.get(&number)
                    };
                let stone = jewel.and_then(|k| d.jewel(k));
                if let (Some(k), Some(j)) = (jewel, stone) {
                    add_piece_skills(&mut skills, &j.stats, Some(k));
                }
                let xx = x + (i % 3) as i32 * (space + 8);
                let yy = ly + (i / 3) as i32 * 56;
                if yy + 53 > y + h {
                    break;
                }
                let r = Rect(xx, yy, space, 52);
                if self.view() == Slots
                    && let Some(row_idx) = self.rows.iter().position(|entry| {
                        entry.gear == Some(id)
                            && matches!(entry.intent, Intent::Hole(h) if h == number)
                    })
                {
                    c.hits.add(r, Target::Row(row_idx));
                } else if self.view() == Equipment && number < 16 {
                    c.hits.add(
                        r,
                        Target::Button(
                            DIRECT_SOCKET_BASE
                                + ((self.part_index() as u32) << 4)
                                + u32::from(number),
                        ),
                    );
                }
                if socket == Some(number) {
                    c.fill(r, 0xff524e20);
                    c.border(r, self.row_tint(), 2.);
                } else {
                    well(c, r);
                }
                icons::socket(c, xx + space / 2, yy + 26, 56, cap, stone);
            }
            for i in count..3 {
                let r = Rect(x + i * (space + 8), ly, space, 52);
                c.fill(r, 0x900e0b08);
                c.label(r, 19, DIM, Center, "—");
            }
            ly += ((count + 2) / 3) * 56 + 6;
        }
        if !skills.is_empty() {
            heading(c, x, ly, w, "装备技能");
            ly += 31;
            for row in skills {
                if ly + 27 > y + h - 9 {
                    break;
                }
                let name = skill_name(d.catalog, row.key);
                let label = format!("{name} +{}", row.points);
                let split = (14 * name.chars().count() as i32 + 34).clamp(w * 55 / 100, w * 2 / 3);
                let mut sources = String::new();
                for (jewel, count) in row.origins {
                    if !sources.is_empty() {
                        sources.push('·');
                    }
                    sources.push_str(jewel.map_or("本体", |id| jewel_name(d.catalog, id)));
                    if count > 1 {
                        sources.push_str(&format!("×{count}"));
                    }
                }
                c.label(Rect(x, ly, split - 10, 27), 17, WHITE, Left, &label);
                c.label(
                    Rect(x + split, ly, w - split, 27),
                    16,
                    PALE,
                    Right,
                    &sources,
                );
                ly += 27;
                rule(c, x, ly, w);
            }
        }
        Self::series_detail(c, d, &gear.equipment, Rect(x, ly, w, y + h - ly));
    }

    pub(super) fn series_detail(c: &mut Canvas, d: &Data, item: &str, Rect(x, y, w, h): Rect) {
        let mut ly = y;
        for (key, series) in &d.catalog.series {
            if !series.members.contains(item) {
                continue;
            }
            let count = d
                .snapshot
                .and_then(|s| s.counts.get(key))
                .copied()
                .unwrap_or_default();
            if ly + 66 > y + h {
                break;
            }
            heading(c, x, ly + 8, w, "系列效果");
            c.label(
                Rect(x + 105, ly + 8, w - 105, 30),
                17,
                PALE,
                Right,
                &series.name,
            );
            ly += 38;
            let active = series.active(count).map(|b| b.0);
            let mut reserved = 28 * series.bonuses.len() as i32;
            for (min, bonus) in &series.bonuses {
                reserved -= 28;
                if ly + 28 > y + h {
                    break;
                }
                let is_met = active == Some(*min);
                let color = if is_met { LIME } else { DIM };
                c.label(Rect(x, ly, w - 48, 28), 18, color, Left, &bonus.name);
                c.label(
                    Rect(x + w - 48, ly, 48, 28),
                    17,
                    if is_met { MINT } else { PALE },
                    Right,
                    &format!("{count}/{min}"),
                );
                ly += 28;
                for text in Canvas::lines(&bonus.description, w, 17) {
                    if ly + 22 + reserved > y + h - 7 {
                        break;
                    }
                    c.label(
                        Rect(x, ly, w, 22),
                        17,
                        if is_met { WHITE } else { DIM },
                        Left,
                        text,
                    );
                    ly += 22;
                }
            }
        }
    }
}
pub(super) fn value(stats: &Stats, key: Stat) -> String {
    stats.get(&key).copied().unwrap_or_default().to_string()
}

pub(super) fn attack(c: &mut Canvas, stats: &Stats, offhand: Option<&Attribute>, r: Rect) -> i32 {
    attack_compare(c, stats, None, offhand, r)
}

pub(super) fn attack_compare(
    c: &mut Canvas,
    stats: &Stats,
    before: Option<&Stats>,
    offhand: Option<&Attribute>,
    Rect(x, y, w, h): Rect,
) -> i32 {
    let atk = stats.get(&Stat::Attack).copied().unwrap_or_default();
    let old_atk = before.map(|s| s.get(&Stat::Attack).copied().unwrap_or_default());
    diff_field(c, Rect(x, y, w, h), "攻击力", old_atk, atk, "");
    let aff = stats.get(&Stat::Affinity).copied().unwrap_or_default();
    let old_aff = before.map(|s| s.get(&Stat::Affinity).copied().unwrap_or_default());
    diff_field(c, Rect(x, y + h, w, h), "会心率", old_aff, aff, "%");
    let mut ly = y + 2 * h;
    let offhand = offhand.map(|a| (&a.stat, i32::from(a.amount)));
    for (key, n) in stats.iter().map(|(key, &n)| (key, n)).chain(offhand) {
        if n == 0 {
            continue;
        }
        let top = ly + (h - 22) / 2;
        match key {
            Stat::Element(e) => icons::element(c, *e, x, top, 22),
            Stat::Ailment(a) => icons::ailment(c, *a, x, top, 22),
            _ => continue,
        }
        let old = before.and_then(|s| s.get(key).copied());
        if let Some(old_val) = old.filter(|&o| o != n) {
            diff_field(
                c,
                Rect(x + 29, ly, w - 29, h),
                &stat_name(key),
                Some(old_val),
                n,
                "",
            );
        } else {
            let color = if n < 0 { RED } else { WHITE };
            field(
                c,
                Rect(x + 29, ly, w - 29, h),
                &stat_name(key),
                &n.to_string(),
                color,
            );
        }
        ly += h;
    }
    if ly == y + 2 * h {
        field(c, Rect(x, ly, w, h), "属性", "无", PALE);
        ly += h;
    }
    ly
}
