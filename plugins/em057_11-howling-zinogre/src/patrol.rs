//! Ground movement after the scripted entrance, while GU has no target.
use crate::{combat, lightning, sound, turn};
use mhfz_sdk::monster::target;
use mhgu_sdk::{
    geometry::Angle,
    monster::context::{MonsterContext, MotionSegment},
};

#[derive(Clone, Copy)]
pub(super) struct Patrol {
    pub stride: u16,
    pub start: Angle,
    pub heading: Angle,
}

fn reach(ctx: &MonsterContext<'_>) -> f32 {
    700. * ctx.character().scale()[0]
}

impl Patrol {
    // Vita 1:7 (81B37D4C) approaches to 700 * scale. 8169DAAE reads
    // EMD root[3][146]+120, 10% in every rank, for the limping gait.
    pub fn choose(ctx: &MonsterContext<'_>, cursor: &mut u8) -> Option<Self> {
        let point = target::patrol_goal(ctx, cursor, reach(ctx))?;
        let (hp, maximum) = ctx.health();
        Some(Self {
            stride: if hp <= maximum / 10 { 6 } else { 65 },
            start: Angle::from_units(ctx.yaw()),
            heading: target::bearing(ctx.simulation_position(), point).yaw,
        })
    }
}

// Recheck the route after each root-motion stride. The turn and stride
// never open a combat hitbox, even when a battle turn uses the same clip.
pub(super) fn tick(ctx: &mut MonsterContext<'_>) -> bool {
    let Some((Some(patrol), cursor)) =
        lightning::with_tracking(ctx, |s| (s.synced.patrol, s.patrol_cursor))
    else {
        return false;
    };
    let delta = patrol.start.delta_to(patrol.heading);
    let turning = delta.unsigned_abs() > 0x0aab;
    let turn_clip = if delta < 0 { 8 } else { 9 };
    let steps = [
        MotionSegment {
            clip: turn_clip,
            markers: &[],
            transition: MotionSegment::ON_END,
        },
        MotionSegment {
            clip: patrol.stride,
            markers: &[],
            transition: 0,
        },
    ];
    if !ctx.entering_action() {
        // Clip 65 can travel farther than twice the arrival radius. Stop
        // inside the radius instead of oscillating on opposite sides.
        if ctx.locally_owned()
            && let Some((point, _)) = ctx.patrol_point(cursor)
            && target::bearing(ctx.simulation_position(), point).distance <= reach(ctx)
        {
            ctx.schedule_emc();
            return true;
        }
        let frame = ctx.character().motion_sample();
        sound::sample(ctx, frame);
        // 1:5 (81B37C50) uses turn profile 82628AC8. 1:7 steers
        // small corrections at 128 angle units per source tick.
        let step = if sound::active_clip(ctx) == Some(turn_clip) {
            ((frame - 12.).clamp(0., 18.) * (32768. / 18.)) as u16
        } else if turning {
            32768
        } else {
            (frame * 64. / combat::clip_speed(patrol.stride)) as u16
        };
        ctx.set_yaw(patrol.start.step_toward(patrol.heading, step));
    }
    let ended = ctx.tick_motion_sequence_local(
        0,
        &steps[usize::from(!turning)..],
        |ctx, clip| {
            sound::begin(ctx, clip, 0, None);
            lightning::log_motion(ctx, clip);
            lightning::blend_frames(ctx, 2, 2)
        },
        |_, _, _, _| {},
    );
    if turn::completed(ctx, ended) {
        crate::resume(ctx);
    } else {
        ctx.set_motion_speed(combat::clip_speed(patrol.stride));
    }
    true
}
