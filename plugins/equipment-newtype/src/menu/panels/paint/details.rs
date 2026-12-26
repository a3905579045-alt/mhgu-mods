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

impl Panels {
    pub(super) fn skills(&self, c: &mut Canvas, d: &Data) {
        if d.snapshot.is_none() {
            return;
        }
        let Rect(x, y, w, h) = SKILLS;
        panel(c, SKILLS);
        header(c, SKILLS, "发动技能", "");
        let rows = &self.skill_rows;
        if rows.is_empty() {
            c.label(
                Rect(x + 16, y + 77, w - 32, 38),
                18,
                DIM,
                Center,
                "暂无发动技能",
            );
            return;
        }
        let inspecting = self.current.on_right;
        let show_sources = inspecting && self.current.sources;
        let part = match self.view() {
            Status | Equipment | Replace | Jewels | Slots if !inspecting => Some(self.part_index()),
            _ => None,
        };
        let focus = if inspecting || self.view() == Jewels {
            self.current.right_index
        } else {
            part.and_then(|index| rows.iter().position(|r| r.contributed_by(index)))
                .unwrap_or_default()
        };
        let mut heights = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let descriptions = Canvas::lines(&row.description, w - 46, 17).len().min(3);
            let sources = if i == focus && show_sources {
                Canvas::lines(&row.source, w - 46, 16).len().min(4)
            } else {
                0
            };
            heights.push(36 + 20 * descriptions as i32 + 20 * sources as i32);
        }
        let block = |i: usize| {
            heights[i]
                + if rows[i].series && (i == 0 || !rows[i - 1].series) {
                    31
                } else {
                    0
                }
        };
        let mut start = 0;
        let mut used = 0;
        for i in 0..=focus {
            used += block(i);
            while used > h - 75 && start < i {
                used -= block(start);
                start += 1;
            }
        }
        let mut y0 = y + 59;
        for (i, row) in rows.iter().enumerate().skip(start) {
            if y0 + block(i) > y + h - 9 {
                c.label(
                    Rect(x + 15, y + h - 33, w - 30, 29),
                    15,
                    GOLD,
                    Right,
                    &format!("{}/{}", focus + 1, rows.len()),
                );
                break;
            }
            if block(i) > heights[i] {
                heading(c, x + 16, y0, w - 32, "系列效果");
                y0 += 31;
            }
            let selected = inspecting && i == focus;
            if part.is_some_and(|n| row.contributed_by(n)) {
                marker(c, x + 12, y0 + 23, MINT);
            }
            let color = if !row.active {
                DIM
            } else if selected {
                LIME
            } else {
                WHITE
            };
            if selected {
                active(c, Rect(x + 12, y0, w - 24, heights[i]));
            }
            if self.pane_labels().is_some() {
                c.hits
                    .add(Rect(x + 12, y0, w - 24, heights[i]), Target::Secondary(i));
            }
            let gap = if row.series || row.changed { 112 } else { 72 };
            c.label(
                Rect(x + 23, y0 + 3, w - 46 - gap, 30),
                19,
                color,
                Left,
                &row.title,
            );
            c.label(
                Rect(x + w - 22 - gap, y0 + 3, gap, 30),
                17,
                if row.changed && row.active {
                    MINT
                } else {
                    color
                },
                Right,
                &row.value,
            );
            let mut ly = y0 + 31;
            for line in Canvas::lines(&row.description, w - 46, 17)
                .into_iter()
                .take(3)
            {
                c.label(
                    Rect(x + 23, ly, w - 46, 20),
                    17,
                    if row.active { WHITE } else { DIM },
                    Left,
                    line,
                );
                ly += 20;
            }
            if selected && show_sources {
                for line in Canvas::lines(&row.source, w - 46, 16).into_iter().take(4) {
                    c.label(Rect(x + 23, ly, w - 46, 20), 16, MINT, Left, line);
                    ly += 20;
                }
            }
            y0 += heights[i];
            rule(c, x + 15, y0, w - 30);
        }
    }

    pub(super) fn equipment(&self, c: &mut Canvas, d: &Data) {
        let Some(save) = d.save() else {
            return;
        };
        let Rect(x, y, w, _) = LEFT_BOX;
        let part = self.part_index();
        let socket = match self.selected().map(|r| &r.intent) {
            Some(Intent::Hole(n)) => Some(*n),
            _ if self.view() == Jewels => Some(self.socket),
            _ => None,
        };
        panel(c, LEFT_BOX);
        for (i, slot) in SLOTS.iter().enumerate() {
            let y = y + 5 + i as i32 * CELL;
            let selected = i == part && (self.view() != Status || !self.current.on_right);
            let selectable = self.view() == Equipment
                || self.view() == Status && save.outfit.equipped.contains_key(slot);
            let focused = selectable && selected && !self.current.on_right;
            if selectable {
                c.hits.add(Rect(x + 10, y, w - 20, CELL), Target::Row(i));
            }
            if focused {
                active(c, Rect(x + 10, y, w - 20, CELL));
            } else if selected {
                c.fill(Rect(x + 10, y, w - 20, CELL), 0x554c4728);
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
                rule(c, x + 12, y + CELL, w - 24);
                continue;
            };
            let Some(gear) = save.instances.get(&id) else {
                continue;
            };
            let mut name = equipment_name(d.catalog, &gear.equipment).to_string();
            let mut title = Rect(x + 82, y, w - 146, CELL);
            if *slot == Slot::Weapon {
                name.push_str(&format!(" #{id:02}"));
                if let Some(style) = d.session.snapshot().and_then(styles::equipped_name) {
                    title = Rect(x + 82, y + 7, w - 146, 36);
                    c.label(Rect(x + 82, y + 42, w - 146, 29), 17, GOLD, Left, &style);
                }
            }
            c.label(title, 20, if selected { LIME } else { WHITE }, Left, &name);
            if let Some(p) = d.panel(id) {
                let mut positions = sockets(p);
                for j in 0..3 {
                    let sy = y + j * 25 + 15;
                    let r = Rect(x + w - 60, sy - 12, 42, 24);
                    let Some((n, cap)) = positions.next() else {
                        c.label(r, 16, DIM, Center, "—");
                        continue;
                    };
                    if selected && self.view() == Slots {
                        c.hits.add(r, Target::Row(j as usize));
                    }
                    if selected && Some(n) == socket {
                        c.fill(r, 0xff4b4823);
                        c.border(r, self.row_tint(), 2.);
                    } else {
                        c.fill(r, 0xd90e0c08);
                    }
                    let stone = gear.sockets.get(&n).and_then(|k| d.jewel(k));
                    icons::jewel(c, x + w - 39, sy, 30, Some(cap), stone);
                }
            }
            rule(c, x + 12, y + CELL, w - 24);
        }
        if self.view() == Status && self.current.on_right {
            self.status(c, d);
            return;
        }
        let id = if self.view() == Replace {
            self.selected().and_then(|r| r.gear)
        } else {
            self.worn(save)
        };
        if let Some(id) = id {
            self.detail(c, d, id, socket, DETAIL);
        }
        match self.view() {
            Actions | Jewels => self.popover(c, d, part),
            Replace => self.list(
                c,
                d,
                Rect(354, 74, 292, 570),
                "更换装备",
                &self.rows,
                self.current.index,
                List::Main,
            ),
            _ => {}
        }
    }
    pub(super) fn popover(&self, c: &mut Canvas, d: &Data, anchor: usize) {
        let rows = &self.rows;
        let first = self.current.index / PAGE * PAGE;
        let count = (rows.len().saturating_sub(first)).clamp(1, PAGE);
        let paged = rows.len() > PAGE;
        let h = if self.view() == Jewels { 54 } else { 50 };
        let height = h * count as i32 + 20 + if paged { 33 } else { 0 };
        let x = 354;
        let y = (LEFT_BOX.1 + 5 + anchor as i32 * CELL).min(644 - height);
        let w = 292;
        panel(c, Rect(x, y, w, height));
        if rows.is_empty() {
            c.label(
                Rect(x + 17, y + 11, w - 34, h),
                18,
                PALE,
                Center,
                "暂无可用珠子",
            );
        }
        for (i, row) in rows.iter().enumerate().skip(first).take(PAGE) {
            let yy = y + 10 + (i - first) as i32 * h;
            c.hits.add(Rect(x + 10, yy, w - 20, h), Target::Row(i));
            let selected = i == self.current.index;
            if selected {
                self.row_highlight(c, Rect(x + 10, yy, w - 20, h));
            }
            let color = if selected { self.row_tint() } else { WHITE };
            if let Some(j) = row.jewel.as_ref().and_then(|k| d.jewel(k)) {
                icons::jewel(c, x + 38, yy + h / 2, 57, None, Some(j));
                c.label(Rect(x + 63, yy, 82, h), 18, color, Left, &row.label);
                c.label(Rect(x + 150, yy, w - 170, h), 16, color, Right, &row.badge);
                if row.current {
                    c.fill(Rect(x + 11, yy + 5, 3, h - 10), MINT);
                }
            } else {
                c.label(Rect(x + 26, yy, w - 52, h), 19, color, Left, &row.label);
            }
            rule(c, x + 14, yy + h, w - 28);
        }
        if paged {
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

    pub(super) fn detail(&self, c: &mut Canvas, d: &Data, id: Id, socket: Option<u16>, r: Rect) {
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
        let mut title = def.name.clone();
        if weapon {
            title.push_str(&format!(" #{id:02}"));
        }
        panel(c, r);
        let category = self.equipment_details.then(|| Category::of(def).label());
        header(
            c,
            r,
            category.as_deref().unwrap_or("装备详情"),
            &armor_badge(gear),
        );
        c.label(Rect(x + 16, y + 57, w - 32, 35), 22, WHITE, Left, &title);
        let x = x + 17;
        let w = w - 34;
        let mut ly = y + 94;
        if weapon {
            let offhand = p.weapon.as_ref().and_then(|weapon| weapon.offhand.as_ref());
            ly = attack(c, &p.stats, offhand, Rect(x, ly, w, 30));
            if let Some(s) = d
                .snapshot
                .filter(|s| s.outfit.equipped.get(&Slot::Weapon) == Some(&id))
            {
                ly = sharpness(c, s, x, ly, w, 31);
                ly = self.weapon_summary(
                    c,
                    s,
                    equipment_newtype_api::panel::DETAIL,
                    Rect(x, ly, w, 30),
                );
            }
        } else if let Some(n) = p.stats.get(&Stat::Defense) {
            field(c, Rect(x, ly, w, 32), "防御力", &n.to_string(), WHITE);
            ly += 34;
        }
        let mut skills = Vec::new();
        add_piece_skills(&mut skills, &p.stats, None);
        let mut holes = sockets(p).peekable();
        if holes.peek().is_some() {
            heading(c, x, ly + 11, w, "镶嵌槽");
            ly += 47;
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
                let yy = ly + (i / 3) as i32 * 57;
                if yy + 54 > y + h {
                    break;
                }
                let r = Rect(xx, yy, space, 53);
                if self.view() == Slots {
                    c.hits.add(r, Target::Row(i));
                }
                if socket == Some(number) {
                    c.fill(r, 0xff524e20);
                    c.border(r, self.row_tint(), 2.);
                } else {
                    c.fill(r, 0xb10e0c08);
                }
                icons::jewel(c, xx + space / 2, yy + 26, 59, Some(cap), stone);
            }
            for i in count..3 {
                let r = Rect(x + i * (space + 8), ly, space, 53);
                c.fill(r, 0xa70e0b08);
                c.label(r, 19, DIM, Center, "—");
            }
            ly += ((count + 2) / 3) * 57 + 6;
        }
        if !skills.is_empty() {
            heading(c, x, ly, w, "装备技能");
            ly += 31;
            for row in skills {
                if ly + 27 > y + h - 9 {
                    break;
                }
                let label = format!("{} +{}", skill_name(d.catalog, row.key), row.points);
                let split = if row.origins.len() > 1 {
                    w * 55 / 100
                } else {
                    w * 3 / 5
                };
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
            for (min, bonus) in &series.bonuses {
                if ly + 68 > y + h - 9 {
                    break;
                }
                let is_met = count >= *min;
                let color = if is_met { LIME } else { DIM };
                heading(c, x, ly + 8, w, "系列效果");
                c.label(
                    Rect(x + w / 2, ly + 8, w / 2, 30),
                    17,
                    if is_met { MINT } else { PALE },
                    Right,
                    &format!("{} {count}/{min}", series.name),
                );
                ly += 38;
                c.label(Rect(x, ly, w, 28), 18, color, Left, &bonus.name);
                ly += 28;
                for text in Canvas::lines(&bonus.description, w, 17) {
                    if ly + 22 > y + h - 7 {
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

pub(super) fn attack(
    c: &mut Canvas,
    stats: &Stats,
    offhand: Option<&(Stat, i16)>,
    Rect(x, y, w, h): Rect,
) -> i32 {
    field(
        c,
        Rect(x, y, w, h),
        "攻击力",
        &value(stats, Stat::Attack),
        WHITE,
    );
    field(
        c,
        Rect(x, y + h, w, h),
        "会心率",
        &format!("{}%", value(stats, Stat::Affinity)),
        WHITE,
    );
    let mut ly = y + 2 * h;
    let offhand = offhand.map(|(key, n)| (key, i32::from(*n)));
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
        let color = if n < 0 { RED } else { WHITE };
        field(
            c,
            Rect(x + 29, ly, w - 29, h),
            &stat_name(key),
            &n.to_string(),
            color,
        );
        ly += h;
    }
    if ly == y + 2 * h {
        field(c, Rect(x, ly, w, h), "属性", "无", PALE);
        ly += h;
    }
    ly
}

pub(super) fn sharpness(c: &mut Canvas, s: &Snapshot, x: i32, y: i32, w: i32, h: i32) -> i32 {
    if !s.weapon_features.contains_key("melee:sharpness") {
        return y;
    }
    if !sharpness_bar(c, &s.weapon, s, Rect(x + 91, y, w - 91, h)) {
        return y;
    }
    c.label(Rect(x, y, 84, h), 19, PALE, Left, "锋利度");
    y + h
}

pub(super) fn sharpness_bar(
    c: &mut Canvas,
    weapon: &equipment_newtype_core::weapon::Weapon,
    s: &Snapshot,
    Rect(x, y, width, h): Rect,
) -> bool {
    let ends = if weapon.ends[6] != 0 {
        weapon.ends
    } else if let Some(curve) = host::sharpness(weapon.curve) {
        curve
    } else {
        return false;
    };
    let extra = if s.native_skills.contains(&83) {
        2
    } else if s.native_skills.contains(&84) {
        1
    } else {
        0
    };
    let limit = 150 + 25 * u32::from(weapon.level.saturating_add(extra).min(12));
    let colors = [
        0xffc44339, 0xffe88d34, 0xffe7cf39, 0xff77b33a, 0xff3068dc, 0xfff7f5e6, 0xffac69c4,
    ];
    let top = y + (h - 13) / 2;
    c.fill(Rect(x - 2, top - 2, width + 4, 17), 0xf10a0906);
    let mut prev = 0;
    for (i, end) in ends.into_iter().enumerate() {
        let next = width * u32::from(end).min(limit) as i32 / 450;
        c.fill(Rect(x + prev, top, next - prev, 13), colors[i]);
        prev = next;
    }
    true
}
