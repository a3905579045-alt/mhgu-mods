//! Adjust signed amounts before GU applies its waivers, elapsed time and clamps.
use super::{
    Params, Sample, Scope, action, active, events, gu, has_ailment, inline, locomotion, params,
    read, stamina_reduction,
};
use core::ffi::c_void;

static mut ORIGINAL: *const c_void = core::ptr::null();

pub(super) fn install(base: u32) {
    unsafe {
        forge::sys::hook::forge_hook_create(
            (base + 0x2a3e50) as *const _,
            amount as *const _,
            &raw mut ORIGINAL,
        );
        // Both bridges need the same original GU settlement function.
        if !ORIGINAL.is_null() {
            inline(base, 0x2a6080, fixed_cost);
        }
    }
    inline(base, 0x2a5b3c, hunger);
}

// 2A5EBC keeps the initial cost in s16. By 2A6080, s0 already includes
// 156/157, compound skills, bubbles and meals. GU checks r5 only for == 1
// (wall meal at 2A6018). A style can explicitly identify an evade with 2
// before it commits its blight recovery. Otherwise pass the saved LR.
#[unsafe(naked)]
unsafe extern "C" fn fixed_cost() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "mov r1,r5",
        "vmov r2,s16",
        "vmov r3,s0",
        "vpop {{d8}}",
        "pop {{r4,r5,r6,lr}}",
        "cmp r1,#2",
        "movne r1,lr",
        "b {adjust}",
        adjust = sym fixed_amount,
    );
}

extern "C" fn fixed_amount(actor: u32, source: u32, raw: u32, bits: u32) -> u32 {
    let value = f32::from_bits(bits);
    let mut next = value;
    let p = params(actor);
    if value < 0.
        && let Some(p) = p
    {
        // 2D1228 spends on wall evades. Normal ladder movement is free.
        // Other users of GU's meal flag (including vaults) are not wall evades.
        let site = source.wrapping_sub(forge::mem::text_addr());
        let wall = site == 0x2d1330;
        let adjustment = events::adjustment(actor);
        let cut = fixed_cut(actor, &p, adjustment.fixed_cost_cut, wall);
        if cut != 0 {
            // Preserve GU penalties and the better of its reduction and ours.
            let basis = f32::from_bits(raw).min(value);
            next = value.max(discount(basis, cut));
        }
        let extra = adjustment.evade_cost_cut;
        if extra != 0 && (wall || source == 2 || evade_charge(actor, site)) {
            next = discount(next, u16::from(extra.min(100)));
        }
    }
    settle(actor, 1, next, p)
}

// The fixed charge can precede the timer (2CFD90). Match GU's actual
// debit sites so an unrelated cost, e.g. a guard, cannot get the bonus.
// Light bowgun 119320C tail-calls the debit from three dispatcher arms.
fn evade_charge(actor: u32, site: u32) -> bool {
    if matches!(
        unsafe { action::current(actor) },
        (action::GROUP, action::FIRST..)
    ) {
        // A registered style calls from its NRO. Never inherit its
        // evade for a GU .text caller, e.g. 2C535C -> 2A609C (guard).
        return site >= 0x13efd44 && events::evade_id(actor).is_some();
    }
    matches!(
        site,
        0x2cfd94
            | 0x2dab58
            | 0x2df6c8
            | 0x2df704
            | 0x2e2d28
            | 0x116b790
            | 0x118d914
            | 0x118d940
            | 0x118d9cc
            | 0x11c1f00
    ) && unsafe { locomotion::evade_kind(actor) } != super::Evade::None
}

// GU passes the signed amount in s0, discrete flag in r1. This entry also
// receives direct adjustments outside the ordinary fixed-cost routine.
#[unsafe(naked)]
unsafe extern "C" fn amount() {
    core::arch::naked_asm!(
        "vmov r2,s0",
        "mov r3,lr",
        "b {adjust}",
        adjust = sym adjust,
    );
}

extern "C" fn adjust(actor: u32, fixed: u32, bits: u32, caller: u32) -> u32 {
    let site = caller.wrapping_sub(forge::mem::text_addr());
    let value = f32::from_bits(bits);
    // 179678 -> 2A62EC tail-calls this entry for incoming stamina damage.
    let p = if site == 0x17967c {
        None
    } else {
        params(actor)
    };
    let next = match p {
        // Only the passive recovery in 29CEC4. Ignore forced recovery and refills.
        Some(p) if site == 0x29de64 && value > 0. && p.recovery_speed != 0 => {
            value * (1. + f32::from(p.recovery_speed) / 100.)
        }
        // Keep the native rates for riding and Valor drains.
        Some(p) if value < 0. && fixed == 1 && !matches!(site, 0x2d2820 | 0x120bf2c) => {
            let dynamic = events::adjustment(actor).fixed_cost_cut;
            discount(value, fixed_cut(actor, &p, dynamic, false))
        }
        Some(p) if value < 0. && fixed == 0 && matches!(site, 0x2a5e24 | 0x2a6228) => {
            let mut cut = cost_cut(actor, &p, p.continuous_cost_cut);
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
    settle(actor, fixed, next, p)
}

// GU 2A3E50 can waive the entire debit, scale by elapsed time, and clamp
// against the available stamina. Sample *only* this call, before recovery,
// another debit, or the hunger timer can change the gauge again.
fn settle(actor: u32, fixed: u32, value: f32, p: Option<Params>) -> u32 {
    let update = p.filter(|_| value < 0.).and_then(|p| p.update);
    let before = update.map(|_| unsafe { read::<f32>(actor, 5088) });
    let out;
    unsafe {
        core::arch::asm!(
            "blx {entry}",
            entry = in(reg) ORIGINAL,
            inlateout("r0") actor => out,
            in("r1") fixed, in("s0") value, clobber_abi("C"),
        );
    }
    if let (Some(update), Some(before)) = (update, before) {
        let spent = before - unsafe { read::<f32>(actor, 5088) };
        if spent > 0.
            && spent.is_finite()
            && let Some(scope) = Scope::current(actor)
        {
            events::observe(
                scope,
                update,
                Sample {
                    stamina_spent: spent / 6.,
                    ..Default::default()
                },
            );
        }
    }
    out
}

fn discount(value: f32, cut: u16) -> f32 {
    if cut == 0 {
        value
    } else {
        value * f32::from(100 - cut) / 100.
    }
}

fn fixed_cut(actor: u32, p: &Params, dynamic: u8, wall: bool) -> u16 {
    let mut cut = p.fixed_cost_cut.max(dynamic);
    if wall {
        cut = cut.max(p.wall_cost_cut);
    }
    if p.ailment_cost_cut > cut && has_ailment(actor) {
        cut = p.ailment_cost_cut;
    }
    cost_cut(actor, p, cut)
}

fn cost_cut(actor: u32, p: &Params, mut cut: u8) -> u16 {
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
    if let Some(p) = params(actor) {
        if p.hunger_interval != 0 {
            rate = rate.min(100. / (100. + f32::from(p.hunger_interval)));
        }
        let gain = events::adjustment(actor).hunger_speed;
        if gain != 0 {
            rate *= 1. + f32::from(gain) / 100.;
        }
    }
    (u64::from(rate.to_bits()) << 32) | u64::from(forge::mem::text_addr() + 0x2a5b44)
}
