//! Change only the movement produced by a particular GU action.
use super::{action, gu, inline, params, read, set, shorten_motion};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, dive);
    forge::install_hook!(base, landing);
    forge::install_hook!(base, airborne);
    // Leave the motion vtable target available to styles.
    inline(base, 0x29c03c, motion_call);
    inline(base, 0x2ec130, dive_skill);
}

// 2CBFCC -> 2CF8A4, vtable+1916/+1936 and weapon step handlers.
// 1169A7C, 117F3B8 and 118D334 dispatch weapon-local grounded evasions.
// Do not scale wall jumps, Aerial vaults, Adept follow-ups or Hunter Arts.
pub(super) unsafe fn ground_evade(actor: u32) -> bool {
    match unsafe { action::current(actor) } {
        (
            1,
            6
            | 7
            | 55..=67
            | 158..=160
            | 196
            | 198
            | 204
            | 207
            | 232
            | 265
            | 283..=285
            | 314
            | 382..=384,
        ) => true,
        (16, slot) => {
            let kind = unsafe { read::<u8>(read(actor, 5060), 1236) };
            matches!((kind, slot),
                (1, 25) | (4, 53 | 54 | 74..=76 | 86 | 112 | 114 | 119 | 120)
                    | (5, 82..=87 | 94..=96))
        }
        _ => false,
    }
}

// 29C03C: mov r0,r4 / blx r1. The next instruction reloads r0 from r4.
#[unsafe(naked)]
unsafe extern "C" fn motion_call() {
    core::arch::naked_asm!("mov r0,r4", "bl {step}", "bx r0", step = sym motion);
}

extern "C" fn motion(actor: u32, advance: unsafe extern "C" fn(u32)) -> u32 {
    let gain = params(actor).map_or(0, |p| {
        // The sheathed crouch table (1002) binds slow and fast walk, not
        // the bowgun's weapon-specific crouch or the transition to standing.
        if p.crouch_speed != 0 && matches!(unsafe { action::current(actor) }, (2, 6 | 7)) {
            p.crouch_speed
        } else if p.evade_distance != 0 && unsafe { ground_evade(actor) } {
            p.evade_distance
        } else {
            0
        }
    });
    unsafe {
        if gain == 0 {
            advance(actor);
        } else {
            // 281EF8 integrates the clip including blends. Add only its X/Z
            // delta before 2E7AA0 checks walls. Never amplify external pushes.
            let before: [f32; 3] = read(actor, 64);
            advance(actor);
            for (offset, start) in [(64, before[0]), (72, before[2])] {
                let end = read::<f32>(actor, offset);
                set(
                    actor,
                    offset,
                    end + (end - start) * (f32::from(gain) / 100.),
                );
            }
        }
    }
    forge::mem::text_addr() + 0x29c044
}

// GU checks input 66, stamina, stance and action group before 2EC130.
// Keep 66F5C's same-area monster check and the sprint mask at 2EC1D8.
#[unsafe(naked)]
unsafe extern "C" fn dive_skill() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "bl {branch}",
        "mov ip,r0",
        "mov r0,r4",
        "mov r1,#157",
        "bx ip",
        branch = sym dive_branch,
    );
}

extern "C" fn dive_branch(actor: u32) -> u32 {
    forge::mem::text_addr()
        + match params(actor).map_or(0, |p| p.forward_dive) {
            1.. => 0x2ec1a8,   // forward dive eligible
            ..=-1 => 0x2ea82c, // ordinary panic-run check
            0 => 0x2ec138,     // original 2864C4(actor, 157)
        }
}

// 1:36 enters clip 47 with velocity and acceleration rotated by GU.
// Scale once on launch. Leave vertical velocity, gravity and landing intact.
#[forge::hook(offset = 0x2d1dbc)]
unsafe fn dive(actor: u32) -> u32 {
    let phase = unsafe { action::phase(actor) };
    let out = original!(actor);
    if phase == 1
        && unsafe { action::phase(actor) } == 2
        && let Some(p) = params(actor)
        && p.dive_distance != 0
    {
        let gain = 1. + f32::from(p.dive_distance) / 100.;
        for offset in [4112, 4120, 4128, 4136] {
            unsafe { set(actor, offset, read::<f32>(actor, offset) * gain) };
        }
    }
    out
}

// 2BB164 switches from flight to clip 1015 at ground contact. Speed up
// this recovery only. GU retains its input, stun and get-up decisions.
#[forge::hook(offset = 0x2bb164)]
unsafe fn landing(actor: u32, direction: u32) -> u32 {
    let phase = unsafe { action::phase(actor) };
    let out = original!(actor, direction);
    if phase == 1
        && direction <= 1
        && let Some(p) = params(actor)
        && p.landing_time_cut != 0
        && unsafe {
            action::phase(actor) == 2
                && matches!(action::current(actor), (64, 6 | 7))
                && read::<u8>(actor, 11988) != 0
                && action::weapon_drawn(actor)
                && read::<i16>(actor, 5078) > 0
                && !action::forced(actor)
                && gu!(0x2f1900, actor) == 0
                && gu!(0x2a98ac, actor) == 0
        }
    {
        unsafe { shorten_motion(actor, p.landing_time_cut) };
    }
    out
}

// 2EE508 queries this resistance after normal poise. Limit it to GU's light
// reaction group in airborne movement mode (2A8E08), with no status override.
#[forge::hook(offset = 0x2f147c)]
unsafe fn airborne(actor: u32, kind: u32) -> u32 {
    if matches!(kind, 1 | 15 | 16 | 34..=36 | 72 | 73)
        && params(actor).is_some_and(|p| p.airborne_flinch_resist)
        && unsafe {
            read::<u8>(actor, 9477) == 2
                && read::<i16>(actor, 5078) > 0
                && read::<u32>(actor, 10392) < 50
                && read::<i32>(actor, 10412) <= 0
                && read::<i32>(actor, 10404) <= 0
                && read::<i32>(actor, 10560) <= 0
        }
    {
        return 1;
    }
    original!(actor, kind)
}
