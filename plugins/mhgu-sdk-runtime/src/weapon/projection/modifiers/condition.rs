//! Observe one live local hunter. The equipment provider owns the policy and
//! timers. Stat calculation and HUD queries only consume the latest result.
use super::{super::global, Scope, ailments, in_battle, inventory, with_actor};
use crate::gu::{gu, read, set};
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
    frenzy_remainder: u8,
}

static LIVE: Shared<Option<Cache>> = Shared::new(None);

pub(super) fn install(base: u32) {
    stats::install(base);
    forge::install_hook!(base, change_health);
}

pub(super) fn install_frenzy(base: u32) {
    forge::install_hook!(base, advance_frenzy);
}

fn cached(actor: u32) -> Option<Cache> {
    LIVE.with(|slot| slot.filter(|c| c.scope.actor == actor))
}

pub(super) fn active(actor: u32) -> u32 {
    cached(actor).map_or(0, |c| c.adjustment.active)
}

pub(in crate::weapon::projection) fn temporary_skills(equipment: u32) -> [u16; 2] {
    LIVE.with(|slot| {
        slot.filter(|c| c.scope.equipment == equipment)
            .map_or([0; 2], |c| c.adjustment.skills)
    })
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
    observe(actor, 0., false, 0);
}

pub(super) fn leave(actor: u32) {
    let removed = LIVE.with(|slot| slot.take_if(|c| c.scope.actor == actor));
    if removed.is_some_and(|c| c.adjustment.bubbles) {
        super::defense::bubbles(actor, false);
    }
    if let Some(c) = removed
        && c.adjustment.skills != [0; 2]
        && super::binding(actor) == Some(c.scope.equipment)
    {
        stats::skills(c.scope.equipment, c.adjustment.skills, [0; 2]);
    }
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
        observe(actor, elapsed, false, 0);
    }
}

pub(super) fn guarded(actor: u32) {
    observe(actor, 0., true, 0);
}

pub(in crate::weapon::projection) fn stance_changed(actor: u32) {
    observe(actor, 0., false, 0);
}

// GU 2A451C is the common signed HP change (hunter vtable +1264). Count
// actual reductions after GU's immunity, mitigation, floors and clamping.
#[forge::hook(offset = 0x2a451c)]
unsafe fn change_health(actor: u32, amount: i32, kind: u32) -> u32 {
    if amount == 0 || !in_battle(actor) || cached(actor).is_none() {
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
    if after != before
        && with_actor(actor, |m| m.condition.watch & HEALTH_CHANGE != 0) == Some(true)
    {
        observe(actor, 0., false, 0);
    }
    result
}

pub(super) fn prepared(actor: u32, preparation: u8) {
    observe(actor, 0., false, preparation);
}

// 29EDF4 derives the three GU status bits from these fields. Inspect the
// counters themselves so an infection and its outcome cannot overlap.
unsafe fn frenzy(actor: u32) -> Frenzy {
    unsafe {
        if read::<f32>(actor, 10640) > 0. {
            Frenzy::Overcome
        } else if read::<f32>(actor, 10632) > 0. {
            Frenzy::Sick
        } else if read::<i16>(actor, 10628) > 0 {
            Frenzy::Infected
        } else {
            Frenzy::Clear
        }
    }
}

// Only the hunter that owns the projection may commit changes. A frozen
// teammate profile can still follow the clock of its own GU replay actor.
pub(super) fn peer(actor: u32, leaving: bool, preparation: u8, callback: extern "C" fn(&Sample)) {
    let slot = unsafe { read(actor, 4177) };
    if leaving {
        callback(&Sample {
            slot,
            reset: true,
            ..Sample::default()
        });
        return;
    }
    let dt = if preparation == 0 {
        let elapsed = unsafe { read::<f32>(actor, 28) };
        if !elapsed.is_finite() || elapsed <= 0. {
            return;
        }
        elapsed
    } else {
        0.
    };
    let monsters = global(0x1851fe0);
    let sample = unsafe {
        Sample {
            actor,
            slot,
            health: read(actor, 5078),
            max_health: read(actor, 5080),
            faints: read(actor, 10352),
            drawn: mhgu_sdk::weapon::style::action::weapon_drawn(actor),
            frenzy: frenzy(actor),
            elapsed: dt,
            preparation,
            engaged: monsters != 0 && gu!(0x66f5c, monsters, actor) == 1,
            ..Sample::default()
        }
    };
    callback(&sample);
}

// 2A49C0 increments the meter by one or two at a time. Carry fractions
// across increments. Initial application and items that remove points stay GU.
#[forge::hook(offset = 0x2f4648)]
unsafe fn advance_frenzy(actor: u32, mut amount: i32) -> u32 {
    if amount as i16 > 0
        && let Some(cut) = with_actor(actor, |m| m.condition.frenzy_growth_cut).filter(|&v| v != 0)
        && unsafe { frenzy(actor) } == Frenzy::Infected
    {
        LIVE.with(|slot| {
            if let Some(c) = slot.as_mut().filter(|c| c.scope.actor == actor) {
                let n = i32::from(amount as i16) * i32::from(100u8.saturating_sub(cut))
                    + i32::from(c.frenzy_remainder);
                amount = n / 100;
                c.frenzy_remainder = (n % 100) as u8;
            }
        });
    }
    original!(actor, amount)
}

fn apply(actor: u32, s: &Sample, actions: Actions) {
    if s.health <= 0 || actions == Actions::default() {
        return;
    }
    unsafe {
        if actions.infect && s.frenzy == Frenzy::Clear {
            gu!(0x2f4648, actor, 1);
        }
        if actions.refill {
            // Spawn replenishment is not a healing item and never raises the caps.
            set(actor, 5078, s.max_health);
            set(actor, 5082, s.max_health);
            set(actor, 5088, s.max_stamina);
        } else {
            if actions.heal != 0 {
                gu!(0x2a4804, actor, u32::from(actions.heal));
            }
            if actions.stamina != 0 && s.stamina < s.max_stamina {
                set(
                    actor,
                    5088,
                    (s.stamina + 6. * f32::from(actions.stamina)).min(s.max_stamina),
                );
            }
        }
    }
    if actions.restore_sharpness != 0 || actions.reload != 0 {
        super::weapon::restore(
            actor,
            actions.restore_sharpness,
            actions.reload,
            actions.evade_repair,
        );
    }
}

// GU 29EDF4 checks for an enraged large monster in the hunter's current area.
// A roar can arrive between hunter ticks. Never reuse an earlier observation.
pub(super) fn enraged(actor: u32) -> bool {
    let monsters = global(0x1851fe0);
    monsters != 0 && unsafe { gu!(0x694d0, monsters, actor) == 1 }
}

fn observe(actor: u32, elapsed: f32, guarded: bool, preparation: u8) {
    let Some(params) = with_actor(actor, |m| m.condition).filter(|p| p.watch != 0) else {
        leave(actor);
        return;
    };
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
        let (ailments, blights) = super::defense::group_bubbles(ailments(actor));
        Sample {
            actor,
            slot: scope.slot,
            defense: read(equipment + 4, 838),
            drawn: mhgu_sdk::weapon::style::action::weapon_drawn(actor),
            frenzy: frenzy(actor),
            preparation,
            elapsed,
            health: read(actor, 5078),
            max_health: read(actor, 5080),
            red_health: read(actor, 5082),
            stamina: read(actor, 5088),
            max_stamina: read(actor, 5092),
            faints: scope.faints,
            // 29EDF4 uses distinct bits for different tiers of a single
            // condition. 2A645C removes each elemental pair together.
            ailments: families(ailments, &[0x84_0001, 0x08_0040]),
            blights: families(
                u64::from(blights),
                &[3, 0xc, 0x30, 0xc0, 0x300, 0xc00, 0x0780_0000, 0xe000_0000],
            ) as u32,
            native_full_health: read::<u32>(actor, 10304) & 0x0800_0000 != 0,
            enraged: params.watch & ENRAGED != 0 && enraged(actor),
            engaged: params.watch & COMBAT_BONUS != 0
                && monsters != 0
                && gu!(0x66f5c, monsters, actor) == 1,
            guarding: read::<u32>(actor, 9488) & 16 != 0
                || (params.watch & TIMED_GUARD != 0
                    && crate::weapon::style::private_guard_active(actor)),
            guarded,
            spawned: false,
            reset: true,
            damage: 0,
        }
    };
    sample.spawned = sample.health > 0
        && sample.max_health > 0
        && previous.is_none_or(|old| {
            old.scope.quest != scope.quest
                || old.scope.slot != scope.slot
                || old.scope.faints != scope.faints
                || old.health <= 0
                || old.max_health <= 0
        });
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
    publish(&params, &sample, previous, scope);
    // E1FE4 computes attack before defense. A provider reading final defense
    // needs the new value now, without repeating the triggering event.
    if params.watch & DEFENSE_CHANGE != 0 && sample.health > 0 {
        let defense = unsafe { read(equipment + 4, 838) };
        // A heal can already have published a newer HP observation (2A451C).
        // Its own pass also settled defense. Never replay the pre-heal state.
        if sample.defense != defense
            && let Some(current) = cached(actor)
            && current.scope == scope
            && current.health == sample.health
        {
            sample.defense = defense;
            sample.elapsed = 0.;
            sample.damage = 0;
            sample.guarded = false;
            sample.preparation = 0;
            sample.spawned = false;
            sample.reset = false;
            publish(&params, &sample, Some(current), scope);
        }
    }
}

fn publish(params: &Params, sample: &Sample, previous: Option<Cache>, scope: Scope) {
    let Some(update) = params.update else { return };
    let actor = sample.actor;
    let equipment = scope.equipment;
    let mut adjustment = update(params, sample);
    let actions = core::mem::take(&mut adjustment.actions);
    if previous.is_some_and(|c| c.adjustment.bubbles) != adjustment.bubbles {
        super::defense::bubbles(actor, adjustment.bubbles);
    }
    let old_skills = previous
        .filter(|c| c.scope.equipment == equipment)
        .map_or([0; 2], |c| c.adjustment.skills);
    if old_skills != adjustment.skills {
        stats::skills(equipment, old_skills, adjustment.skills);
    }
    LIVE.with(|slot| {
        *slot = Some(Cache {
            scope,
            health: sample.health,
            max_health: sample.max_health,
            native_full_health: sample.native_full_health,
            damage: 0,
            adjustment,
            frenzy_remainder: if sample.reset || sample.frenzy != Frenzy::Infected {
                0
            } else {
                slot.map_or(0, |c| c.frenzy_remainder)
            },
        })
    });
    apply(actor, sample, actions);
    // A change in GU's own multiplier can leave the public active bit set.
    let changed = previous.map_or(sample.health > 0 && sample.max_health > 0, |c| {
        c.adjustment != adjustment
            || actions.refill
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
