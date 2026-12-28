//! Battle effects belong to the active quest actor, never to menu previews.
use super::{api, element, extension, inventory, modifiers, private_weapon};
use crate::gu::{gu, read, set};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

static HUNTER: AtomicU32 = AtomicU32::new(0);
static EVENTS: AtomicU32 = AtomicU32::new(0);
static TICKING: AtomicBool = AtomicBool::new(false);

pub(super) fn install(base: u32) {
    super::style::attack::enable_clock(base);
    forge::install_hook!(base, stance);
}

pub(super) fn reset() {
    leave(HUNTER.load(Relaxed));
}

pub(crate) fn in_battle(actor: u32) -> bool {
    actor != 0 && HUNTER.load(Relaxed) == actor
}

pub(in crate::weapon) fn enter(actor: u32, dest: u32) {
    let Some((events, timers)) =
        private_weapon::get(dest, |p| (p.view.events, modifiers::timers(&p.modifiers)))
    else {
        return;
    };
    if unsafe { inventory::actor_equipment(actor) } != dest {
        return;
    }
    clear_effects();
    EVENTS.store(events, Relaxed);
    HUNTER.store(actor, Relaxed);
    event(actor, api::ENTER);
    // The first condition sample can already call the bound provider.
    modifiers::enter(actor, timers);
    if unsafe { mhgu_sdk::weapon::style::action::weapon_drawn(actor) } {
        event(actor, api::DRAW);
    }
}
pub(in crate::weapon) fn leave(actor: u32) {
    if !in_battle(actor) {
        modifiers::peer_clock(actor, true);
        return;
    }
    event(actor, api::LEAVE);
    modifiers::leave(actor);
    clear_effects();
    HUNTER.store(0, Relaxed);
}

fn clear_effects() {
    EVENTS.store(0, Relaxed);
    TICKING.store(false, Relaxed);
    element::set_bonus(0);
}

/// GU ticks the hunter's timers once, before dispatching one or more actions.
pub(crate) fn tick(actor: u32) {
    if !in_battle(actor) {
        modifiers::peer_clock(actor, false);
        return;
    }
    modifiers::tick(actor);
    if TICKING.load(Relaxed) {
        event(actor, api::TICK);
    }
}
pub(crate) fn guarded(actor: u32) {
    if in_battle(actor) {
        modifiers::guarded(actor);
        event(actor, api::GUARD);
    }
}
pub(crate) fn melee(actor: u32) {
    if in_battle(actor) {
        event(actor, api::MELEE);
    }
}

#[forge::hook(offset = 0x2a2560)]
unsafe fn stance(actor: u32, drawn: u32) -> u32 {
    let changed = in_battle(actor)
        && modifiers::watches_stance()
        && unsafe { mhgu_sdk::weapon::style::action::weapon_drawn(actor) } != (drawn & 1 != 0);
    let out = original!(actor, drawn);
    if in_battle(actor) {
        if changed {
            modifiers::stance_changed(actor);
        }
        event(
            actor,
            if drawn & 1 != 0 {
                api::DRAW
            } else {
                api::SHEATHE
            },
        );
    }
    out
}

fn event(actor: u32, kind: u32) {
    // The original cEquip may already be detached when GU retires a hunter.
    // Keep its subscription through LEAVE but never apply a stale callback.
    let events = EVENTS.load(Relaxed);
    if events & kind == 0 {
        return;
    }
    let equipment = if kind == api::LEAVE {
        0
    } else {
        let eq = unsafe { inventory::actor_equipment(actor) };
        if !super::bound(eq) {
            return;
        }
        eq
    };
    let Some(listener) = extension::listener() else {
        return;
    };
    let mut reply = api::BattleReply::default();
    if kind == api::TICK {
        reply.elapsed = unsafe { read::<f32>(actor, 28) };
        if !reply.elapsed.is_finite() || reply.elapsed <= 0. {
            return;
        }
    }
    if !unsafe { (listener.battle)(kind, actor, &mut reply) } {
        return;
    }
    if matches!(kind, api::ENTER | api::DRAW | api::SHEATHE | api::TICK) {
        TICKING.store(reply.ticking && events & api::TICK != 0, Relaxed);
        if events & api::ELEMENT_DAMAGE != 0 {
            element::set_bonus(reply.element_damage_bonus);
        }
    }
    unsafe {
        if reply.restore_sharpness != 0 {
            mhgu_sdk::hunter::restore_sharpness(actor, reply.restore_sharpness);
        }
        if reply.update_stats && matches!(kind, api::DRAW | api::SHEATHE) {
            if !private_weapon::update_stats(equipment, &reply) {
                return;
            }
            let stats = equipment + 4;
            set(stats, 332, reply.attack);
            set(stats, 334, reply.affinity);
            set(stats, 342, reply.amounts);
            set(stats, 346, reply.defense);
            let style = gu!(0xe79a0, u32::from(read::<u8>(equipment, 1241)));
            gu!(
                0xe1fe4,
                stats,
                actor,
                read::<u32>(equipment, 1296),
                0,
                style
            );
        }
    }
}

/// GU 17885C reads the signed affinity at hit+144 and its existing roll at +146.
/// Change only the former for the duration of that call.
pub(crate) unsafe fn before_affinity(actor: u32, hit: u32, target: u32, part: u32) -> Option<i16> {
    if actor == 0 || hit == 0 || target == 0 || part == 0 {
        return None;
    }
    unsafe {
        let (zone, bonus, callback) = if in_battle(actor) {
            let eq = inventory::actor_equipment(actor);
            private_weapon::get(eq, |v| {
                (
                    v.view.min_zone,
                    v.view.hit_affinity,
                    v.modifiers.impact.on_hit,
                )
            })?
        } else {
            (0, 0, Some(modifiers::peer_hit(actor)?))
        };
        // Fixed contacts also need the Before phase, independently of GU's
        // eligibility for affinity and the optional Weakness Exploit bonus.
        let adjustment = callback.map_or(0, |callback| {
            crate::monster::damage::before(actor, hit, target, part, callback)
        });
        if read::<u8>(hit, 50) & 2 == 0 {
            return None;
        }
        let bonus = if zone != 0
            && bonus != 0
            && crate::monster::damage::physical_zone(actor, hit, target, part) >= zone
        {
            bonus.saturating_add(adjustment)
        } else {
            adjustment
        };
        if bonus == 0 {
            return None;
        }
        let old = read::<i16>(hit, 144);
        set(hit, 144, old.saturating_add(bonus));
        Some(old)
    }
}
