use super::*;
use details::{attack, sharpness, value};

impl Panels {
    pub(super) fn status(&self, c: &mut Canvas, d: &Data) {
        let Some(s) = d.snapshot else {
            return;
        };
        let stats = d.live.as_ref().unwrap_or(&s.stats);
        let mut ly = DETAIL.1 + 54;
        let x = DETAIL.0 + 17;
        let w = DETAIL.2 - 34;
        panel(c, DETAIL);
        header(c, DETAIL, "能力与外观", "");
        ly = attack(c, stats, x, ly, w, 31);
        ly = sharpness(c, s, x, ly, w, 32);
        ly = self.weapon_summary(
            c,
            s,
            equipment_newtype_api::panel::STATUS,
            Rect(x, ly, w, 30),
        );
        field(
            c,
            Rect(x, ly, w, 32),
            "防御力",
            &value(stats, Stat::Defense),
            WHITE,
        );
        ly += 42;
        heading(c, x, ly, w, "武器外观");
        ly += 31;
        c.label(
            Rect(x, ly, w, 29),
            18,
            WHITE,
            Left,
            appearance_name(d.catalog, s.appearances.get(&Slot::Weapon)),
        );
        ly += 36;
        heading(c, x, ly, w, "防具幻化");
        ly += 31;
        for i in 1..=5 {
            c.label(Rect(x, ly, 65, 30), 17, PALE, Left, PARTS[i]);
            c.label(
                Rect(x + 66, ly, w - 66, 30),
                18,
                WHITE,
                Right,
                appearance_name(d.catalog, s.appearances.get(&SLOTS[i])),
            );
            ly += 30;
            rule(c, x, ly, w);
        }
    }

    pub(super) fn abilities(&self, c: &mut Canvas, d: &Data) {
        let Some(stats) = d.live.as_ref().or_else(|| d.snapshot.map(|s| &s.stats)) else {
            return;
        };
        let wide = self.native.is_some()
            || matches!(
                self.view(),
                Forge | Workshop(..) | Modify(..) | Craft(_) | ForgeArmor | Tree(_) | Traits(_)
            );
        match self.view() {
            Equipment | Status | Slots => self.equipment(c, d),
            Jewels | Replace => self.list(
                c,
                d,
                LEFT_BOX,
                if self.view() == Jewels {
                    "装饰品"
                } else {
                    "更换装备"
                },
                &self.rows,
                self.current.index,
                List::Main,
            ),
            Sets | Record => self.presets(c, d),
            System => self.systems(c, d),
            ForgeArmor => self.armor_detail(c, d, Rect(24, 74, 430, 570)),
            Tree(_) => self.branch_detail(c, d, Rect(24, 74, 430, 570)),
            _ => self.workshop(c, d),
        }
        if !wide && self.view() != System {
            self.skills(c, d);
        }
        // Keep both outer columns visible. The opaque centre covers only
        // the mannequin and the compact item summary behind this modal.
        let x = if wide { 467 } else { 354 };
        let width = if wide { 789 } else { 585 };
        let r = Rect(x, 74, width, 570);
        c.fill(r, 0xff16120c);
        panel(c, r);
        c.hits.modal();
        if self.weapon_page(c, d, r) {
            return;
        }
        let left = x + 23;
        let right = x + width / 2 + 14;
        let w = width / 2 - 39;
        let vitals = self.vitals;
        for (x, key, n, color) in [
            (left, "体力", vitals.map(|pair| pair.0), MINT),
            (right, "耐力", vitals.map(|pair| pair.1), GOLD),
        ] {
            c.label(Rect(x, 145, 54, 36), 19, WHITE, Left, key);
            c.fill(Rect(x + 59, 157, w - 121, 12), 0xff0b0905);
            if let Some(n) = n {
                c.fill(
                    Rect(x + 60, 158, (w - 123) * i32::from(n.min(150)) / 150, 10),
                    color,
                );
            }
            c.label(
                Rect(x + w - 58, 145, 58, 36),
                20,
                color,
                Right,
                &n.map_or_else(|| "—".into(), |v| v.to_string()),
            );
        }
        heading(c, left, 201, w, "攻击状态");
        if let Some(s) = d.snapshot {
            let weapon = s.outfit.equipped.get(&Slot::Weapon).copied();
            let key = if matches!(self.view(), Tree(Category::Weapon { .. })) {
                self.tree
                    .graph
                    .nodes
                    .get(self.current.index)
                    .map(|n| &n.equipment)
            } else {
                weapon
                    .and_then(|id| {
                        self.preview
                            .as_ref()
                            .and_then(|p| p.edited(id))
                            .or_else(|| d.save()?.instances.get(&id))
                    })
                    .map(|i| &i.equipment)
                    .or_else(|| d.catalog.starter.get(&Slot::Weapon))
            };
            if let Some(k) = key {
                let label = equipment_name(d.catalog, k);
                c.label(
                    Rect(left, 238, w, 44),
                    20,
                    WHITE,
                    Left,
                    &if let Tree(Category::Weapon { .. }) = self.view() {
                        label.to_string()
                    } else {
                        format!("{label} #{:02}", weapon.unwrap_or(0))
                    },
                );
                rule(c, left, 282, w);
            }
            let gun = s.weapon.gun.is_some();
            let y = attack(c, stats, left, 283, w, if gun { 35 } else { 43 });
            let y = sharpness(c, s, left, y, w, 46);
            self.weapon_summary(
                c,
                s,
                equipment_newtype_api::panel::STATS,
                Rect(left, y, w, if gun { 32 } else { 36 }),
            );
        } else {
            c.label(
                Rect(left, 238, w, 44),
                20,
                WHITE,
                Left,
                self.native_weapon(),
            );
            rule(c, left, 282, w);
            attack(c, stats, left, 283, w, 43);
        }
        heading(c, right, 201, w, "防御状态");
        field(
            c,
            Rect(right, 238, w, 44),
            "防御力",
            &value(stats, Stat::Defense),
            WHITE,
        );
        for (i, e) in RESISTS.into_iter().enumerate() {
            let stat = Stat::Resistance(e);
            let n = stats.get(&stat).copied().unwrap_or_default();
            let y = 282 + i as i32 * 46;
            icons::element(c, e, right, y + 11, 24);
            field(
                c,
                Rect(right + 35, y, w - 35, 46),
                &stat_name(&stat),
                &if n > 0 {
                    format!("+{n}")
                } else {
                    n.to_string()
                },
                if n > 0 {
                    MINT
                } else if n < 0 {
                    RED
                } else {
                    WHITE
                },
            );
        }
    }
}
