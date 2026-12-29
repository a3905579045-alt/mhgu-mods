//! The node is charged before GU rolls a drop. Do not reroll, add to the
//! pouch directly or modify the shared drop table.
use super::*;
use mhgu_sdk::equipment::modifiers::utility::{ACCOUNT, BONE, MINING};

pub(super) fn install(base: u32) {
    forge::install_hook!(base, consume_node);
    forge::install_hook!(base, collect);
    forge::install_hook!(base, gather);
    forge::install_hook!(base, poise);
}

// 2CBFCC dispatches hand gathering, pickaxe and net to 2D4544, modes 0..2.
// Exclude carving (53/54, D5/D6), quest interactions and other actions.
fn gathering(actor: u32) -> bool {
    unsafe {
        read::<u16>(actor, 9478) == 1
            && matches!(
                read::<u16>(actor, 9482),
                0x4d | 0x4e | 0x51 | 0x52 | 0xd1..=0xd4
            )
    }
}

#[forge::hook(offset = 0x2d4544)]
unsafe fn gather(actor: u32, mode: u32, crouched: u32, variant: u32) -> u32 {
    let starting = mode <= 2 && unsafe { read::<u8>(actor, 5) } == 0;
    let result = original!(actor, mode, crouched, variant);
    if starting
        && let Some(p) = params(actor)
        && p.gather_speed != 0
    {
        // GU sets the base speed on entry only. Multiplying each frame would
        // accelerate the animation without bound.
        let speed = unsafe { read::<f32>(actor, 5296) };
        if speed.is_finite() && speed > 0. {
            unsafe { set(actor, 5296, speed * factor(p.gather_speed)) };
        }
    }
    result
}

#[forge::hook(offset = 0x2f4ee0)]
unsafe fn poise(actor: u32) -> u32 {
    if gathering(actor) && params(actor).is_some_and(|p| p.gather_poise != 0) {
        return 1;
    }
    original!(actor)
}

fn item_row(item: u32) -> Option<u32> {
    let data = unsafe { read::<u32>(forge::mem::text_addr(), 0x18583a8) };
    if item == 0 || data == 0 || unsafe { read::<u32>(data, 28) } == 0 {
        return None;
    }
    let row = unsafe { gu!(0x194228, data, item) };
    (row != 0).then_some(row)
}

fn extra_drop(item: u32, mask: u32) -> bool {
    // GU gives the Huskberry and Small Bone Husk the same ammo icon.
    let icon = if item == 98 {
        8
    } else if let Some(row) = item_row(item) {
        unsafe { read::<u8>(row, 24) }
    } else {
        return false;
    };
    icon < 32 && mask & (1 << icon) != 0
}

#[forge::hook(offset = 0x2e04d4)]
unsafe fn collect(actor: u32, item: u32, count: u32, tool: u32, fish: u32) -> u32 {
    let add = fish == 0
        && (1..255).contains(&count)
        && gathering(actor)
        && params(actor)
            .is_some_and(|p| p.extra_drop_icons != 0 && extra_drop(item, p.extra_drop_icons));
    original!(actor, item, count + u32::from(add), tool, fish)
}

// 31A4F4 / 31ACD4 load IPS fixed and random field nodes (sources 1 and 2).
// 31B37C uses rows [weight, qty, item:u16] terminated by weight 0xff.
fn eligible(node: u32, mask: u8) -> bool {
    unsafe {
        if !matches!(read::<u32>(node, 96), 1 | 2) {
            return false;
        }
        match (read::<u32>(node, 100), read::<u32>(node, 104)) {
            (1, _) => return false,
            (_, 7 | 8) => return mask & BONE != 0,
            (2 | 18, _) | (_, 9 | 10) => return mask & MINING != 0,
            _ if mask & ACCOUNT == 0 => return false,
            _ => {}
        }
        let table = read::<u32>(node, 56);
        if table == 0 {
            return false;
        }
        for i in 0..256 {
            let row = table + i * 4;
            match read::<u8>(row, 0) {
                0xff => break,
                0 => continue,
                _ => {}
            }
            let id = u32::from(read::<u16>(row, 2));
            if let Some(item) = item_row(id)
                && read::<u8>(item, 18) != 0
                && gu!(0x1943bc, 0, id) == 0
            {
                return true;
            }
        }
    }
    false
}

// Sole caller 2E07C4: GU explicitly rolls 31B290 for the local hunter.
// Result 2 is the last successful draw, 1 means more draws are available.
#[forge::hook(offset = 0x31b228)]
unsafe fn consume_node(manager: u32, handle: u32, output: u32) -> u32 {
    let result = original!(manager, handle, output);
    if result != 2 || output == 0 || !mhgu_sdk::service::on_game_thread() {
        return result;
    }
    let Some(mask) = local(|m| m.utility.extra_nodes).filter(|&v| v != 0) else {
        return result;
    };
    let node = unsafe { read::<u32>(output, 0) };
    if node == 0 || !eligible(node, mask) {
        return result;
    }
    // GU decrements the guaranteed count (+80) before its depletion roll.
    // Ordinary exhaustion always leaves zero. A single reserved draw with
    // two guaranteed units therefore skips the roll and ends at (0,1).
    // Normalize the counter then, even if the slot will be reused immediately.
    unsafe {
        if read::<u16>(node, 80) == 0 {
            set(node, 78, 1u16);
            set(node, 80, 2u16);
            return 1;
        }
        set(node, 80, 0u16);
    }
    result
}
