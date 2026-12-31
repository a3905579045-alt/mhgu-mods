//! Vita +1262 blocks body contact. +2731 still lets damage and break awards through.
use crate::{
    lightning::{self, with_protection, with_tracking},
    port, sound,
    turn::{ENTRY_DELAY, Opening},
};
use mhgu_sdk::{
    combat::collision::scene_frames,
    monster::{
        ActionId,
        context::MonsterContext,
        hit::{CombatHooks, Reaction},
    },
};

const BODY_GATE: u16 = 0x400;
const VITA_TICK: f32 = 2.;

pub(super) static HOOKS: CombatHooks = CombatHooks {
    shared_hit: false,
    allow_secondary: Some(allow_secondary),
    break_flinch: None,
    allow_death: Some(allow_death),
    painted: None,
    before_ailments: None,
    reaction: Some(reaction),
};

pub(super) fn update(ctx: &mut MonsterContext<'_>, action: ActionId, intro: bool) {
    // 81B372C4/D4 refresh both counters in 0:18. 81B375EC keeps only
    // +2731 alive in 0:19. Derive the remaining two ticks of +1262 from
    // the synced entrance countdown, including a late first notification.
    let opening = intro.then(|| with_tracking(ctx, |s| s.opening)).flatten();
    let blocked = match opening {
        Some(Opening::New | Opening::Waiting { .. }) => true,
        Some(Opening::Delay(entry)) => ENTRY_DELAY - entry.remaining < 2. * VITA_TICK,
        _ => false,
    };
    ctx.set_collision_gates(BODY_GATE, if blocked { BODY_GATE } else { 0 });

    // Check the running segment after the motion tick. A skipped 3:15 or
    // the turn preceding 177 must not grant protection (81B3A6AA).
    let refresh = match (action.group, action.slot) {
        _ if intro => matches!(opening, Some(stage) if !matches!(stage, Opening::Done)),
        (3, _) => match port::motion(action).map(|m| m.0) {
            Some(177) => lightning::charging(ctx) && sound::active_clip(ctx) == Some(177),
            Some(67 | 188 | 191 | 192) => true, // 81B3C8E0, 81B3C9CA
            Some(148 | 173 | 175) => true,      // 81B44022, 81B44FDA, 81B45670
            _ => false,
        },
        (10, 114..=117) => sound::active_clip(ctx) == Some(111), // 81B38C1E
        _ => false,
    };
    // 816B4626 decrements +2731 on the logic clock, independent of motion speed.
    with_protection(ctx, |remaining| {
        *remaining = if action.group == 11 {
            0.
        } else if refresh {
            4. * VITA_TICK
        } else {
            (*remaining - scene_frames()).max(0.)
        };
    });
}

fn protected(ctx: &MonsterContext<'_>) -> bool {
    with_protection(ctx, |remaining| *remaining > 0.).unwrap_or(false)
}

// 81B41A34 vetoes the cut before the tail is released. GU leaves one
// point in the secondary pool, so a fresh cutting hit is still required.
extern "C" fn allow_secondary(ctx: &MonsterContext<'_>, part: u8) -> bool {
    if part != port::TAIL_PART {
        return true;
    }
    // +1040 is 2 from entry into 116 through 119 (81B36CB8..81B36D98).
    let escaping = ctx.current_action() == ActionId::new(10, 98)
        && matches!(sound::active_clip(ctx), Some(116 | 119));
    // 81D96FB0 -> 8168766A vetoes a sever on the same hit that queues
    // sleep or paralysis. GU applies the doses after this predicate.
    !ctx.tail_detached()
        && !protected(ctx)
        && !escaping
        && !ctx.queued_sleep_or_paralysis_threshold()
}

extern "C" fn allow_death(ctx: &MonsterContext<'_>) -> bool {
    !protected(ctx)
}

// 8168BF82 calls 8169450C before the flinch test. Preserve GU's part
// counters, rewards and all higher-priority reactions, including ailments.
extern "C" fn reaction(ctx: &mut MonsterContext<'_>, mut pending: Reaction) -> Reaction {
    if pending.kind == 3 && protected(ctx) {
        pending.kind = 0;
    }
    pending
}
