//! Contact +52 changes when GU reopens a piercing shot or multi-hit blade.
//! Count action entries and projectile lifetimes instead of motion frames.
use super::inline;
use crate::{
    gu::{gu, read},
    weapon::party,
};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use mhgu_sdk::{
    character::Character, hunter::party::PLAYER_COUNT, service::on_game_thread, sync::Shared,
};

static ACTION: [AtomicU32; PLAYER_COUNT] = [const { AtomicU32::new(1) }; PLAYER_COUNT];
static LAUNCH: AtomicU32 = AtomicU32::new(0);
static PROJECTILES: Shared<Vec<(u32, u32)>> = Shared::new(Vec::new());

pub(crate) fn begin_hunt() {
    PROJECTILES.with(Vec::clear);
}

pub(super) fn install(base: u32) {
    inline(base, 0x2ab9c4, action_entry);
    forge::install_hook!(base, bind_shell);
}

// 2AB670 has committed the action, including a re-entry of the same slot.
// The style dispatcher already owns the function entry.
#[unsafe(naked)]
unsafe extern "C" fn action_entry() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "bl {record}",
        "mov ip,r0",
        "movw r0,#0x274a",
        "mov r1,r4",
        "bx ip",
        record = sym advance,
    );
}

extern "C" fn advance(actor: u32) -> u32 {
    if on_game_thread()
        && let Some(member) = party::find(actor)
    {
        ACTION[member.index()].fetch_add(1, Relaxed);
    }
    forge::mem::text_addr() + 0x2ab9cc
}

// 4A24F8 binds a fresh setup record to the pooled shell at +4972.
// Discard the previous identity even when a different player reuses it.
#[forge::hook(offset = 0x4a24f8)]
unsafe fn bind_shell(shell: u32, setup: u32) -> u32 {
    if on_game_thread() {
        PROJECTILES.with(|shots| shots.retain(|&(old, _)| old != shell));
    }
    original!(shell, setup)
}

pub(crate) unsafe fn attack(
    actor: u32,
    slot: u8,
    hit: u32,
    target: u32,
    flags: u32,
) -> Option<(u32, bool, bool)> {
    unsafe {
        let source = read::<u32>(hit, 12);
        let ranged = flags & 1 != 0;
        // GU 176AD0 chooses 178030 first, then special/fixed branches,
        // then 178660. Only its bit-0 path uses projectile physical zones.
        let fixed = flags & 0x20 == 0 && (!ranged || flags & 0x18000 != 0);
        let attack = match read::<u8>(hit, 16) {
            0 if source == actor => {
                if crate::weapon::style::attack::detached(actor, hit, target) {
                    0x4000_0000 | u32::from(read::<u16>(hit, 52))
                } else if !fixed {
                    ACTION[usize::from(slot)].load(Relaxed) & 0x3fff_ffff
                } else {
                    return None;
                }
            }
            2 if source != 0 && read::<u32>(hit, 112) == actor => {
                // A pooled shell can already have been rebound. When GU
                // exposes a direct launcher it must agree with the contact.
                let launcher = gu!(0x4a1b6c, source);
                if launcher != 0 && launcher != actor {
                    return None;
                }
                // 42 is the bowgun shell used by 17885C. Other weapon
                // shells have uShellPlwXX DTI names. Exclude uShellPlcom,
                // item throws, barrels and siege equipment even when owned.
                if gu!(0x4a1b38, source) != 42
                    && !Character::from_raw(source)?
                        .class_name()
                        .is_some_and(|name| name.starts_with("uShellPlw"))
                {
                    return None;
                }
                PROJECTILES.with(|shots| {
                    if let Some(&(_, serial)) = shots.iter().find(|&&(old, _)| old == source) {
                        return serial;
                    }
                    let serial = 0x8000_0000 | LAUNCH.fetch_add(1, Relaxed);
                    shots.push((source, serial));
                    serial
                })
            }
            _ => return None,
        };
        Some((attack, ranged, fixed))
    }
}
