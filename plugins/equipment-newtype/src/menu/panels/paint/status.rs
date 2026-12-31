use super::*;
use details::attack_compare;

// The owner supplies the weapon lines because a teammate's sharpness is
// already settled, while a local outfit still needs its active skills.
pub(super) fn overview_compare(
    c: &mut Canvas,
    area: Rect,
    counter: &str,
    stats: &Stats,
    before: Option<&Stats>,
    offhand: Option<&Attribute>,
    weapon: impl FnOnce(&mut Canvas, Rect),
) -> Rect {
    let body @ Rect(x, y, w, _) = page_body(c, area, "能力值", counter);
    let col = w / 2 - 14;
    heading(c, x, y, col, "攻击状态");
    // Allow eight bowgun rows and one registered feature above the arts.
    let top = attack_compare(c, stats, before, offhand, Rect(x, y + 37, col, 32));
    weapon(c, Rect(x, top, col, 32));
    Panels::defense_compare(c, stats, before, x + w - col, y, col);
    body
}

impl Panels {
    pub(super) fn status(&self, c: &mut Canvas, d: &Data, area: Rect, counter: &str) {
        let Some(stats) = d.live.as_ref().or_else(|| d.snapshot.map(|s| &s.stats)) else {
            return;
        };
        // Compare against committed loadout whenever inspecting a candidate preview.
        let before = (self.stats
            && d.live.is_none()
            && matches!(
                self.view(),
                Box | Actions
                    | Replace
                    | AugmentGroups(_)
                    | Jewels
                    | ForgeArmor
                    | Tree(_)
                    | Craft(_)
                    | Workshop(..)
                    | Modify(..)
            ))
        .then(|| d.session.snapshot().map(|s| &s.stats))
        .flatten();
        let body = overview_compare(
            c,
            area,
            counter,
            stats,
            before,
            d.offhand.as_ref(),
            |c, r| {
                if let Some(s) = d.snapshot {
                    let Rect(x, _, w, h) = r;
                    let top = sharpness::draw(c, s, r);
                    let position = if self.stats {
                        equipment_newtype_api::panel::STATS
                    } else {
                        equipment_newtype_api::panel::STATUS
                    };
                    self.weapon_summary(c, s, position, Rect(x, top, w, h));
                }
            },
        );
        self.draw_vitals(c, area, d);
        let Rect(x, y, w, h) = body;
        if let Some(name) = self.ranged_title(d.session) {
            let (hint, key) = if self.stats { ("→", RIGHT) } else { ("X", X) };
            weapon::ranged_link(c, Rect(x, y + h - 186, w / 2 - 14, 30), hint, name, key);
        }
        let label = Rect(x + 100, y, w / 2 - 114, 30);
        let Some(s) = d.snapshot else {
            c.label(label, 17, WHITE, Right, self.native_weapon());
            return;
        };
        // The left equipment list already identifies its weapon. Previews
        // from other lists still need the name of the candidate here.
        if !matches!(self.view(), Status | Equipment | Slots)
            && let Some(key) = s.definitions.get(&Slot::Weapon)
        {
            let name = equipment_name(d.catalog, key);
            let title = match self.view() {
                Tree(Category::Weapon { .. }) => name.to_string(),
                _ => format!("{name} #{:02}", s.outfit.equipped[&Slot::Weapon]),
            };
            c.label(label, 17, WHITE, Right, &title);
        }
        if let Some(&weapon) = s.equipment_models.get(&Slot::Weapon) {
            let outfit = &s.outfit;
            let style = styles::name(weapon, outfit.style)
                .unwrap_or_else(|| format!("风格 #{}", outfit.style));
            let slots = self
                .game
                .weapon_style(weapon, outfit.style)
                .map_or(outfit.arts.len() as u8, |(_, slots)| slots);
            hunting::summary(c, body, &style, slots, &outfit.arts, outfit.sp);
        }
    }

    fn draw_vitals(&self, c: &mut Canvas, Rect(x, y, w, _): Rect, d: &Data) {
        let width = (w - 260) / 2;
        let bonus = d.snapshot.map_or(0, crate::skills::health);
        let health = self.vitals.map(|(value, _)| {
            if self.native.is_some() {
                return value;
            }
            let active = d.session.snapshot().map_or(0, crate::skills::health);
            value.saturating_sub(active) + bonus
        });
        for (i, key, n, max, left_c, right_c) in [
            (0, "体力", health, 150 + bonus, 0xff3fb88c, MINT),
            (
                1,
                "耐力",
                self.vitals.map(|pair| pair.1),
                150,
                0xffd49a38,
                GOLD_MAX,
            ),
        ] {
            let x = x + 138 + i * (width + 16);
            c.label(Rect(x, y + 8, 38, 36), 17, WHITE, Left, key);
            let bar = width - 84;
            let track = Rect(x + 44, y + 20, bar, 12);
            c.fill(track, 0xf00a0906);
            c.border(track, 0xff7a6948, 1.);
            if let Some(n) = n {
                let fill_w = (bar - 2) * i32::from(n.min(max)) / i32::from(max);
                if fill_w > 0 {
                    c.gradient(Rect(x + 45, y + 21, fill_w, 10), left_c, right_c);
                    c.fill(Rect(x + 45, y + 21, fill_w, 2), 0x58ffffff);
                }
            }
            // Subtle 100-cap reference tick.
            let tick_x = x + 45 + (bar - 2) * 100 / i32::from(max).max(100);
            if tick_x > x + 46 && tick_x < x + 44 + bar - 2 {
                c.fill(Rect(tick_x, y + 21, 1, 10), 0x800a0906);
            }
            c.label(
                Rect(x + width - 39, y + 8, 39, 36),
                18,
                right_c,
                Right,
                &n.map_or_else(|| "—".into(), |v| v.to_string()),
            );
        }
    }

    pub(super) fn abilities(&self, c: &mut Canvas, d: &Data) {
        let wide = self.native.is_some()
            || matches!(
                self.view(),
                Box | BoxMenu
                    | AugmentGroups(_)
                    | Forge
                    | Workshop(..)
                    | Modify(..)
                    | Craft(_)
                    | ForgeArmor
                    | Tree(_)
                    | Traits(_)
            );
        match self.view() {
            Equipment | Actions | Status | Slots => self.equipment(c, d),
            Box | BoxMenu => {
                if let Some(id) = self.selected().and_then(|r| r.gear).or(self.box_item) {
                    self.detail(c, d, id, None, None, Rect(24, 74, 430, 570));
                }
            }
            Jewels | Replace => self.list(
                c,
                d,
                LEFT_BOX,
                if self.view() == Jewels {
                    "装饰品"
                } else {
                    "更换装备"
                },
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
        let r = if wide {
            Rect(467, 74, 789, 570)
        } else {
            CENTER
        };
        c.fill(r, 0xff16120c);
        panel(c, r);
        c.hits.modal();
        self.weapon_page(c, d, r);
    }

    pub(super) fn defense(c: &mut Canvas, stats: &Stats, right: i32, top: i32, w: i32) {
        Self::defense_compare(c, stats, None, right, top, w);
    }

    pub(super) fn defense_compare(
        c: &mut Canvas,
        stats: &Stats,
        before: Option<&Stats>,
        right: i32,
        top: i32,
        w: i32,
    ) {
        heading(c, right, top, w, "防御状态");
        let def_val = stats.get(&Stat::Defense).copied().unwrap_or_default();
        let old_def = before.map(|s| s.get(&Stat::Defense).copied().unwrap_or_default());
        diff_field(
            c,
            Rect(right, top + 37, w, 44),
            "防御力",
            old_def,
            def_val,
            "",
        );
        for (i, e) in RESISTS.into_iter().enumerate() {
            let stat = Stat::Resistance(e);
            let n = stats.get(&stat).copied().unwrap_or_default();
            let old = before.map(|s| s.get(&stat).copied().unwrap_or_default());
            let y = top + 81 + i as i32 * 46;
            if i % 2 == 1 {
                c.fill(Rect(right - 4, y, w + 8, 45), ROW_ALT);
            }
            icons::element(c, e, right, y + 11, 24);
            if let Some(o) = old.filter(|&o| o != n) {
                diff_field(
                    c,
                    Rect(right + 35, y, w - 35, 46),
                    &stat_name(&stat),
                    Some(o),
                    n,
                    "",
                );
            } else {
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
}
