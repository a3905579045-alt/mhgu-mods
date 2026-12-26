//! GU 1.4 hunter defense. Only a live, locally bound hunter supplies adjustments.
use super::{inline, resume, with_actor};
use crate::gu::{gu, read, set};
use mhgu_sdk::{equipment::modifiers::defense::Params, sync::Shared};

mod reactions;
mod recovery;
mod status;

fn params(actor: u32) -> Option<Params> {
    with_actor(actor, |m| m.defense)
}

pub(super) fn install(base: u32) {
    reactions::install(base);
    recovery::install(base);
    status::install(base);
    inline(base, 0x2f4a5c, impact);
    inline(base, 0x2a60d8, cost);
    inline(base, 0x2f0ff4, protect);
}

pub(super) fn enter(actor: u32) {
    status::reset();
    recovery::enter(actor);
}

pub(super) fn leave(actor: u32) {
    status::reset();
    recovery::leave(actor);
}

pub(super) fn tick(actor: u32) {
    recovery::tick(actor);
}

fn remaining(cut: u8) -> f32 {
    f32::from(100u8.saturating_sub(cut)) / 100.
}

// 2F4A2C has already excluded nonstandard guards via vtable+1432. R5
// holds the original impact. Keep the stack copy in sync for GU's no-skill
// path and let the weapon's vtable+2168 make the final adjustment.
#[unsafe(naked)]
unsafe extern "C" fn impact() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "mov r1,r5",
        "bl {adjust}",
        "mov r5,r0",
        "str r0,[sp,#4]",
        "mov ip,r1",
        "mov r0,r4",
        "mov r1,#168",
        "bx ip",
        adjust = sym guard_impact,
    );
}

extern "C" fn guard_impact(actor: u32, power: u32) -> u64 {
    let cut = with_actor(actor, |m| m.defense.guard_impact_cut).unwrap_or(0);
    let value = if cut > 0 && power > 0 {
        power.saturating_sub(u32::from(cut)).max(1)
    } else {
        power
    };
    resume(0x2f4a64, value)
}

// 2A609C is the actual guard recoil debit. S0 holds the negative cost
// selected by GU. Tail-call its usual fixed stamina routine, including any
// other active stamina modifiers, before the gauge is clamped to zero.
#[unsafe(naked)]
unsafe extern "C" fn cost() {
    core::arch::naked_asm!(
        "vmov r1,s0",
        "bl {adjust}",
        "vmov s0,r0",
        "mov ip,r1",
        "mov r0,r4",
        "mov r1,#0",
        "pop {{r4,lr}}",
        "bx ip",
        adjust = sym guard_cost,
    );
}

extern "C" fn guard_cost(actor: u32, bits: u32) -> u64 {
    let cost = f32::from_bits(bits);
    let cut = with_actor(actor, |m| m.defense.guard_cost_cut).unwrap_or(0);
    let value = if cut != 0 && cost < 0. {
        (cost * remaining(cut)).to_bits()
    } else {
        bits
    };
    resume(0x2a5ebc, value)
}

// Only GU's successful equipment protection roll reaches 2F0FF4. Failed
// rolls, horns, meals and unmitigable damage take their own native branches.
#[unsafe(naked)]
unsafe extern "C" fn protect() {
    core::arch::naked_asm!(
        "mov r0,r9",
        "mov r1,r7",
        "bl {adjust}",
        "mov r7,r0",
        "mov ip,r1",
        "mov r0,r9",
        "mov r1,#208",
        "bx ip",
        adjust = sym protection,
    );
}

extern "C" fn protection(actor: u32, damage: u32) -> u64 {
    let cut = with_actor(actor, |m| m.defense.protection_cut).unwrap_or(0);
    if cut == 0 || damage == 0 {
        return resume(0x2f0ffc, damage);
    }
    // Match GU's effect (2F1044) and minimum damage. Continue before the
    // independent frenzy, damage reduction and survival checks.
    unsafe {
        let effect: unsafe extern "C" fn(u32, u32) =
            core::mem::transmute(read::<u32>(read(actor, 0), 2220));
        effect(actor, 6);
    }
    let scaled = u64::from(damage) * u64::from(100u8.saturating_sub(cut)) / 100;
    resume(0x2f1078, scaled.max(1) as u32)
}
