use crate::{ActionId, actions::PATROL, with_state};
use mhfz_sdk::monster::target::{Perception, Targeting, Tracking, bearing, patrol_goal};
use mhgu_sdk::monster::context::MonsterContext;

pub struct Target;

#[derive(Default)]
pub struct Patrol {
    cursor: u8,
    pub heading: u16,
    pub single_stride: bool,
}

// One complete cycle of em130 MOT 3. The LMT root, not this distance,
// moves the actor. Use it to skip reached points and avoid an extra cycle.
const STRIDE: f32 = 580.9375;

pub fn patrol(ctx: &MonsterContext<'_>) -> Option<ActionId> {
    let mut cursor = with_state(ctx, |s| {
        (!s.targeting.has_recognized_hunter()).then_some(s.patrol.cursor)
    })?;
    let reach = STRIDE * ctx.character().scale()[2];
    let goal = patrol_goal(ctx, &mut cursor, reach)?;
    let path = bearing(ctx.simulation_position(), goal);
    with_state(ctx, |s| {
        s.synced.pc = 0;
        s.patrol = Patrol {
            cursor,
            heading: path.yaw.units(),
            single_stride: path.distance <= 2. * reach,
        };
    });
    Some(PATROL)
}

impl Targeting for Target {
    const PERCEPTION: Perception = Perception {
        close_range: 300.,
        proximity: [1000., 8000.],
        missing_timer: 3600.,
    };

    fn with_tracking<R>(ctx: &MonsterContext<'_>, f: impl FnOnce(&mut Tracking) -> R) -> R {
        with_state(ctx, |s| f(&mut s.targeting))
    }
}
