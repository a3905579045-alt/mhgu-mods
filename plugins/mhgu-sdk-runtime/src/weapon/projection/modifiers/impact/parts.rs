//! Preserve GU's break thresholds for both stagger and cut damage. 97DDC
//! only asks virtual +928 for its multiplier while a stage remains available.
use super::{super::Scope, damage, inline, params, rate, resume};
use crate::gu::{gu, read};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use mhgu_sdk::{
    combat::damage::HunterDamage, entity::MonsterSpawn, monster::context::MonsterContext,
    scene::MONSTER_CAPACITY, service::on_game_thread, sync::Shared,
};

const RATE: u32 = 0x6c208;
mod blast;

static ENABLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn enabled() -> bool {
    ENABLED.load(Relaxed)
}

pub(crate) fn install(base: u32) {
    if ENABLED.swap(true, Relaxed) {
        return;
    }
    damage::enable();
    forge::install_hook!(base, settle);
    inline(base, 0x98070, break_check);
    inline(base, RATE, part_multiplier);
    inline(base, 0x9d6bc, clear);
}

pub(super) fn install_hits(base: u32) {
    install(base);
    blast::install(base);
    inline(base, 0x981cc, separate);
    inline(base, 0x98640, stagger);
}

// 98540..985C8 selects the rank-dependent stagger break threshold, while
// 987xx compares the separate 711F8 cut/break count. A part can have both.
pub(crate) unsafe fn break_state(target: u32, status: u32, part: u8) -> (bool, bool) {
    unsafe {
        let tune = read::<u32>(target, 30188);
        if tune == 0 || part >= 8 {
            return (false, false);
        }
        let parts = read::<u32>(tune, 104);
        let i = u32::from(part);
        if parts == 0 || read::<u16>(parts, 10 * i) == 0 {
            return (false, false);
        }
        let stages = read::<u16>(parts, 10 * i + 2);
        let Some(ctx) = MonsterContext::from_raw(target) else {
            return (false, false);
        };
        let last = ctx
            .stagger_break_thresholds()
            .filter_map(|(p, count)| (p == part).then_some(count))
            .max()
            .unwrap_or(0);
        let breakable = stages > 0 || last > 0;
        let [stagger, cut] = read::<[u8; 2]>(status, 956 + 12 * i);
        (
            breakable,
            breakable && stagger >= last && u16::from(cut) >= stages,
        )
    }
}

// 9D6F8 combines stagger and 9D8B4 combines three typed channels. Keep
// both sources outside the monster: several GU attacks clear +5168 before
// the batch is processed, and another hunter's 177 can set it at any time.
type Amounts = [u16; 4];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    target: u32,
    spawn: MonsterSpawn,
    // A registered peer can fight alongside a local player with stock gear.
    scope: Option<Scope>,
    bonus: u8,
}

#[derive(Clone, Copy)]
struct Batch {
    key: Key,
    extra: [[f32; 4]; 8],
    native: [Amounts; 8],
    stagger: [f32; 8],
    adjust_break: bool,
    blast: Option<blast::Blast>,
}

static PENDING: Shared<[Option<Batch>; MONSTER_CAPACITY]> = Shared::new([None; MONSTER_CAPACITY]);
static ACTIVE: Shared<Option<Batch>> = Shared::new(None);

fn queue(slot: usize, key: Key, add: impl FnOnce(&mut Batch)) {
    PENDING.with(|all| {
        let entry = &mut all[slot];
        if entry.as_ref().is_some_and(|b| b.key != key) {
            *entry = None;
        }
        add(entry.get_or_insert_with(|| Batch {
            key,
            extra: [[0.; 4]; 8],
            native: [[0; 4]; 8],
            stagger: [0.; 8],
            adjust_break: key.bonus != 0,
            blast: None,
        }));
    });
}

// The reaction handler already owns 9D67C. Expire any bypassed batch
// immediately after GU clears the queues, with R4 pointing to actor +5160.
#[unsafe(naked)]
unsafe extern "C" fn clear() {
    core::arch::naked_asm!(
        "mov r0,r4",
        "bl {reset}",
        "str r6,[r5,#0x4d8]",
        "str r6,[r5,#0x4dc]",
        "bx r0",
        reset = sym reset_batch,
    );
}

extern "C" fn reset_batch(status_ptr: u32) -> u32 {
    if on_game_thread() {
        PENDING.with(|all| {
            for entry in all {
                entry.take_if(|b| b.key.target + 5160 == status_ptr);
            }
        });
    }
    forge::mem::text_addr() + 0x9d6c4
}

fn amounts(target: u32, part: u32) -> Amounts {
    let status = unsafe { read::<u32>(target, 5160) };
    core::array::from_fn(|i| unsafe { read(status, 1160 + 16 * i as u32 + 2 * part) })
}

pub(crate) struct BreakContact {
    slot: usize,
    key: Key,
    before: Amounts,
    extra: f32,
    stagger: f32,
    native: bool,
}

impl BreakContact {
    pub(crate) fn begin(
        actor: u32,
        hit: u32,
        target: u32,
        part: u32,
        player: u32,
        bonus: u8,
        positive: bool,
    ) -> Option<Self> {
        // 170968 uses 173A24 for the alternate role; only 176AD0 checks 177.
        let part = unsafe { read::<u8>(part, 8) };
        if part >= 8 || unsafe { read::<u8>(hit, 109) != 1 || gu!(0x27c6f8, actor) == 1 } {
            return None;
        }
        let (dynamic, stagger) = damage::current(hit, |h, r| {
            let active = h.breakable && !h.broken;
            (if active { r.part_break } else { 0. }, r.critical_stagger)
        });
        let stagger = if positive {
            rate(stagger).unwrap_or(1.) - 1.
        } else {
            0.
        };
        let eligible = unsafe { read::<u8>(hit, 50) & 1 == 0 };
        let source_bonus = if actor == player {
            bonus
        } else {
            super::super::peer_effects(actor).map_or(0, |p| p.part_break)
        };
        let native = eligible
            && source_bonus == 0
            && unsafe { read::<u32>(actor, 5060) != 0 && gu!(0x2864c4, actor, 177) == 1 };
        let extra = if eligible {
            (f32::from(source_bonus) / 100.).max(rate(dynamic).unwrap_or(1.) - 1.)
        } else {
            0.
        };
        Self::capture(target, part, player, bonus, extra, stagger, native)
    }

    /// Direct hits have no HDP or affinity. Keep only the channels 9D6F8
    /// writes for this part, independent of any surrounding contact's reply.
    pub(crate) fn direct(actor: u32, target: u32, part: u8) -> Option<Self> {
        if !enabled() {
            return None;
        }
        let player = unsafe { mhgu_sdk::hunter::local() }?;
        let source_bonus = super::strike_params(actor)?.part_break;
        let native =
            actor == player && source_bonus == 0 && unsafe { gu!(0x2864c4, actor, 177) == 1 };
        // Use the same batch key as regular hits and blast, even when the
        // hunter who owns the monster has no projected equipment.
        let bonus = params(player).map_or(0, |p| p.part_break);
        Self::capture(
            target,
            part,
            player,
            bonus,
            f32::from(source_bonus) / 100.,
            0.,
            native,
        )
    }

    fn capture(
        target: u32,
        part: u8,
        player: u32,
        bonus: u8,
        mut extra: f32,
        stagger: f32,
        native: bool,
    ) -> Option<Self> {
        if !native && extra == 0. && stagger == 0. {
            return None;
        }
        let ctx = unsafe { MonsterContext::from_raw(target) }?;
        let scope = Scope::current(player);
        let table = unsafe { read::<u32>(target, 0) };
        let standard =
            table != 0 && unsafe { read::<u32>(table, 928) } == forge::mem::text_addr() + RATE;
        if !standard {
            if stagger == 0. {
                return None;
            }
            extra = 0.;
        } else if native && extra > 0. {
            extra = extra.max(unsafe { read::<f32>(forge::mem::text_addr(), RATE + 8) } - 1.);
        }
        Some(Self {
            slot: ctx.roster_slot()?,
            key: Key {
                target,
                spawn: ctx.spawn(),
                scope,
                bonus,
            },
            before: amounts(target, u32::from(part)),
            extra,
            stagger,
            native: standard && native && extra == 0.,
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
        queue(self.slot, self.key, |batch| {
            let i = usize::from(event.part);
            batch.stagger[i] += self.stagger * event.amount as f32;
            if self.native {
                // Direct hits skip +5168. Keep the native amount per source
                // so a second hunter or a retired issuer gets no free bonus.
                batch.adjust_break |= self.key.scope.is_some();
                for (n, added) in batch.native[i].iter_mut().zip(delta) {
                    *n = n.saturating_add(added);
                }
            } else if self.extra > 0. {
                batch.adjust_break = true;
                for (n, added) in batch.extra[i].iter_mut().zip(delta) {
                    *n += f32::from(added) * self.extra;
                }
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
        k.scope.is_none_or(|scope| {
            Scope::current(scope.actor) == Some(scope)
                && params(scope.actor).is_some_and(|p| p.part_break == k.bonus)
        }) && unsafe { MonsterContext::from_raw(target) }.is_some_and(|c| c.spawn() == k.spawn)
    });
    if batch.is_none() && ACTIVE.with(|slot| slot.is_none()) {
        return original!(target);
    }
    let previous = ACTIVE.with(|slot| core::mem::replace(slot, batch));
    let result = original!(target);
    let completed = ACTIVE.with(|slot| core::mem::replace(slot, previous));
    if let Some(blast) = completed.and_then(|b| b.blast) {
        blast.notify();
    }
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
    let address = if ACTIVE.with(|b| {
        b.as_ref()
            .is_some_and(|b| b.key.target == target && b.adjust_break)
    }) {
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
    let Some((extra, other)) = ACTIVE.with(|slot| {
        let b = slot
            .as_ref()
            .filter(|b| b.key.target == target && b.adjust_break)?;
        Some((b.extra[part as usize], b.native[part as usize]))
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
    let stock = other[channel].min(queued);
    let extra = extra[channel] + f32::from(stock) * (f32::from_bits(native) - 1.);
    (1. + extra / f32::from(queued)).to_bits()
}

// 97DDC separates blast from the ordinary part coefficient (virtual
// +932, S0). Keep GU's HP copy and the coefficient intact. Carry only
// the difference of the two rounded stagger totals through to 98640.
#[unsafe(naked)]
unsafe extern "C" fn separate() {
    core::arch::naked_asm!(
        "str r7,[sp,#0x48]",
        "mov r0,r9",
        "mov r1,r8",
        "sxth r2,r4",
        "vmov r3,s0",
        "vpush {{d0}}",
        "push {{r7,lr}}",
        "bl {lookup}",
        "pop {{r7,lr}}",
        "vpop {{d0}}",
        "mov r6,r0",
        "bx r1",
        lookup = sym separated,
    );
}

extern "C" fn separated(target: u32, part: u32, mut blast: i32, bits: u32, total: i32) -> u64 {
    if on_game_thread() {
        ACTIVE.with(|slot| {
            let Some(b) = slot.as_mut().filter(|b| b.key.target == target) else {
                return;
            };
            if blast != 0
                && let Some(actual) = b.blast.and_then(blast::Blast::amount)
            {
                blast = actual;
            }
            let extra = &mut b.stagger[part as usize];
            let ordinary = (total - blast) as i16;
            if *extra > 0. && ordinary > 0 {
                let base = f32::from(ordinary);
                let rounded = |n: f32| (n * f32::from_bits(bits) + 0.5).max(1.) as i32;
                *extra = (rounded(base + *extra) - rounded(base)) as f32;
            }
        });
    }
    resume(0x981d4, blast as u32)
}

// At 98640 R7 feeds only stagger. GU saved HP separately at SP+48
// and has finished skill 177. Do not touch the typed or KO queues.
#[unsafe(naked)]
unsafe extern "C" fn stagger() {
    core::arch::naked_asm!(
        "mov r0,r9",
        "mov r1,r8",
        "mov r2,r7",
        "bl {adjust}",
        "mov r7,r0",
        "ldr r0,[sp,#0x1c]",
        "ldrb r0,[r0]",
        "bx r1",
        adjust = sym adjust_stagger,
    );
}

extern "C" fn adjust_stagger(target: u32, part: u32, value: i32) -> u64 {
    let bonus = ACTIVE.with(|slot| {
        slot.as_ref()
            .filter(|b| b.key.target == target)
            .and_then(|b| b.stagger.get(part as usize).copied())
    });
    let amount = match bonus {
        Some(extra) if extra > 0. && value as i16 > 0 => {
            (value as i16).saturating_add(extra as i16) as i32
        }
        _ => value,
    };
    resume(0x98648, amount as u32)
}
