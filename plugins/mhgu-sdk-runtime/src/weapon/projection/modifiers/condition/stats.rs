//! E1FE4 calls four independent hunter calculators. Each consumes a fresh
//! E0B54 base field and writes a separate final result. Keep the private
//! weapon row, stance and raw cEquip fields unchanged outside that call.
use super::{Adjustment, cached, in_battle};
use crate::gu::{gu, read, set};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, attack);
    forge::install_hook!(base, attributes);
    forge::install_hook!(base, defense);
    forge::install_hook!(base, affinity);
}

// E0DA0 and 2864C4 query this bitset directly. Do not change the native
// skill list or clear a skill already supplied by the outfit.
pub(super) fn skills(equipment: u32, old: [u16; 2], new: [u16; 2]) {
    let Some(base) = super::super::private_weapon::get(equipment, |p| p.view.skills) else {
        return;
    };
    unsafe {
        let table = read::<u32>(equipment + 4, 392);
        if table == 0 {
            return;
        }
        // 29D740 refreshes Dragonheart's dragonblight while active but normally
        // leaves up to 30 ticks after it ends. Keep a temporary grant and its
        // own status in sync. Permanent skills and other blights stay with GU.
        if !base.contains(&185) && old.contains(&185) != new.contains(&185) {
            let actor = read::<u32>(equipment, 1292);
            if actor != 0 {
                let flags = read::<u32>(actor, 10320);
                if new.contains(&185) {
                    set(actor, 10496, 30f32);
                    set(actor, 10320, (flags & !0x300) | 0x200);
                } else if flags & 0x300 == 0x200 {
                    set(actor, 10496, 0f32);
                    set(actor, 10320, flags & !0x300);
                }
            }
        }
        for id in old.into_iter().chain(new) {
            if id == 0 || id >= 352 || base.contains(&id) {
                continue;
            }
            let offset = 988 + 4 * u32::from(id / 32);
            let bits = read::<u32>(table, offset);
            let mask = 1 << (id % 32);
            set(
                table,
                offset,
                if new.contains(&id) {
                    bits | mask
                } else {
                    bits & !mask
                },
            );
        }
    }
}

pub(super) fn refresh(actor: u32, equipment: u32) {
    unsafe {
        let style = gu!(0xe79a0, u32::from(read::<u8>(equipment, 1241)));
        gu!(
            0xe1fe4,
            equipment + 4,
            actor,
            read::<u32>(equipment, 1296),
            0,
            style
        );
    }
}

static APPLYING: AtomicBool = AtomicBool::new(false);

unsafe fn calculate<T: Copy + Eq>(
    calc: u32,
    actor: u32,
    offset: u32,
    adjust: impl FnOnce(T, Adjustment) -> T,
    native: impl FnOnce() -> u32,
) -> u32 {
    if !in_battle(actor) || APPLYING.load(Relaxed) {
        return native();
    }
    let Some(c) = cached(actor).filter(|c| c.scope.equipment + 4 == calc) else {
        return native();
    };
    unsafe {
        if read::<u32>(actor, 5060) != c.scope.equipment
            || read::<u32>(c.scope.equipment, 1292) != actor
        {
            return native();
        }
        let base = read(calc, offset);
        let value = adjust(base, c.adjustment);
        if value == base {
            return native();
        }
        APPLYING.store(true, Relaxed);
        set(calc, offset, value);
        let result = native();
        set(calc, offset, base);
        APPLYING.store(false, Relaxed);
        result
    }
}

pub(super) fn attribute(kind: i16, amount: u32, a: Adjustment) -> u32 {
    match kind {
        1..=5 if amount != 0 => amount.saturating_add_signed(i32::from(a.element)),
        6..=9 => amount.saturating_add(amount.saturating_mul(u32::from(a.status_percent)) / 100),
        _ => amount,
    }
}

#[forge::hook(offset = 0xe23c8)]
unsafe fn attack(calc: u32, actor: u32, meal: u32, pouch: u32) -> u32 {
    unsafe {
        calculate(
            calc,
            actor,
            332,
            |n: i16, a| {
                let gain = i32::from(n) * i32::from(a.attack_bp) / 10_000;
                (i32::from(n) + gain + i32::from(a.attack)).clamp(i16::MIN.into(), i16::MAX.into())
                    as i16
            },
            || original!(calc, actor, meal, pouch),
        )
    }
}

#[forge::hook(offset = 0xe2f50)]
unsafe fn defense(calc: u32, actor: u32, meal: u32, pouch: u32) -> u32 {
    unsafe {
        calculate(
            calc,
            actor,
            346,
            |n: i16, a| n.saturating_add(a.defense),
            || original!(calc, actor, meal, pouch),
        )
    }
}

#[forge::hook(offset = 0xe3ff8)]
unsafe fn affinity(calc: u32, actor: u32) -> u32 {
    unsafe {
        calculate(
            calc,
            actor,
            334,
            |n: i16, a| n.saturating_add(a.affinity),
            || original!(calc, actor),
        )
    }
}

#[forge::hook(offset = 0xe2db4)]
unsafe fn attributes(calc: u32, actor: u32, meal: u32) -> u32 {
    unsafe {
        calculate(
            calc,
            actor,
            342,
            |mut amounts: [i16; 2], a| {
                let kinds = read::<[i16; 2]>(calc, 338);
                for (value, kind) in amounts.iter_mut().zip(kinds) {
                    if *value > 0 {
                        *value = attribute(kind, *value as u32, a).min(i16::MAX as u32) as i16;
                    }
                }
                amounts
            },
            || original!(calc, actor, meal),
        )
    }
}
