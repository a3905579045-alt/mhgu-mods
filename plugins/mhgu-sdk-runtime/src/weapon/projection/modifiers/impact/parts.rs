//! Preserve GU's break thresholds for both stagger and cut damage. 97DDC
//! only asks virtual +928 for its multiplier while a stage remains available.
use super::{super::Scope, inline, params, resume};
use crate::gu::{gu, read};
use mhgu_sdk::{
    combat::damage::HunterDamage, entity::MonsterSpawn, monster::context::MonsterContext,
    scene::MONSTER_CAPACITY, service::on_game_thread, sync::Shared,
};

const RATE: u32 = 0x6c208;

pub(super) fn install(base: u32) {
    forge::install_hook!(base, settle);
    inline(base, 0x98070, break_check);
    inline(base, RATE, part_multiplier);
}

// 9D6F8 combines stagger and 9D8B4 combines three typed channels. Keep
// both sources outside the monster: several GU attacks clear +5168 before
// the batch is processed, and another hunter's 177 can set it at any time.
type Amounts = [u16; 4];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    target: u32,
    spawn: MonsterSpawn,
    scope: Scope,
    bonus: u8,
}

#[derive(Clone, Copy)]
struct Batch {
    key: Key,
    local: [Amounts; 8],
    native: [Amounts; 8],
}

static PENDING: Shared<[Option<Batch>; MONSTER_CAPACITY]> = Shared::new([None; MONSTER_CAPACITY]);
static ACTIVE: Shared<Option<Batch>> = Shared::new(None);

fn amounts(target: u32, part: u32) -> Amounts {
    let status = unsafe { read::<u32>(target, 5160) };
    core::array::from_fn(|i| unsafe { read(status, 1160 + 16 * i as u32 + 2 * part) })
}

pub(crate) struct BreakContact {
    slot: usize,
    key: Key,
    before: Amounts,
}

impl BreakContact {
    pub(crate) fn begin(
        actor: u32,
        hit: u32,
        target: u32,
        part: u32,
        player: u32,
        bonus: u8,
    ) -> Option<Self> {
        // 170968 uses 173A24 for the alternate role; only 176AD0 checks 177.
        let part = unsafe { read::<u8>(part, 8) };
        if part >= 8
            || unsafe { read::<u8>(hit, 109) != 1 || read::<u8>(hit, 50) & 1 != 0 }
            || unsafe { gu!(0x27c6f8, actor) == 1 }
            || (actor != player
                && unsafe { read::<u32>(actor, 5060) == 0 || gu!(0x2864c4, actor, 177) != 1 })
        {
            return None;
        }
        let ctx = unsafe { MonsterContext::from_raw(target) }?;
        let table = unsafe { read::<u32>(target, 0) };
        if table == 0 || unsafe { read::<u32>(table, 928) } != forge::mem::text_addr() + RATE {
            return None;
        }
        Some(Self {
            slot: ctx.roster_slot()?,
            key: Key {
                target,
                spawn: ctx.spawn(),
                scope: Scope::current(player)?,
                bonus,
            },
            before: amounts(target, u32::from(part)),
        })
    }

    pub(crate) fn finish(self, event: &HunterDamage) {
        if event.hunter_slot >= 4 {
            return;
        }
        let mut delta = amounts(self.key.target, u32::from(event.part));
        for (n, before) in delta.iter_mut().zip(self.before) {
            *n = n.saturating_sub(before);
        }
        delta[0] = event.amount as u16;
        PENDING.with(|all| {
            let entry = &mut all[self.slot];
            if entry.as_ref().is_some_and(|b| b.key != self.key) {
                *entry = None;
            }
            let batch = entry.get_or_insert_with(|| Batch {
                key: self.key,
                local: [[0; 4]; 8],
                native: [[0; 4]; 8],
            });
            let parts = if event.local {
                &mut batch.local
            } else {
                &mut batch.native
            };
            for (n, added) in parts[usize::from(event.part)].iter_mut().zip(delta) {
                *n = n.saturating_add(added);
            }
        });
    }
}

// Consume exactly once, even if GU takes an early return. A nested commit
// must not use another monster's data or discard an outer commit.
#[forge::hook(offset = 0x97ddc)]
unsafe fn settle(target: u32) -> u32 {
    if !on_game_thread() {
        return original!(target);
    }
    let batch = PENDING.with(|all| {
        all.iter_mut()
            .find_map(|entry| entry.take_if(|b| b.key.target == target))
    });
    let batch = batch.filter(|b| {
        let k = b.key;
        Scope::current(k.scope.actor) == Some(k.scope)
            && params(k.scope.actor).is_some_and(|p| p.part_break == k.bonus)
            && unsafe { MonsterContext::from_raw(target) }.is_some_and(|c| c.spawn() == k.spawn)
    });
    if batch.is_none() && ACTIVE.with(|slot| slot.is_none()) {
        return original!(target);
    }
    let previous = ACTIVE.with(|slot| core::mem::replace(slot, batch));
    let result = original!(target);
    ACTIVE.with(|slot| *slot = previous);
    result
}

// 98070 computes the address used ONLY by 98538 and 988C8. Supply a
// read-only true byte for this invocation, preserving GU's own flag.
#[unsafe(naked)]
unsafe extern "C" fn break_check() {
    core::arch::naked_asm!(
        "mov r0,r9",
        "bl {address}",
        "bx r1",
        address = sym flag_address,
    );
}

extern "C" fn flag_address(target: u32) -> u64 {
    static CHECK: u8 = 1;
    let address = if ACTIVE.with(|b| b.as_ref().is_some_and(|b| b.key.target == target)) {
        &raw const CHECK as u32
    } else {
        target + 5168
    };
    resume(0x98078, address)
}

// Like 98860, use the larger of the two cut channels allowed by the part.
fn cut_channel(target: u32, part: u32, totals: Amounts) -> Option<usize> {
    let row = unsafe { gu!(0x711f8, target, part) };
    unsafe { read::<[u8; 2]>(row, 2) }
        .into_iter()
        .filter(|&kind| kind != 255)
        .map(|kind| unsafe { gu!(0x710f0, target, u32::from(kind)) })
        .filter(|&index| index < 3)
        .map(|index| index as usize + 1)
        .max_by_key(|&channel| totals[channel])
}

// Original two words: vldr s0,[pc] and bx lr. The constant immediately
// following them remains the authority for GU's native multiplier.
#[unsafe(naked)]
unsafe extern "C" fn part_multiplier() {
    core::arch::naked_asm!(
        "push {{r0-r3,ip,lr}}",
        "mov r2,lr",
        "bl {rate}",
        "vmov s0,r0",
        "pop {{r0-r3,ip,pc}}",
        rate = sym multiplier,
    );
}

extern "C" fn multiplier(target: u32, part: u32, link: u32) -> u32 {
    let base = forge::mem::text_addr();
    let native = unsafe { read::<u32>(base, RATE + 8) };
    let caller = link.wrapping_sub(base);
    if !matches!(caller, 0x98614 | 0x9894c) || part >= 8 {
        return native;
    }
    let Some((bonus, local, other)) = ACTIVE.with(|slot| {
        let b = slot.as_ref().filter(|b| b.key.target == target)?;
        Some((b.key.bonus, b.local[part as usize], b.native[part as usize]))
    }) else {
        return native;
    };
    let total = amounts(target, part);
    let channel = if caller == 0x9894c {
        let Some(index) = cut_channel(target, part, total) else {
            return 1f32.to_bits();
        };
        index
    } else {
        0
    };
    let queued = total[channel];
    if queued == 0 {
        return 1f32.to_bits();
    }
    let own = local[channel].min(queued);
    let stock = other[channel].min(queued - own);
    let extra =
        f32::from(own) * f32::from(bonus) / 100. + f32::from(stock) * (f32::from_bits(native) - 1.);
    (1. + extra / f32::from(queued)).to_bits()
}
