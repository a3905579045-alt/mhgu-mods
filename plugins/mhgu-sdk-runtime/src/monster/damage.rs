//! Correlate a hunter contact with GU's accepted damage inside one hit-check call.
use super::MonsterContext;
use crate::gu::{gu, read};
use crate::weapon::projection::modifiers::impact;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use mhgu_sdk::{
    combat::damage::{self, DamageSource, HunterDamage, HunterDamageFn, HunterDamageService},
    hunter,
    service::on_game_thread,
    sync::Shared,
};

mod weapon;
pub(crate) use weapon::{before, blast, current};

struct Roll {
    position: [f32; 3],
    affinity: f32,
    hunter_slot: u8,
    local: bool,
    part: u8,
}

struct Contact {
    hit: u32,
    target: u32,
    part: u32,
    elemental: bool,
    status_crit: bool,
    hitzone: u8,
    roll: Option<Roll>,
    weapon: Option<weapon::WeaponHit>,
    part_break: Option<impact::BreakContact>,
    private_melee: Option<u32>,
    receipt: Option<crate::weapon::style::attack::Recipient>,
    event: Option<HunterDamage>,
}

static CURRENT: Shared<Option<Contact>> = Shared::new(None);
static OBSERVERS: Shared<Vec<HunterDamageFn>> = Shared::new(Vec::new());
static ENABLED: AtomicBool = AtomicBool::new(false);

/// Only the submitted blade that owns this damage pass can supply extra
/// skill eligibility. The next action may already have started.
pub(crate) fn jumping(actor: u32, hit: u32) -> bool {
    CURRENT.with(|slot| {
        slot.as_ref()
            .filter(|c| c.hit == hit)
            .and_then(|c| c.receipt)
            .is_some_and(|r| r.owner().actor == actor && r.skills.jumping)
    })
}

/// 177C84 runs after the damage queue has accepted this contact and before
/// 9DB54 reads the selected KO coefficient. Do not carry from a rejected hit.
pub(crate) fn stun_contact(actor: u32) -> Option<(hunter::party::Member, u32, u32)> {
    CURRENT.with(|slot| {
        let c = slot.as_ref()?;
        let r = c.receipt?;
        let owner = r.owner();
        (owner.actor == actor && r.skills.fractional_stun && c.event.as_ref()?.amount > 0)
            .then_some((owner, c.target, c.part))
    })
}

extern "C" fn subscribe(observer: HunterDamageFn) -> bool {
    if !on_game_thread() {
        return false;
    }
    OBSERVERS.with(|list| {
        if !list.iter().any(|old| core::ptr::fn_addr_eq(*old, observer)) {
            list.push(observer);
        }
    });
    enable();
    true
}

pub(crate) fn enable() {
    if !ENABLED.swap(true, Ordering::AcqRel) {
        super::install_damage_queue();
        let base = forge::mem::text_addr();
        forge::install_hook!(base, dispatch);
        unsafe {
            forge::sys::hook::forge_hook_create(
                (base + 0x177290) as _,
                apply_element as _,
                core::ptr::null_mut(),
            );
            forge::sys::hook::forge_hook_create(
                (base + 0x177334) as _,
                apply_status as _,
                core::ptr::null_mut(),
            );
        }
    }
}

fn notify(event: &HunterDamage) {
    // A callback may subscribe or produce another contact.
    let count = OBSERVERS.with(|list| list.len());
    for i in 0..count {
        let observer = OBSERVERS.with(|list| list[i]);
        observer(event);
    }
}

pub(crate) extern "C" fn report(event: &HunterDamage) -> bool {
    if !ENABLED.load(Ordering::Acquire)
        || !on_game_thread()
        || OBSERVERS.with(|list| list.is_empty())
        || event.amount == 0
        || !event.position.into_iter().all(f32::is_finite)
        || !event.affinity.is_finite()
        || event.affinity <= 0.
    {
        return false;
    }
    notify(event);
    true
}

pub(super) fn publish() {
    static SERVICE: HunterDamageService = HunterDamageService {
        observe: subscribe,
        report,
    };
    unsafe { damage::publish_hunter_damage(&SERVICE) };
}

// A nested dispatch, including direct part damage, must not consume the
// outer attack's pending affinity roll even for the same monster and part.
fn scoped<R>(contact: Option<Contact>, apply: impl FnOnce() -> R) -> (R, Option<Contact>) {
    let previous = CURRENT.with(|slot| core::mem::replace(slot, contact));
    let result = apply();
    let completed = CURRENT.with(|slot| core::mem::replace(slot, previous));
    (result, completed)
}

pub(crate) fn direct(apply: impl FnOnce() -> u32) -> u32 {
    scoped(None, apply).0
}

// GU 16C0C0 passes eight words. 170968 dispatches to 176AD0 or 173A24
// for hunters. Blocked contacts can roll affinity without ever queuing damage.
#[forge::hook(offset = 0x170968)]
unsafe fn dispatch(
    manager: u32,
    hit: u32,
    target: u32,
    point: u32,
    from: u32,
    to: u32,
    part: u32,
    flags: u32,
) -> u32 {
    if !on_game_thread() {
        return original!(manager, hit, target, point, from, to, part, flags);
    }
    let contact =
        (hit != 0 && part != 0 && unsafe { read::<u8>(hit, 109) } == 1).then_some(Contact {
            hit,
            target,
            part,
            elemental: false,
            status_crit: false,
            hitzone: 0,
            roll: None,
            weapon: None,
            part_break: None,
            private_melee: None,
            receipt: None,
            event: None,
        });
    let (result, completed) = scoped(contact, || {
        original!(manager, hit, target, point, from, to, part, flags)
    });
    if let Some(contact) = completed
        && let Some(event) = contact.event
    {
        if let Some(pending) = contact.part_break {
            pending.finish(&event);
        }
        if let Some(weapon) = contact.weapon {
            weapon.applied(&event);
        }
        if let Some(recipient) = contact.receipt {
            recipient.applied(&event);
        }
        if event.amount > 0
            && let Some(actor) = contact.private_melee
        {
            crate::weapon::projection::melee(actor);
        }
        notify(&event);
    }
    result
}

// 176AD0 checks skill 148 and attack eligibility, then truncates the
// boosted buildup into S0. Preserve the two displaced words and compare
// with the pre-bonus amount before overwriting the stack slot.
#[unsafe(naked)]
unsafe extern "C" fn apply_status() {
    core::arch::naked_asm!(
        "ldr r1,[sp,#0x34]",
        "vmov r0,s0",
        "mov r2,r0",
        "mov r0,r6",
        "bl {record}",
        "str r0,[sp,#0x34]",
        "bx r1",
        record = sym record_status,
    );
}

extern "C" fn record_status(hit: u32, before: u32, mut after: u32) -> u64 {
    if before > 0 && on_game_thread() {
        CURRENT.with(|slot| {
            if let Some(c) = slot
                && c.hit == hit
                && c.roll.is_some()
            {
                if let Some(w) = &c.weapon
                    && let Some(rate) = impact::rate(w.reply.critical_status)
                {
                    after = (before as f32 * rate) as u32;
                }
                c.status_crit =
                    after > before && unsafe { read::<u32>(hit, 72) } & 0x2000_0000 == 0;
            }
        });
    }
    (u64::from(forge::mem::text_addr() + 0x17733c) << 32) | u64::from(after)
}

// GU 176AD0 has already filtered skill 149, excluded projectiles and
// non-positive rolls. Hook 177290 (mov r0,r5; mov r1,r6) rather than 17729C
// so Switch Forge's two-word patch never overwrites 1772A0, which is the
// branch target for hits without Critical Element. Call 2AD1CC directly,
// inspect the multiplier against post-hitzone element in S20, then resume
// at 17729C (vmul.f32 s20, s20, s0).
#[unsafe(naked)]
unsafe extern "C" fn apply_element() {
    core::arch::naked_asm!(
        "push {{r4,lr}}",
        "bl {target}",
        "mov ip,r0",
        "mov r0,r5",
        "mov r1,r6",
        "blx ip",
        "vmov r4,s0",
        "mov r0,r6",
        "vmov r1,s20",
        "mov r2,r4",
        "bl {record}",
        "vmov s0,r0",
        "pop {{r4,lr}}",
        "bx r1",
        target = sym element_multiplier,
        record = sym record_element,
    );
}

extern "C" fn element_multiplier() -> u32 {
    forge::mem::text_addr() + 0x2ad1cc
}

extern "C" fn record_element(hit: u32, value: u32, mut multiplier: u32) -> u64 {
    if f32::from_bits(value) > 0. && on_game_thread() {
        CURRENT.with(|slot| {
            if let Some(c) = slot
                && c.hit == hit
                && c.roll.is_some()
            {
                if let Some(w) = &c.weapon
                    && let Some(rate) = impact::rate(w.reply.critical_element)
                {
                    multiplier = rate.to_bits();
                }
                c.elemental = f32::from_bits(multiplier) > 1.;
            }
        });
    }
    (u64::from(forge::mem::text_addr() + 0x17729c) << 32) | u64::from(multiplier)
}

// Match 17885C's Weakness Exploit choice. The weights choose the
// physical channel, but the threshold is applied to its unscaled value.
pub(crate) unsafe fn physical_zone(actor: u32, hit: u32, target: u32, part: u32) -> u8 {
    unsafe {
        let flags = read::<u32>(hit, 48);
        if flags & 0x21 == 0 {
            return 0;
        }
        let row = gu!(0xbab60, target, u32::from(read::<u8>(part, 6)));
        if row == 0 {
            return 0;
        }
        let [cut, blunt, shot] = read::<[u8; 3]>(row, 0);
        if flags & 1 != 0 {
            return shot;
        }
        let [a, b] = read::<[u8; 2]>(actor, 11120);
        if u32::from(cut) * u32::from(a) > u32::from(blunt) * u32::from(b) {
            cut
        } else {
            blunt
        }
    }
}

// Read the same weights as 17885C before control returns to any plugin.
pub(crate) unsafe fn observed_zone(actor: u32, hit: u32, target: u32, part: u32) -> Option<u8> {
    if !ENABLED.load(Ordering::Acquire)
        || !on_game_thread()
        || actor == 0
        || hit == 0
        || part == 0
        || target == 0
    {
        return None;
    }
    Some(unsafe { physical_zone(actor, hit, target, part) })
}

// Apply a projected positive critical floor to GU's roll before either
// observers or GU's physical calculation consume it. Never roll again.
pub(crate) unsafe fn resolved(
    actor: u32,
    hit: u32,
    target: u32,
    part: u32,
    affinity: *mut f32,
    zone: u8,
) {
    if affinity.is_null() {
        return;
    }
    let player = unsafe { hunter::local() };
    let local = player == Some(actor);
    let projected = player.and_then(impact::params).unwrap_or_default();
    // 17885C skips clearing +84 if +50 bit 1 is clear. A pooled HDP
    // can therefore still contain the previous strike's critical flag.
    let positive =
        unsafe { read::<u8>(hit, 50) & 2 != 0 && read::<u8>(hit, 84) == 2 && affinity.read() > 1. };
    if positive {
        let floor = current(hit, |h, r| if h.fixed { 0 } else { r.positive_critical });
        let floor = if local {
            projected.positive_critical.max(floor)
        } else {
            floor
        };
        let minimum = f32::from(floor) / 100.;
        if unsafe { affinity.read() } < minimum {
            unsafe { affinity.write(minimum) };
        }
    }
    // GU pools native 177 and ordinary contacts, regardless of hit order.
    // Snapshot before either queue is written, but only publish accepted hits.
    let part_break = player.filter(|_| impact::break_enabled()).and_then(|id| {
        impact::BreakContact::begin(actor, hit, target, part, id, projected.part_break, positive)
    });
    let receipt = unsafe { crate::weapon::style::attack::receipt(actor, hit, target) };
    CURRENT.with(|slot| {
        let Some(c) = slot else { return };
        if (c.hit, c.target, c.part) != (hit, target, part) {
            return;
        }
        c.hitzone = zone;
        if let Some(w) = &mut c.weapon {
            w.hit.positive = positive && !w.hit.fixed;
        }
        c.receipt = receipt;
        c.part_break = part_break;
        // Sample the owner and contact flags before callbacks can reuse the
        // hit buffer. Publish only after this exact contact commits damage.
        c.private_melee = (local
            && crate::weapon::projection::in_battle(actor)
            && unsafe { read::<u32>(hit, 48) } & 0x21 == 0x20)
            .then_some(actor);
        unsafe {
            c.roll = Some(Roll {
                position: read(hit, 32),
                affinity: affinity.read(),
                part: read(part, 8),
                hunter_slot: read(actor, 4177),
                local,
            });
        }
    });
}

pub(super) fn accepted(ctx: &MonsterContext<'_>, part: u8, amount: u32) {
    if ENABLED.load(Ordering::Acquire) {
        CURRENT.with(|slot| {
            if let Some(c) = slot
                && c.target == ctx.actor_address()
                && let Some(roll) = c.roll.take_if(|roll| roll.part == part)
            {
                c.event = Some(HunterDamage {
                    hitzone: c.hitzone,
                    elemental_crit: c.elemental,
                    status_crit: c.status_crit,
                    kind: ctx.kind(),
                    part,
                    amount,
                    position: roll.position,
                    affinity: roll.affinity,
                    hunter_slot: roll.hunter_slot,
                    local: roll.local,
                    source: DamageSource::NONE,
                });
            }
        });
    }
}
