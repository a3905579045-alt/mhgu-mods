//! Successful weapon actions and one-off repairs for the bound hunter.
use super::super::{PEER_COMBAT, condition, peer_support, with_actor};
use crate::gu::{gu, read};
use core::sync::atomic::Ordering::Relaxed;
use mhgu_sdk::{
    equipment::{modifiers::weapon, traits::combat_fx},
    service::on_game_thread,
};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, heavy_reload);
    forge::install_hook!(base, light_reload);
    forge::install_hook!(base, apply_coating);
}

pub(super) fn notify(actor: u32, event: u8) {
    if !on_game_thread() {
        return;
    }
    if with_actor(actor, |m| m.resource.preparation) == Some(true) {
        condition::prepared(actor, event);
    } else if event == weapon::SHARPENED
        && PEER_COMBAT.load(Relaxed)
        && let Some((_, p)) = peer_support(actor)
        && p.preparation
        && let Some(observe) = p.observe
    {
        condition::peer(actor, false, event, observe);
    }
}

fn manual_reload(slot: u16, timed: u16) -> bool {
    matches!(slot, 1..=3) || slot == timed || slot == timed + 1
}

// GU skips the local pouch operation for a remote hunter. 1FF308 restores
// the ammo/coating ID and only four bits of the loaded count. An unchanged
// or ambiguous count cannot prove that a manual reload succeeded.
pub(in crate::weapon) fn peer_action(actor: u32, unpack: impl FnOnce() -> u32) -> u32 {
    if actor == 0 || !PEER_COMBAT.load(Relaxed) || unsafe { read::<u16>(actor, 9478) } != 16 {
        return unpack();
    }
    let Some((scope, p)) = peer_support(actor).filter(|(_, p)| p.preparation) else {
        return unpack();
    };
    let Some(observe) = p.observe else {
        return unpack();
    };
    let (slot, kind, ammo, rounds) = unsafe {
        (
            read(actor, 9482),
            read::<u8>(scope.equipment, 1236),
            read::<u32>(actor, 11128),
            read::<u8>(actor, 11138),
        )
    };
    let result = unpack();
    let current = unsafe { read::<u32>(actor, 11128) };
    let event = match kind {
        4 | 6
            if manual_reload(slot, if kind == 4 { 0x51 } else { 0x58 })
                && current == ammo
                && unsafe { read::<u8>(actor, 11138) } > rounds =>
        {
            weapon::RELOADED
        }
        10 if slot == 15 && ammo != 9 && current == 9 => weapon::BLAST_COATED,
        _ => return result,
    };
    condition::peer(actor, false, event, observe);
    result
}

// Vtable +1036 also handles siege fire, evades and arts. Only the reload
// actions in the two group 16 dispatchers are manual: regular/draw (1..3)
// and the timed variants (1185A8C / 1193964). +460 reads the loaded count.
// An empty pouch or a reload that does not add a round is not an event.
fn reload(actor: u32, timed: u16, run: impl FnOnce() -> u32) -> u32 {
    let manual = unsafe {
        let slot = read::<u16>(actor, 9482);
        read::<u16>(actor, 9478) == 16 && manual_reload(slot, timed)
    };
    if !manual {
        return run();
    }
    let before = unsafe { read::<u8>(actor, 11138) };
    let result = run();
    if unsafe { read::<u8>(actor, 11138) } > before {
        notify(actor, weapon::RELOADED);
    }
    result
}

#[forge::hook(offset = 0x1188a8c)]
unsafe fn heavy_reload(actor: u32, stock: u32, cap: u32, mode: u32) -> u32 {
    reload(actor, 0x51, || original!(actor, stock, cap, mode))
}

#[forge::hook(offset = 0x11952f4)]
unsafe fn light_reload(actor: u32, stock: u32, cap: u32, mode: u32) -> u32 {
    reload(actor, 0x58, || original!(actor, stock, cap, mode))
}

// Bow action 16/15 calls 2FFCA0 on phase zero. It toggles an already
// equipped coating off (74); 11B7AF4 maps coating 9 to the blast flag.
#[forge::hook(offset = 0x11b4944)]
unsafe fn apply_coating(actor: u32) -> u32 {
    let attaching = unsafe { read::<u8>(actor, 5) == 0 && read::<u32>(actor, 11128) != 9 };
    let result = original!(actor);
    if attaching && unsafe { read::<u32>(actor, 11128) == 9 } {
        notify(actor, weapon::BLAST_COATED);
    }
    result
}

// 2DF9D0 already handles the innate sharpen counter (1) and guaranteed
// reload (2) at evade entry. Keep GU's owner for those evades. A separate
// sheathing award never competes with the native evade effect.
pub(crate) fn restore(actor: u32, sharpness: u8, rounds: u8, evade: bool) {
    if !on_game_thread() || super::super::binding(actor).is_none() {
        return;
    }
    unsafe {
        let eq = read::<u32>(actor, 5060);
        let kind = read::<u8>(eq, 1236);
        if evade
            && (combat_fx::has_skill(actor, 95)
                || combat_fx::has_skill(actor, 297)
                || matches!(gu!(0xde16c, eq + 24), 1 | 2))
        {
            return;
        }
        match kind {
            // +1492 (1188AE4 / 119539C) caps against both 2FFBA0's total
            // stock and +464 capacity. The pouch is debited only when fired.
            4 | 6 if rounds != 0 && read::<u8>(actor, 11136) != 255 => {
                if combat_fx::reload_bowgun_ammo(actor, u32::from(rounds)) && evade {
                    combat_fx::play_reload_feedback(actor, 1);
                }
            }
            0..=3 | 7..=9 | 11..=14 if sharpness != 0 => {
                let before = read::<i32>(actor, 10100);
                if before < read::<i32>(actor, 10104) {
                    combat_fx::restore_sharpness(actor, i32::from(sharpness));
                    if evade && read::<i32>(actor, 10100) > before {
                        combat_fx::play_bladescale_se(actor, 129);
                    }
                }
            }
            _ => {}
        }
    }
}
