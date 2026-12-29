//! Shot-specific attributes. A bow's own element already came from cEquip.
//! Ammunition and coatings instead supply a separate value on the hit.
use super::with_actor;
use crate::gu::{read, set};
use mhgu_sdk::weapon::Element;

pub(super) fn install(base: u32) {
    super::inline(base, 0x11b87b8, coating);
}

// 2ACFB8 translates GU equipment element IDs into these hit flags.
fn adjusted(actor: u32, flags: u32, amount: u32) -> u32 {
    if amount == 0 {
        return amount;
    }
    let element = match flags {
        0x10 => Element::FIRE,
        0x20 => Element::WATER,
        0x40 => Element::THUNDER,
        0x80 => Element::DRAGON,
        0x200 => Element::ICE,
        2 => Element::POISON,
        4 => Element::PARALYSIS,
        1 => Element::SLEEP,
        0x20000 => Element::BLAST,
        _ => return amount,
    };
    let Some(bonus) = with_actor(actor, |m| m.projectile[usize::from(element.id() - 1)]) else {
        return amount;
    };
    let value = amount * (100 + u32::from(bonus.increase_pct)) / 100 + u32::from(bonus.add);
    let adjusted = super::condition::projectile(actor, element, value);
    if adjusted == amount {
        amount
    } else {
        adjusted.min(400)
    }
}

// 470E70 uses the projectile's hit at +5032. Leave its physical field intact.
pub(super) unsafe fn round(actor: u32, projectile: u32) {
    unsafe {
        let flags = read::<u32>(projectile, 5104);
        let amount = u32::from(read::<u16>(projectile, 5112));
        let new = adjusted(actor, flags, amount);
        if new != amount {
            set(projectile, 5112, new as u16);
        }
    }
}

// 11B7AF4: R11 marks an inherited weapon value. The four status coatings
// clear it while replacing +72. Reproduce vmov / strh and GU's return value.
#[unsafe(naked)]
unsafe extern "C" fn coating() {
    core::arch::naked_asm!(
        "mov r0,r5",
        "ldr r1,[r4,#72]",
        "vmov r2,s0",
        "mov r3,r11",
        "bl {apply}",
        "strh r0,[r4,#80]",
        "bx r1",
        apply = sym apply_coating,
    );
}

extern "C" fn apply_coating(actor: u32, flags: u32, amount: u32, inherited: u32) -> u64 {
    let amount = if inherited == 0 && matches!(flags, 1 | 2 | 4 | 0x20000) {
        adjusted(actor, flags, amount)
    } else {
        amount
    };
    super::resume(0x11b87c0, amount)
}
