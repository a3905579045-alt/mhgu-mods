//! Hunter-local changes at GU's stamina, movement and action entry points.
use super::{Scope, has_ailment, inline, stamina_reduction, with_actor};
use crate::gu::{gu, read, set};
use mhgu_sdk::{equipment::modifiers::movement::Params, sync::Shared, weapon::style::action};

mod locomotion;
mod stamina;

pub(super) fn install(base: u32) {
    stamina::install(base);
    locomotion::install(base);
    forge::install_hook!(base, evade);
    forge::install_hook!(base, sheathe);
}

fn params(actor: u32) -> Option<Params> {
    with_actor(actor, |m| m.movement)
}

struct TimedCost {
    scope: Scope,
    below: bool,
    remaining: f32,
}

static COST: Shared<Option<TimedCost>> = Shared::new(None);

pub(super) fn active(actor: u32) -> bool {
    COST.with(|slot| {
        slot.as_ref()
            .is_some_and(|s| s.scope.actor == actor && s.remaining > 0.)
    })
}

pub(super) fn reset() {
    COST.with(|slot| *slot = None);
}

pub(super) fn tick(actor: u32) {
    let Some(p) = params(actor).filter(|p| p.low_health_frames != 0) else {
        reset();
        return;
    };
    let Some(scope) = Scope::current(actor) else {
        reset();
        return;
    };
    let (hp, max, elapsed) = unsafe {
        (
            read::<i16>(actor, 5078),
            read::<i16>(actor, 5080),
            read::<f32>(actor, 28),
        )
    };
    COST.with(|slot| {
        let s = slot.get_or_insert(TimedCost {
            scope,
            below: false,
            remaining: 0.,
        });
        if s.scope != scope {
            s.scope = scope;
            s.below = false;
            s.remaining = 0.;
        }
        if hp <= 0 || max <= 0 {
            s.remaining = 0.;
            s.below = false;
        } else if elapsed > 0. && elapsed.is_finite() {
            let below = i32::from(hp) * 100 <= i32::from(max) * i32::from(p.low_health_percent);
            s.remaining = if below && !s.below {
                f32::from(p.low_health_frames)
            } else {
                (s.remaining - elapsed).max(0.)
            };
            s.below = below;
        }
    });
}

// GU writes the actual evade clock here. Types 1, 5 and 6 use dedicated
// windows. A wall dodge (2), hit recovery (3) and the separate Adept
// counter should all keep their native timers.
#[forge::hook(offset = 0x2a6844)]
unsafe fn evade(actor: u32, kind: u32) -> u32 {
    let out = original!(actor, kind);
    if matches!(kind, 0 | 4 | 7)
        && let Some(p) = params(actor)
        && unsafe { locomotion::ground_evade(actor) }
    {
        let mut extra = p.evade_frames;
        if p.ailment_evade_frames > extra && has_ailment(actor) {
            extra = p.ailment_evade_frames;
        }
        if extra != 0 {
            let window = unsafe { read::<f32>(actor, 11072) };
            if window > 0. {
                unsafe { set(actor, 11072, window + f32::from(extra)) };
            }
        }
    }
    out
}

// The ordinary standing and moving sheathe share 2CDB38. GU sets the base
// speed on entry and resets it on action change. Valor has its own dispatcher.
#[forge::hook(offset = 0x2cdb38)]
unsafe fn sheathe(actor: u32, moving: u32, variant: u32) -> u32 {
    let start = unsafe { action::waiting_to_start(actor) };
    let out = original!(actor, moving, variant);
    if start
        && let Some(p) = params(actor)
        && p.sheathe_time_cut != 0
    {
        unsafe { shorten_motion(actor, p.sheathe_time_cut) };
    }
    out
}

unsafe fn shorten_motion(actor: u32, cut: u8) {
    let rate = unsafe { read::<f32>(actor, 5296) };
    if rate > 0. && cut < 100 {
        unsafe { action::set_motion_rate(actor, rate * 100. / f32::from(100 - cut)) };
    }
}
