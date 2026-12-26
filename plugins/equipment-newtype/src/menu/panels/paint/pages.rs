use super::*;
use details::{sharpness, value};
use equipment_newtype_core::view::Row;

pub(super) fn help(c: &mut Canvas) {
    let rect = Rect(228, 74, 824, 570);
    panel(c, rect);
    header(c, rect, "操作说明", "Newtype");
    let lines = include_str!("../../../manual.txt").lines();
    let height = (500 / lines.clone().count().max(1) as i32).min(45);
    for (i, line) in lines.enumerate() {
        let (topic, hint) = line.split_once('\t').unwrap_or(("", line));
        let y = 133 + i as i32 * height;
        c.label(Rect(253, y, 156, height), 20, GOLD, Left, topic);
        c.label(Rect(409, y, 617, height), 20, WHITE, Left, hint);
        rule(c, 253, y + height - 1, 773);
    }
}

fn summary(c: &mut Canvas, stats: &Stats, x: i32, y: i32, w: i32, h: i32) {
    for (i, stat) in [Stat::Attack, Stat::Affinity, Stat::Defense]
        .into_iter()
        .enumerate()
    {
        let suffix = if stat == Stat::Affinity { "%" } else { "" };
        field(
            c,
            Rect(x, y + i as i32 * h, w, h),
            &stat_name(&stat),
            &format!("{}{suffix}", value(stats, stat)),
            WHITE,
        );
    }
}

impl Panels {
    pub(super) fn presets(&self, c: &mut Canvas, d: &Data) {
        let Some(save) = d.save() else { return };
        let recording = self.view() == Record;
        let index = self.parent(Sets);
        let set = if recording {
            None
        } else {
            save.loadouts.get(index)
        };
        if recording {
            panel(c, LEFT_BOX);
            header(c, LEFT_BOX, "登记当前配装", "");
            let row = Rect(39, 140, 288, 66);
            c.hits.add(row, Target::Row(0));
            self.row_highlight(c, row);
            c.label(
                Rect(56, 140, 250, 66),
                22,
                self.row_tint(),
                Left,
                &self.name,
            );
        } else {
            if self.view() == SetMenu {
                let entries: Vec<_> = save
                    .loadouts
                    .iter()
                    .map(|p| Entry {
                        gear: p.outfit.equipped.get(&Slot::Weapon).copied(),
                        ..Entry::new(&p.name, Intent::None)
                    })
                    .collect();
                self.list(c, d, LEFT_BOX, "装备组合", &entries, index, List::Context);
                self.popover(c, d, index % PAGE);
            } else {
                self.list(c, d, LEFT_BOX, "装备组合", &self.rows, index, List::Main);
            }
        }
        let Some(s) = d.snapshot else {
            return;
        };
        let Rect(x, y, w, _) = DETAIL;
        panel(c, DETAIL);
        header(c, DETAIL, "装备与镶嵌", "");
        let mut ly = y + 54;
        for (i, part) in SLOTS.iter().enumerate() {
            let id = s.outfit.equipped.get(part);
            let item = id.and_then(|id| save.instances.get(id));
            if self.shows_source(i) {
                marker(c, x + 8, ly + 20, MINT);
            }
            c.label(Rect(x + 17, ly, 42, 40), 16, GOLD, Left, PARTS[i]);
            if let (Some(gear), Some(&id)) = (item, id) {
                let name = equipment_name(d.catalog, &gear.equipment);
                let label = if i == 0 {
                    format!("{name} #{id:02}")
                } else {
                    name.into()
                };
                let n = d.panel(id).map_or(0, |p| sockets(p).count().min(3)) as i32;
                c.label(
                    Rect(x + 60, ly, w - 77 - n * 24, 40),
                    17,
                    WHITE,
                    Left,
                    &label,
                );
                if let Some(p) = d.panel(id) {
                    let gems = set
                        .and_then(|preset| preset.sockets.get(&id))
                        .unwrap_or(&gear.sockets);
                    for (j, (hole, cap)) in sockets(p).take(3).enumerate() {
                        icons::jewel(
                            c,
                            x + w - 23 - (n - 1 - j as i32) * 24,
                            ly + 20,
                            26,
                            Some(cap),
                            gems.get(&hole).and_then(|key| d.jewel(key)),
                        );
                    }
                }
            } else {
                c.label(Rect(x + 62, ly, 54, 40), 17, DIM, Left, "—");
            }
            ly += 40;
            rule(c, x + 15, ly, w - 30);
        }
        heading(c, x + 15, ly + 8, w - 30, "能力值");
        ly += 42;
        summary(c, &s.stats, x + 15, ly, w - 30, 33);
        ly += 99;
        ly = sharpness(c, s, x + 15, ly, w - 30, 39);
        if let Some(message) = &self.problem {
            c.label(
                Rect(x + 14, ly + 4, w - 28, 37),
                17,
                RED,
                Left,
                error_text(message),
            );
        }
    }

    pub(super) fn systems(&self, c: &mut Canvas, d: &Data) {
        self.list(
            c,
            d,
            LEFT_BOX,
            "切换装备系统",
            &self.rows,
            self.current.index,
            List::Main,
        );
        if let Some(stats) = d.live.as_ref().filter(|_| self.native.is_some()) {
            if self.stats {
                return;
            }
            let r = Rect(865, 74, 391, 292);
            panel(c, r);
            header(c, r, "切换预览", "Classic");
            c.label(
                Rect(887, 138, 347, 42),
                23,
                WHITE,
                Left,
                self.native_weapon(),
            );
            summary(c, stats, 887, 186, 347, 31);
        } else if let Some(s) = d.snapshot.filter(|_| self.current.index == 1) {
            panel(c, DETAIL);
            header(c, DETAIL, "Newtype", "");
            for (i, part) in SLOTS.iter().enumerate() {
                let name = s
                    .outfit
                    .equipped
                    .get(part)
                    .and_then(|id| d.save()?.instances.get(id))
                    .map(|gear| &gear.equipment)
                    .or_else(|| d.catalog.starter.get(part));
                let y = 141 + i as i32 * 53;
                if self.shows_source(i) {
                    marker(c, 669, y + 24, MINT);
                }
                c.label(Rect(678, y, 51, 49), 18, GOLD, Left, PARTS[i]);
                c.label(
                    Rect(740, y, 181, 49),
                    18,
                    WHITE,
                    Right,
                    name.map_or("—", |k| equipment_name(d.catalog, k)),
                );
                rule(c, 675, y + 50, 244);
            }
            summary(c, &s.stats, 675, 523, 244, 33);
            self.skills(c, d);
        }
    }

    pub(in crate::menu::panels) fn changes(
        &self,
        session: &Session,
        catalog: &Catalog,
    ) -> Vec<Row> {
        let Some((id, next)) = self.preview.as_ref().and_then(Preview::item) else {
            return Vec::new();
        };
        let old = session
            .saved()
            .and_then(|s| s.instances.get(&id))
            .and_then(|i| catalog.panel(i).ok());
        let mut rows = if let Some(old) = &old {
            crate::features::compare(
                weapon_kind(session, catalog, id),
                catalog,
                &old.features,
                &next.features,
            )
        } else {
            Vec::new()
        };
        for (stat, &n) in &next.stats {
            let previous = old
                .as_ref()
                .and_then(|o| o.stats.get(stat))
                .copied()
                .unwrap_or_default();
            if previous != n {
                let label = match stat {
                    Stat::Skill(id) => skill_name(catalog, id).into(),
                    _ => stat_name(stat),
                };
                rows.push(if old.is_some() {
                    Row::change(label, previous, n)
                } else {
                    Row::Text(format!("{label}  {n}"))
                });
            }
        }
        // Removing a modifier can remove its stat entirely (e.g. a skill).
        if let Some(old) = &old {
            for (stat, &previous) in &old.stats {
                if previous != 0 && !next.stats.contains_key(stat) {
                    let label = match stat {
                        Stat::Skill(id) => skill_name(catalog, id).into(),
                        _ => stat_name(stat),
                    };
                    rows.push(Row::change(label, previous, 0));
                }
            }
        }
        rows
    }
}
