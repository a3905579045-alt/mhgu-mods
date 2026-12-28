//! One local hunter, one committed outfit. Only the resolved tiers survive
//! entry. Previews, network profiles and individual particle tracks own no rules.
use equipment_newtype_core::{
    character::Slot,
    content::Model,
    loadout::Snapshot,
    stat::{Stat, Stats},
};
use fx::{Fx, Player};
use mhgu_sdk::{
    entity::MonsterSpawn,
    equipment::modifiers::{
        condition::{self, Actions, Frenzy},
        movement,
    },
};
use targets::Targets;

mod actions;
mod fx;
mod hit;
mod notices;
#[cfg(target_arch = "arm")]
pub(crate) use hit::recovery;
#[cfg(target_arch = "arm")]
pub(crate) use notices::skill_description;
pub(crate) use notices::timed;
#[cfg(target_arch = "arm")]
pub(crate) mod peer;
#[cfg(target_arch = "arm")]
mod runtime;
mod targets;
#[cfg(target_arch = "arm")]
pub(crate) use runtime::*;
#[cfg(test)]
mod tests;

const SECOND: f32 = 60.;
const HEROICS_LINE: u8 = 45;

// Minimum effective rank and spent stamina for each Thunderlord tier.
fn latent_power(tier: u8) -> Option<(u8, u16)> {
    match tier {
        1 => Some((3, 180)),
        2 => Some((5, 120)),
        _ => None,
    }
}

// The series keys are the first source armor rows in the manifest. Resolve
// once, rather than looking up definitions, names or armor models on contact.
#[derive(Clone, Copy, Default, PartialEq)]
struct Gear {
    critical_element: f32,
    critical_status: f32,
    bladescale: bool,
    antivirus: bool,
    bubbles: bool,
    chain: bool,
    hunger: bool,
    fury: bool,
    blast: bool,
    infection: bool,
    kirin: bool,
    scales: bool,
    dragon: bool,
    wind: bool,
    haze: bool,
    guard: bool,
    tempest: bool,
    pressure: bool,
    hard_hide: bool,
    refill: bool,
    heroics: bool,
    thunder: bool,
    claws: u8,
    snow: u8,
    shield: u8,
    venom: u8,
    crush: u8,
    gust: u8,
    treasure: u8,
    eye: u8,
    flame: u8,
    gold: u8,
    quake: u8,
    cinder: u8,
    hone: u8,
    feather: u8,
    counter: u8,
    charge: u8,
    frost: u8,
    rage: u8,
    weapon: u16,
    base_attack: u16,
    claw_base: i16,
}

impl Gear {
    fn read(s: &Snapshot) -> Option<Self> {
        if s.set_levels.is_empty() {
            return None;
        }
        let mut gear = Self::resolve(
            s.equipment_models.get(&Slot::Weapon).copied(),
            &s.weapon_stats,
            |id| s.set_level(id),
        )?;
        gear.claw_base = Snapshot::redhelm_attack(
            u16::from(gear.claws),
            s.stats.get(&Stat::Defense).copied().unwrap_or(0),
        ) as i16;
        Some(gear)
    }

    fn resolve(model: Option<Model>, stats: &Stats, tier: impl Fn(&str) -> u16) -> Option<Self> {
        let level = |id| tier(id).min(2) as u8;
        let has = |id| level(id) != 0;
        let weapon = model.filter(|m| !m.registered).map_or(0, |m| m.kind);
        let element = match weapon {
            7 => 0.20,
            8 | 18 | 17 => 0.35,
            11 | 13 => 0.30,
            _ => 0.25,
        };
        let mut gear = Self {
            critical_element: if has("s1004") {
                1. + element * 1.5
            } else if has("s916") {
                1. + element
            } else {
                0.
            },
            critical_status: if has("s1006") {
                1.30
            } else if has("s623") {
                1.20
            } else {
                0.
            },
            bladescale: has("s968"),
            antivirus: has("s932"),
            bubbles: has("s924"),
            chain: has("s926"),
            hunger: has("s1050"),
            fury: has("s1048"),
            blast: has("s1052"),
            infection: has("s1044"),
            kirin: has("s934"),
            scales: has("s982"),
            dragon: has("s990"),
            wind: has("s996"),
            haze: has("s1000"),
            guard: has("s938"),
            tempest: has("s1060"),
            pressure: has("s1054"),
            hard_hide: has("s1058"),
            refill: has("s1253"),
            heroics: has("s1074"),
            thunder: has("s1080"),
            claws: level("s617"),
            snow: level("s619"),
            shield: level("s621"),
            venom: level("s623"),
            crush: level("s625"),
            gust: level("s627"),
            treasure: level("s629"),
            eye: level("s631"),
            flame: level("s633"),
            gold: level("s635"),
            quake: level("s637"),
            cinder: level("s639"),
            hone: level("s1108"),
            feather: level("s1110"),
            counter: level("s1112"),
            charge: level("s1114"),
            frost: level("s1116"),
            rage: level("s1118"),
            ..Self::default()
        };
        if gear == Self::default() {
            return None;
        }
        gear.weapon = weapon;
        gear.base_attack = stats
            .get(&Stat::Attack)
            .copied()
            .unwrap_or(0)
            .clamp(0, u16::MAX.into()) as u16;
        Some(gear)
    }

    fn observes_hits(self) -> bool {
        self.critical_element != 0.
            || self.critical_status != 0.
            || self.chain
            || self.hunger
            || self.fury
            || self.blast
            || self.infection
            || self.kirin
            || self.scales
            || self.haze
            || self.pressure
            || self.hard_hide
            || self.thunder
            || self.snow != 0
            || self.crush != 0
            || self.eye != 0
            || self.flame != 0
            || self.quake != 0
            || self.cinder != 0
            || self.hone != 0
            || self.feather != 0
            || self.counter != 0
            || self.charge != 0
            || self.frost == 2
            || self.rage != 0
    }

    fn precise_evade(self) -> bool {
        self.haze || self.gust != 0 || self.counter != 0
    }
}

#[derive(Default)]
struct State {
    gear: Gear,
    fx: Player,
    targets: Targets,
    actions: Actions,
    drawn: bool,
    full: bool,
    engaged: bool,
    frenzy: Frenzy,
    latent: bool,
    spent: f32,
    chain: hit::Chain,
    scales: bool,
    scales_hits: u8,
    thunder_part: Option<u8>,
    thunder_hits: u8,
    thunder_cd: f32,
    power: f32,
    bubble_evade: movement::Evade,
    bubble_hits: u8,
    bubble_gap: f32,
    bubbles: f32,
    wind: f32,
    veil: f32,
    unhurt: f32,
    shield_cd: f32,
    quake_cd: f32,
    cinder: f32,
    burns: alloc::vec::Vec<(MonsterSpawn, f32)>,
    honed: bool,
    sheathed: f32,
    opener: hit::Opener,
    counter: Option<MonsterSpawn>,
    counter_window: f32,
    counter_cd: f32,
    steady: f32,
    rage_time: f32,
    disengaged: f32,
}

impl State {
    fn clear(&mut self) {
        self.fx.clear();
        *self = Self {
            gear: self.gear,
            ..Self::default()
        };
    }

    fn triggers(&self) -> (u8, bool) {
        let threshold = if self.gear.heroics { HEROICS_LINE } else { 35 };
        let charged =
            latent_power(self.gear.gold).is_some_and(|(_, cost)| self.spent >= f32::from(cost));
        (threshold, charged)
    }

    fn rage(&self) -> u8 {
        let seconds = match self.gear.rage {
            1 => 30.,
            2 => 20.,
            _ => return 0,
        };
        ((self.rage_time / (seconds * SECOND)) as u8).min(3)
    }

    fn seamless(&self) -> bool {
        self.unhurt >= 30. * SECOND
    }

    fn target_weight_cut(&self) -> u8 {
        if self.gear.haze && self.veil > 0. {
            50
        } else {
            0
        }
    }

    fn dragon(&self, s: &condition::Sample) -> bool {
        self.gear.dragon && 3 * i32::from(s.health) <= 2 * i32::from(s.max_health)
    }

    fn advance(&mut self, s: &condition::Sample, out: &mut condition::Adjustment) {
        let g = self.gear;
        let dt = s.elapsed;
        let full = s.health == s.max_health;
        if !full {
            self.scales_hits = 0;
        }
        self.full = full;
        for timer in [
            &mut self.power,
            &mut self.thunder_cd,
            &mut self.bubbles,
            &mut self.wind,
            &mut self.veil,
            &mut self.shield_cd,
            &mut self.quake_cd,
            &mut self.cinder,
            &mut self.opener.time,
            &mut self.counter_window,
            &mut self.counter_cd,
        ] {
            *timer = (*timer - dt).max(0.);
        }
        self.burns.retain_mut(|(_, remaining)| {
            *remaining -= dt;
            *remaining > 0.
        });
        self.bubble_gap += dt;
        if self.chain.target.is_some() {
            self.chain.age += dt;
            if self.chain.age > 5. * SECOND {
                self.reset_chain();
            }
        }
        if s.preparation != 0 && g.cinder != 0 {
            self.cinder = if g.cinder == 2 { 45. } else { 30. } * SECOND;
        }
        if s.frenzy == Frenzy::Overcome {
            if g.scales && self.frenzy != Frenzy::Overcome {
                self.scales = true;
                self.scales_hits = 0;
            }
            // E3FF8 supplies the first 15. GU skill 24 would also increase
            // progress per attack, which this armor does not do.
            if g.antivirus {
                out.affinity += 15;
            }
        }
        self.frenzy = s.frenzy;
        if g.infection && !self.engaged && s.engaged && s.frenzy == Frenzy::Clear {
            self.actions.infect = true;
        }
        self.engaged = s.engaged;
        self.stance(s.drawn);
        if !s.drawn {
            self.sheathed += dt;
        }
        if g.tempest {
            self.unhurt = if s.engaged { self.unhurt + dt } else { 0. };
            if self.seamless() {
                out.stamina_reduction = out.stamina_reduction.max(30);
                out.skills = [85, 139];
            }
        }
        if g.rage != 0 {
            if s.engaged {
                self.rage_time += dt;
                self.disengaged = 0.;
            } else {
                self.disengaged += dt;
                if self.disengaged >= 10. * SECOND {
                    self.rage_time = 0.;
                }
            }
        }
        if g.gold != 0 {
            let latent = out.active & condition::COMBAT_BONUS != 0;
            if latent && !self.latent {
                self.fx.play(Fx::Gold);
            }
            if latent || self.latent {
                self.spent = 0.;
            }
            self.latent = latent;
        }
        if g.chain && self.chain.count != 0 {
            out.affinity += if self.chain.count >= 5 { 30 } else { 25 };
        }
        if g.fury && self.power > 0. {
            out.skills = [87, 136];
        }
        if self.dragon(s) {
            out.skills = [185, 0];
        }
        if g.charge == 2 && self.power > 0. {
            out.affinity += 15;
        }
        if g.gust != 0 && self.veil > 0. {
            out.affinity += if g.gust == 2 { 30 } else { 20 };
        }
        if g.claws != 0 && s.defense > 0 {
            out.attack += Snapshot::redhelm_attack(u16::from(g.claws), i32::from(s.defense)) as i16
                - g.claw_base;
        }
        if g.treasure != 0 {
            let n = i16::from(self.targets.stacks());
            out.attack += n * if g.treasure == 2 { 8 } else { 5 };
            out.defense += n * if g.treasure == 2 { 25 } else { 15 };
        }
        self.actions.refill = g.refill && s.spawned;
        out.active |= self.active_effects(s);
        out.bubbles = self.bubbles > 0.;
        out.actions = core::mem::take(&mut self.actions);
        self.present(s);
    }

    fn present(&mut self, s: &condition::Sample) {
        let g = self.gear;
        for (effect, enabled, active) in [
            (Fx::Wind, g.wind, self.wind > 0.),
            (Fx::Scales, g.scales, self.scales),
            (Fx::Dragon, g.dragon, self.dragon(s)),
            (Fx::Shield, g.shield > 0, self.drawn && self.shield_cd == 0.),
            (Fx::Bubble, g.counter > 0, self.counter_window > 0.),
            (Fx::Tempest, g.tempest, self.seamless()),
            (Fx::Kirin, g.kirin, self.power > 0.),
            (Fx::Fury, g.fury, self.power > 0.),
            (Fx::Haze, g.haze, self.veil > 0.),
            (Fx::Charge, g.charge > 0, self.power > 0.),
            (Fx::Cinder, g.cinder > 0, self.cinder > 0.),
            (Fx::Frost, g.frost > 0, self.steady >= 2. * SECOND),
        ] {
            if enabled {
                self.fx.set(effect, u8::from(active));
            }
        }
        if g.rage != 0 {
            self.fx.set(Fx::Rage, self.rage());
        }
        if g.feather != 0 {
            let stage = if self.opener.time > 0. {
                2
            } else {
                u8::from(self.sheathed >= 2. * SECOND)
            };
            self.fx.set(Fx::Feather, stage);
        }
        self.fx.tick(s.actor, s.elapsed);
    }
}
