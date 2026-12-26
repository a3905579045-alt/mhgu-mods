//! GU applies the artillery and food cap at E6D78. The return address
//! distinguishes each damage source before its final integer conversion.
use super::{inline, params, scale};
use crate::gu::{gu, read, set};

pub(super) fn install(base: u32) {
    inline(base, 0xe6d98, capped);
    inline(base, 0x11b0a44, cooldown);
}

// Preserve GU's comparison, write-back and boolean result. The callers
// retain the projectile in R4, or the impact phial's hunter in R7.
#[unsafe(naked)]
unsafe extern "C" fn capped() {
    core::arch::naked_asm!(
        "movgt r0,#1",
        "vstrgt s0,[r1]",
        "push {{r0-r3,ip,lr}}",
        "mov r0,lr",
        "mov r2,r4",
        "mov r3,r7",
        "bl {adjust}",
        "pop {{r0-r3,ip,pc}}",
        adjust = sym ordnance_rate,
    );
}

extern "C" fn ordnance_rate(link: u32, rate: &mut f32, projectile: u32, hunter: u32) {
    let caller = link.wrapping_sub(forge::mem::text_addr());
    let owner = || unsafe { gu!(0x4a1b6c, projectile) };
    let bonus = match caller {
        // Ballista (Plcom_008) and cannon (Plcom_011). No Dragonator.
        0x462ec0 | 0x466e18 => params(owner()).map(|p| p.siege),
        // Gunlance shells including Wyvern's Fire. The fire attribute
        // stays in GU's independent +5112 field.
        0x4764b8 => params(owner()).map(|p| p.shelling),
        // Element phials use 11E00C8 instead of 11E01A0.
        0x11e0284 => params(hunter).map(|p| p.impact_phial),
        // 4718CC is the explosion. Exclude the other GU artillery rounds
        // (internal cannon and chained blasts) as well as the initial bullet.
        0x471988 if matches!(unsafe { gu!(0x4a1b50, projectile) }, 9..=11) => {
            params(owner()).map(|p| p.crag_explosion)
        }
        _ => None,
    };
    if let Some(bonus) = bonus.filter(|&bonus| bonus != 0) {
        *rate = scale(*rate, bonus);
    }
}

// 11B086C sets the timer once after 11AA480 and its optional variant
// adjustment. Neither a normal overheat nor a later timer tick comes here.
#[unsafe(naked)]
unsafe extern "C" fn cooldown() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "bl {adjust}",
        "mov ip,r0",
        "movw r0,#0x332c",
        "mov r1,r4",
        "bx ip",
        adjust = sym wyvern_timer,
    );
}

extern "C" fn wyvern_timer(actor: u32) -> u32 {
    if let Some(p) = params(actor)
        && p.wyvern_cooldown_cut != 0
    {
        let remaining = 100u8.saturating_sub(p.wyvern_cooldown_cut);
        unsafe {
            let ticks = read::<f32>(actor, 13096);
            if ticks > 0. && ticks.is_finite() {
                set(actor, 13096, ticks * (f32::from(remaining) / 100.));
            }
        }
    }
    forge::mem::text_addr() + 0x11b0a4c
}
