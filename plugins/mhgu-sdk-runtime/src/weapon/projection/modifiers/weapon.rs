//! Per-hunter changes at the corresponding GU weapon calculation sites.
use super::{inline, resume};
use crate::gu::{gu, read, set};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use mhgu_sdk::equipment::modifiers::weapon::{self, Params, Resource};

mod charge;
mod duration;
mod melody;
mod preparation;
mod resource;

pub(in crate::weapon) use preparation::peer_action;
pub(super) use preparation::restore;
pub(super) use resource::defer_sharpness;

fn params(actor: u32) -> Option<Params> {
    super::with_actor(actor, |m| m.weapon)
}

pub(super) fn install(base: u32) {
    forge::install_hook!(base, sharpen);
    install_sharpened(base);
    forge::install_hook!(base, change_ammo);
    charge::install(base);
    duration::install(base);
    install_melody(base);
}

pub(super) fn install_sharpened(base: u32) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if !INSTALLED.swap(true, Relaxed) {
        inline(base, 0x2d6870, sharpened);
    }
}

pub(super) fn enable_resource(p: Resource) {
    let base = forge::mem::text_addr();
    resource::install(base, p);
    static PREPARATION: AtomicBool = AtomicBool::new(false);
    if p.preparation && !PREPARATION.swap(true, Relaxed) {
        install_sharpened(base);
        preparation::install(base);
    }
}

/// A recipient may have a healing bonus without any weapon adjustments.
pub(super) fn install_melody(base: u32) {
    melody::install(base);
}

const LOCK: u32 = 10108;
const CAPACITY: u32 = 11140;

pub(super) fn enter(actor: u32) {
    charge::reset();
    capacity(actor, true);
}

pub(super) fn leave(actor: u32) {
    charge::reset();
    capacity(actor, false);
    if active(actor) && unsafe { gu!(0x2864c4, actor, 89) == 0 } {
        unsafe { set(actor, LOCK, 0f32) };
    }
}

/// The original whetstone action stores its food-adjusted stroke count in
/// byte 7 during phase 0. Phase 1 already supports 1, 2 and 3 stroke paths.
#[forge::hook(offset = 0x2d6634)]
unsafe fn sharpen(actor: u32) -> u32 {
    let starting = unsafe { read::<u8>(actor, 5) == 0 };
    let result = original!(actor);
    if starting
        && let Some(p) = params(actor)
        && p.sharpening_strokes_removed > 0
    {
        unsafe {
            let strokes = match read::<u8>(actor, 7) {
                0 => 4 - u8::from(read::<u8>(actor, 11040) != 0) + gu!(0x2864c4, actor, 82) as u8,
                food => food,
            };
            set(
                actor,
                7,
                strokes.saturating_sub(p.sharpening_strokes_removed).max(1),
            );
        }
    }
    result
}

// Only 2D686C reaches this point, after the use was accepted and the item
// consumed. A repair from another source, or an interrupted action, cannot
// start protection. GU owns the timer's countdown (29D35C) and expiry.
#[unsafe(naked)]
unsafe extern "C" fn sharpened() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "bl {start}",
        "mov ip,r0",
        "movw r0,#0x2778",
        "movw r1,#0x2774",
        "bx ip",
        start = sym start_lock,
    );
}

extern "C" fn start_lock(actor: u32) -> u32 {
    if let Some(p) = params(actor)
        && p.sharpness_lock_ticks != 0
        && unsafe { gu!(0x27c7ec, actor, 1) == 0 && gu!(0x2864c4, actor, 89) == 0 }
    {
        unsafe { set(actor, LOCK, f32::from(p.sharpness_lock_ticks)) };
    }
    preparation::notify(actor, weapon::SHARPENED);
    forge::mem::text_addr() + 0x2d6878
}

pub(super) fn active(actor: u32) -> bool {
    params(actor).is_some_and(|p| p.sharpness_lock_ticks != 0)
        && unsafe { read::<f32>(actor, LOCK) > 0. && gu!(0x27c7ec, actor, 1) == 0 }
}

// 11B1350 initializes a gunlance from cEquip + 4 + 854. 11DD730 resets
// ordinary phial capacity to five every update and immediately calls 2AD4F4
// to clamp current ammo. Respect the separately managed Limit Breaker caps.
fn capacity(actor: u32, enable: bool) {
    let Some(p) = params(actor) else { return };
    if p.extra_shells == 0 && p.extra_phials == 0 {
        return;
    }
    unsafe {
        let equipment = read::<u32>(actor, 5060);
        let (base, extra) = match read::<u8>(equipment, 1236) {
            9 if p.extra_shells != 0
                && gu!(0x2864c4, actor, 137) == 0
                && gu!(0x2864c4, actor, 308) == 0 =>
            {
                (read::<u16>(equipment, 858) as u8, p.extra_shells)
            }
            14 if p.extra_phials != 0 && read::<u32>(actor, 13132) == 0 => (5, p.extra_phials),
            _ => return,
        };
        let extended = base.saturating_add(extra);
        let (from, to) = if enable {
            (base, extended)
        } else {
            (extended, base)
        };
        if base != 0 && read::<u8>(actor, CAPACITY) == from {
            set(actor, CAPACITY, to);
        }
    }
}

#[forge::hook(offset = 0x2ad4f4)]
unsafe fn change_ammo(actor: u32, amount: i32) -> u32 {
    if amount >= 0 {
        capacity(actor, true);
    }
    original!(actor, amount)
}
