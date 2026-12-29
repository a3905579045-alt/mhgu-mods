//! Scope the overrides to the performer's synchronous delivery. The local
//! recipient of another player's melody must never supply its modifiers.
use super::{
    super::{local, with_actor},
    inline, params,
};
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed};
use mhgu_sdk::{equipment::modifiers::weapon::Melody, service::on_game_thread};

pub(super) fn install(base: u32) {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Relaxed) {
        return;
    }
    forge::install_hook!(base, perform);
    forge::install_hook!(base, self_performance);
    forge::install_hook!(base, melody_row);
    inline(base, 0x2b0420, heal);
    inline(base, 0x2b0a98, heal_with_buff);
    inline(base, 0x2afd3c, heal_companion);
}

struct Performance {
    duration: u8,
    healing: u8,
    row: [u16; 8],
}

// GU consumes each row before looking up another (including compound songs).
// Keep the copy on the game-thread stack, and restore the outer scope on
// reentry. Never publish the copy to menus, the renderer or the native table.
static CURRENT: AtomicPtr<Performance> = AtomicPtr::new(core::ptr::null_mut());

fn deliver(p: Option<Melody>, run: impl FnOnce() -> u32) -> u32 {
    if !on_game_thread() {
        return run();
    }
    let p = p.unwrap_or_default();
    let mut current = Performance {
        duration: p.duration_pct,
        healing: p.healing_pct,
        row: [0; 8],
    };
    let previous = CURRENT.swap(&raw mut current, Relaxed);
    let result = run();
    CURRENT.store(previous, Relaxed);
    result
}

// 11C4DDC / 11C7A38 / 11C8F88 / 11C9B64 all pass -1 for a local
// performance. Network reception at 20B888 passes the actual room slot.
#[forge::hook(offset = 0x278460)]
unsafe fn perform(manager: u32, first: u32, second: u32, area: u32, slot: i32) -> u32 {
    let p = if slot == -1 {
        local(|m| m.weapon.melody)
    } else if (0..4).contains(&slot) && manager != 0 {
        let source = unsafe { crate::gu::read::<u32>(manager, 28 + 4 * slot as u32) };
        crate::weapon::profile::public::support(source).map(|p| p.weapon.melody)
    } else {
        None
    };
    deliver(p, || original!(manager, first, second, area, slot))
}

// The self-only performance calls 2AFF84 directly without 278460.
#[forge::hook(offset = 0x11c9fc8)]
unsafe fn self_performance(actor: u32, art: u32) -> u32 {
    deliver(params(actor).map(|p| p.melody), || original!(actor, art))
}

fn increased(value: u16, pct: u8) -> u16 {
    (u32::from(value) * (100 + u32::from(pct)) / 100).min(u32::from(u16::MAX)) as u16
}

// 13F2B0 tail-branches to this reader. 2AFF84 and 112A030 use +8/+10
// for base time/extension and +12/+14 for a native boosted performance.
#[forge::hook(offset = 0x12ad80)]
unsafe fn melody_row(table: u32, effect: u32) -> u32 {
    let row = original!(table, effect);
    let current = CURRENT.load(Relaxed);
    if row == 0 || current.is_null() || !on_game_thread() {
        return row;
    }
    unsafe {
        let p = &mut *current;
        if p.duration == 0 {
            return row;
        }
        p.row = (row as *const [u16; 8]).read_unaligned();
        for i in [4, 5] {
            p.row[i] = increased(p.row[i], p.duration);
            p.row[i + 2] = p.row[i + 2].max(p.row[i]);
        }
        p.row.as_ptr() as u32
    }
}

// GU sends these three song heals straight to vtable+1264. They bypass
// 2A4804 (items) and 11DE170 (charge blade phials), which have their own
// recipient checks. Apply the performer's bonus first, then the recipient's.
extern "C" fn recovery<const RESUME: u32>(recipient: u32, amount: u32) -> u64 {
    let mut value = amount;
    if on_game_thread() {
        let current = CURRENT.load(Relaxed);
        if !current.is_null() {
            value = u32::from(increased(value as u16, unsafe { (*current).healing }));
        }
        let bonus = with_actor(recipient, |m| m.defense.healing_bonus).unwrap_or(0);
        value = u32::from(increased(value as u16, bonus));
    }
    (u64::from(forge::mem::text_addr() + RESUME) << 32) | u64::from(value)
}

macro_rules! recovery_call {
    ($name:ident, $actor:literal, $target:literal, $resume:expr) => {
        #[unsafe(naked)]
        unsafe extern "C" fn $name() {
            core::arch::naked_asm!(
                $actor, "push {{r0,r3}}", "bl {scale}",
                "mov lr,r1", "mov r1,r0", "pop {{r0,r3}}", "mov r2,#0", $target,
                scale = sym recovery::<$resume>,
            );
        }
    };
}

recovery_call!(heal, "mov r0,r10", "bx r7", 0x2b0428);
recovery_call!(heal_with_buff, "mov r0,r10", "bx r3", 0x2b0aa0);
recovery_call!(heal_companion, "mov r0,r4", "bx r3", 0x2afd44);
