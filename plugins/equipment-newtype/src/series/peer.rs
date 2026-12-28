//! Monster authority can move during a quest. Follow each frozen peer's
//! observed contacts on the local simulation. Never apply its hunter commands.
use super::{Gear, State};
use alloc::boxed::Box;
use equipment_newtype_core::{character::Slot, content::Catalog, profile::EquipmentSnapshot};
use mhgu_sdk::{
    entity::MonsterSpawn,
    equipment::modifiers::{Support, condition, impact, movement},
    sync::Shared,
};

struct Peer {
    actor: u32,
    faints: u32,
    state: State,
}

static PEERS: Shared<[Option<Box<Peer>>; 4]> = Shared::new([const { None }; 4]);

pub(crate) fn bind(slot: usize, outfit: &EquipmentSnapshot, catalog: &Catalog, out: &mut Support) {
    if slot >= 4 {
        return;
    }
    if let Some(mut old) = PEERS.with(|p| p[slot].take()) {
        old.state.fx.clear();
    }
    let Some(weapon) = outfit.equipment.get(&Slot::Weapon) else {
        return;
    };
    let model = catalog
        .equipment
        .get(&weapon.equipment)
        .and_then(|w| w.model);
    let tier = |id: &str| {
        let Some(&count) = outfit.series.get(id) else {
            return 0;
        };
        let Some(series) = catalog.series.get(id) else {
            return 0;
        };
        // The received items must agree with the advertised count.
        let worn = outfit
            .equipment
            .iter()
            .filter(|(slot, item)| {
                slot.is_armor()
                    && series.members.contains(&item.equipment)
                    && catalog
                        .equipment
                        .get(&item.equipment)
                        .is_some_and(|e| e.slot == **slot)
            })
            .count();
        if worn == usize::from(count) {
            series.level(count)
        } else {
            0
        }
    };
    let Some(gear) = Gear::resolve(model, &weapon.stats, tier) else {
        return;
    };
    if gear.observes_hits() {
        out.on_hit = Some(hit);
    } else if !gear.dragon && !gear.precise_evade() {
        return;
    }
    if gear.snow != 0 || gear.frost != 0 {
        out.movement = Some(moved);
    }
    if gear.precise_evade() {
        out.on_evade = Some(evaded);
    }
    if gear.haze {
        out.target_weight_cut = Some(target_weight_cut);
    }
    let state = State {
        gear,
        ..State::default()
    };
    let peer = Box::new(Peer {
        actor: 0,
        faints: 0,
        state,
    });
    PEERS.with(|p| p[slot] = Some(peer));
    out.observe = Some(tick);
    out.preparation = gear.cinder != 0;
}

fn with_peer<T>(slot: u8, actor: u32, f: impl FnOnce(&mut State) -> T) -> Option<T> {
    PEERS.with(|peers| {
        let p = peers.get_mut(usize::from(slot))?.as_mut()?;
        if p.actor != 0 && p.actor != actor {
            return None;
        }
        p.actor = actor;
        Some(f(&mut p.state))
    })
}

unsafe extern "C" fn hit(h: &impact::Hit, out: &mut impact::Reply) {
    with_peer(h.slot, h.actor, |s| s.hit(h, out));
}

extern "C" fn moved(slot: u8, sample: &movement::Sample) {
    // Only Snow and Frost subscribe here. Never roll another player's RNG.
    with_peer(slot, sample.actor, |s| s.movement(sample, || 0));
}

extern "C" fn evaded(slot: u8, actor: u32, attacker: MonsterSpawn) {
    with_peer(slot, actor, |s| s.evade(attacker));
}

extern "C" fn target_weight_cut(actor: u32, slot: u8) -> u8 {
    with_peer(slot, actor, |s| s.target_weight_cut()).unwrap_or(0)
}

extern "C" fn tick(s: &condition::Sample) {
    let i = usize::from(s.slot);
    let Some(mut peer) = PEERS.with(|p| p.get_mut(i)?.take()) else {
        return;
    };
    if s.reset
        || peer.faints != s.faints
        || (peer.actor != 0 && peer.actor != s.actor)
        || s.health <= 0
    {
        peer.state.clear();
    }
    peer.actor = s.actor;
    peer.faints = s.faints;
    if s.health > 0 {
        let state = &mut peer.state;
        if state.gear.eye > 0 && s.elapsed > 0. {
            state
                .targets
                .tick(s.actor, s.slot, false, true, &mut state.fx);
        }
        state.advance(s, &mut condition::Adjustment::default());
    }
    PEERS.with(|p| p[i] = Some(peer));
}
