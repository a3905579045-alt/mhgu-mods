//! Optional elemental damage scaling for a local private hunter loadout.
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

static ENABLED: AtomicBool = AtomicBool::new(false);
static BONUS: AtomicU32 = AtomicU32::new(0);

pub(super) fn set_bonus(percent: u16) {
    BONUS.store(u32::from(percent), Relaxed);
}

pub(super) fn enable() {
    if !ENABLED.swap(true, Relaxed) {
        unsafe {
            forge::sys::hook::forge_hook_create(
                (forge::mem::text_addr() + 0x1772a0) as _,
                apply as _,
                core::ptr::null_mut(),
            );
        }
    }
}

// GU 176AD0 merges the five element hitzones into S20. Both the normal
// and skill 149 paths arrive here, before physical damage is added. R5
// is the resolved attacker for melee and projectiles. Replay the two
// displaced instructions for GU's independent skill 148 (status) check.
#[unsafe(naked)]
unsafe extern "C" fn apply() {
    core::arch::naked_asm!(
        "push {{r4,lr}}",
        "mov r0,r5",
        "vmov r1,s20",
        "bl {scale}",
        "vmov s20,r0",
        "mov ip,r1",
        "pop {{r4,lr}}",
        "mov r0,r5",
        "mov r1,#148",
        "bx ip",
        scale = sym scale,
    );
}

// AAPCS returns the float's bits in R0 and the continuation in R1.
extern "C" fn scale(actor: u32, bits: u32) -> u64 {
    let bonus = BONUS.load(Relaxed);
    let value = f32::from_bits(bits);
    let scaled = if bonus != 0
        && value > 0.
        && super::in_battle(actor)
        && mhgu_sdk::service::on_game_thread()
        && super::bound(unsafe { super::inventory::actor_equipment(actor) })
    {
        (value * ((100 + bonus) as f32 / 100.)).to_bits()
    } else {
        bits
    };
    let resume = forge::mem::text_addr() + 0x1772a8;
    ((resume as u64) << 32) | u64::from(scaled)
}
