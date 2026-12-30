//! Change only the movement produced by a particular GU action.
use super::{Evade, action, events, gu, inline, params, read, set, shorten_motion};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, dive);
    forge::install_hook!(base, landing);
    forge::install_hook!(base, airborne);
    install_motion(base);
    inline(base, 0x2ec130, dive_skill);
}

pub(super) fn install_motion(base: u32) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if !INSTALLED.swap(true, Relaxed) {
        // Leave the motion vtable target available to styles.
        inline(base, 0x29c03c, motion_call);
    }
}

// 2CBFCC -> 2CF8A4, vtable+1916/+1936 and weapon-specific handlers.
// The long-window roll and Aerial vaults have their own GU timers.
pub(super) unsafe fn ground_evade(actor: u32) -> bool {
    !matches!(unsafe { action::current(actor) }, (1, 27))
        && matches!(unsafe { evade_kind(actor) }, Evade::Roll | Evade::Step)
}

// Distance alone can be active, with no observer or timer hook for this
// action. Check the exact registered style and slot, not a previous evade.
unsafe fn extended_step(actor: u32) -> bool {
    let (group, slot) = unsafe { action::current(actor) };
    if let Some(id) = action::custom_id(group, slot) {
        return unsafe { crate::weapon::style::actor_entry(actor) }
            .is_some_and(|entry| entry.extends_step(id));
    }
    unsafe { ground_evade(actor) }
}

pub(super) unsafe fn evade_kind(actor: u32) -> Evade {
    let weapon = || unsafe { read::<u8>(read(actor, 5060), 1236) };
    match unsafe { action::current(actor) } {
        (1, 6 | 7 | 27 | 158 | 196 | 232 | 314) => Evade::Roll,
        // 2DA61C variants 0 and 4 and dual blades' 11C1E30 spend once
        // and set a second timer after takeoff. The free follow-ups don't.
        (1, 166 | 187 | 198) => Evade::Aerial,
        (1, 64..=67 | 204 | 207 | 265 | 283..=285 | 382..=384) => Evade::Step,
        // 2DFCE8 / 1195884 call 2DF630 with type 1. Match GU's actual
        // roll/step split for blight recovery, including the stance switch
        // in vtable+860 (11DD71C) and the native light bowgun styles.
        (1, 13 | 14 | 55..=63 | 159 | 160) => match weapon() {
            0 | 1 | 2 | 4 | 7 | 11..=13 => Evade::Roll,
            6 if matches!(unsafe { read::<u8>(read(actor, 5060), 1241) }, 1 | 3) => Evade::Roll,
            14 if unsafe { read::<u32>(actor, 13096) } != 1 => Evade::Roll,
            _ => Evade::Step,
        },
        // 1169A7C, 117F3B8 and 118D334 dispatch weapon-local evasions.
        (16, slot) => match (weapon(), slot) {
            (1, 25) | (6, 82..=87 | 94..=96) => Evade::Step,
            (4, 53 | 54 | 74..=76 | 86 | 112 | 114 | 119 | 120) => Evade::Roll,
            _ => Evade::None,
        },
        _ => Evade::None,
    }
}

// 2E5810 selects the drawn gait (including bowgun 5042/5043 and 5034).
// 2C5B18 binds guard walk 5011. Hammer 11714F8 and bow 11B484C use
// 5131 and 5005 with analog steering, unlike stationary charges and recoil.
unsafe fn walking(actor: u32) -> bool {
    let current = unsafe { action::current(actor) };
    let gait = match current {
        (2, 0..=2 | 5..=7 | 9 | 11..=16 | 18 | 20 | 22 | 24 | 30 | 47..=50) | (32, 6) => true,
        (16, action::FIRST..) => {
            // SDK bind_drawn_ground uses GU's walk + sprint flags.
            unsafe { read::<u32>(actor, 9488) & 0x180 == 0x180 }
        }
        (16, slot @ (13 | 17 | 41)) => {
            let eq = unsafe { read::<u32>(actor, 5060) };
            eq != 0
                && matches!(
                    (unsafe { read::<u8>(eq, 1236) }, slot),
                    (2, 17 | 41) | (10, 13)
                )
        }
        _ => false,
    };
    gait && unsafe { read::<u8>(actor, 9477) != 2 }
}

// 29C03C: mov r0,r4 / blx r1. The next instruction reloads r0 from r4.
#[unsafe(naked)]
unsafe extern "C" fn motion_call() {
    core::arch::naked_asm!("mov r0,r4", "bl {step}", "bx r0", step = sym motion);
}

extern "C" fn motion(actor: u32, advance: unsafe extern "C" fn(u32)) -> u32 {
    let p = params(actor);
    // 27C97C clears a peer's input before dispatch. Both roles use GU's
    // gait and actual root displacement. Only local input can be sampled.
    let on_move = match p {
        Some(p) => p.update.is_some() && unsafe { walking(actor) && gu!(0x27e608, actor, 0) != 0 },
        None => events::enabled_peer(actor) && unsafe { walking(actor) },
    };
    let gain = p.map_or(0, |p| {
        // The sheathed crouch table (1002) binds slow and fast walk, not
        // the bowgun's weapon-specific crouch or the transition to standing.
        if p.crouch_speed != 0 && matches!(unsafe { action::current(actor) }, (2, 6 | 7)) {
            p.crouch_speed
        } else if p.evade_distance != 0 && unsafe { extended_step(actor) } {
            p.evade_distance
        } else if on_move && unsafe { action::weapon_drawn(actor) } {
            events::adjustment(actor).drawn_speed
        } else {
            0
        }
    });
    unsafe {
        if gain == 0 && !on_move {
            advance(actor);
        } else {
            // 281EF8 integrates the clip including blends. Add only its X/Z
            // delta before 2E7AA0 checks walls. Never amplify external pushes.
            let before: [f32; 3] = read(actor, 64);
            advance(actor);
            let mut moved = false;
            for (offset, start) in [(64, before[0]), (72, before[2])] {
                let end = read::<f32>(actor, offset);
                moved |= end != start;
                if gain != 0 {
                    set(
                        actor,
                        offset,
                        end + (end - start) * (f32::from(gain) / 100.),
                    );
                }
            }
            if moved && on_move {
                events::moved(actor);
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
