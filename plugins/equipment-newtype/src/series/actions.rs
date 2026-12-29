//! Action completion, actual evasion and direct damage are distinct events.
use super::{Fx, MonsterSpawn, SECOND, State};
use mhgu_sdk::equipment::modifiers::{
    defense::{self, Incoming},
    movement::{Adjustment, Art, Evade, Sample},
};

impl State {
    pub(super) fn stance(&mut self, drawn: bool) {
        if self.drawn == drawn {
            return;
        }
        self.drawn = drawn;
        if drawn {
            if self.gear.feather != 0 && self.sheathed >= 2. * SECOND {
                self.opener.arm(5.);
            }
        } else {
            self.wind = 0.;
            self.steady = 0.;
            if self.gear.feather != 0 {
                self.opener.time = 0.;
            }
            if self.honed {
                self.honed = false;
                self.restore(self.gear.hone, false);
                self.fx.play(Fx::Hone);
            }
        }
        self.sheathed = 0.;
    }

    fn restore(&mut self, amount: u8, evade: bool) {
        match self.gear.weapon {
            11 | 13 => self.actions.reload = amount,
            17 => self.actions.stamina += 15 * u16::from(amount),
            _ => self.actions.restore_sharpness = 5 * amount,
        }
        self.actions.evade_repair = evade;
    }

    pub(super) fn movement(&mut self, s: &Sample, roll: impl FnOnce() -> u32) -> Adjustment {
        let g = self.gear;
        self.stance(s.drawn);
        if g.wind && s.art != Art::None {
            self.wind = 30. * SECOND;
        }
        if g.gold != 0 && s.engaged && !self.latent {
            self.spent += s.stamina_spent;
        }
        if g.frost != 0 {
            if s.launched {
                self.reaction(defense::LAUNCH);
            } else if !s.drawn || s.moving || s.evading || s.sheathing || s.evade != Evade::None {
                self.steady = 0.;
            } else {
                self.steady += s.elapsed;
            }
        }
        if s.evade != Evade::None {
            if g.snow != 0 {
                self.opener.arm(4.);
                self.fx.play(Fx::Snow);
            }
            if g.bladescale && s.evade_drawn && g.weapon != 17 {
                let chance = if matches!(g.weapon, 11 | 13) { 50 } else { 20 };
                if roll() % 100 < chance {
                    self.restore(1, true);
                }
            }
            if g.bubbles && matches!(s.evade, Evade::Roll | Evade::Step) {
                if self.bubble_gap > 5. * SECOND || self.bubble_evade != s.evade {
                    self.bubble_hits = 0;
                }
                self.bubble_evade = s.evade;
                self.bubble_hits += 1;
                self.bubble_gap = 0.;
                if self.bubble_hits >= if s.evade == Evade::Step { 4 } else { 3 } {
                    self.bubble_hits = 0;
                    self.bubbles = 30. * SECOND;
                }
            }
        }
        // Movement is sampled just before advance(). Action edges have no
        // elapsed time, while a clock sample may end a timed benefit.
        Adjustment {
            drawn_speed: 15 * u8::from(self.wind > s.elapsed && s.drawn),
            evade_frames: crate::EVADE_WINDOW_FRAMES[3] * u8::from(self.bubbles > s.elapsed),
            fixed_cost_cut: 30 * u8::from(self.bubbles > s.elapsed),
            evade_cost_cut: 25 * u8::from(g.gust == 2 && self.veil > s.elapsed),
            hunger_speed: 100 * u8::from(g.hunger && !s.engaged),
        }
    }

    pub(super) fn evade(&mut self, attacker: MonsterSpawn) {
        if self.gear.haze {
            self.veil = 10. * SECOND;
        }
        if self.gear.gust != 0 {
            self.veil = if self.gear.gust == 2 { 15. } else { 10. } * SECOND;
            self.fx.play(Fx::Gust);
        }
        if self.gear.counter != 0 && self.counter_cd == 0. {
            self.counter = Some(attacker);
            self.counter_window = 8. * SECOND;
        }
    }

    pub(super) fn incoming(&mut self, h: &mut Incoming) {
        if h.damage == 0 {
            return;
        }
        let g = self.gear;
        if g.guard && h.damage <= 5 {
            h.cut = 100;
            h.ignore |= defense::FLINCH | defense::TRIP;
            self.fx.play(Fx::Guard);
        }
        if g.shield > 0 && self.drawn && h.large && self.shield_cd == 0. {
            h.cut = h.cut.max(if g.shield == 2 { 50 } else { 35 });
            h.ignore |= defense::FLINCH | defense::TRIP;
            if g.shield == 2 {
                h.ignore |= defense::LAUNCH;
            }
            self.shield_cd = if g.shield == 2 { 8. } else { 12. } * SECOND;
            self.fx.play(Fx::Shield);
        }
        if g.frost != 0 && self.steady >= 2. * SECOND {
            h.cut = h.cut.max(if g.frost == 2 { 25 } else { 15 });
            h.ignore |= defense::FLINCH;
            if g.frost == 2 {
                h.ignore |= defense::TRIP;
            }
        }
    }

    pub(super) fn damaged(&mut self) {
        self.full = false;
        self.scales_hits = 0;
        if self.seamless() {
            self.fx.play(Fx::Tempest);
        }
        self.unhurt = 0.;
    }

    pub(super) fn reaction(&mut self, kind: u8) {
        self.bubbles = 0.;
        self.bubble_hits = 0;
        if kind == defense::LAUNCH {
            if self.steady >= 2. * SECOND {
                self.fx.play(Fx::Frost);
            }
            self.steady = 0.;
        }
    }

    pub(super) fn immunity(&self) -> u8 {
        let mut result = 0;
        if self.wind > 0. {
            result |= defense::WIND;
        }
        if self.gear.rage == 2 && self.rage() == 3 {
            result |= defense::ROAR;
        }
        result
    }
}
