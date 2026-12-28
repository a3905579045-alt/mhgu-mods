//! One incoming collision, from GU's guard decision through the last reaction.
use super::*;
use mhgu_sdk::{equipment::modifiers::defense::Incoming, weapon::style::action};

pub(super) fn install(base: u32) {
    inline(base, 0x29bd9c, receive);
    inline(base, 0x2f0cf4, debit);
}

// 2F0C9C is also used for hazards and status ticks. Only a live 2EE508
// contact can supply a pending debit or a reaction override. Keep the outer
// contact intact across nested dispatch, with no lock held over GU calls.
#[derive(Clone, Copy, Default)]
struct Contact {
    actor: u32,
    hp: i16,
    protection: Option<(u32, u8)>,
    ignore: u8,
}

static CONTACT: Shared<Option<Contact>> = Shared::new(None);

// 29BD9C: mov r0,r4 / bl 2EE508. This is GU's only call. Both the
// hunter update and the callee have inline patches for movement and status.
#[unsafe(naked)]
unsafe extern "C" fn receive() {
    core::arch::naked_asm!("mov r0,r4", "bl {step}", "bx r1", step = sym step);
}

extern "C" fn step(actor: u32) -> u64 {
    resume(0x29bda4, resolve(actor))
}

fn resolve(actor: u32) -> u32 {
    let original = || unsafe { gu!(0x2ee508, actor) };
    if unsafe { read::<u8>(actor, 12768) } == 0 {
        return original();
    }
    let Some(p) = params(actor)
        .filter(|p| p.before_hit.is_some() || p.on_damage.is_some() || p.on_reaction.is_some())
    else {
        return original();
    };
    let kind = unsafe { read::<u8>(actor, 12822) };
    let hp = unsafe { read::<i16>(actor, 5078) };
    if hp <= 0 || (!attack(kind) && !(37..=47).contains(&kind)) {
        return original();
    }
    let previous = CONTACT.with(|slot| {
        slot.replace(Contact {
            actor,
            hp: if attack(kind) { hp } else { 0 },
            ..Contact::default()
        })
    });
    let before = p.on_reaction.map(|_| action_stamp(actor));
    let result = original();
    finish_damage(actor);
    CONTACT.with(|slot| *slot = previous);
    if let Some(before) = before
        && let Some(notify) = with_actor(actor, |m| m.defense.on_reaction).flatten()
        && unsafe { read::<i16>(actor, 5078) } > 0
    {
        let after = action_stamp(actor);
        // 2F01E0 sends captures (11, 12, 71) directly to group 128.
        if before != after && (after.0 == 64 || after.0 == 128 && matches!(kind, 11 | 12 | 71)) {
            notify(actor, reactions::category(kind, after.1));
        }
    }
    result
}

// 283090 writes the group, slot, phase and per-action random word on a
// committed transition. The slot actually selected can differ from the pair
// passed to 2F22E8 (direction, super armor and status overrides).
fn action_stamp(actor: u32) -> (u16, u16, u8, u16) {
    unsafe {
        let (group, slot) = action::current(actor);
        (group, slot, action::phase(actor), read(actor, 9506))
    }
}

pub(super) fn protected(actor: u32, amount: u32, cut: u8) {
    CONTACT.with(|slot| {
        if let Some(hit) = slot.as_mut().filter(|hit| hit.actor == actor) {
            hit.protection = Some((amount, cut));
        }
    });
}

pub(super) fn ignored(actor: u32) -> u8 {
    CONTACT.with(|slot| {
        slot.filter(|hit| hit.actor == actor)
            .map_or(0, |hit| hit.ignore)
    })
}

// Impact-triggered blast is a second, unrelated debit inside 2EE508.
// Close at that boundary, or at return when no blast was applied.
pub(super) fn finish_damage(actor: u32) {
    let before = CONTACT.with(|slot| {
        slot.as_mut()
            .filter(|hit| hit.actor == actor)
            .map(|hit| core::mem::take(&mut hit.hp))
    });
    if let Some(before) = before.filter(|&hp| hp > 0)
        && let Some(notify) = with_actor(actor, |m| m.defense.on_damage).flatten()
    {
        let after = unsafe { read::<i16>(actor, 5078) }.max(0);
        if before > after {
            notify(actor, u32::from(before.abs_diff(after)));
        }
    }
}

// After GU checks the player and both invulnerability gates, before
// vtable+1264 and Guts. R6 must agree with the signed debit used by both.
#[unsafe(naked)]
unsafe extern "C" fn debit() {
    core::arch::naked_asm!(
        "mov r0,r5",
        "mov r1,r6",
        "mov r2,r8",
        "bl {adjust}",
        "mov r6,r0",
        "movw r0,#5078",
        "mov r9,r5",
        "bx r1",
        adjust = sym adjust,
    );
}

extern "C" fn adjust(actor: u32, delta: i32, mode: u32) -> u64 {
    let unchanged = resume(0x2f0cfc, delta as u32);
    // Mode 1 is the explicit 12891 & 0x20 bypass. GU's guarded chip and
    // Valor red damage (0, 4) can still be direct attacks.
    if delta >= 0 || !matches!(mode, 0 | 2 | 4) {
        return unchanged;
    }
    let Some(hit) = CONTACT.with(|slot| slot.filter(|hit| hit.actor == actor && hit.hp > 0)) else {
        return unchanged;
    };
    let Some(callback) = with_actor(actor, |m| m.defense.before_hit).flatten() else {
        return unchanged;
    };
    let damage = delta.unsigned_abs();
    // Guard chip (mode 0) has not yet gone through the two independent
    // multipliers in 2A4588..2A45F4. Preview the signed result with GU's
    // identical floor operations. Apply the cut to the input just once.
    let mut incoming = Incoming {
        damage: if mode == 0 {
            unsafe { gu!(0x2a4780, actor, delta as u32) }.wrapping_neg()
        } else {
            damage
        },
        large: attacker(actor).is_some(),
        ..Incoming::default()
    };
    callback(actor, &mut incoming);
    CONTACT.with(|slot| {
        if let Some(hit) = slot.as_mut().filter(|hit| hit.actor == actor) {
            hit.ignore = incoming.ignore;
        }
    });
    let amount = reduced(actor, damage, incoming.cut, hit.protection);
    resume(0x2f0cfc, amount.wrapping_neg())
}

fn reduced(actor: u32, damage: u32, cut: u8, protection: Option<(u32, u8)>) -> u32 {
    if cut >= 100 {
        return 0;
    }
    let scale = |value: u32| (value * u32::from(100 - cut) / 100).max(1);
    let Some((original, rolled)) = protection else {
        return scale(damage);
    };
    if cut <= rolled {
        return damage;
    }
    // Replace the successful roll, never divide a truncated amount back up.
    // Reapply only 2F1078's independent frenzy term and 2A4780's reductions.
    let frenzy = unsafe { read::<i16>(actor, 12870) };
    let extra = if frenzy > 0 && unsafe { read::<i16>(actor, 10628) } >= 100 {
        frenzy as u32 / 4
    } else {
        0
    };
    unsafe { gu!(0x2a4780, actor, scale(original) + extra) }.clamp(1, damage)
}
