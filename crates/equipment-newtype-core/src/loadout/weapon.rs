//! Effects that depend on the weapon a skill is applied to. Settle these once
//! on the outfit, so the preview, GU projection and public snapshot agree.
use super::Snapshot;
use crate::{
    Result,
    stat::{Ailment, Element, Stat},
    weapon::{WeaponKind, bow, bowgun, offhand},
};

impl Snapshot {
    /// GU E1EEC selects the highest matching tier, including compound skills.
    /// A custom extension only supplies the range beyond that result.
    pub fn native_sharpness(&self) -> u16 {
        let has = |id| self.native_skills.contains(&id);
        if [83, 277, 295].into_iter().any(has) {
            50
        } else if [84, 309, 281, 299].into_iter().any(has) {
            25
        } else {
            0
        }
    }

    pub fn sharpness_bonus(&self) -> u16 {
        self.native_sharpness()
            .max(self.level("handicraft").min(5) * 10)
    }

    /// Bonus percentage and flat addition, applied in that order. Projectiles
    /// use the same coefficients on their own attribute rather than the weapon's.
    pub fn attribute_bonus(&self, stat: &Stat) -> (u8, u8) {
        let id = match stat {
            Stat::Element(Element::Fire) => "fire_attack",
            Stat::Element(Element::Water) => "water_attack",
            Stat::Element(Element::Thunder) => "thunder_attack",
            Stat::Element(Element::Ice) => "ice_attack",
            Stat::Element(Element::Dragon) => "dragon_attack",
            Stat::Ailment(Ailment::Poison) => "poison_attack",
            Stat::Ailment(Ailment::Paralysis) => "paralysis_attack",
            Stat::Ailment(Ailment::Sleep) => "sleep_attack",
            Stat::Ailment(Ailment::Blast) => "blast_attack",
            _ => return (0, 0),
        };
        let level = usize::from(self.level(id));
        if matches!(stat, Stat::Element(_)) {
            let (percent, add) =
                [(0, 0), (0, 3), (0, 6), (0, 10), (5, 10), (10, 10), (20, 10)][level.min(6)];
            (percent, add + self.resistance_bonus())
        } else {
            [(0, 0), (5, 1), (10, 1), (20, 1), (30, 1)][level.min(4)]
        }
    }

    // E2DB4 caps each weapon hand separately. Rounds and coatings use
    // their own hit limit and only share the coefficients above.
    fn boosted(&self, stat: &Stat, value: i32) -> i16 {
        let (percent, flat) = self.attribute_bonus(stat);
        let result = i64::from(value) * (100 + i64::from(percent)) / 100 + i64::from(flat);
        result.min(128) as i16
    }

    pub(super) fn apply_weapon_skills(&mut self) -> Result<()> {
        let main = self.weapon_stats.keys().find(|s| {
            matches!(s, Stat::Element(_) | Stat::Ailment(_))
                && self.stats.get(s).is_some_and(|&n| n > 0)
        });
        if let Some(stat) = main {
            let amount = self.boosted(stat, self.stats[stat]);
            self.stats.insert(stat.clone(), i32::from(amount));
        }
        if let Some(off) = &self.weapon.offhand {
            let amount = self.boosted(&off.stat, off.amount.into());
            if amount != off.amount {
                self.weapon.offhand.as_mut().unwrap().amount = amount;
                let feature = self.weapon_features.get_mut(offhand::ID).unwrap();
                // The validated feature contains exactly one attribute.
                *feature
                    .data
                    .as_object_mut()
                    .unwrap()
                    .values_mut()
                    .next()
                    .unwrap() = amount.into();
            }
        }
        if self.level("non_elemental_boost") > 0
            && main.is_none()
            && self.weapon.offhand.is_none()
            && !self
                .weapon
                .bowgun()
                .is_some_and(bowgun::Bowgun::has_elemental_ammo)
            && let Some(&attack) = self.weapon_stats.get(&Stat::Attack)
        {
            let total = self.stats.entry(Stat::Attack).or_default();
            *total = total.checked_add(attack / 20).ok_or("攻击力超出范围")?;
        }
        match self.weapon.kind {
            WeaponKind::Bow(_) => self.bow_skills(),
            WeaponKind::Bowgun(_) => self.ammo_up()?,
            _ => {}
        }
        Ok(())
    }

    fn bow_skills(&mut self) {
        let charge = self.level("bow_charge_plus") > 0;
        let coatings = [
            (5, "poison_coating"),
            (6, "paralysis_coating"),
            (7, "sleep_coating"),
            (9, "blast_coating"),
        ]
        .map(|(slot, skill)| (slot, self.level(skill) > 0));
        let WeaponKind::Bow(weapon) = &mut self.weapon.kind else {
            return;
        };
        if charge
            && weapon
                .shots
                .get(usize::from(weapon.charges))
                .is_some_and(|&shot| shot != 0)
        {
            weapon.charges += 1;
            self.weapon_features.get_mut(bow::CHARGE).unwrap().data["levels"] =
                weapon.charges.into();
        }
        for (slot, enabled) in coatings {
            if enabled && weapon.coatings[slot] == 0 {
                weapon.coatings[slot] = 1;
                self.weapon_features.get_mut(bow::COATING).unwrap().data["bottles"][slot] =
                    1.into();
            }
        }
    }

    fn ammo_up(&mut self) -> Result<()> {
        let level = self.level("ammo_up");
        if level == 0 {
            return Ok(());
        }
        let WeaponKind::Bowgun(gun) = &mut self.weapon.kind else {
            return Ok(());
        };
        let feature = self.weapon_features.get_mut(bowgun::AMMO).unwrap();
        for (key, row) in feature.data["ammo"].as_object_mut().unwrap() {
            let id = bowgun::shell_id(key)?;
            if let Some(slot) = &mut gun.ammo[id]
                && slot.enabled
                && bowgun::ammo_level(id) <= level
            {
                slot.capacity = (slot.capacity + 1).min(99);
                row["capacity"] = slot.capacity.into();
            }
        }
        Ok(())
    }
}
