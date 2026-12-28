//! 9D8B4 queues doses from all hunters. AAB9C tests their sum only once.
//! Remember the contact that crossed the threshold, then require a real AAC54.
use super::{
    ACTIVE, Key, MonsterContext, Scope, damage, inline, on_game_thread, params, queue, rate, read,
    resume,
};
use mhgu_sdk::equipment::modifiers::impact::{Hit, HitFn, Phase, Reply};

pub(super) fn install(base: u32) {
    inline(base, 0x9d98c, dose);
    inline(base, 0xaacac, detonate);
}

#[derive(Clone, Copy)]
pub(super) struct Blast {
    hit: Hit,
    callback: HitFn,
    multiplier: f32,
}

impl Blast {
    pub(super) fn amount(self) -> Option<i32> {
        (self.hit.amount != 0).then_some(self.hit.amount as i32)
    }

    pub(super) fn notify(self) {
        if self.hit.amount != 0 && super::super::still_bound(&self.hit, self.callback) {
            unsafe { (self.callback)(&self.hit, &mut Reply::default()) };
        }
    }
}

// Only channel 15. R10 is the actual signed dose after monster-specific
// overrides. +23984 records the last part, not the hunter that caused blast.
#[unsafe(naked)]
unsafe extern "C" fn dose() {
    core::arch::naked_asm!(
        "mov r0,r6",
        "mov r1,r4",
        "sxth r2,r10",
        "bl {record}",
        "mov ip,r0",
        "ldr r0,[r5]",
        "movw r1,#0x5db0",
        "bx ip",
        record = sym remember,
    );
}

extern "C" fn remember(target: u32, part: u32, added: i32) -> u32 {
    let next = forge::mem::text_addr() + 0x9d994;
    if added <= 0 || !on_game_thread() {
        return next;
    }
    let Some((mut hit, callback, multiplier)) = damage::blast(target, part) else {
        return next;
    };
    let status = unsafe { read::<u32>(target, 5160) };
    let threshold = i32::from(unsafe { read::<i16>(status, 23976) });
    let after = i32::from(unsafe { read::<i16>(status, 23978) })
        + i32::from(unsafe { read::<i16>(status, 1232) });
    if threshold <= 0 || after < threshold || after - added >= threshold {
        return next;
    }
    let Some(ctx) = (unsafe { MonsterContext::from_raw(target) }) else {
        return next;
    };
    let Some(slot) = ctx.roster_slot() else {
        return next;
    };
    let Some(player) = (unsafe { mhgu_sdk::hunter::local() }) else {
        return next;
    };
    let scope = Scope::current(player);
    let bonus = params(player).map_or(0, |p| p.part_break);
    hit.phase = Phase::Blast;
    hit.positive = false;
    let key = Key {
        target,
        scope,
        spawn: hit.spawn,
        bonus,
    };
    queue(slot, key, |batch| {
        batch.blast = Some(Blast {
            hit,
            callback,
            multiplier,
        })
    });
    next
}

// Scale the one signed load shared by HP and channel 126. The DTT row
// remains immutable even across nested commits to a monster of the same kind.
#[unsafe(naked)]
unsafe extern "C" fn detonate() {
    core::arch::naked_asm!(
        "ldrsh r7,[r0,#12]",
        "push {{r0-r3}}",
        "mov r0,r4",
        "mov r1,r7",
        "bl {scale}",
        "mov r7,r0",
        "mov ip,r1",
        "pop {{r0-r3}}",
        "ldrb r1,[r1,r8]",
        "bx ip",
        scale = sym amount,
    );
}

extern "C" fn amount(target: u32, native: i32) -> u64 {
    let mut value = native;
    if native > 0 && on_game_thread() {
        ACTIVE.with(|slot| {
            if let Some(b) = slot.as_mut().filter(|b| b.key.target == target)
                && let Some(blast) = &mut b.blast
            {
                if let Some(factor) = rate(blast.multiplier) {
                    value = ((native as f32 * factor) as i16).max(1) as i32;
                }
                blast.hit.amount = value as u32;
            }
        });
    }
    resume(0xaacb4, value as u32)
}
