//! Optional policy for the local hunter's battle conditions. The hunter handle
//! is borrowed for the duration of a game-thread callback.

pub const ENRAGED: u32 = 1 << 0;
pub const FULL_HEALTH: u32 = 1 << 1;
pub const RED_HEALTH: u32 = 1 << 2;
pub const LOW_HEALTH: u32 = 1 << 3;
pub const FAINTED: u32 = 1 << 4;
pub const COMBAT_BONUS: u32 = 1 << 5;
pub const FULL_STAMINA: u32 = 1 << 6;
pub const TIMED_GUARD: u32 = 1 << 7;
pub const RECOVERED: u32 = 1 << 8;
/// Observe the hunter clock even without a built-in condition to watch.
pub const CLOCK: u32 = 1 << 9;
/// Also sample an actual change to current HP, without advancing the clock.
pub const HEALTH_CHANGE: u32 = 1 << 10;
/// Sample the final GU defense after a stat refresh on the same clock tick.
pub const DEFENSE_CHANGE: u32 = 1 << 11;
/// Observe draw and sheathe transitions immediately, without advancing the clock.
pub const STANCE_CHANGE: u32 = 1 << 12;
/// Query the registered reaction policy on this outfit's roar, wind and tremor
/// checks. ENRAGED additionally requests GU's current same-area rage state.
pub const REACTIONS: u32 = 1 << 13;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(unpredictable_function_pointer_comparisons)]
pub struct Params {
    /// Requested condition bits. Zero disables observation and stat updates.
    pub watch: u32,
    /// Opaque, copied with the loadout. Never interpreted by the runtime.
    pub data: [u8; 8],
    /// Percent reduction of positive increments to a running GU infection.
    pub frenzy_growth_cut: u8,
    pub update: Option<extern "C" fn(&Params, &Sample) -> Adjustment>,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frenzy {
    #[default]
    Clear,
    Infected,
    Sick,
    Overcome,
}

/// One observation on the game thread. Only the hunter timer advances elapsed
/// time (GU 60 Hz units). Guard settlement can also deliver a zero-time sample.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub actor: u32,
    pub slot: u8,
    pub defense: i16,
    pub drawn: bool,
    pub frenzy: Frenzy,
    /// One of weapon::{SHARPENED, RELOADED, BLAST_COATED}, or zero.
    pub preparation: u8,
    /// GU status words with tiers of the same ailment grouped together.
    pub ailments: u64,
    pub blights: u32,
    pub faints: u32,
    /// Actual HP lost since the last observation, before any subsequent heals.
    pub damage: u32,
    pub elapsed: f32,
    pub stamina: f32,
    pub max_stamina: f32,
    pub health: i16,
    pub max_health: i16,
    pub red_health: i16,
    pub native_full_health: bool,
    pub enraged: bool,
    pub engaged: bool,
    pub guarding: bool,
    pub guarded: bool,
    /// First live sample at quest start or after a faint. Rebinding gear alone
    /// resets the provider's state without spawning a hunter.
    pub spawned: bool,
    /// Discard previous observations on entry, a different quest, faint or exit.
    pub reset: bool,
}

/// Commands consumed once, separate from the cached stat adjustment.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    pub heal: u16,
    /// Stamina in displayed points.
    pub stamina: u16,
    pub refill: bool,
    pub infect: bool,
    pub restore_sharpness: u8,
    pub reload: u8,
    pub evade_repair: bool,
}

/// Deltas to the current weapon stance, before GU applies food, inventory and
/// native skills. Relative changes are increments, so zero is always neutral.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Adjustment {
    pub active: u32,
    pub attack: i16,
    /// Additional basis points, applied before the flat attack delta.
    pub attack_bp: u16,
    pub affinity: i16,
    pub defense: i16,
    pub element: i16,
    pub status_percent: u16,
    pub stamina_reduction: u16,
    /// Temporarily enable these native skills on the private cEquip.
    pub skills: [u16; 2],
    /// Request mild bubbles for this interval. GU retains stronger ailments.
    pub bubbles: bool,
    pub actions: Actions,
}
