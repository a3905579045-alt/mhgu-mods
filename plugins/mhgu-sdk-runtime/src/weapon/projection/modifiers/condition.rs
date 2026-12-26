//! Observe one live local hunter. The equipment provider owns the policy and
//! timers. Stat calculation and HUD queries only consume the latest result.
use super::{super::global, Scope, ailments, in_battle, inventory, with_actor};
use crate::gu::{gu, read};
use mhgu_sdk::{equipment::modifiers::condition::*, sync::Shared, weapon::Element};

mod stats;

#[derive(Clone, Copy)]
struct Cache {
    scope: Scope,
    health: i16,
    max_health: i16,
    native_full_health: bool,
    damage: u32,
    adjustment: Adjustment,
}

static LIVE: Shared<Option<Cache>> = Shared::new(None);

pub(super) fn install(base: u32) {
    stats::install(base);
    forge::install_hook!(base, change_health);
}

fn cached(actor: u32) -> Option<Cache> {
    LIVE.with(|slot| slot.filter(|c| c.scope.actor == actor))
}

pub(super) fn active(actor: u32) -> u32 {
    cached(actor).map_or(0, |c| c.adjustment.active)
}

pub(super) fn stamina_reduction(actor: u32) -> u16 {
    cached(actor).map_or(0, |c| c.adjustment.stamina_reduction)
}

/// Only for a round's or coating's own attribute. Inherited weapon values
/// already went through E2DB4.
pub(super) fn projectile(actor: u32, element: Element, amount: u32) -> u32 {
    cached(actor).map_or(amount, |c| {
        stats::attribute(i16::from(element.id()), amount, c.adjustment)
    })
}

pub(super) fn enter(actor: u32) {
    LIVE.with(|slot| *slot = None);
    observe(actor, 0., false);
}

pub(super) fn leave(actor: u32) {
    let removed = LIVE.with(|slot| slot.take_if(|c| c.scope.actor == actor));
    if removed.is_some()
        && let Some(params) = with_actor(actor, |m| m.condition)
        && let Some(update) = params.update
    {
        update(
            &params,
            &Sample {
                reset: true,
                ..Sample::default()
            },
        );
    }
}

pub(super) fn tick(actor: u32) {
    let elapsed = unsafe { read::<f32>(actor, 28) };
    if elapsed.is_finite() && elapsed > 0. {
        observe(actor, elapsed, false);
    }
}

pub(super) fn guarded(actor: u32) {
    observe(actor, 0., true);
}

// GU 2A451C is the common signed HP change (hunter vtable +1264). Count
// actual reductions after GU's immunity, mitigation, floors and clamping.
#[forge::hook(offset = 0x2a451c)]
unsafe fn change_health(actor: u32, amount: i32, kind: u32) -> u32 {
    if amount >= 0 || !in_battle(actor) || cached(actor).is_none() {
        return original!(actor, amount, kind);
    }
    let before = unsafe { read::<i16>(actor, 5078) };
    let result = original!(actor, amount, kind);
    let after = unsafe { read::<i16>(actor, 5078) };
    if after < before {
        LIVE.with(|slot| {
            if let Some(c) = slot.as_mut().filter(|c| c.scope.actor == actor) {
                c.damage = c.damage.saturating_add(u32::from(before.abs_diff(after)));
            }
        });
    }
    result
}

fn observe(actor: u32, elapsed: f32, guarded: bool) {
    let Some(params) = with_actor(actor, |m| m.condition).filter(|p| p.watch != 0) else {
        leave(actor);
        return;
    };
    let Some(update) = params.update else { return };
    let previous = cached(actor);
    let equipment = unsafe { inventory::actor_equipment(actor) };
    let Some(scope) = Scope::current(actor) else {
        // A bound private cEquip can outlive the local quest scene. Recalculate
        // only while its actor and back-pointer still match, never at teardown.
        leave(actor);
        if previous.is_some_and(|c| c.scope.equipment == equipment && c.adjustment.active != 0) {
            stats::refresh(actor, equipment);
        }
        return;
    };
    let mut sample = unsafe {
        let monsters = global(0x1851fe0);
        let (ailments, blights) = ailments(actor);
        Sample {
            elapsed,
            health: read(actor, 5078),
            max_health: read(actor, 5080),
            red_health: read(actor, 5082),
            stamina: read(actor, 5088),
            max_stamina: read(actor, 5092),
            faints: scope.faints,
            // 29EDF4 uses distinct bits for different tiers of a single
            // condition. 2A645C removes each elemental pair together.
            ailments: families(ailments, &[0x84_0001, 0x08_0040, 0x6_0020_0000]),
            blights: families(
                u64::from(blights),
                &[
                    3,
                    0xc,
                    0x30,
                    0xc0,
                    0x300,
                    0xc00,
                    0x1c000,
                    0x0780_0000,
                    0xe000_0000,
                ],
            ) as u32,
            native_full_health: read::<u32>(actor, 10304) & 0x0800_0000 != 0,
            // 29EDF4 and 29CEC4 use the same-area large-monster queries below.
            enraged: params.watch & ENRAGED != 0
                && monsters != 0
                && gu!(0x694d0, monsters, actor) == 1,
            engaged: params.watch & COMBAT_BONUS != 0
                && monsters != 0
                && gu!(0x66f5c, monsters, actor) == 1,
            guarding: read::<u32>(actor, 9488) & 16 != 0,
            guarded,
            reset: true,
            damage: 0,
        }
    };
    if let Some(old) = previous.filter(|c| c.scope == scope && c.health > 0) {
        sample.reset = false;
        sample.damage = old.damage;
        // Some effects write HP directly. Do not double count the same loss,
        // or a clamp caused by changing maximum health.
        if old.max_health == sample.max_health && old.health > sample.health {
            sample.damage = old
                .damage
                .max(u32::from(old.health.abs_diff(sample.health)));
        }
    }
    let adjustment = update(&params, &sample);
    LIVE.with(|slot| {
        *slot = Some(Cache {
            scope,
            health: sample.health,
            max_health: sample.max_health,
            native_full_health: sample.native_full_health,
            damage: 0,
            adjustment,
        })
    });
    // A change in GU's own multiplier can leave the public active bit set.
    let changed = previous.map_or(sample.health > 0 && sample.max_health > 0, |c| {
        c.adjustment != adjustment
            || c.scope != scope
            || c.native_full_health != sample.native_full_health
    });
    if changed {
        stats::refresh(actor, scope.equipment);
    }
}

fn families(mut bits: u64, groups: &[u64]) -> u64 {
    for &mask in groups {
        if bits & mask != 0 {
            bits |= mask;
        }
    }
    bits
}
