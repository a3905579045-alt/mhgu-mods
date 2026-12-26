//! Scale elapsed time only at the native decrements for ordinary weapon
//! buffs. GU keeps its normal refresh limits, pause conditions and expiry.
use super::{inline, params};
use crate::gu::read;

pub(super) fn install(base: u32) {
    inline(base, 0x119efe8, spirit);
    inline(base, 0x11c1280, demon);
    inline(base, 0x11dd7dc, shield);
    inline(base, 0x11d2fe8, extracts);
    inline(base, 0x11d3028, end_extracts);
}

fn step(actor: u32, resume: u32) -> u64 {
    // DB 11C1664 checks bit 1. Before that mode has been reached, its
    // partial gauge still decays at the native pace.
    let pct = params(actor).map_or(0, |p| p.power_duration_pct);
    let rate = if pct == 0 || (resume == 0x11c1288 && unsafe { read::<u8>(actor, 13168) & 2 == 0 })
    {
        1f32
    } else {
        100. / (100. + f32::from(pct))
    };
    (u64::from(forge::mem::text_addr() + resume) << 32) | u64::from(rate.to_bits())
}

// Each site has loaded S0 = 1. Replay both argument moves and let GU
// 53AA84 subtract actor.delta * S0 and perform the original zero test.
macro_rules! timer {
    ($name:ident, $resume:expr) => {
        #[unsafe(naked)]
        unsafe extern "C" fn $name() {
            extern "C" fn rate(actor: u32) -> u64 {
                step(actor, $resume)
            }
            core::arch::naked_asm!(
                "mov r0,r4", "bl {rate}", "vmov s0,r0",
                "mov ip,r1", "mov r0,r4", "mov r1,r5", "bx ip",
                rate = sym rate,
            );
        }
    };
}

timer!(spirit, 0x119eff0); // +13100, colour only
timer!(demon, 0x11c1288); // +13136, periodic decay, not attacks
timer!(shield, 0x11dd7e4); // +13100, not the art timers at +13104/+13108

// 11D3350 grants red/white/orange at +13096/+13100/+13104, also when all
// three are active. 11D2DFC reuses S16 for later independent timers.
#[unsafe(naked)]
unsafe extern "C" fn extracts() {
    core::arch::naked_asm!(
        "mov r0,r4", "bl {rate}", "vmov s16,r0", "movw r0,#0x3328", "bx r1",
        rate = sym extract_rate,
    );
}

extern "C" fn extract_rate(actor: u32) -> u64 {
    step(actor, 0x11d2ff0)
}

#[unsafe(naked)]
unsafe extern "C" fn end_extracts() {
    core::arch::naked_asm!(
        "bl {resume}", "mov ip,r0",
        "vmov.f32 s16,#1.0", "vmov.f32 s0,s16", "movw r0,#0x3334", "bx ip",
        resume = sym after_extracts,
    );
}

extern "C" fn after_extracts() -> u32 {
    forge::mem::text_addr() + 0x11d3030
}
