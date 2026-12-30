use super::*;
use details::value;

pub(super) fn help(c: &mut Canvas) {
    let rect = Rect(24, 74, 1232, 570);
    panel(c, rect);
    header(c, rect, "操作说明", "Newtype 猎人指南");
    let entries: Vec<(&str, &str)> = include_str!("../../../manual.txt")
        .lines()
        .map(|line| line.split_once('\t').unwrap_or(("", line)))
        .collect();
    let split = entries.len().div_ceil(2);
    let col_w = 582;
    let row_h = (488 / split.max(1) as i32).clamp(28, 38);
    let font = 15;
    for (col, slice) in [&entries[..split], &entries[split..]].into_iter().enumerate() {
        let cx = 44 + col as i32 * (col_w + 28);
        if col == 1 {
            c.fill(Rect(cx - 14, 134, 1, 492), HAIR);
        }
        for (i, &(topic, hint)) in slice.iter().enumerate() {
            let y = 136 + i as i32 * row_h;
            if i % 2 == 1 {
                c.fill(Rect(cx - 4, y, col_w + 8, row_h - 1), ROW_ALT);
            }
            pill(
                c,
                Rect(cx, y + (row_h - 24) / 2, 92, 24),
                topic,
                GOLD,
                0xd018150f,
                0x809a8252,
            );
            c.label(
                Rect(cx + 100, y, col_w - 102, row_h),
                font,
                WHITE,
                Left,
                hint,
            );
            rule(c, cx, y + row_h - 1, col_w);
        }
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
            heading(c, 40, 134, 286, "名称设置");
            let row = Rect(39, 170, 288, 62);
            c.hits.add(row, Target::Row(0));
            self.row_highlight(c, row);
            c.label(
                Rect(54, 170, 212, 62),
                21,
                self.row_tint(),
                Left,
                &self.name,
            );
            let used = self.name.encode_utf16().count();
            c.label(
                Rect(268, 170, 50, 62),
                15,
                if used > usize::from(NAME_LIMIT) {
                    RED
                } else {
                    MINT
                },
                Right,
                &format!("{used}/{NAME_LIMIT}"),
            );
            let rename_btn = Rect(39, 240, 288, 34);
            c.hits.add(rename_btn, Target::Button(Y));
            pill(c, rename_btn, "Y  修改名称", GOLD, WELL, WELL_BORDER);

            // Summary of what this preset captures.
            heading(c, 40, 294, 286, "登记内容");
            let equipped_n = save.outfit.equipped.len();
            let jewels_n: usize = save
                .outfit
                .equipped
                .values()
                .filter_map(|id| save.instances.get(id))
                .map(|it| it.sockets.len())
                .sum();
            let style_name = d
                .snapshot
                .and_then(styles::equipped_name)
                .unwrap_or_else(|| "—".into());
            field(
                c,
                Rect(40, 330, 286, 34),
                "已穿戴装备",
                &format!("{equipped_n} 件"),
                WHITE,
            );
            field(
                c,
                Rect(40, 366, 286, 34),
                "已镶装饰品",
                &format!("{jewels_n} 颗"),
                MINT,
            );
            field(c, Rect(40, 402, 286, 34), "狩猎风格", &style_name, GOLD);
            well(c, Rect(39, 450, 288, 72));
            for (i, line) in Canvas::lines(
                "组合仅保存装备实例、孔位珠子、风格与狩技，不保存防具幻化或武器外观。",
                266,
                15,
            )
            .into_iter()
            .take(3)
            .enumerate()
            {
                c.label(Rect(50, 458 + i as i32 * 20, 266, 20), 15, PALE, Left, line);
            }
            let commit_btn = Rect(39, 542, 288, 52);
            c.hits.add(commit_btn, Target::Button(A));
            active(c, commit_btn);
            draw_key(c, 58, 554, A, false);
            c.label(Rect(92, 542, 212, 52), 20, LIME, Center, "确认登记组合");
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
                self.list(c, d, LEFT_BOX, "装备组合", List::Context(&entries, index));
                self.popover(c, d, index % PAGE);
            } else {
                self.list(c, d, LEFT_BOX, "装备组合", List::Main);
            }
        }
        let Some(s) = d.snapshot else {
            return;
        };
        let Rect(x, y, w, _) = DETAIL;
        panel(c, DETAIL);
        let style_tag = styles::equipped_name(s).unwrap_or_default();
        header(c, DETAIL, "装备与镶嵌", &style_tag);
        let mut ly = y + 54;
        for (i, part) in SLOTS.iter().enumerate() {
            let id = s.outfit.equipped.get(part);
            let item = id.and_then(|id| save.instances.get(id));
            if i % 2 == 1 {
                c.fill(Rect(x + 12, ly, w - 24, 40), ROW_ALT);
            }
            if self.shows_source(i) {
                marker(c, x + 8, ly + 20, MINT);
            }
            let piece = item.and_then(|gear| d.catalog.definition(gear).ok());
            self.icons
                .draw(c, *part, piece, Rect(x + 16, ly + 7, 26, 26), false);
            if let (Some(gear), Some(&id)) = (item, id) {
                let name = equipment_name(d.catalog, &gear.equipment);
                let label = if i == 0 {
                    format!("{name} #{id:02}")
                } else {
                    name.into()
                };
                let n = d.panel(id).map_or(0, |p| sockets(p).count().min(3)) as i32;
                c.label(
                    Rect(x + 48, ly, w - 64 - n * 24, 40),
                    17,
                    WHITE,
                    Left,
                    &label,
                );
                if let Some(p) = d.panel(id) {
                    let gems = match set {
                        Some(preset) => preset.sockets.get(&id),
                        None => Some(&gear.sockets),
                    };
                    for (j, (hole, cap)) in sockets(p).take(3).enumerate() {
                        let jewel = gems
                            .and_then(|row| row.get(&hole))
                            .and_then(|key| d.jewel(key))
                            .filter(|jewel| {
                                piece.is_some_and(|def| def.accepts_jewel(hole, cap, jewel))
                            });
                        icons::socket(
                            c,
                            x + w - 23 - (n - 1 - j as i32) * 24,
                            ly + 20,
                            26,
                            cap,
                            jewel,
                        );
                    }
                }
            } else {
                c.label(Rect(x + 48, ly, 84, 40), 17, DIM, Left, PARTS[i]);
            }
            ly += 40;
            rule(c, x + 15, ly, w - 30);
        }
        heading(c, x + 15, ly + 8, w - 30, "能力值");
        ly += 42;
        summary(c, &s.stats, x + 15, ly, w - 30, 33);
        ly += 99;
        ly = sharpness::draw(c, s, Rect(x + 15, ly, w - 30, 39));
        if let Some(message) = &self.problem {
            let err_r = Rect(x + 14, ly + 4, w - 28, 36);
            c.fill(err_r, 0xc82a100c);
            c.border(err_r, RED, 1.);
            c.label(Rect(x + 20, ly + 4, w - 40, 36), 16, RED, Center, message);
        }
    }

    pub(super) fn systems(&self, c: &mut Canvas, d: &Data) {
        self.list(c, d, LEFT_BOX, "切换装备系统", List::Main);
        // Helpful MHW system overview card filling the lower portion of the left panel.
        let card = Rect(LEFT_BOX.0 + 14, 304, LEFT_BOX.2 - 28, 322);
        well(c, card);
        heading(c, card.0 + 10, card.1 + 10, card.2 - 20, "系统说明");
        let mut sy = card.1 + 48;
        for (tag, tint, body) in [
            ("共用数据", GOLD, "角色进度、HR、金钱与普通道具箱素材在两套系统间实时共用。"),
            ("独立装备", MINT, "装备箱、装饰品、防具幻化、武器外观、风格狩技与组合独立保存。"),
            ("随时切换", PALE, "在村庄或准备出发前的集会所可随时切换，不丢失另一套配装。"),
        ] {
            pill(c, Rect(card.0 + 10, sy, 86, 22), tag, tint, 0xd016140e, 0x809a8252);
            sy += 26;
            for line in Canvas::lines(body, card.2 - 22, 15) {
                if sy + 20 > card.1 + card.3 - 8 {
                    break;
                }
                c.label(Rect(card.0 + 12, sy, card.2 - 22, 20), 15, PALE, Left, line);
                sy += 20;
            }
            sy += 8;
        }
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
                let name = s.definitions.get(part);
                let y = 141 + i as i32 * 53;
                if i % 2 == 1 {
                    c.fill(Rect(671, y, 252, 50), ROW_ALT);
                }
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
}
