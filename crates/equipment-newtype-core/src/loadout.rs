//! Resolve only the equipped instances. The cache belongs to one session and one immutable catalog.
use crate::{
    Result,
    battle::{Binding, Origin, Source},
    character::{ArmorAppearances, Id, Instance, Outfit, Slot},
    content::{Catalog, Model, Panel, Reward, Stack, Table},
    stat::{Stat, Stats, settle},
};
use alloc::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    format,
    string::String,
    sync::Arc,
    vec::Vec,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Contributor {
    Item(Id),
    Decoration(Id, u16),
    Set(String, u16),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub contributions: Vec<(Contributor, u16)>,
    pub raw: u32,
    pub active: u16,
    pub cap: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub outfit: Outfit,
    /// Actual GU identities. The appearance maps below may only affect rendering.
    pub equipment_models: BTreeMap<Slot, Model>,
    pub weapon_level: u16,
    pub weapon: crate::weapon::Weapon,
    pub weapon_stats: Stats,
    /// Display overrides for this candidate only. Never copied into an outfit or preset.
    pub appearances: BTreeMap<Slot, String>,
    pub models: BTreeMap<Slot, Model>,
    pub stats: Stats,
    pub weapon_features: Table<crate::feature::Feature>,
    pub skills: Table<Level>,
    pub native_skills: BTreeSet<u16>,
    pub hit_affinity: Vec<crate::content::HitAffinity>,
    pub counts: Table<u16>,
    pub effects: Vec<Binding>,
}

#[derive(Default)]
pub(crate) struct Panels {
    rows: BTreeMap<Id, (Instance, Arc<Panel>)>,
    order: VecDeque<Id>,
    pub computed: usize,
}

impl Panels {
    pub fn clear(&mut self) {
        self.rows.clear();
        self.order.clear();
    }
    pub fn get(&mut self, catalog: &Catalog, item: &Instance) -> Result<Arc<Panel>> {
        if let Some((saved, panel)) = self.rows.get(&item.id)
            && saved.equipment == item.equipment
            && saved.level == item.level
            && saved.modifiers == item.modifiers
            && saved.augment == item.augment
            && saved.tuning == item.tuning
        {
            return Ok(Arc::clone(panel));
        }
        let panel = Arc::new(catalog.panel(item)?);
        self.computed += 1;
        if !self.rows.contains_key(&item.id) {
            if self.rows.len() >= 128
                && let Some(id) = self.order.pop_front()
            {
                self.rows.remove(&id);
            }
            self.order.push_back(item.id);
        }
        self.rows
            .insert(item.id, (item.clone(), Arc::clone(&panel)));
        Ok(panel)
    }
}

impl Snapshot {
    /// None means the part displays its own model.
    pub fn appearance(&self, slot: Slot) -> Option<&str> {
        self.appearances.get(&slot).map(String::as_str)
    }

    fn contribute(&mut self, stats: &Stats, source: Contributor) -> Result<()> {
        for (stat, &n) in stats {
            match stat {
                Stat::Skill(id) => {
                    let n = u16::try_from(n).map_err(|_| "invalid skill level")?;
                    if n > 0 {
                        self.skills
                            .entry(id.clone())
                            .or_default()
                            .contributions
                            .push((source.clone(), n));
                    }
                }
                Stat::SocketLevel(_) | Stat::Feature(_) => {}
                _ => {
                    let value = self.stats.entry(stat.clone()).or_default();
                    *value = value.checked_add(n).ok_or("loadout stat overflow")?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn build<'a>(
        catalog: &Catalog,
        outfit: &Outfit,
        armor_appearances: &ArmorAppearances,
        lookup: impl Fn(Id) -> Option<&'a Instance>,
        panels: &mut Panels,
    ) -> Result<Self> {
        if !outfit.equipped.contains_key(&Slot::Weapon) || !outfit.valid_arts() {
            return Err("invalid weapon or arts".into());
        }
        let mut result = Self {
            outfit: outfit.clone(),
            ..Self::default()
        };
        let mut rewards: Vec<&Reward> = Vec::new();
        let mut barrel_bonus = 0;
        for (&slot, &id) in &outfit.equipped {
            let item = lookup(id).ok_or_else(|| format!("missing instance {id}"))?;
            let def = catalog.definition(item)?;
            if def.slot != slot {
                return Err(format!("wrong equipment slot {slot:?}"));
            }
            let panel = panels.get(catalog, item)?;
            result.contribute(&panel.stats, Contributor::Item(id))?;
            if slot == Slot::Weapon {
                result.weapon_level = item.level;
                result.weapon_stats = panel.stats.clone();
                barrel_bonus = panel.barrel_bonus;
                if let Some(raw) = result.weapon_stats.get_mut(&Stat::Attack) {
                    *raw -= barrel_bonus;
                }
                result.weapon_features = panel.features.clone();
            }
            if let Some(model) = def.model {
                result.equipment_models.insert(slot, model);
            }
            for (&socket, jewel) in &item.sockets {
                if !catalog.fits(item, &panel, socket, jewel)? {
                    return Err(format!("{id}: {jewel} does not fit socket {socket}"));
                }
                result.contribute(
                    &catalog.decorations[jewel].stats,
                    Contributor::Decoration(id, socket),
                )?;
            }
            for (series, set) in &catalog.series {
                if set.members.contains(&item.equipment) {
                    *result.counts.entry(series.clone()).or_default() += 1;
                }
            }
            let selected = if slot == Slot::Weapon {
                item.weapon_appearance.as_ref()
            } else {
                armor_appearances.get(&slot)
            };
            let (appearance, shown) = if let Some(name) = selected {
                let look = catalog
                    .equipment
                    .get(name)
                    .filter(|other| def.can_wear_appearance(other))
                    .ok_or("missing or incompatible appearance")?;
                result.appearances.insert(slot, name.clone());
                (name, look)
            } else {
                (&item.equipment, def)
            };
            if let Some(model) = shown.model {
                result.models.insert(slot, model);
            }
            for effect in def.effects.iter().filter(|e| e.source == Source::Equipment) {
                result.effects.push(Binding {
                    origin: Origin::Equipment(id),
                    effect: effect.clone(),
                });
            }
            for effect in shown
                .effects
                .iter()
                .filter(|e| e.source == Source::Appearance)
            {
                result.effects.push(Binding {
                    origin: Origin::Appearance(id, appearance.clone()),
                    effect: effect.clone(),
                });
            }
        }
        let mut caps = Table::<u16>::new();
        for (id, count) in &result.counts {
            for (&threshold, bonus) in catalog.series[id].bonuses.range(..=*count) {
                for (name, &n) in &bonus.skills {
                    result
                        .skills
                        .entry(name.clone())
                        .or_default()
                        .contributions
                        .push((Contributor::Set(id.clone(), threshold), n));
                }
                for (name, &cap) in &bonus.caps {
                    let max = caps.entry(name.clone()).or_default();
                    *max = (*max).max(cap);
                }
                rewards.push(&bonus.reward);
                for effect in &bonus.reward.effects {
                    result.effects.push(Binding {
                        origin: Origin::SetBonus(id.clone(), threshold),
                        effect: effect.clone(),
                    });
                }
            }
        }
        for (id, level) in &mut result.skills {
            let skill = catalog
                .skills
                .get(id)
                .ok_or_else(|| format!("missing skill {id}"))?;
            let counts = level.contributions.iter().map(|(_, v)| u32::from(*v));
            level.raw = match skill.stack {
                Stack::Sum => counts.sum(),
                Stack::Highest => counts.max().unwrap_or_default(),
                Stack::Once => 1,
            };
            level.cap = skill.cap.max(caps.get(id).copied().unwrap_or_default());
            level.active = level.raw.min(u32::from(level.cap)) as u16;
            if let Some(reward) = skill.levels.get(&level.active) {
                rewards.push(reward);
                for effect in &reward.effects {
                    result.effects.push(Binding {
                        origin: Origin::Skill(id.clone()),
                        effect: effect.clone(),
                    });
                }
            }
        }
        result
            .effects
            .sort_by(|a, b| (&a.origin, &a.effect.id).cmp(&(&b.origin, &b.effect.id)));
        let mut seen = BTreeSet::new();
        let mut all = Vec::new();
        for reward in rewards {
            all.extend(&reward.modifiers);
            result.native_skills.extend(&reward.native_skills);
            if let Some(affinity) = reward.hit_affinity {
                result.hit_affinity.push(affinity);
            }
        }
        for binding in &result.effects {
            if !seen.insert((&binding.origin, &binding.effect.id)) {
                return Err("duplicate effect on source".into());
            }
            if binding.effect.condition.is_none() {
                all.extend(&binding.effect.modifiers);
            }
        }
        let mut combined = Panel {
            barrel_bonus,
            stats: result.stats,
            features: result.weapon_features,
        };
        combined.apply(catalog, all, true)?;
        if let Some(&model) = result.equipment_models.get(&Slot::Weapon) {
            result.weapon =
                crate::weapon::Weapon::resolve(model, &combined.features, &catalog.templates)?;
            let raw = result.weapon_stats.get(&Stat::Attack).copied().unwrap_or(0);
            let delta = result.weapon.barrel_bonus(raw) - barrel_bonus;
            if delta != 0 {
                let attack = combined.stats.entry(Stat::Attack).or_default();
                *attack = attack.checked_add(delta).ok_or("攻击力超出范围")?;
            }
        }
        result.stats = combined.stats;
        result.weapon_features = combined.features;
        // An invalid draw would otherwise be discovered only after the old loadout had been released.
        settle(
            &result.stats,
            result
                .effects
                .iter()
                .filter(|b| b.effect.condition.is_some())
                .flat_map(|b| &b.effect.modifiers),
        )?;
        Ok(result)
    }
}
