//! The native Focus and compound-skill branches take precedence. All
//! adjustment sites below are on the fall-through path of those checks.
use super::{inline, params};
use crate::gu::read;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

// One active hunter, one equipped gauge. Carry fractions across small gains
// (notably passive switch-axe recovery) without ever writing a fractional
// value to GU's integer gauge. Drop overflow at the cap and on rebind.
static REMAINDER: AtomicU32 = AtomicU32::new(0);

pub(super) fn reset() {
    REMAINDER.store(0, Relaxed);
}

fn gain(actor: u32, amount: u32, offset: u32) -> u32 {
    let pct = params(actor).map_or(0, |p| p.gauge_gain_pct);
    if pct == 0 || amount == 0 || amount > 100 {
        return amount;
    }
    let hundredths = amount * u32::from(pct) + REMAINDER.load(Relaxed);
    let added = amount + hundredths / 100;
    let current = unsafe { read::<u32>(actor, offset) };
    REMAINDER.store(
        if current.saturating_add(added) >= 100 {
            0
        } else {
            hundredths % 100
        },
        Relaxed,
    );
    added
}

fn spirit_or_demon(actor: u32, amount: u32) -> u32 {
    gain(actor, amount, 10112)
}

fn slash(actor: u32, bits: u32) -> u32 {
    let amount = f32::from_bits(bits);
    let whole = amount as u32;
    let adjusted = gain(actor, whole, 13100);
    if whole == adjusted {
        bits
    } else {
        (amount + (adjusted - whole) as f32).to_bits()
    }
}

fn time_percent(actor: u32) -> u32 {
    100 - u32::from(params(actor).map_or(0, |p| p.charge_time_reduction_pct.min(99)))
}

fn duration(actor: u32, bits: u32) -> u32 {
    match time_percent(actor) {
        100 => bits,
        pct => (f32::from_bits(bits) * (pct as f32 / 100.)).to_bits(),
    }
}

fn elapsed(actor: u32, ticks: u32) -> u32 {
    match time_percent(actor) {
        100 => ticks,
        pct => ticks.saturating_mul(100) / pct,
    }
}

// Each site displaces exactly "mov r0,r4; mov r1,#153" before BL 2864C4.
// The hunter lives in R4, the input in R5 or S16. GU resumes at its negative
// skill check, retaining its original flags, style and gauge clipping logic.
macro_rules! adjust {
    ($base:expr, $site:expr, $scale:ident, $get:literal, $put:literal) => {{
        extern "C" fn scale(actor: u32, value: u32) -> u64 {
            let resume = forge::mem::text_addr() + $site + 8;
            (u64::from(resume) << 32) | u64::from($scale(actor, value))
        }
        #[unsafe(naked)]
        unsafe extern "C" fn hook() {
            core::arch::naked_asm!(
                "mov r0,r4", $get, "bl {scale}", $put,
                "mov ip,r1", "mov r0,r4", "mov r1,#153", "bx ip",
                scale = sym scale,
            );
        }
        inline($base, $site, hook);
    }};
}

pub(super) fn install(base: u32) {
    // 2A309C: long sword / charge blade. 11C1454: dual blades, after its
    // style-specific move table. 11A7968: switch axe, before VCVT.S32.
    adjust!(base, 0x2a3234, spirit_or_demon, "mov r1,r5", "mov r5,r0");
    adjust!(base, 0x11c15f8, spirit_or_demon, "mov r1,r5", "mov r5,r0");
    adjust!(base, 0x11a7a28, slash, "vmov r1,s16", "vmov s16,r0");

    // GS charge threshold, hammer threshold and bow action time.
    adjust!(base, 0x116838c, duration, "vmov r1,s16", "vmov s16,r0");
    adjust!(base, 0x117569c, duration, "vmov r1,s16", "vmov s16,r0");
    adjust!(base, 0x11b7718, duration, "vmov r1,s16", "vmov s16,r0");
    // Bow level and bowgun charge read elapsed time. Neither touches the
    // hunter art gauge or changes the number of available bow levels.
    adjust!(base, 0x11b8a2c, elapsed, "mov r1,r5", "mov r5,r0");
    adjust!(base, 0x118d310, elapsed, "mov r1,r5", "mov r5,r0");
    inline(base, 0x1166ed4, aerial_speed);
}

// 1166CC4 uses the same GS threshold, then sets reciprocal motion speed
// separately. Only the neutral "vmov.f32 s0,#1; b 1166E2C" reaches here.
#[unsafe(naked)]
unsafe extern "C" fn aerial_speed() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "bl {speed}",
        "vmov s0,r0",
        "bx r1",
        speed = sym aerial_factor,
    );
}

extern "C" fn aerial_factor(actor: u32) -> u64 {
    let resume = forge::mem::text_addr() + 0x1166e2c;
    (u64::from(resume) << 32) | u64::from(duration(actor, 1f32.to_bits()))
}
