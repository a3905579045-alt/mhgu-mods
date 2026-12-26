use super::*;

impl Panels {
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
        if let Some(gear) = self.worn(save).and_then(|id| save.instances.get(&id)) {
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
                &format!(
                    "{} #{:02}",
                    equipment_name(d.catalog, &gear.equipment),
                    gear.id
                ),
            );
            field(
                c,
                Rect(49, 237, 327, 49),
                "当前",
                appearance_name(d.catalog, gear.weapon_appearance.as_ref()),
                MINT,
            );
        }
        self.list(
            c,
            d,
            right,
            "外观",
            &self.rows,
            self.current.index,
            List::Main,
        );
        if let Some(row) = self.selected() {
            c.fill(Rect(441, 95, 390, 71), 0xbf120e0a);
            c.label(Rect(441, 98, 390, 25), 16, GOLD, Center, "试穿预览");
            c.label(Rect(441, 123, 390, 38), 23, WHITE, Center, &row.label);
        }
    }

    fn armor_appearance(&self, c: &mut Canvas, d: &Data, save: &Save) {
        let focused = self.view() == Armor;
        let browsing = self.parent(Armor) == 5;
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
        let left = Rect(24, 74, 352, 530);
        panel(c, left);
        let title = preset.map_or("当前搭配", |p| p.name.as_str());
        header(
            c,
            left,
            title,
            if parts != &save.armor_appearances {
                "试穿"
            } else {
                ""
            },
        );
        for (i, &slot) in SLOTS[1..=5].iter().enumerate() {
            let y = 132 + i as i32 * 77;
            let here = !browsing && i == self.parent(Armor);
            let chosen = here && focused;
            if !menu {
                c.hits.add(Rect(36, y, 328, 76), Target::Row(i));
            }
            if chosen {
                active(c, Rect(36, y, 328, 76));
            } else if here {
                c.fill(Rect(36, y, 328, 76), 0x665d5530);
                c.fill(Rect(36, y, 3, 76), GOLD);
            }
            let look = parts.get(&slot);
            let piece = look
                .and_then(|key| d.catalog.equipment.get(key))
                .or_else(|| d.worn(slot));
            self.icons
                .draw(c, slot, piece, Rect(50, y + 16, 44, 44), chosen);
            let tint = if chosen {
                LIME
            } else if look.is_some() {
                MINT
            } else {
                WHITE
            };
            c.label(
                Rect(110, y, 50, 76),
                17,
                if here { GOLD } else { PALE },
                Left,
                PARTS[i + 1],
            );
            c.label(
                Rect(165, y, 184, 76),
                19,
                tint,
                Left,
                piece.map_or("—", |p| p.name.as_str()),
            );
            rule(c, 38, y + 76, 324);
        }
        let preset_row = Rect(36, 517, 328, 76);
        if !menu {
            c.hits.add(preset_row, Target::Row(5));
        }
        if browsing && focused {
            active(c, preset_row);
        } else if browsing {
            c.fill(preset_row, 0x665d5530);
            c.fill(Rect(36, 517, 3, 76), GOLD);
        }
        let tint = if browsing && focused { LIME } else { GOLD };
        marker(c, 72, 555, tint);
        c.label(Rect(110, 517, 165, 76), 20, tint, Left, "幻化组合");
        c.label(
            Rect(275, 517, 74, 76),
            18,
            PALE,
            Right,
            &save.armor_presets.len().to_string(),
        );

        let options;
        let (rows, selected) = if focused {
            options = if browsing {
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
            _ if browsing => "幻化组合".into(),
            _ => format!("{}外观", PARTS[self.parent(Armor) + 1]),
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
            c.label(Rect(920, 133, 316, 63), 18, DIM, Center, "尚未保存组合");
        }
        for (j, row) in rows.iter().enumerate().skip(first).take(PAGE) {
            let y = 132 + (j - first) as i32 * 65;
            let focus = !focused && j == selected;
            c.hits.add(
                Rect(912, y, 332, 64),
                if menu {
                    Target::Row(j)
                } else {
                    Target::Secondary(j)
                },
            );
            if focus {
                active(c, Rect(912, y, 332, 64));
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
                Intent::Wear(looks) if !browsing => {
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
            c.label(Rect(x, y, 1196 - x, 64), 19, color, Left, &row.label);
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
                rule(c, 914, y + 64, 328);
            }
        }
    }
}
