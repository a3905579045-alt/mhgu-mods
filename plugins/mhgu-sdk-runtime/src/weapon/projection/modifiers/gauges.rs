//! GU initializes equipment maxima before the quest actor is registered.
//! Subsequent consumable changes belong only to that actor.
use super::{inline, inventory, resume, with_actor, with_equipment};
use crate::gu::{gu, read, set};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, equipment_health);
    forge::install_hook!(base, health_limit);
    inline(base, 0x2a4824, item_heal);
}

// 645658 gives the current, maximum and red gauges separate 150-point
// clamps and denominators. 645868 then clamps before the width calculation.
// Scope the larger scale to one draw of this hunter's own gauge.
pub(crate) unsafe fn health_bar(panel: u32, draw: impl FnOnce() -> u32) -> u32 {
    if !super::private_weapon::active() {
        return draw();
    }
    let actor = unsafe { crate::weapon::local_hunter() };
    let extra = with_actor(actor, |m| m.health).unwrap_or(0);
    if extra == 0 {
        return draw();
    }
    unsafe {
        let limit = 150i16.saturating_add_unsigned(extra);
        // 6458D0 also compares against an immediate 150 before animating
        // group 18 on a rising edge. Below the real cap keep it finished.
        let current = read::<i16>(actor, 5080);
        if (150..limit).contains(&current) {
            set(panel, 236, current);
            set(panel, 240, 2f32);
        }
        let offsets = [100, 148, 208];
        let previous = offsets.map(|offset| read::<[f32; 2]>(panel, offset));
        for offset in offsets {
            set(panel, offset, [f32::from(limit); 2]);
        }
        let result = draw();
        for (offset, pair) in offsets.into_iter().zip(previous) {
            set(panel, offset, pair);
        }
        result
    }
}

// E1BBC clamps the equipment + meal result to GU's limit of 150. 2A4324
// copies this value on quest entry and after fainting. Merely projecting a
// different cEquip must never write to the actor's current HP.
#[forge::hook(offset = 0xe1bbc)]
unsafe fn equipment_health(stats: u32, actor: u32, food: u32) -> u32 {
    let result = original!(stats, actor, food);
    let extra = with_equipment(stats - 4, |m| m.health).unwrap_or(0);
    if extra == 0 {
        return result;
    }
    unsafe {
        let value = read::<i16>(stats, 820).saturating_add_unsigned(extra);
        set(stats, 820, value);
        set(
            stats,
            932,
            u32::from(value > 100) + 2 * u32::from(value < 100),
        );
        value as u32
    }
}

// Hunter vtable +1268. GU caps both the live gauge and the permanent
// maximum here. The latter is restored when a temporary melody expires.
#[forge::hook(offset = 0x2a490c)]
unsafe fn health_limit(actor: u32, amount: i32, temporary: u32) -> u32 {
    let extra = with_actor(actor, |m| m.health).unwrap_or(0);
    if extra == 0 {
        return original!(actor, amount, temporary);
    }
    unsafe {
        let ready = gu!(0x27bcd0, actor);
        if ready != 1 {
            return ready;
        }
        let cap = 150i16.saturating_add_unsigned(extra);
        let adjusted = |offset| {
            read::<i16>(actor, offset)
                .saturating_add(amount as i16)
                .clamp(1, cap)
        };
        let value = adjusted(5080);
        set(actor, 5080, value);
        if temporary == 0 {
            set(actor, 5086, adjusted(5086));
        }
        for offset in [5078, 5082] {
            set(actor, offset, read::<i16>(actor, offset).min(value));
        }
        actor + 5080
    }
}

// 2FAFC4 / 2FCD64 use GU's full capacity as the amount for full restores.
// 2A4824 follows the recipient and positive-amount checks, before the meal
// and recovery multipliers. Both the caller and the heal may be interpreted.
#[unsafe(naked)]
unsafe extern "C" fn item_heal() {
    core::arch::naked_asm!(
        "mov r0,r4", "mov r1,r5", "bl {adjust}", "mov r5,r0",
        "mov ip,r1", "mov r0,r4", "mov r1,#3", "bx ip",
        adjust = sym heal_amount,
    );
}

extern "C" fn heal_amount(actor: u32, amount: u32) -> u64 {
    let extra = if amount == 150 {
        with_actor(actor, |m| m.health).unwrap_or(0)
    } else {
        0
    };
    resume(0x2a482c, amount + u32::from(extra))
}

// Run once after GU's 29B7D4 has initialized the weapon for this hunt.
pub(crate) unsafe fn init_weapon(actor: u32) {
    unsafe {
        let eq = inventory::actor_equipment(actor);
        let Some((sharpness, shells)) =
            with_equipment(eq, |m| (m.sharpness, m.weapon.extra_shells))
        else {
            return;
        };
        if read::<u32>(eq, 1292) != actor {
            return;
        }
        // 11B1350 reads the starting count before 2AD4F4 extends the cap.
        // Use GU's counter update here, never on subsequent partial reloads.
        if shells != 0 && read::<u8>(eq, 1236) == 9 {
            gu!(0x2ad4f4, actor, u32::from(shells));
        }
        if sharpness == 0 {
            return;
        }
        // 2AD288 consumes and restores points against +10104.
        let limit = (read::<u32>(actor, 10104) + u32::from(sharpness)).min(450);
        set(actor, 10104, limit);
        set(actor, 10100, limit);
        set(actor, 5104, gu!(0x29cdfc, actor, limit));
    }
}
