//! Outfit-wide effects that must agree in fittings, player profiles and battle.
use super::{Contributor, Snapshot};
use crate::{Result, character::Slot, content::Catalog, stat::Stat};

impl Snapshot {
    // Ahtal-Ka duplicates only the intrinsic skill points of the charm.
    pub(super) fn apply_charm_skills(&mut self, catalog: &Catalog) -> Result<()> {
        if self.set_level("s1066") != 0
            && let Some(charm) = self.definitions.get(&Slot::Charm)
        {
            for (stat, &points) in &catalog.equipment[charm].stats {
                if let Stat::Skill(id) = stat
                    && points > 0
                {
                    let n = u16::try_from(points).map_err(|_| "invalid charm skill")?;
                    self.skills
                        .entry(id.clone())
                        .or_default()
                        .contributions
                        .push((Contributor::Set("s1066".into(), 5), n));
                }
            }
        }
        Ok(())
    }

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
