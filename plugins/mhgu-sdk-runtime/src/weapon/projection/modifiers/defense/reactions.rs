//! GU 2EE508 selects the reaction after guard, HP and ailment processing.
use super::super::live_reactions;
use super::*;
use mhgu_sdk::{
    equipment::modifiers::defense::{
        DragonWind, FLINCH, IGNORE_TRIP, LAUNCH, ROAR, SOFTEN_TRIP, STAGGER, TRIP, WIND,
    },
    weapon::style::action,
};

pub(in super::super) fn install(base: u32) {
    forge::install_hook!(base, wind);
    forge::install_hook!(base, roar);
    forge::install_hook!(base, reaction);
    forge::install_hook!(base, dispatch);
}

// Check before GU can consume a disposable earplug. The same predicate is
// used for the airborne fallback and the mounted hunter's roar check.
#[forge::hook(offset = 0x2f1918)]
unsafe fn roar(actor: u32, kind: u32, mounted: u32, consume: u32) -> u32 {
    if (37..=47).contains(&kind)
        && (with_actor(actor, |m| m.defense.immunity)
            .flatten()
            .is_some_and(|query| query(actor) & ROAR != 0)
            || live_reactions(actor).roar_cut[usize::from(kind >= 42)] >= 100)
    {
        return 1;
    }
    original!(actor, kind, mounted, consume)
}

// GU's small wind types are 4 and 5. Type 6 is large, 7 dragon. Check the
// source rather than a native downgrade of 7 to 6 by an independent buff.
#[forge::hook(offset = 0x2f2874)]
unsafe fn wind(actor: u32, kind: u32) -> u32 {
    let result = original!(actor, kind);
    if result != 0
        && (4..=7).contains(&kind)
        && let Some(p) = params(actor)
    {
        if p.immunity.is_some_and(|query| query(actor) & WIND != 0) {
            return 0;
        }
        let live = live_reactions(actor);
        if kind == 7 {
            return match live.dragon_wind {
                DragonWind::Ignore => 0,
                DragonWind::ReduceToLarge => 6,
                DragonWind::Normal => result,
            };
        }
        let grade = usize::from(kind == 6);
        if p.wind_cut[grade].max(live.wind_cut[grade]) >= 100 {
            return 0;
        }
    }
    result
}

// 2EE508's launch pairs are 4/5, 25/36 (short), 6/7, 117/118 and
// 141/142. 2F1C60 selects 0/1 vs 2/3 by impact and 137/138 for kind 72.
// 2BEE4C launches vertically (38) and 2BBC1C propels the hunter back (67).
// Captures, forced knockdowns and ailments can share the initial motion.
pub(super) fn category(kind: u8, slot: u16) -> u8 {
    match (kind, slot) {
        (37..=47, _) => ROAR,
        (1 | 15 | 16 | 34..=36 | 72 | 73, 0 | 1 | 137 | 138) => FLINCH,
        (1 | 15 | 16 | 34..=36 | 72 | 73, 2 | 3) => TRIP,
        (2 | 3 | 10 | 13 | 30 | 31 | 74, 4..=7 | 25 | 36 | 117 | 118 | 141 | 142)
        | (24, 38)
        | (49, 67) => LAUNCH,
        _ => STAGGER,
    }
}

// The two slot arguments are alternatives for opposite attack directions.
// Leave forced and status reactions with GU, even when they use a short
// flinch as their lead-in. Static flinch/trip modifiers remain grounded.
#[forge::hook(offset = 0x2f22e8)]
unsafe fn reaction(actor: u32, angle: u32, front: u32, back: u32, facing: u32, forced: u32) -> u32 {
    let Some(p) = params(actor) else {
        return original!(actor, angle, front, back, facing, forced);
    };
    if forced == 0 && unsafe { read::<i16>(actor, 5078) > 0 } {
        let kind = unsafe { read::<u8>(actor, 12822) };
        let grounded = unsafe { read::<u8>(actor, 9477) } != 2;
        if grounded
            && matches!((kind, front, back), (18, 21, 21) | (19, 22, 22))
            && tremor_cut(actor, &p, usize::from(kind - 18)) >= 100
        {
            return 0;
        }
        let reaction = category(kind, front as u16);
        if matches!(reaction, FLINCH | TRIP | LAUNCH)
            && !unsafe { mhgu_sdk::hunter::is_restrained(actor) }
        {
            if p.before_hit.is_some() && direct::ignored(actor) & reaction != 0 {
                return 0;
            }
            if grounded {
                match (front, back) {
                    (0, 1) | (137, 138) if p.ignore_flinch != 0 => return 0,
                    (2, 3) if p.trip_response == IGNORE_TRIP => return 0,
                    (2, 3) if p.trip_response == SOFTEN_TRIP => {
                        return original!(actor, angle, 0, 1, facing, forced);
                    }
                    _ => {}
                }
            }
        }
    }
    original!(actor, angle, front, back, facing, forced)
}

fn tremor_cut(actor: u32, p: &Params, grade: usize) -> u8 {
    p.tremor_cut[grade].max(live_reactions(actor).tremor_cut[grade])
}

fn animation_cut(actor: u32, p: &Params, slot: u16, kind: u8) -> u8 {
    match (slot, kind) {
        (12..=15 | 80 | 86..=90, 37..=47) => {
            let grade = usize::from(kind >= 42);
            p.roar_cut[grade].max(live_reactions(actor).roar_cut[grade])
        }
        (2 | 3 | 16 | 97 | 101, 4 | 5) => p.wind_cut[0].max(live_reactions(actor).wind_cut[0]),
        (17 | 97 | 101, 6) => p.wind_cut[1].max(live_reactions(actor).wind_cut[1]),
        _ => 0,
    }
}

// 2B99D4 dispatches GU's damage group (64). Adjust a countdown only on
// the phase transition which initializes it, never on every update. Stun
// (2BCFD0) reloads its timer once per stage, including mash transitions.
#[forge::hook(offset = 0x2b99d4)]
unsafe fn dispatch(actor: u32) -> u32 {
    let Some(p) = params(actor) else {
        return original!(actor);
    };
    let (slot, phase, stage, kind) = unsafe {
        (
            read::<u16>(actor, 9482),
            action::phase(actor),
            read::<u8>(actor, 7),
            read::<u8>(actor, 12822),
        )
    };
    let result = original!(actor);
    if unsafe { action::current(actor) } != (64, slot) {
        return result;
    }
    let next = unsafe { action::phase(actor) };
    let (timer, cut) = match (slot, phase, next) {
        (21 | 22, 0, 1) => (9512, tremor_cut(actor, &p, usize::from(slot - 21))),
        (26, 0, 1) => (9512, p.stun_time_cut),
        (26, 1, 1) if unsafe { read::<u8>(actor, 7) } < stage => (9512, p.stun_time_cut),
        (29, 1, 2) => (9512, p.sleep_time_cut),
        // 31 reuses the current timer when paralysis resumes after a fall.
        (30 | 32 | 113 | 114, 0, 1) => (10420, p.paralysis_time_cut),
        (_, 0, 1) => {
            let cut = animation_cut(actor, &p, slot, kind);
            if (1..100).contains(&cut) {
                // 28E538 resets the base rate on the next action. Leave
                // hitstop and the running motion layer under GU's control.
                let rate = unsafe { read::<f32>(actor, 5296) };
                if rate.is_finite() && rate > 0. {
                    unsafe { action::set_motion_rate(actor, rate / remaining(cut)) };
                }
            }
            return result;
        }
        _ => return result,
    };
    if cut != 0 {
        let duration = unsafe { read::<f32>(actor, timer) };
        if duration > 0. {
            unsafe { set(actor, timer, duration * remaining(cut)) };
        }
    }
    result
}
