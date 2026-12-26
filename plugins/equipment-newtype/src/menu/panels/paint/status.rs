use super::*;
use details::{attack, value};
use equipment_newtype_core::session::World;

impl Panels {
    pub(super) fn status(&self, c: &mut Canvas, d: &Data) {
        let Some(s) = d.snapshot else {
            return;
        };
        let stats = d.live.as_ref().unwrap_or(&s.stats);
        panel(c, CENTER);
        let body @ Rect(x, y, w, _) = page_body(c, CENTER, "能力与外观", "");
        let col = w / 2 - 14;
        let right = x + w - col;
        heading(c, x, y, col, "攻防状态");
        let row = |top| Rect(x, top, col, 35);
        let top = attack(c, stats, d.offhand.as_ref(), row(y + 37));
        let top = sharpness::draw(c, s, row(top));
        let top = self.weapon_summary(c, s, equipment_newtype_api::panel::STATUS, row(top));
        field(c, row(top), "防御力", &value(stats, Stat::Defense), WHITE);

        let appearance = |slot| appearance_name(d.catalog, s.appearances.get(&slot));
        heading(c, right, y, col, "武器外观");
        c.label(
            Rect(right, y + 37, col, 35),
            18,
            WHITE,
            Left,
            appearance(Slot::Weapon),
        );
        rule(c, right, y + 72, col);
        heading(c, right, y + 82, col, "防具幻化");
        for i in 1..=5 {
            let top = y + 119 + (i - 1) as i32 * 38;
            c.label(Rect(right, top, 60, 38), 17, PALE, Left, PARTS[i]);
            c.label(
                Rect(right + 60, top, col - 60, 38),
                18,
                WHITE,
                Right,
                appearance(SLOTS[i]),
            );
            rule(c, right, top + 38, col);
        }

        if let Some(&weapon) = s.equipment_models.get(&Slot::Weapon) {
            let outfit = &s.outfit;
            let kind = if weapon.registered { 0 } else { weapon.kind };
            let slots = Game
                .weapon_slots(weapon, outfit.style)
                .unwrap_or(outfit.arts.len() as u8);
            hunting::summary(c, body, kind, outfit.style, slots, &outfit.arts, outfit.sp);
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
        let r @ Rect(x, _, width, _) = if wide {
            Rect(467, 74, 789, 570)
        } else {
            CENTER
        };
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
            if let Some(key) = s.definitions.get(&Slot::Weapon) {
                let label = equipment_name(d.catalog, key);
                let title = match self.view() {
                    Tree(Category::Weapon { .. }) => label.to_string(),
                    _ => format!("{label} #{:02}", s.outfit.equipped[&Slot::Weapon]),
                };
                c.label(Rect(left, 238, w, 44), 20, WHITE, Left, &title);
                rule(c, left, 282, w);
            }
            let gun = s.weapon.bowgun().is_some();
            let y = attack(
                c,
                stats,
                d.offhand.as_ref(),
                Rect(left, 283, w, if gun { 35 } else { 43 }),
            );
            let y = sharpness::draw(c, s, Rect(left, y, w, 46));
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
            attack(c, stats, d.offhand.as_ref(), Rect(left, 283, w, 43));
        }
        Self::defense(c, stats, right, 201, w);
    }

    pub(super) fn defense(c: &mut Canvas, stats: &Stats, right: i32, top: i32, w: i32) {
        heading(c, right, top, w, "防御状态");
        field(
            c,
            Rect(right, top + 37, w, 44),
            "防御力",
            &value(stats, Stat::Defense),
            WHITE,
        );
        for (i, e) in RESISTS.into_iter().enumerate() {
            let stat = Stat::Resistance(e);
            let n = stats.get(&stat).copied().unwrap_or_default();
            let y = top + 81 + i as i32 * 46;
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
