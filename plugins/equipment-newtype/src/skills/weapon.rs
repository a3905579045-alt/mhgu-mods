//! Native rewards in the skill catalog own Mind's Eye, Razor Sharp,
//! Bludgeoner and the single-stroke sharpening tier.
use mhgu_sdk::equipment::modifiers::weapon::{Melody, Params};

pub(super) fn params(level: impl Fn(&str) -> u16) -> Params {
    let focus = usize::from(level("focus").min(3));
    let power = usize::from(level("power_prolonger").min(3));
    let capacity = u8::from(level("capacity_boost") != 0);
    Params {
        charge_time_reduction_pct: [0, 5, 10, 15][focus],
        gauge_gain_pct: [0, 5, 10, 20][focus],
        power_duration_pct: [0, 10, 20, 40][power],
        sharpening_strokes_removed: match level("speed_sharpening") {
            level @ 1..=2 => level as u8,
            _ => 0, // GU 81 at level 3.
        },
        sharpness_lock_ticks: if level("protective_polish") != 0 {
            60 * 60
        } else {
            0
        },
        extra_shells: capacity,
        extra_phials: capacity,
        melody: melody(level("horn_maestro")),
    }
}

fn melody(level: u16) -> Melody {
    let pct = match level {
        1 | 2 => 10 * level as u8,
        _ => 0,
    };
    Melody {
        duration_pct: pct,
        healing_pct: pct,
    }
}
