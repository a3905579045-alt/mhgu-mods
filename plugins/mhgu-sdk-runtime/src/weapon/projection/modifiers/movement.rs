//! Local adjustments and read-only observations of GU's replayed movements.
use super::{Scope, has_ailment, inline, peer_support, stamina_reduction, with_actor};
use crate::gu::{gu, read, set};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use mhgu_sdk::{
    equipment::modifiers::Support,
    equipment::modifiers::movement::{Adjustment, Art, Evade, Params, Sample, StyleModifiers},
    sync::Shared,
    weapon::style::action,
};

mod events;
mod locomotion;
mod stamina;

pub(super) fn evade_id(actor: u32) -> Option<u32> {
    events::evade_id(actor)
}

pub(super) fn install(base: u32) {
    install_actions(base);
    events::install_style(base);
    stamina::install(base);
    locomotion::install(base);
    forge::install_hook!(base, sheathe);
}

fn install_actions(base: u32) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if !INSTALLED.swap(true, Relaxed) {
        events::install(base);
        forge::install_hook!(base, evade);
    }
}

pub(super) fn enable_peer(base: u32, slot: usize, motion: bool) {
    install_actions(base);
    if motion {
        locomotion::install_motion(base);
    }
    events::enable_peer(slot);
}

pub(super) fn stop_peer(slot: usize) {
    events::stop_peer(slot);
}

pub(super) fn unbind_peer(equipment: u32, next: u32) -> Option<usize> {
    events::unbind_peer(equipment, next)
}

pub(super) fn peer_tick(scope: Scope, support: Support, leaving: bool) {
    events::peer_tick(scope, support, leaving);
}

pub(super) fn peer_attempt(actor: u32) -> Option<(u8, u32, Support)> {
    events::peer_attempt(actor)
}

fn params(actor: u32) -> Option<Params> {
    with_actor(actor, |m| m.movement)
}

fn evade_frames(actor: u32, p: &Params) -> u8 {
    if p.ailment_evade_frames > p.evade_frames && has_ailment(actor) {
        p.ailment_evade_frames
    } else {
        p.evade_frames
    }
}

pub(crate) extern "C" fn style_modifiers(actor: u32) -> StyleModifiers {
    let Some(p) = params(actor) else {
        return StyleModifiers::default();
    };
    let adjustment = events::adjustment(actor);
    StyleModifiers {
        evade_frames: evade_frames(actor, &p).max(adjustment.evade_frames),
        evade_distance: p.evade_distance,
        fixed_cost_cut: stamina::fixed_cut(actor, &p, adjustment.fixed_cost_cut, false),
        evade_cost_cut: adjustment.evade_cost_cut,
    }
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
    events::reset();
}

pub(super) fn tick(actor: u32) {
    let Some(p) = params(actor) else {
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
    if hp <= 0 || max <= 0 {
        reset();
        return;
    }
    if !elapsed.is_finite() || elapsed <= 0. {
        return;
    }
    if let Some(update) = p.update {
        events::observe(
            scope,
            update,
            Sample {
                elapsed,
                ..Default::default()
            },
        );
    }
    if p.low_health_frames == 0 {
        COST.with(|slot| *slot = None);
        return;
    }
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
        let below = i32::from(hp) * 100 <= i32::from(max) * i32::from(p.low_health_percent);
        s.remaining = if below && !s.below {
            f32::from(p.low_health_frames)
        } else {
            (s.remaining - elapsed).max(0.)
        };
        s.below = below;
    });
}

// GU writes the actual evade clock here. Types 1, 5 and 6 use dedicated
// windows. A wall dodge (2), hit recovery (3) and the separate Adept
// counter should all keep their native timers.
#[forge::hook(offset = 0x2a6844)]
unsafe fn evade(actor: u32, kind: u32) -> u32 {
    let out = original!(actor, kind);
    events::native_evade(actor, kind);
    if matches!(kind, 0 | 4 | 7)
        && let Some(p) = params(actor)
        && unsafe { locomotion::ground_evade(actor) }
    {
        let extra = evade_frames(actor, &p);
        let minimum = events::adjustment(actor).evade_frames;
        let window = unsafe { read::<f32>(actor, 11072) };
        if window > 0. && (extra != 0 || minimum != 0) {
            let mut adjusted = window + f32::from(extra);
            if minimum > extra {
                // 2A6934/2A6960 select row 30 without GU Evasion.
                // 2A699C selects row 117 for the heavy bowgun roll.
                // Compare against GU's existing bonus instead of adding to it.
                let base: f32;
                unsafe {
                    core::arch::asm!(
                        "blx {lookup}",
                        lookup = in(reg) forge::mem::text_addr() + 0x282828,
                        in("r0") actor, in("r1") if kind == 7 { 117u32 } else { 30 },
                        lateout("s0") base, clobber_abi("C"),
                    );
                }
                adjusted = adjusted.max(base.min(window) + f32::from(minimum));
            }
            unsafe { set(actor, 11072, adjusted) };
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
