//! Override individual GU resource decisions. GU still owns the magazine,
//! pouch, sharpness colours, evade counter and guard policy.
use super::{Resource, inline, resume};
use crate::gu::{gu, read};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use mhgu_sdk::{service::on_game_thread, sync::Shared};

pub(super) fn install(base: u32, p: Resource) {
    static EDGE: AtomicBool = AtomicBool::new(false);
    static CRITICAL: AtomicBool = AtomicBool::new(false);
    static AMMO: AtomicBool = AtomicBool::new(false);
    static COATING: AtomicBool = AtomicBool::new(false);
    static EVADE: AtomicBool = AtomicBool::new(false);
    if p.sharpness_save_pct != 0 && !EDGE.swap(true, Relaxed) {
        inline(base, 0x2ad320, sharpness);
    }
    if p.critical_sharpness && !CRITICAL.swap(true, Relaxed) {
        inline(base, 0x176d08, begin);
        inline(base, 0x176dd4, debit);
        inline(base, 0x1770b8, finish);
    }
    if p.ammo_save_pct != 0 && !AMMO.swap(true, Relaxed) {
        inline(base, 0x301738, ammo);
    }
    if p.close_coating_pct != 0 && !COATING.swap(true, Relaxed) {
        inline(base, 0x11b7c24, coating);
    }
    if p.evade_sharpness_pct != 0 && !EVADE.swap(true, Relaxed) {
        inline(base, 0x2dfb78, evade);
    }
}

fn resource(actor: u32) -> Option<Resource> {
    if !on_game_thread() {
        return None;
    }
    super::super::with_actor(actor, |m| m.resource)
}

// 2DF9D0 reaches this addition only for a drawn melee weapon with GU's
// repair ability and missing sharpness. R2 is the action's native progress
// (1628EF0), R3 the weapon thresholds (1628F14). Keep the native comparison,
// reset and single payout. The completion command skips native owners.
#[unsafe(naked)]
unsafe extern "C" fn evade() {
    core::arch::naked_asm!(
        "push {{r0,r3}}", "mov r0,r4", "bl {progress}",
        "mov ip,r1", "mov r1,r0", "pop {{r0,r3}}",
        "str r1,[r0]", "bx ip",
        progress = sym evade_progress,
    );
}

extern "C" fn evade_progress(actor: u32, prior: u32, points: u32, thresholds: u32) -> u64 {
    let mut gain = points;
    if let Some(p) = resource(actor).filter(|p| p.evade_sharpness_pct != 0) {
        let threshold = unsafe {
            let kind = read::<u8>(read(actor, 5060), 1236);
            read::<u32>(thresholds, 4 * u32::from(kind))
        };
        let minimum = (threshold * u32::from(p.evade_sharpness_pct.min(100))).div_ceil(100);
        gain = gain.max(minimum);
    }
    resume(0x2dfb80, prior.wrapping_add(gain))
}

// 2AD288 has accepted a negative, non-fixed change and checked skill 89.
// Replace the whole 85/compound-skill decision, including its random draw.
#[unsafe(naked)]
unsafe extern "C" fn sharpness() {
    core::arch::naked_asm!(
        "mov r0,r4", "mov r1,r5", "bl {adjust}",
        "mov r7,r0", "mov ip,r1",
        "mov r0,r4", "mov r1,#85", "bx ip",
        adjust = sym sharpness_cost,
    );
}

extern "C" fn sharpness_cost(actor: u32, amount: i32) -> u64 {
    let native = || resume(0x2ad328, 0);
    let Some(p) = resource(actor).filter(|p| p.sharpness_save_pct != 0) else {
        return native();
    };
    let cost = if p.sharpness_save_pct >= 100
        || unsafe { gu!(0x27c8f8, actor) } % 100 < u32::from(p.sharpness_save_pct)
    {
        0
    } else {
        amount
    };
    resume(if cost == 0 { 0x2ad48c } else { 0x2ad3c4 }, cost as u32)
}

// 176AD0 calls 178030 (debit) before 17885C (affinity). The first use of
// SP+1C is a store at 17754C. Keep the pending signed cost and fixed flag
// there for this invocation only. Nested contacts have their own stack frame.
#[unsafe(naked)]
unsafe extern "C" fn begin() {
    core::arch::naked_asm!(
        "bl {next}", "mov ip,#0", "str ip,[sp,#0x1c]",
        "str r0,[sp,#0x58]", "bx r1",
        next = sym initialize,
    );
}

extern "C" fn initialize() -> u64 {
    resume(0x176d10, 1f32.to_bits())
}

// Scope the debit to the one call followed by an affinity roll. Patching
// inside 178030 would bypass the style's hitzone and contact hooks on Recomp.
static DEBIT: Shared<Option<(u32, u32)>> = Shared::new(None);

#[unsafe(naked)]
unsafe extern "C" fn debit() {
    core::arch::naked_asm!(
        "mov r1,r6", "bl {contact}", "str r0,[sp,#0x1c]", "bx r1",
        contact = sym contact,
    );
}

extern "C" fn contact(
    manager: u32,
    hit: u32,
    target: u32,
    part: u32,
    point: u32,
    actor: u32,
    factor: u32,
    element: u32,
) -> u64 {
    let defer = resource(actor).is_some_and(|p| p.critical_sharpness);
    let previous = DEBIT.with(|d| core::mem::replace(d, defer.then_some((actor, 0))));
    unsafe {
        gu!(
            0x178030, manager, hit, target, part, point, actor, factor, element
        )
    };
    let pending = DEBIT.with(|d| core::mem::replace(d, previous));
    resume(0x176ddc, pending.map_or(0, |(_, cost)| cost))
}

pub(in crate::weapon) fn defer_sharpness(actor: u32, amount: i32, fixed: u32) -> bool {
    DEBIT.with(|d| {
        let Some((owner, cost)) = d else { return false };
        if *owner != actor || *cost != 0 {
            return false;
        }
        *cost = (fixed << 16) | u32::from(amount as u16);
        true
    })
}

// Use GU's final roll, including any registered critical adjustment. Positive
// hits never enter the ordinary sharpness lottery. A disabled roll can leave
// the previous +84 value in a reused hit buffer, so also check eligibility.
#[unsafe(naked)]
unsafe extern "C" fn finish() {
    core::arch::naked_asm!(
        "mov r0,r5", "mov r1,r6", "ldr r2,[sp,#0x1c]", "ldr r3,[sp,#0x4c]",
        "bl {settle}", "mov ip,r0",
        "vadd.f32 s0,s24,s20", "mov r0,r5", "bx ip",
        settle = sym settle,
    );
}

extern "C" fn settle(actor: u32, hit: u32, pending: u32, bits: u32) -> u32 {
    unsafe {
        if pending != 0
            && !(read::<u8>(hit, 50) & 2 != 0
                && read::<u8>(hit, 84) == 2
                && f32::from_bits(bits) > 1.)
        {
            gu!(0x2ad288, actor, pending as i16 as i32 as u32, pending >> 16);
        }
    }
    forge::mem::text_addr() + 0x1770c0
}

// Only the negative branch of 3016F0. This is the shared bowgun and bow
// pouch debit. Reuse GU's per-shot word, never refund or reroll the magazine.
#[unsafe(naked)]
unsafe extern "C" fn ammo() {
    core::arch::naked_asm!(
        "mov r0,r6", "bl {adjust}", "mov ip,r0",
        "movw r0,#0x2522", "mov r1,#139", "bx ip",
        adjust = sym ammo_cost,
    );
}

extern "C" fn ammo_cost(actor: u32) -> u32 {
    let base = forge::mem::text_addr();
    let Some(p) = resource(actor).filter(|p| p.ammo_save_pct != 0) else {
        return base + 0x301740;
    };
    let roll = unsafe { read::<u16>(actor, 9506) } % 100;
    base + if roll < u16::from(p.ammo_save_pct) {
        0x301778
    } else {
        0x30170c
    }
}

// 11B7AF4: R7 still holds the actual coating before being reused for hit+72.
// GU has resolved the enhanced row in S22. Mode 4 ignores every coating.
#[unsafe(naked)]
unsafe extern "C" fn coating() {
    core::arch::naked_asm!(
        "mov r0,r5", "mov r1,r7", "mov r2,r9", "vmov r3,s22",
        "bl {adjust}", "vmov s22,r0", "mov ip,r1",
        "mov r7,r4", "ldr r1,[r7,#72]!", "bx ip",
        adjust = sym close_rate,
    );
}

extern "C" fn close_rate(actor: u32, kind: u32, mode: u32, bits: u32) -> u64 {
    let mut rate = f32::from_bits(bits);
    if kind == 4
        && mode != 4
        && let Some(p) = resource(actor)
    {
        rate = rate.max(f32::from(p.close_coating_pct) / 100.);
    }
    resume(0x11b7c2c, rate.to_bits())
}
