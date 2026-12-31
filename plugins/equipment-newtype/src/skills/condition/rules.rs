use mhgu_sdk::equipment::modifiers::{
    condition::*,
    defense::{DragonWind, Reactions},
};

const SECOND: f32 = 60.;

fn defiance(params: &Params, enraged: bool) -> u8 {
    if enraged { params.data[0] >> 4 } else { 0 }
}

pub(crate) extern "C" fn reactions(_: u32, params: &Params, enraged: bool) -> Reactions {
    let level = defiance(params, enraged);
    let cut = match level {
        0 => return Reactions::default(),
        1 => [100, 0],
        2 => [100, 50],
        _ => [100, 100],
    };
    Reactions {
        roar_cut: cut,
        wind_cut: cut,
        tremor_cut: cut,
        dragon_wind: match level {
            4 => DragonWind::ReduceToLarge,
            5 => DragonWind::Ignore,
            _ => DragonWind::Normal,
        },
    }
}

pub(crate) fn heroics_bonus(level: u8) -> (u16, i16) {
    (
        [0, 0, 5, 5, 10, 15][level as usize],
        if level < 3 { 50 } else { 100 },
    )
}

#[derive(Default)]
pub(super) struct Timers {
    combat: f32,
    damage: u32,
    latent: f32,
    full: f32,
    grace: f32,
    guard_age: Option<f32>,
    draw_age: Option<f32>,
    offensive: f32,
    ailments: (u64, u32),
    recovery: f32,
}

impl Timers {
    pub(super) fn advance(
        &mut self,
        params: &Params,
        s: &Sample,
        heroics_line: u8,
        charged: bool,
    ) -> Adjustment {
        let [
            rage,
            peak,
            resentment,
            heroics,
            latent,
            might,
            guard_and_draw,
            recovery,
        ] = params.data;
        let guard = guard_and_draw & 0xf;
        let draw = guard_and_draw >> 4;
        let mut out = Adjustment::default();
        if rage != 0 && s.enraged {
            let agitator = rage & 0xf;
            out.active |= ENRAGED;
            out.attack += 4 * i16::from(agitator);
            out.affinity += [0, 5, 5, 7, 7, 10][agitator as usize];
            out.defense += [0, 0, 5, 10, 20, 30][defiance(params, s.enraged) as usize];
        }
        if params.watch & FULL_HEALTH != 0
            && s.health == s.max_health
            && (peak != 0 || s.native_full_health)
        {
            out.active |= FULL_HEALTH;
            out.attack += [0, 5, 10, 20][peak as usize];
        }
        if params.watch & RED_HEALTH != 0 && s.health < s.red_health {
            out.active |= RED_HEALTH;
            out.attack += 5 * i16::from(resentment);
        }
        if heroics > 0
            && i32::from(s.health) * 100 <= i32::from(s.max_health) * i32::from(heroics_line)
        {
            out.active |= LOW_HEALTH;
            let (attack, defense) = heroics_bonus(heroics);
            out.attack_bp = 100 * attack;
            out.defense += defense;
        }
        if params.watch & FAINTED != 0 && s.faints != 0 {
            out.active |= FAINTED; // GU 189 applies the two capped multipliers.
        }
        if latent > 0 && self.latent(s, charged) {
            out.active |= COMBAT_BONUS;
            out.affinity += 10 * i16::from(latent);
            out.stamina_reduction = if latent < 3 { 30 } else { 50 };
        }
        if might > 0 && self.might(s, might) {
            out.active |= FULL_STAMINA;
            out.affinity += 10 * i16::from(might);
        }
        if !s.drawn {
            self.draw_age = None;
        } else if draw > 0 {
            // Keep the expired timer until a real sheathe. A rebind is not a draw.
            let duration = 5. * SECOND;
            let age = self
                .draw_age
                .get_or_insert(if s.reset { duration } else { 0. });
            *age += s.elapsed;
            if *age < duration {
                out.active |= STANCE_CHANGE;
                out.affinity += [0, 10, 25, 40][draw as usize];
            }
        }
        if guard > 0 && self.guard(s) {
            out.active |= TIMED_GUARD;
            // Multiply both factors against the same unmodified base, rounding once.
            let percent = 5 * u16::from(guard);
            out.attack_bp += percent * (100 + out.attack_bp / 100);
        }
        if recovery > 0 && self.recovered(s) {
            out.active |= RECOVERED;
            out.attack += 9 + 3 * i16::from(recovery);
            out.element = 3 * i16::from(recovery);
            out.status_percent = 5 * u16::from(recovery);
        }
        out
    }

    fn latent(&mut self, s: &Sample, charged: bool) -> bool {
        if self.latent > 0. {
            self.latent = (self.latent - s.elapsed).max(0.);
        } else {
            if s.engaged {
                self.combat += s.elapsed;
            }
            self.damage = self.damage.saturating_add(s.damage);
            if charged || self.combat >= 300. * SECOND || self.damage >= 180 {
                self.latent = 120. * SECOND;
                self.combat = 0.;
                self.damage = 0;
            }
        }
        self.latent > 0.
    }

    fn might(&mut self, s: &Sample, level: u8) -> bool {
        self.grace = (self.grace - s.elapsed).max(0.);
        if s.max_stamina > 0. && s.stamina >= s.max_stamina {
            self.full += s.elapsed;
            if self.full >= 5. * SECOND {
                self.grace = if level == 1 { 2. * SECOND } else { 3. * SECOND };
            }
        } else {
            self.full = 0.;
        }
        self.grace > 0.
    }

    fn guard(&mut self, s: &Sample) -> bool {
        self.offensive = (self.offensive - s.elapsed).max(0.);
        // Settlement may already have switched to recoil and cleared the stance.
        if s.guarding {
            self.guard_age = Some(self.guard_age.unwrap_or(0.) + s.elapsed);
        }
        if s.guarded && self.guard_age.is_some_and(|age| age <= SECOND / 2.) {
            self.offensive = 12. * SECOND;
        }
        if !s.guarding {
            self.guard_age = None;
        }
        self.offensive > 0.
    }

    fn recovered(&mut self, s: &Sample) -> bool {
        // Clearing one family counts even if another remains active.
        if self.ailments.0 & !s.ailments != 0 || self.ailments.1 & !s.blights != 0 {
            self.recovery = 90. * SECOND;
        } else {
            self.recovery = (self.recovery - s.elapsed).max(0.);
        }
        self.ailments = (s.ailments, s.blights);
        self.recovery > 0.
    }
}
