//! Adjust signed amounts before GU applies its waivers, elapsed time and clamps.
use super::{Params, active, gu, has_ailment, inline, params, stamina_reduction};
use core::ffi::c_void;

static mut ORIGINAL: *const c_void = core::ptr::null();

pub(super) fn install(base: u32) {
    unsafe {
        forge::sys::hook::forge_hook_create(
            (base + 0x2a3e50) as *const _,
            amount as *const _,
            &raw mut ORIGINAL,
        );
        // The fixed-cost bridge tail-calls this trampoline, even for Classic.
        if !ORIGINAL.is_null() {
            inline(base, 0x2a6080, fixed_cost);
        }
    }
    inline(base, 0x2a5b3c, hunger);
}

// 2A5EBC keeps the initial cost in s16. By 2A6080, s0 already includes
// 156/157, compound skills, bubbles and meals. Recover the caller from
// the push of {r4,r5,r6,lr} and d8, then tail-call 2A3E50 exactly once.
#[unsafe(naked)]
unsafe extern "C" fn fixed_cost() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "ldr r1,[sp,#20]",
        "vmov r2,s16",
        "vmov r3,s0",
        "bl {adjust}",
        "mov ip,r0",
        "vmov s0,r1",
        "mov r0,r4",
        "mov r1,#1",
        "vpop {{d8}}",
        "pop {{r4,r5,r6,lr}}",
        "bx ip",
        adjust = sym fixed_amount,
    );
}

extern "C" fn fixed_amount(actor: u32, caller: u32, raw: u32, bits: u32) -> u64 {
    let value = f32::from_bits(bits);
    let mut next = value;
    if value < 0.
        && let Some(p) = params(actor)
    {
        // 2D1228 spends on wall evades. Normal ladder movement is free.
        // Other users of GU's meal flag (including vaults) are not wall evades.
        let wall = caller == forge::mem::text_addr() + 0x2d1330;
        let cut = cost_cut(actor, &p, true, wall);
        if cut != 0 {
            // Preserve GU penalties and the better of its reduction and ours.
            let basis = f32::from_bits(raw).min(value);
            next = value.max(discount(basis, cut));
        }
    }
    resume(next)
}

// GU passes the signed amount in s0, discrete flag in r1. This entry also
// receives direct adjustments outside the ordinary fixed-cost routine.
#[unsafe(naked)]
unsafe extern "C" fn amount() {
    core::arch::naked_asm!(
        "push {{r0,r1,r4,lr}}",
        "vmov r2,s0",
        "mov r3,lr",
        "bl {adjust}",
        "mov ip,r0",
        "vmov s0,r1",
        "pop {{r0,r1,r4,lr}}",
        "bx ip",
        adjust = sym adjust,
    );
}

extern "C" fn adjust(actor: u32, fixed: u32, bits: u32, caller: u32) -> u64 {
    let site = caller.wrapping_sub(forge::mem::text_addr());
    let value = f32::from_bits(bits);
    let next = match params(actor) {
        // Only the passive recovery in 29CEC4. Ignore forced recovery and refills.
        Some(p) if site == 0x29de64 && value > 0. && p.recovery_speed != 0 => {
            value * (1. + f32::from(p.recovery_speed) / 100.)
        }
        // Exclude incoming stamina damage (2A62EC), riding and Valor drains.
        Some(p) if value < 0. && fixed == 1 && !matches!(site, 0x17967c | 0x2d2820 | 0x120bf2c) => {
            discount(value, cost_cut(actor, &p, true, false))
        }
        Some(p) if value < 0. && fixed == 0 && matches!(site, 0x2a5e24 | 0x2a6228) => {
            let mut cut = cost_cut(actor, &p, false, false);
            // Both continuous paths have already applied the native half-cost
            // skill or one of its compound forms.
            if cut != 0
                && [154, 302, 284, 282, 300]
                    .iter()
                    .any(|&id| unsafe { gu!(0x2864c4, actor, id) } != 0)
            {
                cut = cut.saturating_sub(50) * 2;
            }
            discount(value, cut)
        }
        _ => value,
    };
    resume(next)
}

fn resume(value: f32) -> u64 {
    (u64::from(value.to_bits()) << 32) | unsafe { ORIGINAL as u64 }
}

fn discount(value: f32, cut: u16) -> f32 {
    if cut == 0 {
        value
    } else {
        value * f32::from(100 - cut) / 100.
    }
}

fn cost_cut(actor: u32, p: &Params, fixed: bool, wall: bool) -> u16 {
    let mut cut = if fixed {
        p.fixed_cost_cut
    } else {
        p.continuous_cost_cut
    };
    if wall {
        cut = cut.max(p.wall_cost_cut);
    }
    if fixed && p.ailment_cost_cut > cut && has_ailment(actor) {
        cut = p.ailment_cost_cut;
    }
    if p.low_health_cost_cut > cut && active(actor) {
        cut = p.low_health_cost_cut;
    }
    u16::from(cut).max(stamina_reduction(actor)).min(100)
}

// 2A59E0 keeps natural hunger in s18, separate from s16 (cold). GU skips
// this block entirely for hunger immunity. Keep the real timer and delta.
#[unsafe(naked)]
unsafe extern "C" fn hunger() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "vmov r1,s18",
        "bl {adjust}",
        "vmov s18,r1",
        "mov ip,r0",
        "ldr r0,[r4]",
        "mov r2,#0",
        "bx ip",
        adjust = sym hunger_amount,
    );
}

extern "C" fn hunger_amount(actor: u32, bits: u32) -> u64 {
    let mut rate = f32::from_bits(bits);
    if let Some(p) = params(actor)
        && p.hunger_interval != 0
    {
        rate = rate.min(100. / (100. + f32::from(p.hunger_interval)));
    }
    (u64::from(rate.to_bits()) << 32) | u64::from(forge::mem::text_addr() + 0x2a5b44)
}
