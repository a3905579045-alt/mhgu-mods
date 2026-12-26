//! All pages use the same resolved candidate as the complete ability panel.
use super::*;
use crate::{bowgun, features};
use equipment_newtype_api::panel as region;
use equipment_newtype_core::weapon::{Gun, SHELL_KEYS};
use mhgu_sdk::weapon::native::{HornMelody, SpecialShot, horn_notes};

mod melee;

const PER_COLUMN: usize = 8;
const PER_PAGE: usize = 2 * PER_COLUMN;

fn heavy(s: &Snapshot) -> bool {
    s.equipment_models
        .get(&Slot::Weapon)
        .is_some_and(|m| !m.registered && m.kind == 11)
}

fn standard(gun: &Gun) -> impl Iterator<Item = usize> + '_ {
    (0..SHELL_KEYS.len()).filter(|&i| gun.enabled[i] != 0 && gun.capacity[i] != 0)
}

fn internal(gun: &Gun) -> impl Iterator<Item = usize> + '_ {
    (0..gun.internal.len()).filter(|&i| (33..74).contains(&gun.internal[i]))
}

struct WeaponPages {
    native: usize,
    total: usize,
    melodies: Vec<HornMelody>,
}

impl Panels {
    fn weapon_pages(&self, s: &Snapshot) -> WeaponPages {
        let mut melodies = Vec::new();
        let native = if let Some(g) = &s.weapon.gun {
            standard(g).count().div_ceil(PER_PAGE) + usize::from(internal(g).next().is_some())
        } else if s.weapon.charges > 0 {
            1 + usize::from(s.weapon.coatings.iter().any(|&v| v != 0))
        } else if s.weapon_features.contains_key("hunting_horn:melody") {
            melodies = HornMelody::for_song(s.weapon.value as u8);
            melodies.len().div_ceil(PER_COLUMN)
        } else {
            usize::from(s.weapon_features.contains_key("insect_glaive:kinsect"))
        };
        WeaponPages {
            native,
            total: 1 + native + self.panels_for(s, region::PAGE).count(),
            melodies,
        }
    }

    pub(in crate::menu::panels) fn stats_pages(&self, session: &Session) -> usize {
        self.snapshot(session)
            .map_or(1, |s| self.weapon_pages(s).total)
    }

    pub(super) fn weapon_summary(
        &self,
        c: &mut Canvas,
        s: &Snapshot,
        position: u32,
        r: Rect,
    ) -> i32 {
        let Rect(x, mut y, w, h) = r;
        let weapon = &s.weapon;
        let mut line = |key: &str, text: &str| {
            field(c, Rect(x, y, w, h), key, text, WHITE);
            y += h;
        };
        if let Some(feature) = ["switch_axe:phial", "charge_blade:phial"]
            .into_iter()
            .find(|&id| s.weapon_features.contains_key(id))
        {
            let mut name = features::display(0, feature, &["type"], weapon.extra.to_string());
            name.push('瓶');
            if weapon.value > 0 {
                name.push_str(&format!(" {}", weapon.value));
            }
            line("瓶种", &name);
        } else if s.weapon_features.contains_key("gunlance:shelling") {
            let kind =
                features::display(16, "gunlance:shelling", &["type"], weapon.extra.to_string());
            line("炮击", &format!("{kind}型 Lv.{}", weapon.value + 1));
        } else if s.weapon_features.contains_key("hunting_horn:melody") {
            if let Some(notes) = horn_notes(weapon.value as u8) {
                melee::tones(c, r, notes);
                y += h;
            } else {
                line("旋律组", &format!("#{}", weapon.value));
            }
        } else if s.weapon_features.contains_key("insect_glaive:kinsect") {
            let name = features::kinsect(weapon.insect[0]);
            c.label(Rect(x, y, 48, h), 18, PALE, Left, "猎虫");
            c.label(
                Rect(x + 48, y, w - 48, h),
                18,
                WHITE,
                Right,
                &format!("{name} Lv.{}", weapon.insect[1] + 1),
            );
            y += h;
            rule(c, x, y, w);
        } else if let Some(gun) = &weapon.gun {
            let barrel = match gun.modifications & !8 {
                2 => "消音器",
                16 => "盾牌",
                4 if heavy(s) => "动力枪管",
                4 => "长枪管",
                _ => "标准",
            };
            let scope = gun.modifications & 8 != 0;
            if position == region::STATS {
                line("枪口改造", barrel);
                line("瞄准镜", if scope { "已安装" } else { "无" });
                line("装填速度", &gun.reload.to_string());
                line("基础反动", &gun.recoil.to_string());
                line("偏移", &gun.deviation.to_string());
            } else {
                let mods = if scope {
                    format!("{barrel} · 瞄准镜")
                } else {
                    barrel.into()
                };
                c.label(Rect(x, y, 56, h), 18, PALE, Left, "改造");
                c.label(Rect(x + 56, y, w - 56, h), 18, WHITE, Right, &mods);
                y += h;
                rule(c, x, y, w);
            }
        } else if weapon.charges > 0 {
            let arc = features::display(17, "bow:charge", &["arc"], weapon.arc.to_string());
            line("曲射", &arc);
            if position == region::STATS {
                line("蓄力阶段", &weapon.charges.to_string());
                line(
                    "可用瓶种",
                    &weapon
                        .coatings
                        .iter()
                        .filter(|v| **v != 0)
                        .count()
                        .to_string(),
                );
            }
        }
        // One narrow line per position. Additional providers retain their own
        // full page even when there is no room in the shared summary.
        if let Some(ext) = self.panels_for(s, position).next() {
            ext.draw(c, s, position, Rect(x, y, w, h));
            y += h;
            rule(c, x, y, w);
        }
        y
    }

    pub(super) fn weapon_page(&self, c: &mut Canvas, d: &Data, r: Rect) -> bool {
        let Some(s) = d.snapshot else {
            header(c, r, "完整能力值", "");
            return false;
        };
        let pages = self.weapon_pages(s);
        let count = pages.total;
        let page = self.stats_page.min(count - 1);
        let Rect(x, y, w, h) = r;
        let counter = if count > 1 {
            key_target(c, Rect(x + w - 105, y + 6, 93, 41), "←→");
            format!("< {}/{} >", page + 1, count)
        } else {
            String::new()
        };
        if page == 0 {
            header(c, r, "完整能力值", &counter);
            return false;
        }
        let body = Rect(x + 24, y + 65, w - 48, h - 86);
        let n = page - 1;
        if n >= pages.native {
            if let Some(ext) = self.panels_for(s, region::PAGE).nth(n - pages.native) {
                header(c, r, &ext.title, &counter);
                ext.draw(c, s, region::PAGE, body);
            }
        } else if !pages.melodies.is_empty() {
            header(c, r, "旋律表", &counter);
            melee::melodies(c, body, s, &pages.melodies[n * PER_COLUMN..]);
        } else if s.weapon_features.contains_key("insect_glaive:kinsect") {
            header(c, r, "猎虫信息", &counter);
            melee::kinsect(c, body, s);
        } else if let Some(gun) = &s.weapon.gun {
            let inside = n >= standard(gun).count().div_ceil(PER_PAGE);
            header(c, r, if inside { "内藏弹" } else { "弹种表" }, &counter);
            ammo(c, body, gun, heavy(s), n, inside);
        } else if n == 0 {
            header(c, r, "蓄力箭种", &counter);
            arrows(c, body, s);
        } else {
            header(c, r, "可用瓶种", &counter);
            coatings(c, body, s);
        }
        true
    }
}

fn ammo(c: &mut Canvas, Rect(x, y, w, _): Rect, gun: &Gun, heavy: bool, page: usize, inside: bool) {
    let mut special = [0; 74];
    for &row in &gun.special {
        if let Some(shot) = if heavy {
            SpecialShot::siege(row)
        } else {
            SpecialShot::rapid(row)
        } {
            special[shot.shell as usize] = shot.count;
        }
    }
    let rows: Vec<_> = if inside {
        internal(gun).collect()
    } else {
        standard(gun).skip(page * PER_PAGE).take(PER_PAGE).collect()
    };
    let cols = if rows.len() > PER_COLUMN { 2 } else { 1 };
    let width = (w + 20) / cols - 20;
    for col in 0..cols {
        let x = x + col * (width + 20);
        let extra = if inside { 90 } else { 0 };
        let mag = x + width - 151 - extra;
        let last = x + width - 79;
        for (x, w, title) in [
            (x, mag - x, "弹种"),
            (mag, 70, "装填"),
            (last, 79, if heavy { "蹲射" } else { "速射" }),
        ] {
            c.label(
                Rect(x, y, w, 36),
                17,
                GOLD,
                if title == "弹种" { Left } else { Right },
                title,
            );
        }
        if inside {
            c.label(Rect(mag + 79, y, 80, 36), 17, GOLD, Right, "携带");
        }
        rule(c, x, y + 38, width);
        for (j, &i) in rows
            .iter()
            .skip(col as usize * PER_COLUMN)
            .take(PER_COLUMN)
            .enumerate()
        {
            let top = y + 43 + 53 * j as i32;
            let (shell, name, capacity) = if inside {
                let id = gun.internal[i];
                // GU 18E8E8: internal ammunition items 164..204.
                let name = mhgu_sdk::item::name(164 + u16::from(id) - 33)
                    .unwrap_or_else(|| format!("内藏弹 #{id}"));
                c.label(
                    Rect(mag + 79, top, 80, 52),
                    20,
                    WHITE,
                    Right,
                    &gun.carry[i].to_string(),
                );
                (id as usize, name, gun.magazine[i])
            } else {
                (i, bowgun::name(SHELL_KEYS[i]).into(), gun.capacity[i])
            };
            let burst = special[shell];
            c.label(
                Rect(x, top, mag - x + 15, 52),
                if cols == 1 { 20 } else { 17 },
                WHITE,
                Left,
                &name,
            );
            if cols == 1 && i32::from(capacity) * 16 <= mag - x - 163 {
                icons::rounds(
                    c,
                    x + 151,
                    top + 8,
                    mag - x - 158,
                    capacity as usize,
                    capacity as usize,
                );
            }
            c.label(
                Rect(mag, top, 70, 52),
                20,
                WHITE,
                Right,
                &format!("{capacity}发"),
            );
            let shot = if burst == 0 {
                "—".into()
            } else if heavy {
                format!("{burst}发")
            } else {
                format!("×{burst}")
            };
            c.label(
                Rect(last, top, 79, 52),
                20,
                if burst == 0 { DIM } else { MINT },
                Right,
                &shot,
            );
            rule(c, x, top + 52, width);
        }
    }
}

fn arrows(c: &mut Canvas, Rect(x, y, w, _): Rect, s: &Snapshot) {
    let bow = &s.weapon;
    field(
        c,
        Rect(x, y, w, 46),
        "曲射",
        &features::display(17, "bow:charge", &["arc"], bow.arc.to_string()),
        WHITE,
    );
    for (i, &id) in bow.shots.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let top = y + 62 + i as i32 * 85;
        let tint = if i < usize::from(bow.charges) {
            WHITE
        } else {
            DIM
        };
        c.label(
            Rect(x, top, 128, 78),
            20,
            tint,
            Left,
            &format!("蓄力 {}", i + 1),
        );
        for j in 0..4 {
            c.fill(
                Rect(x + 138 + j * 28, top + 33, 21, 11),
                if j > i as i32 {
                    0xff4e4838
                } else if tint == DIM {
                    DIM
                } else {
                    GOLD
                },
            );
        }
        let Some(name) = features::shot(id.into()) else {
            continue;
        };
        c.label(Rect(x + w - 180, top, 180, 78), 22, tint, Right, &name);
        rule(c, x, top + 78, w);
    }
}

fn coatings(c: &mut Canvas, Rect(x, y, w, _): Rect, s: &Snapshot) {
    let width = (w - 26) / 2;
    for (i, (slot, &state)) in s
        .weapon
        .coatings
        .iter()
        .enumerate()
        .filter(|(_, v)| **v != 0)
        .enumerate()
    {
        let left = x + i as i32 % 2 * (width + 26);
        let top = y + i as i32 / 2 * 74;
        let color = if state == 2 { MINT } else { WHITE };
        let Some(name) = features::coating(slot) else {
            continue;
        };
        marker(c, left + 9, top + 35, if state == 2 { MINT } else { GOLD });
        c.label(Rect(left + 28, top, width - 88, 70), 19, color, Left, name);
        if state == 2 {
            c.label(
                Rect(left + width - 58, top, 58, 70),
                17,
                MINT,
                Right,
                "强化",
            );
        }
        rule(c, left, top + 70, width);
    }
}
