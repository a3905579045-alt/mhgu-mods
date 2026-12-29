//! GU only invokes these callbacks for the active hunter's private equipment.
use super::{Gear, State};
use alloc::boxed::Box;
use equipment_newtype_core::loadout::Snapshot;
use mhgu_sdk::{
    entity::MonsterSpawn,
    equipment::modifiers::{Modifiers, condition, defense, impact, movement},
    sync::Shared,
};

static LIVE: Shared<Option<Box<State>>> = Shared::new(None);

pub(crate) fn enabled(s: &Snapshot) -> bool {
    Gear::read(s).is_some()
}

pub(crate) fn project(s: &Snapshot, out: &mut Modifiers) {
    let r = &mut out.resource;
    if s.set_level("s869") != 0 || s.set_level("s1253") != 0 {
        r.sharpness_save_pct = 75;
        r.ammo_save_pct = 30;
    }
    r.critical_sharpness = s.set_level("s1002") != 0;
    let Some(g) = Gear::read(s) else { return };
    if g.bladescale {
        r.evade_sharpness_pct = 20;
        r.close_coating_pct = 115;
    }
    r.preparation = g.cinder != 0;
    if g.observes_hits() {
        out.impact.on_hit = Some(hit);
    }
    if g.critical_status > 0. {
        out.impact.critical_blast = 1;
    }
    if g.guard || g.shield != 0 || g.frost != 0 {
        out.defense.before_hit = Some(incoming);
    }
    if g.tempest || g.scales {
        out.defense.on_damage = Some(damaged);
    }
    if g.wind || g.rage == 2 {
        out.defense.immunity = Some(immunity);
    }
    if g.bubbles || g.frost != 0 {
        out.defense.on_reaction = Some(reaction);
    }
    let precise = g.precise_evade();
    if precise {
        out.defense.on_evade = Some(evade);
    }
    if g.haze {
        out.target_weight_cut = Some(target_weight_cut);
    }
    if precise
        || g.wind
        || g.bladescale
        || g.bubbles
        || g.gold != 0
        || g.snow != 0
        || g.frost != 0
        || g.hunger
    {
        out.movement.update = Some(movement);
    }
    let p = &mut out.condition;
    p.watch |= condition::CLOCK;
    if g.dragon || g.scales {
        p.watch |= condition::HEALTH_CHANGE;
    }
    if g.claws != 0 {
        p.watch |= condition::DEFENSE_CHANGE;
    }
    if g.tempest || g.infection || g.gold != 0 || g.rage != 0 {
        p.watch |= condition::COMBAT_BONUS;
    }
    if let Some((minimum, _)) = super::latent_power(g.gold) {
        p.data[4] = p.data[4].max(minimum);
    }
    if g.antivirus {
        p.frenzy_growth_cut = 25;
    }
    p.update = Some(crate::skills::condition::update);
}

pub(crate) fn enter(s: &Snapshot) {
    leave();
    if let Some(gear) = Gear::read(s) {
        let state = Box::new(State {
            gear,
            ..Default::default()
        });
        LIVE.with(|slot| *slot = Some(state));
    }
}

pub(crate) fn leave() {
    if let Some(mut state) = LIVE.with(Option::take) {
        state.fx.clear();
    }
}

pub(crate) fn stance(drawn: bool) {
    LIVE.with(|slot| {
        if let Some(state) = slot {
            state.stance(drawn);
        }
    });
}

// Never hold a shared lock during monster, particle or native skill callbacks.
pub(crate) fn update(
    sample: &condition::Sample,
    ordinary: impl FnOnce(u8, bool) -> condition::Adjustment,
) -> condition::Adjustment {
    let Some(mut state) = LIVE.with(Option::take) else {
        return ordinary(35, false);
    };
    if sample.reset || sample.health <= 0 || sample.max_health <= 0 {
        state.clear();
    }
    let (threshold, charged) = state.triggers();
    let mut out = ordinary(threshold, charged);
    if sample.health > 0 && sample.max_health > 0 {
        let g = state.gear;
        if sample.elapsed > 0. || sample.reset {
            state.targets.tick(
                sample.actor,
                sample.slot,
                g.treasure > 0,
                g.eye > 0,
                &mut state.fx,
            );
        }
        state.advance(sample, &mut out);
    }
    LIVE.with(|slot| *slot = Some(state));
    out
}

extern "C" fn movement(sample: &movement::Sample) -> movement::Adjustment {
    LIVE.with(|slot| {
        slot.as_mut().map_or_else(Default::default, |s| {
            s.movement(sample, || unsafe { mhgu_sdk::scene::random_u32() })
        })
    })
}

unsafe extern "C" fn hit(h: &impact::Hit, reply: &mut impact::Reply) {
    LIVE.with(|slot| {
        if let Some(s) = slot {
            s.hit(h, reply);
        }
    });
}

extern "C" fn incoming(_: u32, hit: &mut defense::Incoming) {
    LIVE.with(|slot| {
        if let Some(s) = slot {
            s.incoming(hit);
        }
    });
}

extern "C" fn damaged(_: u32, _: u32) {
    LIVE.with(|slot| {
        if let Some(s) = slot {
            s.damaged();
        }
    });
}

extern "C" fn reaction(_: u32, kind: u8) {
    LIVE.with(|slot| {
        if let Some(s) = slot {
            s.reaction(kind);
        }
    });
}

extern "C" fn evade(_: u32, attacker: MonsterSpawn) {
    LIVE.with(|slot| {
        if let Some(s) = slot {
            s.evade(attacker);
        }
    });
}

extern "C" fn immunity(_: u32) -> u8 {
    LIVE.with(|slot| slot.as_deref().map_or(0, State::immunity))
}

extern "C" fn target_weight_cut(_: u32, _: u8) -> u8 {
    LIVE.with(|slot| slot.as_deref().map_or(0, State::target_weight_cut))
}
