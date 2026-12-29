//! A pending contact only queries modifiers. Count and spend procs when GU
//! accepts damage, never when a hitbox is created or a monster blocks it.
use super::{Fx, MonsterSpawn, SECOND, State, condition::Frenzy};
use alloc::collections::BTreeSet;
use mhgu_sdk::equipment::modifiers::impact::{Hit, Phase, Reply};

#[derive(Default)]
pub(super) struct Chain {
    pub(super) target: Option<MonsterSpawn>,
    pub(super) age: f32,
    pub(super) count: u8,
}

#[derive(Default)]
pub(super) struct Opener {
    pub(super) time: f32,
    // A piercing round can still be in flight after another roll or sheathe.
    // Only the first accepted contact spends the opportunity and pays out.
    attacks: BTreeSet<u32>,
}

impl Opener {
    pub(super) fn arm(&mut self, seconds: f32) {
        self.time = seconds * SECOND;
    }

    fn applies(&self, hit: &Hit) -> bool {
        !hit.fixed && (self.time > 0. || self.attacks.contains(&hit.attack))
    }

    fn consume(&mut self, hit: &Hit) -> bool {
        if self.time <= 0. || hit.fixed || !self.attacks.insert(hit.attack) {
            return false;
        }
        self.time = 0.;
        true
    }
}

impl State {
    pub(super) fn hit(&mut self, h: &Hit, out: &mut Reply) {
        match h.phase {
            Phase::Before => self.attack(h, out),
            Phase::Applied if h.amount > 0 => self.applied(h, out),
            Phase::Blast => {
                if self.gear.blast {
                    self.fx.hit(Fx::Blast, h.position);
                }
                if self.cinder > 0. {
                    self.fx.hit(Fx::Cinder, h.position);
                    if self.gear.cinder == 2 {
                        self.burns.retain(|&(spawn, _)| spawn != h.spawn);
                        self.burns.push((h.spawn, 8. * SECOND));
                    }
                }
            }
            _ => {}
        }
    }

    fn attack(&self, h: &Hit, out: &mut Reply) {
        let g = self.gear;
        if g.crush != 0 && h.breakable && !h.broken {
            out.part_break = if g.crush == 2 { 1.40 } else { 1.25 };
        }
        if h.fixed {
            return;
        }
        out.critical_element = g.critical_element;
        out.critical_status = g.critical_status;
        if g.blast {
            out.blast_damage = 1.20;
        }
        if g.pressure {
            out.critical_stagger = 1.30;
        }
        if g.flame > 0 && h.fire > 0 {
            out.fire_zone_add = 5 * g.flame;
        }
        if g.quake != 0 && h.stun_head && self.quake_cd == 0. {
            let ko = if g.quake == 2 { 15 } else { 10 };
            out.stun_add = if h.angry { 2 * ko } else { ko };
        }
        if g.haze && self.veil > 0. {
            out.status = 1.20;
        }
        // Every physical multiplier below requires at least three armor pieces.
        if self.opener.applies(h) {
            if g.snow > 0 {
                out.physical_pct = if g.snow == 2 { 115 } else { 110 };
            }
            if g.feather > 0 {
                out.physical_pct = if g.feather == 2 { 135 } else { 120 };
                if g.feather == 2 {
                    out.affinity += 20;
                }
            }
        }
        if self.power > 0. {
            if g.kirin {
                out.thunder_add = 10;
            }
            if g.fury {
                out.physical_pct = 106;
            }
            if g.charge != 0 {
                out.positive_critical = if g.charge == 2 { 140 } else { 135 };
            }
        }
        if g.hard_hide && (1..=35).contains(&h.hitzone) {
            out.physical_pct = 120;
        }
        if g.venom > 0 && h.poisoned {
            out.physical_pct = if g.venom == 2 { 112 } else { 105 };
        }
        if g.crush > 0 && h.breakable && h.broken {
            out.physical_pct = if g.crush == 2 { 112 } else { 105 };
        }
        if g.eye > 0 && h.large {
            let step = if g.eye == 2 { 5 } else { 3 };
            let stacks = self.targets.anger(h.spawn);
            if stacks > 0 {
                out.physical_pct = 100 + stacks * step;
            }
        }
        if self.cinder > 0. {
            out.blast_buildup = if g.cinder == 2 { 1.40 } else { 1.25 };
        }
        if self.burns.iter().any(|&(spawn, _)| spawn == h.spawn) {
            out.physical_pct = 110;
        }
        if g.frost == 2 && self.steady >= 2. * SECOND {
            out.physical_pct = 108;
        }
        if g.rage != 0 && self.rage() > 0 {
            out.physical_pct = 100 + self.rage() * (2 + g.rage);
        }
    }

    fn applied(&mut self, h: &Hit, out: &mut Reply) {
        let g = self.gear;
        if self.opener.consume(h) {
            if g.snow != 0 {
                self.actions.stamina += 10 * u16::from(g.snow);
                self.fx.hit(Fx::Snow, h.position);
            }
            if g.feather != 0 {
                self.fx.hit(Fx::Feather, h.position);
            }
        }
        if g.quake != 0 && !h.fixed && h.stun_head && self.quake_cd == 0. {
            self.quake_cd = SECOND;
            self.fx.hit(Fx::Quake, h.position);
        }
        if !h.large {
            return;
        }
        if g.hone != 0 && self.drawn {
            self.honed = true;
        }
        if g.infection && self.engaged && self.frenzy == Frenzy::Clear {
            self.actions.infect = true;
        }
        if self.counter_window > 0. && self.counter == Some(h.spawn) {
            self.counter_window = 0.;
            self.counter_cd = 5. * SECOND;
            self.counter = None;
            out.extra_fixed = if g.counter == 2 { 90 } else { 50 };
            if g.counter == 2 {
                self.actions.stamina += 20;
            }
            self.fx.hit(Fx::Bubble, h.position);
        }
        if self.scales && !self.full {
            self.scales = false;
            self.actions.heal += 20;
            self.fx.play(Fx::Scales);
        }
        if g.chain || g.hunger || g.scales || g.thunder || g.fury || g.kirin || g.charge != 0 {
            self.count_hit(h, out);
        }
    }

    pub(super) fn reset_chain(&mut self) {
        self.chain = Chain::default();
        self.scales_hits = 0;
        self.reset_thunder();
    }

    fn reset_thunder(&mut self) {
        if self.thunder_hits == 3 {
            self.fx.cancel_lead();
        }
        self.thunder_hits = 0;
        self.thunder_part = None;
    }

    fn count_hit(&mut self, h: &Hit, out: &mut Reply) {
        if self.chain.target != Some(h.spawn) {
            self.reset_chain();
            self.chain.target = Some(h.spawn);
        } else if self.chain.age < SECOND / 5. {
            return;
        }
        self.chain.age = 0.;
        self.chain.count = self.chain.count.saturating_add(1);
        let g = self.gear;
        if g.chain && self.chain.count == 5 {
            self.fx.play(Fx::Chain);
        }
        if g.scales && self.full && !self.scales {
            self.scales_hits += 1;
            if self.scales_hits == 5 {
                self.scales = true;
                self.scales_hits = 0;
            }
        }
        if g.thunder && self.thunder_cd <= 0. {
            if self.thunder_part != Some(h.part) {
                self.reset_thunder();
                self.thunder_part = Some(h.part);
            }
            self.thunder_hits += 1;
            if self.thunder_hits == 3 {
                self.fx.hit(Fx::Lead, h.position);
            } else if self.thunder_hits == 4 {
                self.thunder_hits = 0;
                self.thunder_cd = 5. * SECOND;
                out.extra_thunder = f32::from(g.base_attack) * 1.20;
                self.fx.hit(Fx::Thunder, h.position);
            }
        }
        if g.hunger {
            let (hits, hp) = recovery(g.weapon);
            if self.chain.count >= hits {
                self.chain.count = 0;
                self.actions.heal += u16::from(hp);
                self.fx.play(Fx::Hunger);
            }
        }
        if g.kirin || g.fury || g.charge != 0 {
            if self.power > 0. {
                self.chain.count = 0;
            } else if self.chain.count == if g.fury { 6 } else { 5 } {
                self.power = if g.charge == 1 { 15. } else { 20. } * SECOND;
                self.chain.count = 0;
            }
        }
    }
}

// cEquip categories. Independent weapons use the medium cadence.
pub(crate) fn recovery(kind: u16) -> (u8, u8) {
    match kind {
        7 | 9 | 16 | 19 => (4, 20),
        8 | 11 | 13 | 17 => (6, 5),
        18 => (7, 5),
        _ => (5, 10),
    }
}
