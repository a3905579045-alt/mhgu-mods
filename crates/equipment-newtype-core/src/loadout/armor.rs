//! Outfit-wide effects that must agree in fittings, player profiles and battle.
use super::{Contributor, Level, Snapshot};
use crate::{Result, content::Table, stat::Stat};

impl Level {
    pub fn has_equipment_source(&self) -> bool {
        self.contributions
            .iter()
            .any(|(source, _)| !matches!(source, Contributor::Set(..)))
    }

    // Ahtal-Ka adds one point per equipped skill after its sources have stacked.
    pub(super) fn apply_armor_bonus(&mut self, sets: &Table<u16>) {
        if sets.contains_key("s1066")
            && self.raw < u32::from(self.cap)
            && self.has_equipment_source()
        {
            self.raw += 1;
            self.contributions
                .push((Contributor::Set("s1066".into(), 5), 1));
        }
    }
}

impl Snapshot {
    pub fn redhelm_attack(level: u16, defense: i32) -> i32 {
        match level {
            1 => (defense / 50).clamp(0, 18),
            2 => (defense / 30).clamp(0, 30),
            _ => 0,
        }
    }

    pub(super) fn apply_armor_skills(&mut self) -> Result<()> {
        let defense = self.stats.get(&Stat::Defense).copied().unwrap_or(0);
        let bonus = Self::redhelm_attack(self.set_level("s617"), defense);
        if bonus > 0 {
            let raw = self.stats.entry(Stat::Attack).or_default();
            *raw = raw.checked_add(bonus).ok_or("攻击力超出范围")?;
        }
        Ok(())
    }

    // Alatreon counts each positive resistance separately. Both weapon hands
    // and elemental rounds use the same flat addition.
    pub(super) fn resistance_bonus(&self) -> u8 {
        if self.set_level("s1070") == 0 {
            return 0;
        }
        let sum: i64 = self
            .stats
            .iter()
            .filter(|(key, _)| matches!(key, Stat::Resistance(_)))
            .map(|(_, &n)| i64::from(n.max(0)))
            .sum();
        (3 + sum / 10).min(10) as u8
    }
}
