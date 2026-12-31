//! Ground decisions before recognition. Only the controller picks a point.
use crate::{ActionId, Angle, MonsterContext, begin_clip, port, request, with_state};
use mhfz_sdk::monster::target::{bearing, patrol_goal};
use mhgu_sdk::scene::random_u32;

pub(super) const LOOK: ActionId = ActionId::new(3, 244);
pub(super) const FACE: ActionId = ActionId::new(3, 245);
pub(super) const WALK: ActionId = ActionId::new(3, 246);
pub(super) const REST_7: ActionId = ActionId::new(3, 247);
pub(super) const REST_8: ActionId = ActionId::new(3, 248);
pub(super) const LIMP: ActionId = ActionId::new(3, 249);

pub(super) fn active(action: ActionId) -> bool {
    matches!(action, LOOK | FACE | WALK | REST_7 | REST_8 | LIMP)
}

#[derive(Default)]
pub(super) struct Patrol {
    pub heading: Angle,
    cursor: u8,
    area: u8,
    goal: Option<[f32; 3]>,
    elapsed: f32,
}

impl Patrol {
    pub fn parameter(&self) -> u32 {
        u32::from(self.heading.units())
            | (u32::from(self.cursor) << 16)
            | (u32::from(self.area) << 24)
    }

    pub fn receive(&mut self, value: u32) {
        self.heading = Angle::from_units(value as u16);
        self.cursor = (value >> 16) as u8;
        self.area = (value >> 24) as u8;
    }
}

pub(super) fn start(ctx: &mut MonsterContext<'_>) -> bool {
    let area = ctx.character().area();
    let (recognized, mut cursor) = with_state(ctx, |s| {
        let cursor = if s.patrol.area == area {
            s.patrol.cursor
        } else {
            0
        };
        (s.targeting.has_recognized_hunter(), cursor)
    });
    // Keep the original idle while the initial recognition delay is pending.
    if recognized {
        return false;
    }
    // 81D522B0, 1:11 skips points within 500. No point means no turn or walk.
    let Some(goal) = patrol_goal(ctx, &mut cursor, 500.) else {
        return false;
    };
    let heading = bearing(ctx.simulation_position(), goal).yaw;
    with_state(ctx, |s| {
        s.patrol.cursor = cursor;
        s.patrol.area = area;
        s.patrol.heading = heading;
    });
    // 826F13C4, mode 0. A look uses the route bearing, never an unseen hunter.
    let action = match unsafe { random_u32() } & 31 {
        0..12 => LOOK,
        12..20 => FACE,
        20..26 => REST_7,
        _ => REST_8,
    };
    request(ctx, action)
}

pub(super) fn begin_walk(ctx: &mut MonsterContext<'_>) {
    if !ctx.locally_owned() {
        return;
    }
    // 81D61ACE -> 8169DAAE, species 95 rank 3 has a 0.2 limp threshold.
    let (hp, max) = ctx.health();
    let limp = max > 0 && hp <= max / 5;
    request(ctx, if limp { LIMP } else { WALK });
}

pub(super) fn walk(ctx: &mut MonsterContext<'_>, action: ActionId, frames: f32) {
    let entering = ctx.take_action_entry();
    if entering {
        // Resolve the exact index sent by the owner. Peers never search for
        // another waypoint, even if their local GU route is unavailable.
        let cursor = with_state(ctx, |s| s.patrol.cursor);
        let goal = ctx.patrol_point(cursor).map(|(point, _)| point);
        with_state(ctx, |s| {
            s.patrol.goal = goal;
            s.patrol.elapsed = 0.;
        });
    }
    let (area, goal, heading, elapsed) = with_state(ctx, |s| {
        let p = &mut s.patrol;
        if !entering {
            p.elapsed += frames;
        }
        (p.area, p.goal, p.heading, p.elapsed)
    });
    let position = ctx.simulation_position();
    // 81D61ACE sets the duration from row 17. A blocked walker must also
    // return to the main script. Detect crossing even on a skipped sample.
    let limit = 2. * f32::from(port::EMD[17].shorts[0]);
    let passed = goal.is_none_or(|point| {
        let (sin, cos) = heading.sin_cos();
        (point[0] - position[0]) * sin + (point[2] - position[2]) * cos <= 0.
    });
    if ctx.locally_owned() && (area != ctx.character().area() || passed || elapsed >= limit) {
        ctx.schedule_emc();
        return;
    }
    // 81D4FB9C and 81D522B0 call 816A2FEA with 64 units per source tick.
    // GU integrates the walk/limp root track and handles wall collision.
    if !entering && let Some(point) = goal {
        let yaw = Angle::from_units(ctx.yaw());
        ctx.set_yaw(yaw.step_toward(bearing(position, point).yaw, (32. * frames) as u16));
    }
    if entering || ctx.character().motion_ended() {
        let clip = if action == LIMP { 10 } else { 3 };
        let blend = begin_clip(ctx, clip);
        ctx.play_clip_blended(clip, 0, blend);
    }
}
