//! Optional deltas for GU weapon mechanics. Zero preserves the native path.
//! Controllers using the corresponding native routines already receive these
//! adjustments. Only apply them explicitly to independently managed mechanics.

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Params {
    /// GU timer units (60 per second) after a successful whetstone action.
    pub sharpness_lock_ticks: u16,
    /// Reduction in time to charge. A rate-based controller divides its
    /// normal rate by (1 - reduction / 100).
    pub charge_time_reduction_pct: u8,
    /// Increase to positive weapon gauge changes, excluding hunter arts.
    pub gauge_gain_pct: u8,
    /// Increase to ordinary powered-state lifetimes, excluding hunter arts.
    pub power_duration_pct: u8,
    /// Strokes removed from the sharpening action, retaining at least one.
    pub sharpening_strokes_removed: u8,
    /// Additional gunlance capacity, loaded at quest start.
    pub extra_shells: u8,
    /// Additional ordinary charge blade capacity, without granting phials.
    pub extra_phials: u8,
    pub melody: Melody,
}

impl Params {
    /// Scale the threshold of a controller-owned charge, in its own time units.
    pub fn charge_time(self, base: f32) -> f32 {
        base * (f32::from(100 - self.charge_time_reduction_pct.min(99)) / 100.)
    }

    /// For a controller advancing a charge clock instead of changing its threshold.
    /// Apply exactly one of `charge_rate` and `charge_time` to a given clock.
    pub fn charge_rate(self, base: f32) -> f32 {
        base / self.charge_time(1.)
    }

    /// Scale a positive weapon gauge gain, never a cost or the stored balance.
    pub fn gauge_gain(self, base: f32) -> f32 {
        if base > 0. {
            base * (1. + f32::from(self.gauge_gain_pct) / 100.)
        } else {
            base
        }
    }

    /// Keep hundredths alongside each integer gauge. Clear them on reset or
    /// reaching capacity so overflow cannot be spent after the next drain.
    pub fn gauge_gain_int(self, base: u32, remainder: &mut u8) -> u32 {
        let total =
            u64::from(base) * (100 + u64::from(self.gauge_gain_pct)) + u64::from(*remainder);
        *remainder = (total % 100) as u8;
        (total / 100).min(u64::from(u32::MAX)) as u32
    }

    /// Scale the lifetime of an ordinary powered state at activation or refresh.
    pub fn power_duration(self, base: f32) -> f32 {
        base * (1. + f32::from(self.power_duration_pct) / 100.)
    }
}

/// Increases to a performer's initial and encore durations and to
/// immediate recovery melodies, respectively.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Melody {
    pub duration_pct: u8,
    pub healing_pct: u8,
}

/// Successful GU actions reported in the condition sample. Automatic refills
/// and changes to a gauge or magazine alone do not generate these events.
pub const SHARPENED: u8 = 1;
pub const RELOADED: u8 = 2;
pub const BLAST_COATED: u8 = 3;

/// Overrides at GU's point of consumption. Leave an override at zero to keep
/// the native decision. These do not change the style controller's Params.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Resource {
    /// Probability of waiving a sharpness charge, in percent.
    pub sharpness_save_pct: u8,
    /// Probability of sparing a round or coating when charged to the pouch.
    pub ammo_save_pct: u8,
    /// Waive the current melee hit's charge on a positive affinity roll.
    pub critical_sharpness: bool,
    /// Minimum physical multiplier as a percentage for close-range coating.
    pub close_coating_pct: u8,
    /// Observe successful sharpening, manual reloads and blast coating.
    pub preparation: bool,
    /// Minimum progress per evade as a percentage of GU's melee repair
    /// threshold, rounded up to whole points. Requires a native counter.
    pub evade_sharpness_pct: u8,
}

#[cfg(test)]
mod tests {
    use super::Params;

    #[test]
    fn charge_and_power_use_separate_clocks() {
        let mut p = Params::default();
        assert_eq!(p.charge_time(25.), 25.);
        assert_eq!(p.charge_rate(1.5), 1.5);
        assert_eq!(p.power_duration(80.), 80.);
        p.charge_time_reduction_pct = 15;
        p.power_duration_pct = 40;
        assert_eq!(p.charge_time(60.), 51.);
        assert!((p.charge_rate(1.5) * 51. - 90.).abs() < 0.00001);
        assert_eq!(p.power_duration(80.), 112.);
    }

    #[test]
    fn small_gains_accumulate_per_gauge() {
        let mut p = Params::default();
        let mut a = 0;
        let mut b = 0;
        assert_eq!(p.gauge_gain_int(6, &mut a), 6);
        p.gauge_gain_pct = 5;
        for _ in 0..3 {
            assert_eq!(p.gauge_gain_int(6, &mut a), 6);
        }
        assert_eq!(p.gauge_gain_int(0, &mut a), 0);
        assert_eq!(p.gauge_gain_int(6, &mut b), 6);
        assert_eq!(p.gauge_gain_int(6, &mut a), 7);
        assert_eq!((a, b), (20, 30));
        assert_eq!(p.gauge_gain(-20.), -20.);
        assert_eq!(p.gauge_gain(20.), 21.);
    }
}
