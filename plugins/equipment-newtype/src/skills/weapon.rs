//! Native rewards in the skill catalog own Mind's Eye, Razor Sharp,
//! Bludgeoner and the single-stroke sharpening tier.
use equipment_newtype_core::loadout::Snapshot;
use mhgu_sdk::equipment::modifiers::{
    Modifiers,
    weapon::{Melody, Params},
};

pub(super) fn project(s: &Snapshot, out: &mut Modifiers) {
    let focus = usize::from(s.level("focus").min(3));
    let power = usize::from(s.level("power_prolonger").min(3));
    let capacity = u8::from(s.level("capacity_boost") != 0);
    out.weapon = Params {
        charge_time_reduction_pct: [0, 5, 10, 15][focus],
        gauge_gain_pct: [0, 5, 10, 20][focus],
        power_duration_pct: [0, 10, 20, 40][power],
        sharpening_strokes_removed: match s.level("speed_sharpening") {
            level @ 1..=2 => level as u8,
            _ => 0, // GU 81 at level 3.
        },
        sharpness_lock_ticks: if s.level("protective_polish") != 0 {
            60 * 60
        } else {
            0
        },
        extra_shells: capacity,
        extra_phials: capacity,
        melody: melody(s.level("horn_maestro")),
    };
}

pub(super) fn melody(level: u16) -> Melody {
    let pct = match level {
        1 | 2 => 10 * level as u8,
        _ => 0,
    };
    Melody {
        duration_pct: pct,
        healing_pct: pct,
    }
}
