//! Optional adjustments at GU's hunter damage, reaction and healing stages.
//! Percentages are relative to the native value. Zero leaves that stage alone.

use crate::entity::MonsterSpawn;

/// Replace a trip with the corresponding front/back flinch.
pub const SOFTEN_TRIP: u8 = 1;
/// Suppress the trip reaction, keeping damage and ailment buildup.
pub const IGNORE_TRIP: u8 = 2;

/// Individual reaction bits for [`Incoming::ignore`] and [`Params::on_reaction`].
pub const FLINCH: u8 = 1;
pub const TRIP: u8 = 1 << 1;
pub const LAUNCH: u8 = 1 << 2;
/// Other direct hit reactions, including those required by a status. Notification only.
pub const STAGGER: u8 = 1 << 3;
/// Both grades of roar. Also reported by [`Params::on_reaction`].
pub const ROAR: u8 = 1 << 4;
/// All wind pressure, including dragon wind.
pub const WIND: u8 = 1 << 5;

/// GU tests dragon wind separately, even when large wind is already suppressed.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DragonWind {
    #[default]
    Normal,
    ReduceToLarge,
    Ignore,
}

/// Optional live reductions for each small/large reaction. The larger of these
/// and the outfit's static reductions applies. 100 prevents the reaction.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reactions {
    pub roar_cut: [u8; 2],
    pub wind_cut: [u8; 2],
    pub tremor_cut: [u8; 2],
    pub dragon_wind: DragonWind,
}

/// Read-only query on a live local hunter. May run more than once per hit.
/// The last argument is sampled at the check, independently of the hunter clock.
pub type ReactionFn =
    extern "C" fn(actor: u32, params: &super::condition::Params, enraged: bool) -> Reactions;

/// A single direct hit, after GU's defense and protection roll and before HP loss.
/// Only `cut` and `ignore` are outputs. Neither cancels status processing.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Incoming {
    pub damage: u32,
    /// The source (including a projectile's root owner) is a large monster.
    pub large: bool,
    /// Damage reduction in percent. Competes with equipment protection on this hit.
    /// 100 prevents the debit, smaller reductions retain at least one point.
    pub cut: u8,
    /// Any combination of [`FLINCH`], [`TRIP`] and [`LAUNCH`] for this hit only.
    pub ignore: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(unpredictable_function_pointer_comparisons)]
pub struct Params {
    /// Extra speed (%) of natural recovery up to GU's recoverable HP.
    pub red_recovery_speed: u16,
    /// Maximum interval between qualifying hits, in GU time units.
    pub hit_window: u16,
    /// A single burst of contacts may count once within this many time units.
    pub hit_interval: u16,
    /// Positive damage contacts on large monsters per heal, and base HP per heal.
    pub hits_per_heal: u8,
    pub hit_heal: u8,
    pub healing_bonus: u8,
    /// Damage reduction on the native positive protection roll.
    pub protection_cut: u8,
    /// Additional points removed from GU's guard impact, before recoil selection.
    pub guard_impact_cut: u8,
    pub guard_cost_cut: u8,
    pub ignore_flinch: u8,
    pub trip_response: u8,
    /// Duration reductions for small and large reactions, respectively.
    pub roar_cut: [u8; 2],
    pub wind_cut: [u8; 2],
    pub tremor_cut: [u8; 2],
    pub blight_time_cut: u8,
    pub defense_down_time_cut: u8,
    pub paralysis_time_cut: u8,
    pub sleep_time_cut: u8,
    pub stun_time_cut: u8,
    /// Fraction of poison damage ticks to skip. Zero denominator disables it.
    pub poison_skip: u8,
    pub poison_period: u8,
    pub blast_delay: u8,
    pub blast_damage_cut: u8,
    pub prevent_blast: u8,
    pub bleed_damage_cut: u8,
    pub prevent_mud: u8,
    /// Positive, mitigable direct damage to the bound hunter, including guard chip.
    /// GU's protection bypass takes its normal path and can still report HP loss.
    pub before_hit: Option<extern "C" fn(actor: u32, hit: &mut Incoming)>,
    /// Actual HP lost to a direct hit, after survival and remaining HP limits.
    pub on_damage: Option<extern "C" fn(actor: u32, lost_hp: u32)>,
    /// Query current [`WIND`] and [`ROAR`] immunities when GU tests resistance.
    pub immunity: Option<extern "C" fn(actor: u32) -> u8>,
    /// One of [`FLINCH`], [`TRIP`], [`LAUNCH`], [`STAGGER`] or [`ROAR`].
    pub on_reaction: Option<extern "C" fn(actor: u32, reaction: u8)>,
    /// First large monster attack actually evaded during a single evade action.
    /// Uses the attacker's spawn identity, including the root owner of a projectile.
    pub on_evade: Option<extern "C" fn(actor: u32, attacker: MonsterSpawn)>,
}
