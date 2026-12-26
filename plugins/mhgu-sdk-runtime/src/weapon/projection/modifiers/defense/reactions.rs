//! GU 2EE508 selects the reaction after guard, HP and ailment processing.
use super::*;
use mhgu_sdk::{
    equipment::modifiers::defense::{IGNORE_TRIP, SOFTEN_TRIP},
    weapon::style::action,
};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, wind);
    forge::install_hook!(base, reaction);
    forge::install_hook!(base, dispatch);
}

// GU's small wind types are 4 and 5. Type 6 is large, 7 dragon. Check the
// source rather than a native downgrade of 7 to 6 by an independent buff.
#[forge::hook(offset = 0x2f2874)]
unsafe fn wind(actor: u32, kind: u32) -> u32 {
    let result = original!(actor, kind);
    let index = match kind {
        4 | 5 => 0,
        6 => 1,
        _ => return result,
    };
    if with_actor(actor, |m| m.defense.wind_cut[index]).is_some_and(|cut| cut >= 100) {
        return 0;
    }
    result
}

// The two slot arguments are alternatives for opposite attack directions.
// Leave forced, airborne and status reactions with GU, even when they use
// a short flinch as their lead-in.
#[forge::hook(offset = 0x2f22e8)]
unsafe fn reaction(actor: u32, angle: u32, front: u32, back: u32, facing: u32, forced: u32) -> u32 {
    let Some(p) = params(actor) else {
        return original!(actor, angle, front, back, facing, forced);
    };
    if forced == 0 && unsafe { read::<i16>(actor, 5078) > 0 && read::<u8>(actor, 9477) != 2 } {
        let kind = unsafe { read::<u8>(actor, 12822) };
        match (front, back) {
            (21, 21) if kind == 18 && p.tremor_cut[0] >= 100 => return 0,
            (22, 22) if kind == 19 && p.tremor_cut[1] >= 100 => return 0,
            (0, 1) | (2, 3) | (137, 138)
                if matches!(kind, 1 | 15 | 16 | 34..=36 | 72 | 73)
                    && unsafe {
                        read::<u32>(actor, 10392) < 50
                            && read::<i32>(actor, 10404) <= 0
                            && read::<i32>(actor, 10412) <= 0
                    } =>
            {
                if front == 2 {
                    match p.trip_response {
                        IGNORE_TRIP => return 0,
                        SOFTEN_TRIP => return original!(actor, angle, 0, 1, facing, forced),
                        _ => {}
                    }
                } else if p.ignore_flinch != 0 {
                    return 0;
                }
            }
            _ => {}
        }
    }
    original!(actor, angle, front, back, facing, forced)
}

fn animation_cut(p: Params, slot: u16, kind: u8) -> u8 {
    match (slot, kind) {
        (12..=15 | 80 | 86..=90, 37..=41) => p.roar_cut[0],
        (12..=15 | 80 | 86..=90, 42..=47) => p.roar_cut[1],
        (2 | 3 | 16 | 97 | 101, 4 | 5) => p.wind_cut[0],
        (17 | 97 | 101, 6) => p.wind_cut[1],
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
        (21 | 22, 0, 1) => (9512, p.tremor_cut[usize::from(slot - 21)]),
        (26, 0, 1) => (9512, p.stun_time_cut),
        (26, 1, 1) if unsafe { read::<u8>(actor, 7) } < stage => (9512, p.stun_time_cut),
        (29, 1, 2) => (9512, p.sleep_time_cut),
        // 31 reuses the current timer when paralysis resumes after a fall.
        (30 | 32 | 113 | 114, 0, 1) => (10420, p.paralysis_time_cut),
        (_, 0, 1) => {
            let cut = animation_cut(p, slot, kind);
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
