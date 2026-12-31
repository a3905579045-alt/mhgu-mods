//! One policy per committed outfit. Previews only build Params, never advance battle state.
use equipment_newtype_core::loadout::Snapshot;
use mhgu_sdk::{
    equipment::modifiers::{Modifiers, condition::*},
    sync::Shared,
};

mod rules;
pub(crate) use rules::{heroics_bonus, reactions};

pub(super) fn project(s: &Snapshot, out: &mut Modifiers) {
    let mut watch = 0;
    let mut level = |id, flag, cap| {
        let n = s.level(id).min(cap) as u8;
        if n != 0 {
            watch |= flag;
        }
        n
    };
    let data = [
        // One rage observation drives both skills. The reaction query also
        // reads the high nibble if the roar precedes the next hunter tick.
        level("agitator", ENRAGED, 5) | (level("defiance", ENRAGED | REACTIONS, 5) << 4),
        level("peak_performance", FULL_HEALTH, 3),
        level("resentment", RED_HEALTH, 5),
        level("heroics", LOW_HEALTH, 5),
        level("latent_power", COMBAT_BONUS, 5),
        level("maximum_might", FULL_STAMINA, 3),
        // Both levels fit in one byte of the existing v1 condition payload.
        level("offensive_guard", TIMED_GUARD, 3) | (level("critical_draw", STANCE_CHANGE, 3) << 4),
        level("coalescence", RECOVERED, 3),
    ];
    level("fortify", FAINTED, 1);
    // Keep observing native effects for the HUD, without adding their stats twice.
    let mut params = Params {
        watch,
        data,
        frenzy_growth_cut: 0,
        update: (watch != 0).then_some(update),
    };
    if s.native_skills.contains(&183) {
        params.data[1] = 0;
    }
    if s.native_skills.contains(&190) {
        params.data[2] = 0;
    }
    out.condition = params;
}

// The SDK dispatches only the local quest actor, and resets on every handoff.
static TIMERS: Shared<Option<rules::Timers>> = Shared::new(None);

pub(crate) extern "C" fn update(params: &Params, sample: &Sample) -> Adjustment {
    crate::series::update(sample, |threshold, charged| {
        TIMERS.with(|slot| {
            if sample.reset || sample.health <= 0 || sample.max_health <= 0 {
                *slot = None;
            }
            if sample.health <= 0 || sample.max_health <= 0 {
                return Adjustment::default();
            }
            slot.get_or_insert_default()
                .advance(params, sample, threshold, charged)
        })
    })
}
