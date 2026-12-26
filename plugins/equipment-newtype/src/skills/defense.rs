//! Project only effects that GU's native_skills cannot express at this tier.
use equipment_newtype_core::{character::Slot, loadout::Snapshot};
use mhgu_sdk::equipment::modifiers::{
    Modifiers,
    defense::{IGNORE_TRIP, Params, SOFTEN_TRIP},
};

pub(super) fn project(s: &Snapshot, out: &mut Modifiers) {
    let level = |id| s.level(id);
    // Immunity at the cap is supplied by the matching GU skill.
    let partial = |id, first, second| match level(id) {
        1 => first,
        2 => second,
        _ => 0,
    };
    let guard = level("guard").min(5);
    let flinch = level("flinch_free");
    let poison = partial("poison_resistance", 1, 2);
    let blast = partial("blast_resistance", 25, 50);
    let mut p = Params {
        // GU 214 halves the interval and 213 quarters it. Only 3x is missing.
        red_recovery_speed: if level("recovery_speed") == 2 { 200 } else { 0 },
        healing_bonus: 10 * level("recovery_up").min(3) as u8,
        // The native 208 roll already gives exactly 30% at level two.
        protection_cut: match level("divine_blessing") {
            1 => 15,
            3 => 50,
            _ => 0,
        },
        // GU 169 / 168 subtract 10 / 20 impact. The last tier needs 30.
        guard_impact_cut: if guard == 5 { 10 } else { 0 },
        guard_cost_cut: [0, 0, 15, 15, 30, 50][guard as usize],
        ignore_flinch: u8::from(flinch != 0),
        trip_response: match flinch {
            2 => SOFTEN_TRIP,
            3 => IGNORE_TRIP,
            _ => 0,
        },
        // GU 11 and 13 cover small roars and winds from level three.
        // 12 would also downgrade dragon wind, so only suppress large wind here.
        roar_cut: reaction(level("earplugs"), false),
        wind_cut: reaction(level("windproof"), true),
        tremor_cut: match level("tremor_resistance") {
            1 => [100, 0],
            2 => [100, 50],
            _ => [0, 0],
        },
        blight_time_cut: partial("blight_resistance", 50, 75),
        defense_down_time_cut: partial("defense_lock", 50, 75),
        paralysis_time_cut: partial("paralysis_resistance", 30, 60),
        sleep_time_cut: partial("sleep_resistance", 30, 60),
        stun_time_cut: partial("stun_resistance", 60, 90),
        poison_skip: poison,
        poison_period: if poison == 0 { 0 } else { 3 },
        blast_delay: blast,
        blast_damage_cut: blast,
        prevent_blast: u8::from(level("blast_resistance") == 3),
        bleed_damage_cut: partial("bleeding_resistance", 25, 50),
        prevent_mud: u8::from(level("muck_resistance") != 0),
        ..Params::default()
    };
    if level("hasten_recovery") != 0
        && let Some(model) = s.equipment_models.get(&Slot::Weapon)
        && !model.registered
        && let Some((hits, hp)) = recovery_chain(model.kind)
    {
        p.hits_per_heal = hits;
        p.hit_heal = hp;
        p.hit_window = 5 * 60;
        p.hit_interval = 12;
    }
    out.defense = p;
}

fn reaction(level: u16, wind: bool) -> [u8; 2] {
    match level {
        1 => [25, 0],
        2 => [50, 0],
        4 => [0, 50],
        5 if wind => [0, 100],
        _ => [0, 0],
    }
}

// GU cEquip categories, never appearance rows or independent weapon IDs.
// Keep the three healing amounts and adapt the contact count to GU's cadence.
fn recovery_chain(kind: u16) -> Option<(u8, u8)> {
    match kind {
        7 | 9 | 16 | 19 => Some((4, 20)), // GS, hammer, gunlance, horn
        10 | 14 | 15 | 20 | 21 => Some((5, 10)), // lance, LS, SA, IG, CB
        8 | 11 | 13 | 17 => Some((6, 5)), // SnS, bowguns, bow
        18 => Some((7, 5)),               // dual blades
        _ => None,
    }
}
