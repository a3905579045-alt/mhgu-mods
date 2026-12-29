//! Convert capped movement levels once per outfit, including timed effects.
use equipment_newtype_core::loadout::Snapshot;
use mhgu_sdk::equipment::modifiers::{Modifiers, movement::Params};

pub(super) fn project(s: &Snapshot, out: &mut Modifiers) {
    let level = |id| s.level(id) as u8;
    let enabled = |id| u8::from(s.level(id) != 0);
    let afflicted = enabled("resuscitate");
    let low_health = enabled("adrenaline");
    let dive = enabled("leap_of_faith");

    out.movement = Params {
        // GU 154 and 156 supply the 50% tiers. GU 222 and 221 handle
        // doubled and unlimited hunger intervals, including cold areas.
        continuous_cost_cut: match level("marathon_runner") {
            1 => 15,
            2 => 30,
            _ => 0,
        },
        fixed_cost_cut: match level("constitution") {
            n @ 1..=4 => 10 * n,
            _ => 0,
        },
        hunger_interval: 50 * u8::from(level("hunger_resistance") == 1),
        recovery_speed: 10 * level("stamina_surge").min(3),
        wall_cost_cut: 50 * enabled("cliffhanger"),
        ailment_cost_cut: 30 * afflicted,
        ailment_evade_frames: crate::EVADE_WINDOW_FRAMES[3] * afflicted,
        evade_frames: crate::EVADE_WINDOW_FRAMES[s.level("evade_window").min(5) as usize],
        evade_distance: 10 * level("evade_extender").min(3),
        sheathe_time_cut: 10 * level("quick_sheath").min(3),
        landing_time_cut: 50 * enabled("acrobat"),
        crouch_speed: 50 * enabled("speed_crawler"),
        // GU 156 also unlocks a forward dive. Keep that permission separate.
        forward_dive: if dive != 0 {
            1
        } else {
            -i8::from(level("constitution") == 5)
        },
        dive_distance: 30 * dive,
        airborne_flinch_resist: enabled("jump_master") != 0,
        low_health_percent: 40 * low_health,
        low_health_cost_cut: 50 * low_health,
        low_health_frames: 90 * 60 * u16::from(low_health),
        update: None,
    };
}
