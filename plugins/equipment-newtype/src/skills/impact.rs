//! Exact GU tiers are supplied by the catalog's native_skills. All remaining
//! bonuses use the final level once, including the two independent shot axes.
use equipment_newtype_core::loadout::Snapshot;
use mhgu_sdk::equipment::modifiers::{Modifiers, impact::Params};

pub(super) fn project(s: &Snapshot, out: &mut Modifiers) {
    let tier = |id, values: &[u8]| values.get(usize::from(s.level(id))).copied().unwrap_or(0);
    let spread = tier("spread_shots", &[0, 10, 15]);
    let special = tier("special_ammo_boost", &[0, 10, 20]);
    let artillery = tier("artillery", &[0, 10, 20, 30]);
    out.impact = Params {
        // The last tiers use 91, 150 and 177. Element, status and mounting
        // use 149, 148 and 197. Extend 148 to cover the fourth ailment.
        draw_affinity: i16::from(tier("critical_draw", &[0, 30, 60])),
        positive_critical: tier("critical_boost", &[0, 130, 135]),
        critical_blast: tier("critical_status", &[0, 1]),
        part_break: tier("partbreaker", &[0, 10, 20]),
        stun: tier("slugger", &[0, 20, 30, 40]),
        // GU 173, 112 and 113 already supply these three skills' first tiers.
        exhaust: tier("stamina_thief", &[0, 0, 30, 40]),
        normal: tier("normal_shots", &[0, 0, 20]),
        pierce: tier("piercing_shots", &[0, 0, 20]),
        jumping: tier("airborne", &[0, 30]),
        threat: tier("diversion", &[0, 100]),
        spread,
        power_shot: spread,
        arc_shot: special,
        internal_ammo: special,
        siege: tier("heavy_artillery", &[0, 50, 100]),
        shelling: artillery,
        impact_phial: artillery,
        crag_explosion: artillery,
        wyvern_cooldown_cut: tier("artillery", &[0, 15, 30, 50]),
        on_hit: None,
    };
}
