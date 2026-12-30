//! Exact GU tiers are supplied by the catalog's native_skills. All remaining
//! bonuses use the final level once, including the two independent shot axes.
use equipment_newtype_core::loadout::Snapshot;
use mhgu_sdk::equipment::modifiers::{
    Modifiers,
    impact::{Ordnance, Params},
};

pub(super) fn ordnance(level: impl Fn(&str) -> u16) -> Ordnance {
    let tier = usize::from(level("artillery").min(3));
    let bonus = 10 * tier as u8;
    Ordnance {
        siege: 50 * level("heavy_artillery").min(2) as u8,
        shelling: bonus,
        impact_phial: bonus,
        crag_explosion: bonus,
        wyvern_cooldown_cut: [0, 15, 30, 50][tier],
    }
}

pub(super) fn jumping(level: u16) -> u8 {
    if level > 0 { 30 } else { 0 }
}

pub(super) fn stun(level: u16) -> u8 {
    [0, 20, 30, 40][usize::from(level.min(3))]
}

pub(super) fn part_break(level: u16) -> u8 {
    10 * level.min(3) as u8
}

pub(super) fn project(s: &Snapshot, out: &mut Modifiers) {
    let tier = |id, values: &[u8]| values.get(usize::from(s.level(id))).copied().unwrap_or(0);
    let spread = tier("spread_shots", &[0, 10, 15]);
    let special = tier("special_ammo_boost", &[0, 10, 20]);
    out.impact = Params {
        // The last tiers use 150 and 177. Element, status and mounting
        // use 149, 148 and 197. Extend 148 to cover the fourth ailment.
        positive_critical: tier("critical_boost", &[0, 130, 135]),
        critical_blast: tier("critical_status", &[0, 1]),
        part_break: match s.level("partbreaker") {
            3 => 0,
            level => part_break(level),
        },
        stun: stun(s.level("slugger")),
        // GU 173, 112 and 113 already supply these three skills' first tiers.
        exhaust: tier("stamina_thief", &[0, 0, 30, 40]),
        normal: tier("normal_shots", &[0, 0, 20]),
        pierce: tier("piercing_shots", &[0, 0, 20]),
        jumping: jumping(s.level("airborne")),
        threat: tier("diversion", &[0, 100]),
        spread,
        power_shot: spread,
        arc_shot: special,
        internal_ammo: special,
        ordnance: ordnance(|id| s.level(id)),
        ..Default::default()
    };
}
