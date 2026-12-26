//! Project the capped levels of one outfit. GU only receives numeric adjustments.
use equipment_newtype_core::{loadout::Snapshot, profile::EquipmentSnapshot, weapon::WeaponKind};
use mhgu_sdk::equipment::modifiers::{Attribute, Modifiers, Support};

mod condition;
mod defense;
mod impact;
mod movement;
pub(crate) mod notices;
mod utility;
mod weapon;

pub(crate) fn health(s: &Snapshot) -> u16 {
    [0, 15, 30, 50][s.level("health_boost").min(3) as usize]
}

pub(crate) fn project(s: &Snapshot) -> Modifiers {
    let mut out = Modifiers {
        health: health(s),
        sharpness: if s.weapon.sharpness.is_some() {
            s.sharpness_bonus() - s.native_sharpness()
        } else {
            0
        },
        ..Default::default()
    };
    if matches!(s.weapon.kind, WeaponKind::Bow(_) | WeaponKind::Bowgun(_)) {
        for (element, stat) in &crate::game::ATTRIBUTES {
            let (increase_pct, add) = s.attribute_bonus(stat);
            out.projectile[usize::from(element.id() - 1)] = Attribute { increase_pct, add };
        }
    }
    condition::project(s, &mut out);
    defense::project(s, &mut out);
    impact::project(s, &mut out);
    movement::project(s, &mut out);
    utility::project(s, &mut out);
    weapon::project(s, &mut out);
    out
}

/// GU replays shared actions on the recipient. Use the same level tables as
/// the sender, without simulating the rest of another player's loadout.
pub(crate) unsafe extern "C" fn support(data: *const u8, len: u32) -> Support {
    let bytes = unsafe { core::slice::from_raw_parts(data, len as usize) };
    let Some(outfit) = EquipmentSnapshot::decode(bytes) else {
        return Support::default();
    };
    let level = |id: &str| outfit.skills.get(id).copied().unwrap_or(0);
    Support {
        items: utility::sharing(level("wide_range"), level("mushroomancer")),
        melody: weapon::melody(level("horn_maestro")),
    }
}
