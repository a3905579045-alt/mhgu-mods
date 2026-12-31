//! Voljang's calm actions. The owner supplies a heading, never a hunter slot.
use crate::{advance, request, start_clip, with_state};
use mhfz_sdk::monster::target::{bearing, patrol_goal};
use mhgu_sdk::{
    geometry::Angle,
    monster::{ActionId, context::MonsterContext},
    scene::random_u32,
};

pub(super) const TURN: ActionId = ActionId::new(3, 134);
const WALK: ActionId = ActionId::new(3, 135);
const LOOK_A: ActionId = ActionId::new(3, 136);
const LOOK_B: ActionId = ActionId::new(3, 137);
const REST: ActionId = ActionId::new(3, 138);
// em158.pac clip 3, converted LMT root Z delta. GU applies the track itself.
const STRIDE: f32 = 651.125;

pub(super) fn contains(action: ActionId) -> bool {
    matches!(action, TURN | WALK | LOOK_A | LOOK_B | REST)
}

#[derive(Default)]
pub(super) struct Patrol {
    cursor: u8,
    pub heading: Option<Angle>,
}

impl Patrol {
    pub fn pack(&self) -> u32 {
        (u32::from(self.cursor) << 16)
            | self.heading.map_or(0, |a| (1 << 24) | u32::from(a.units()))
    }

    pub fn unpack(&mut self, word: u32) {
        self.cursor = (word >> 16) as u8;
        self.heading = (word & (1 << 24) != 0).then(|| Angle::from_units(word as u16));
    }
}

// 824AFD00, root[0][1] mode zero: 0:6, 0:7, 0:5.
fn rest() -> ActionId {
    match unsafe { random_u32() } & 31 {
        0..12 => LOOK_A,
        12..22 => LOOK_B,
        _ => REST,
    }
}

/// Only called at the owner's decision boundary, after the combat check.
pub(super) fn start(ctx: &mut MonsterContext<'_>) -> bool {
    let entering = ctx.entering_action();
    if !entering && !ctx.character().motion_ended() {
        return false;
    }
    let old = with_state(ctx, |s| s.patrol.cursor);
    let mut cursor = old;
    let heading = patrol_goal(ctx, &mut cursor, STRIDE)
        .map(|point| bearing(ctx.simulation_position(), point).yaw);
    with_state(ctx, |s| s.patrol = Patrol { cursor, heading });
    let next = match heading {
        // No route: let clip 1 finish, then look around and turn in place.
        None if entering => return false,
        None => rest(),
        Some(_) if cursor != old => rest(),
        Some(goal) => {
            let delta = i32::from(Angle::from_units(ctx.yaw()).delta_to(goal));
            let step = (with_state(ctx, |s| s.speed) * (16384. / 24.)) as i32;
            if (-step..step).contains(&delta) {
                WALK
            } else {
                TURN
            }
        }
    };
    request(ctx, next)
}

pub(super) fn tick(ctx: &mut MonsterContext<'_>, action: ActionId, frames: f32) {
    let clip = match action {
        WALK => 3,
        LOOK_A => 53,
        LOOK_B => 54,
        REST => 51,
        _ => return,
    };
    if ctx.entering_action() {
        start_clip(ctx, clip, 0);
        return;
    }
    let sample = ctx.character().motion_sample();
    let (goal, speed, ticks) = with_state(ctx, |s| {
        let m = &mut s.motion;
        let prev = core::mem::replace(&mut m.prev_sample, sample);
        let dt = if action == WALK {
            frames
        } else if sample > prev {
            // 810925A8: VCVT.U32 clamps the earlier negative rate to zero.
            frames * (sample.min(452.) - prev.max(402.)).max(0.) / (sample - prev)
        } else {
            0.
        };
        m.elapsed += dt;
        let ticks = (m.elapsed * 0.5) as u16;
        m.elapsed -= 2. * f32::from(ticks);
        (s.patrol.heading, s.speed, ticks)
    });
    let yaw = Angle::from_units(ctx.yaw());
    match action {
        // 81093170 -> 816A2FEA, 128 angle units per Vita tick.
        WALK => {
            if let Some(goal) = goal {
                ctx.set_yaw(yaw.step_toward(goal, ticks.saturating_mul(128)));
            }
        }
        LOOK_A | LOOK_B => {
            let step = (speed * 655.36) as i32 * i32::from(ticks);
            ctx.set_yaw(yaw.offset(if action == LOOK_A { step } else { -step }));
        }
        _ => {}
    }
    if ctx.character().motion_ended() {
        if ctx.locally_owned() && goal.is_none() && action != WALK {
            // 06 06 {1,2,3} 00 -> 1:0. 81696E72 resolves relative directions.
            let offset = match unsafe { random_u32() } & 31 {
                0..10 => -0x4000,
                10..20 => 0x4000,
                _ => 0x8000,
            };
            with_state(ctx, |s| {
                s.patrol.heading = Some(Angle::from_units(ctx.yaw()).offset(offset))
            });
            request(ctx, TURN);
        } else {
            advance(ctx);
        }
    }
}
