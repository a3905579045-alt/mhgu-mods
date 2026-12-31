use super::*;

impl Model {
    pub(super) fn appearances(&self, c: &mut Canvas, d: &Data) {
        let Some(save) = d.save() else { return };
        if self.view() != WeaponLook {
            self.armor_appearance(c, d, save);
            return;
        }
        let left = Rect(24, 74, 374, 570);
        let right = Rect(875, 74, 381, 570);
        panel(c, left);
        header(c, left, "武器外观", "");
        if let Some(gear) = self
            .box_item
            .or_else(|| self.worn(save))
            .and_then(|id| save.instances.get(&id))
        {
            self.icons.draw(
                c,
                Slot::Weapon,
                d.equipment(gear.id),
                Rect(48, 153, 55, 55),
                false,
            );
            c.label(
                Rect(119, 154, 253, 53),
                22,
                GOLD,
                Left,
                &format!("{} #{:02}", d.catalog.name(gear), gear.id),
            );
            field(
                c,
                Rect(49, 237, 327, 49),
                "当前",
                gear.weapon_appearance
                    .as_deref()
                    .map_or("显示本体", |key| d.catalog.equipment_name(key)),
                MINT,
            );
            let info = Rect(48, 316, 328, 134);
            well(c, info);
            heading(c, info.0 + 10, info.1 + 10, info.2 - 20, "外观说明");
            let mut iy = info.1 + 48;
            for line in Canvas::lines(
                "武器外观仅更改当前武器实例的模型与表现，不改变攻击力、孔位、客制或狩猎风格。",
                info.2 - 22,
                16,
            ) {
                if iy + 22 > info.1 + info.3 - 8 {
                    break;
                }
                c.label(Rect(info.0 + 12, iy, info.2 - 22, 22), 16, PALE, Left, line);
                iy += 22;
            }
        }
        self.list(c, d, right, "外观", List::Main);
        if let Some(row) = self.selected() {
            let banner = Rect(434, 92, 412, 74);
            c.gradient(banner, 0xd4141310, 0xd4221e16);
            c.fill(Rect(banner.0, banner.1, banner.2, 2), 0xb8c5a866);
            c.fill(Rect(banner.0, banner.1 + banner.3 - 2, banner.2, 2), 0xb8c5a866);
            marker(c, banner.0 + 14, banner.1 + banner.3 / 2, GOLD);
            marker(c, banner.0 + banner.2 - 14, banner.1 + banner.3 / 2, GOLD);
            c.label(Rect(454, 97, 372, 25), 16, GOLD, Center, "试穿预览");
            c.label(Rect(454, 122, 372, 38), 23, WHITE, Center, &row.label);
        }
    }

    fn armor_appearance(&self, c: &mut Canvas, d: &Data, save: &Save) {
        let focused = self.view() == Armor;
        let armor_row = self.parent(Armor);
        let browsing_sets = armor_row == 5;
        let browsing_presets = armor_row == 6;
        let menu = matches!(self.view(), ArmorMenu(_));
        let parts = if focused {
            &self.draft
        } else {
            self.fitting_parts(save)
        };
        let preset = self
            .fitting_preset()
            .or_else(|| self.matching_preset(save, parts))
            .and_then(|i| save.armor_presets.get(i));
        let left = Rect(24, 74, 352, 570);
        panel(c, left);
        let title = preset.map_or("当前搭配", |p| p.name.as_str());
        let trying = !focused && parts != &save.armor_appearances;
        header(c, left, title, if trying { "试穿" } else { "" });
        if trying {
            pill(c, Rect(298, 86, 62, 26), "试穿", MINT, 0xd0182b24, MINT);
        }
        let part_h = 72;
        for (i, &slot) in SLOTS[1..=5].iter().enumerate() {
            let y = 132 + i as i32 * part_h;
            let here = !browsing_sets && !browsing_presets && i == armor_row;
            let chosen = here && focused;
            if !menu {
                c.hits.add(Rect(36, y, 328, part_h - 1), Target::Row(i));
            }
            if chosen {
                active(c, Rect(36, y, 328, part_h - 1));
            } else if here {
                c.gradient(Rect(36, y, 328, part_h - 1), 0x70584c26, 0x2e282212);
                c.fill(Rect(36, y, 3, part_h - 1), GOLD);
            } else if i % 2 == 1 {
                c.fill(Rect(36, y, 328, part_h - 1), ROW_ALT);
            }
            let look = parts.get(&slot);
            // Only an explicit override gets the layered armor badge.
            let model = look.map(String::as_str).or_else(|| {
                let item = save.instances.get(save.outfit.equipped.get(&slot)?)?;
                Some(item.text(&Stat::Model).unwrap_or(&item.equipment))
            });
            let piece = model.and_then(|key| d.catalog.equipment.get(key));
            self.icons
                .draw(c, slot, piece, Rect(50, y + 14, 42, 42), chosen);
            let tint = if chosen {
                LIME
            } else if look.is_some() {
                MINT
            } else {
                WHITE
            };
            c.label(
                Rect(104, y + 9, 48, 26),
                16,
                if here { GOLD } else { PALE },
                Left,
                PARTS[i + 1],
            );
            if look.is_some() {
                pill(
                    c,
                    Rect(156, y + 10, 44, 22),
                    "幻化",
                    MINT,
                    0xc0152a24,
                    0x906ed6bc,
                );
            } else {
                c.label(Rect(156, y + 9, 48, 26), 14, DIM, Left, "本体");
            }
            c.label(
                Rect(104, y + 36, 248, 30),
                19,
                tint,
                Left,
                piece.map_or("—", |p| p.name.as_str()),
            );
            rule(c, 38, y + part_h - 1, 324);
        }
        // Row 5: Full-set layered armor quick picker (MHW style)
        let sets_y = 132 + 5 * part_h;
        let sets_row = Rect(36, sets_y, 328, 70);
        if !menu {
            c.hits.add(sets_row, Target::Row(5));
        }
        if browsing_sets && focused {
            active(c, sets_row);
        } else if browsing_sets {
            c.fill(sets_row, 0x665d5530);
            c.fill(Rect(36, sets_y, 3, 70), GOLD);
        }
        let sets_tint = if browsing_sets && focused { LIME } else { MINT };
        marker(c, 71, sets_y + 35, sets_tint);
        c.label(Rect(108, sets_y, 175, 70), 19, sets_tint, Left, "整套外观");
        c.label(Rect(283, sets_y, 68, 70), 16, PALE, Right, "快速套用");
        rule(c, 38, sets_y + 70, 324);

        // Row 6: Saved layered presets
        let preset_y = sets_y + 71;
        let preset_row = Rect(36, preset_y, 328, 70);
        if !menu {
            c.hits.add(preset_row, Target::Row(6));
        }
        if browsing_presets && focused {
            active(c, preset_row);
        } else if browsing_presets {
            c.fill(preset_row, 0x665d5530);
            c.fill(Rect(36, preset_y, 3, 70), GOLD);
        }
        let tint = if browsing_presets && focused {
            LIME
        } else {
            GOLD
        };
        marker(c, 71, preset_y + 35, tint);
        c.label(Rect(108, preset_y, 165, 70), 19, tint, Left, "幻化组合");
        c.label(
            Rect(275, preset_y, 74, 70),
            18,
            PALE,
            Right,
            &save.armor_presets.len().to_string(),
        );

        let options;
        let (rows, selected) = if focused {
            options = if browsing_sets {
                self.armor_sets(save, d.catalog)
            } else if browsing_presets {
                self.armor_presets(save)
            } else {
                self.armor_options(save, d.catalog)
            };
            let cursor = self
                .current
                .candidate
                .or_else(|| options.iter().position(|r| r.current))
                .unwrap_or_default()
                .min(options.len().saturating_sub(1));
            (&options, cursor)
        } else {
            (&self.rows, self.current.index)
        };
        let label = match self.view() {
            ArmorMenu(_) => "组合操作".into(),
            _ if browsing_sets => "整套外观".into(),
            _ if browsing_presets => "幻化组合".into(),
            _ => format!("{}外观", PARTS[armor_row.min(4) + 1]),
        };
        let first = selected / PAGE * PAGE;
        let count = rows.len().saturating_sub(first).clamp(1, PAGE);
        let right = Rect(900, 74, 356, 70 + count as i32 * 65);
        panel(c, right);
        header(c, right, &label, &page(selected, rows.len()));
        if !focused && rows.len() > PAGE {
            key_target(c, Rect(1162, 81, 78, 40), PAGE_KEYS);
        }
        if rows.is_empty() {
            c.label(
                Rect(920, 133, 316, 63),
                18,
                DIM,
                Center,
                if browsing_sets {
                    "暂无多件同组防具"
                } else {
                    "尚未保存组合"
                },
            );
        }
        for (j, row) in rows.iter().enumerate().skip(first).take(PAGE) {
            let y = 132 + (j - first) as i32 * 65;
            let focus = !focused && j == selected;
            c.hits.add(
                Rect(912, y, 330, 64),
                if menu {
                    Target::Row(j)
                } else {
                    Target::Secondary(j)
                },
            );
            if focus {
                active(c, Rect(912, y, 330, 64));
            } else if (j - first) % 2 == 1 {
                c.fill(Rect(912, y, 330, 64), ROW_ALT);
            }
            let color = if row.disabled {
                DIM
            } else if focus {
                LIME
            } else {
                WHITE
            };
            let mut x = 929;
            match &row.intent {
                Intent::Go(ArmorMenu(i)) => {
                    c.label(Rect(x, y, 36, 64), 17, GOLD, Left, &format!("{:02}", i + 1));
                    x += 40;
                }
                Intent::NameArmor if !menu => {
                    c.label(Rect(x, y, 36, 64), 23, GOLD, Left, "+");
                    x += 40;
                }
                Intent::Wear(looks) if !browsing_presets && !browsing_sets => {
                    let part = self.armor_slot();
                    if let Some(piece) = looks
                        .get(&part)
                        .and_then(|key| d.catalog.equipment.get(key))
                    {
                        self.icons
                            .draw(c, part, Some(piece), Rect(x, y + 13, 38, 38), focus);
                    } else {
                        let (x, y) = ((x + 19) as f32, (y + 32) as f32);
                        c.path(
                            &[[x - 5., y - 15.], [x - 13., y - 7.], [x - 5., y + 1.]],
                            GOLD,
                            2.,
                            false,
                        );
                        c.path(
                            &[
                                [x - 13., y - 7.],
                                [x + 4., y - 7.],
                                [x + 10., y - 4.],
                                [x + 12., y + 2.],
                                [x + 10., y + 8.],
                                [x + 4., y + 11.],
                                [x - 5., y + 11.],
                            ],
                            GOLD,
                            2.,
                            false,
                        );
                    }
                    x += 52;
                }
                _ => {}
            }
            let badge_w = if row.badge.is_empty() { 0 } else { 54 };
            c.label(
                Rect(x, y, 1196 - x - badge_w, 64),
                19,
                color,
                Left,
                &row.label,
            );
            if badge_w > 0 {
                c.label(
                    Rect(1196 - badge_w, y, badge_w, 64),
                    16,
                    PALE,
                    Right,
                    &row.badge,
                );
            }
            if row.current {
                let mid = (y + 32) as f32;
                c.path(
                    &[[1208., mid], [1214., mid + 6.], [1226., mid - 7.]],
                    MINT,
                    3.,
                    false,
                );
            }
            if j + 1 < first + count {
                rule(c, 914, y + 64, 326);
            }
        }
        if rows.len() > PAGE {
            scrollbar(
                c,
                Rect(right.0 + right.2 - 10, 132, 3, count as i32 * 65),
                first,
                PAGE,
                rows.len(),
            );
        }
    }
}
