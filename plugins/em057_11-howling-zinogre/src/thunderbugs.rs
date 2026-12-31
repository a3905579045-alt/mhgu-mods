//! Flying thunderbugs, clip 178 scatter and world-space child emitters.
use super::{ACTORS, OwnedEffect, fx, port, state};
use crate::combat::{clip_speed, tick_start};
use alloc::vec::Vec;
use mhfz_sdk::effects::{ChildClock, ChildEmitter};
use mhgu_sdk::{
    combat::collision::scene_frames,
    geometry::Angle,
    monster::{context::MonsterContext, world::WorldAttack},
    particle::Anchor,
};

const PAIR_INTERVAL: i16 = port::EMD[193].shorts[0];
const _: () = assert!(PAIR_INTERVAL > 0);
// 817006A6 precedes the first 81E1B136. The hunter cannot see the
// creation pose, even with no preparation. SDT 2 then waits four ticks.
const SCATTER_OPEN: f32 = port::DELAY_SCATTER + 2.;

#[derive(Default)]
pub(super) struct Swarm {
    shots: Vec<Shot>,
    scatter: Vec<ScatterBug>,
    retire_after_scan: Vec<u32>,
    clouds: Vec<Cloud>,
    launch_queued: bool,
}

impl Swarm {
    pub(super) fn flight_position(&self) -> Option<[f32; 3]> {
        self.shots.first().map(|shot| shot.position)
    }
}

// 816FE058 dispatches SDT 2 and 7's 127/0 to 8183AD9E at shell+56.
// Only 119/126 span +56 and +68. Both flights need each discrete sphere
// in order, with one hit serial and no capsule between spheres.
struct SphereSamples {
    row: (u16, u32),
    first: f32,
    window: f32,
    multiple: bool,
    opening: bool,
}

impl SphereSamples {
    fn new(row: (u16, u32), first: f32, ticks: u16, delta: f32) -> Self {
        // A late pose can predate this scene update. Integrate older
        // centers for terrain and motion only. A pose sync with zero
        // delta still needs the current center.
        let window = if ticks == 0 {
            delta.min(scene_frames().max(2.))
        } else {
            delta
        };
        Self {
            row,
            first,
            window,
            multiple: delta >= 4. && window > 2.,
            opening: 2. * f32::from(ticks) <= first,
        }
    }

    fn submit(
        &mut self,
        ctx: &mut MonsterContext<'_>,
        contact: &mut Option<u32>,
        position: [f32; 3],
        yaw: u16,
        ticks: u16,
        remainder: f32,
    ) {
        let age = 2. * f32::from(ticks - 1);
        if age < self.first || remainder >= self.window {
            return;
        }
        if self.opening {
            self.opening = false;
            *contact = ctx.spawn_world_attack(&WorldAttack {
                row: self.row.0,
                position,
                yaw,
                scale: port::shell_scale(self.row),
                // Consume the HDE windup once, including fractional lateness.
                elapsed: age + remainder,
                delay: 0.,
                damage_flags: 0,
            });
            if !self.multiple {
                return;
            }
        }
        if let Some(id) = *contact
            && (!self.multiple || !ctx.sample_world_sphere(id, position))
        {
            ctx.sustain_world_attack(id, position);
        }
    }
}

struct Shot {
    particles: OwnedEffect,
    contact: Option<u32>,
    position: [f32; 3],
    heading: u16,
    horizontal_step: [f32; 2],
    vertical: f32,
    turn: i16,
    turn_basis: [f32; 2],
    ticks_left: u16,
    ticks: u16,
    remainder: f32,
}

impl Shot {
    fn advance(
        &mut self,
        ctx: &mut MonsterContext<'_>,
        delta: f32,
        impact: &mut Option<[f32; 3]>,
    ) -> bool {
        self.remainder += delta;
        // A discontinuity past the retirement tick must not replay a
        // whole expired flight in one collision pass.
        if self.remainder >= 2. * (f32::from(self.ticks_left) + 1.) {
            return false;
        }
        let mut samples =
            SphereSamples::new(port::ATTACK_FLYING_BUG, 2., self.ticks, self.remainder);
        while self.remainder >= 2. {
            if ctx
                .character()
                .floor_at(self.position)
                .is_some_and(|y| self.position[1] < y)
            {
                // 81E19708 uses the pre-integration position. Discard old sounds on catch-up.
                if self.remainder < 4. {
                    impact.get_or_insert(self.position);
                }
                return false;
            }
            self.remainder -= 2.;
            self.ticks_left -= 1;
            if self.ticks_left == 0 {
                return false;
            }
            self.ticks += 1;
            // 81E18C98 rotates the initial velocity. 81E19708 rotates it again
            // by the SDT row-7 turn before 8183EBA8 integrates each tick.
            self.heading = self.heading.wrapping_add_signed(self.turn);
            let [sin, cos] = self.turn_basis;
            let [x, z] = self.horizontal_step;
            self.horizontal_step = [x * cos + z * sin, z * cos - x * sin];
            self.position[0] += self.horizontal_step[0];
            self.position[1] += self.vertical;
            self.position[2] += self.horizontal_step[1];
            samples.submit(
                ctx,
                &mut self.contact,
                self.position,
                self.heading,
                self.ticks,
                self.remainder,
            );
        }
        true
    }
}

// 81B3FA6A creates shell 2. Its ground follower (3) has a valid shape
// pointer but zero power, scale and active time. Only 2 and 20 can hit.
struct ScatterBug {
    particles: OwnedEffect,
    contact: Option<u32>,
    bolt: Option<[f32; 3]>,
    position: [f32; 3],
    direction: [f32; 2],
    speed: f32,
    acceleration: f32,
    remaining: u16,
    ticks: u16,
    remainder: f32,
}

impl ScatterBug {
    fn advance(&mut self, ctx: &mut MonsterContext<'_>, delta: f32) -> bool {
        self.remainder += delta;
        // The last ground hit outlives the parent by one tick.
        if self.remainder >= 2. * (f32::from(self.remaining) + 2.) {
            return false;
        }
        let mut samples = SphereSamples::new(
            port::ATTACK_SCATTER,
            SCATTER_OPEN,
            self.ticks,
            self.remainder,
        );
        while self.remainder >= 2. {
            self.remainder -= 2.;
            self.remaining -= 1;
            if self.remaining == 0 {
                return false;
            }
            self.ticks += 1;
            // 81E194FA checks the post-decrement timer and samples the
            // ground before moving. 81DBAD70 prepends the child, so
            // 81DBAEAA first visits shell 20 on the following tick.
            if self.remaining == 2 && ctx.in_active_area() {
                let mut p = self.position;
                p[1] = ctx.character().floor_at(p).unwrap_or(ctx.ground_height());
                self.bolt = Some(p);
                super::delayed_strike(ctx, port::ATTACK_SCATTER_BOLT, p, 0., self.remainder - 2.);
            } else if self.remaining == 1
                // A long frame may skip initialization yet land on either
                // damaging tick. Show the bolt while its child is still live.
                && self.remainder < 2. * port::ATTACK_SCATTER_BOLT.1 as f32
                && let Some(p) = self.bolt
            {
                fx(ctx, port::FX_1231_35, p, 1.);
            }
            // 81E194FA clamps deceleration before 8183EBA8 integrates velocity.
            if self.speed.abs() < 5. * self.acceleration.abs() {
                self.acceleration = 0.;
            }
            self.speed += self.acceleration;
            self.position[0] += self.direction[0] * self.speed;
            self.position[2] += self.direction[1] * self.speed;
            samples.submit(
                ctx,
                &mut self.contact,
                self.position,
                0,
                self.ticks,
                self.remainder,
            );
        }
        true
    }
}

fn scatter(ctx: &mut MonsterContext<'_>, late: f32) {
    let Some(mut origin) = ctx.character().joint_position(port::JOINT_1 as u16) else {
        return;
    };
    origin[1] = ctx
        .character()
        .floor_at([origin[0], 1000., origin[2]])
        .unwrap_or(ctx.ground_height())
        + 150.;
    let yaw = ctx.yaw();
    let mut bugs = Vec::with_capacity(port::SCATTER_FLIGHTS.len());
    for &(offset, speed, acceleration, remaining) in port::SCATTER_FLIGHTS {
        let (sin, cos) = Angle::from_units(yaw.wrapping_add(offset)).sin_cos();
        let mut bug = ScatterBug {
            particles: OwnedEffect::default(),
            contact: None,
            bolt: None,
            position: origin,
            direction: [sin, cos],
            speed,
            acceleration,
            remaining,
            ticks: 0,
            remainder: 0.,
        };
        // 81E1B136 enters 81EC71DA on the creation tick.
        if bug.advance(ctx, late + 2.) {
            if ctx.in_active_area() {
                bug.particles = OwnedEffect::emit_routes(
                    &port::SCATTER_PARTICLES,
                    Anchor::World(bug.position, offset),
                )
                .0;
            }
            bugs.push(bug);
        } else if let Some(id) = bug.contact {
            ctx.cancel_world_attack(id);
        }
    }
    state(ctx, |s| s.bugs.scatter.append(&mut bugs));
}

pub(super) struct Cloud {
    tracks: &'static [ChildEmitter],
    center: [f32; 3],
    clock: ChildClock,
    death: bool,
}

impl Cloud {
    pub(super) fn new(center: [f32; 3], tracks: &'static [ChildEmitter], death: bool) -> Self {
        Self {
            tracks,
            center,
            clock: ChildClock::default(),
            death,
        }
    }

    pub(super) fn advance(&mut self, ctx: &MonsterContext<'_>, delta: f32) -> bool {
        self.clock
            .advance(delta, self.tracks, f32::INFINITY, |child| {
                fx(ctx, child.route, child.world_position(self.center), 1.);
            })
    }
}

pub(super) fn stationary(
    ctx: &MonsterContext<'_>,
    tracks: &'static [ChildEmitter],
    center: [f32; 3],
    age: f32,
) {
    if tracks.is_empty() || !ctx.in_active_area() {
        return;
    }
    let mut cloud = Cloud::new(center, tracks, ctx.health().0 == 0);
    if cloud.advance(ctx, age) {
        state(ctx, |s| s.bugs.clouds.push(cloud));
    }
}

pub(crate) fn update(ctx: &mut MonsterContext<'_>) {
    advance(ctx);
    if ctx.entering_action() || ctx.health().0 == 0 {
        state(ctx, |s| s.bug_yaw = None);
    } else if let Some(clip @ (151 | 156 | 164 | 178)) = crate::sound::active_clip(ctx) {
        fire_pending(ctx, clip, ctx.character().motion_sample());
    }
}

fn advance(ctx: &mut MonsterContext<'_>) {
    // Read the old area before state() replaces it. Use no engine calls while
    // the actor-state lock is held, including the effect release callback.
    let Some(slot) = ctx.roster_slot() else {
        return;
    };
    let Some((mut bugs, area)) = ACTORS.with(|actors| {
        let actor = actors[slot].as_mut()?;
        (actor.actor == ctx.actor_address() && actor.spawn == ctx.spawn())
            .then(|| (core::mem::take(&mut actor.bugs), actor.area))
    }) else {
        return;
    };
    for id in bugs.retire_after_scan.drain(..) {
        ctx.cancel_world_attack(id);
    }
    if bugs.shots.is_empty() && bugs.clouds.is_empty() && bugs.scatter.is_empty() {
        return;
    }
    // 81E1854A creates shells with mode 8. 81EC71DA only checks the
    // owner's action or clip on mode bits 2 and 4 respectively.
    let delta = scene_frames();
    let dead = ctx.health().0 == 0;
    if ctx.character().area() == area && ctx.in_active_area() {
        bugs.clouds
            .retain_mut(|cloud| cloud.death == dead && cloud.advance(ctx, delta));
    } else {
        bugs.clouds.clear();
    }
    if dead || ctx.character().area() != area {
        for id in bugs
            .shots
            .iter()
            .filter_map(|s| s.contact)
            .chain(bugs.scatter.iter().filter_map(|s| s.contact))
        {
            ctx.cancel_world_attack(id);
        }
        if !bugs.clouds.is_empty() {
            state(ctx, |s| s.bugs.clouds = bugs.clouds);
        }
        return;
    }
    bugs.launch_queued = false;
    let mut impact = None;
    // A multi-tick update may cross both the last valid center and expiry.
    // Cancel immediately on a single expiry tick. Otherwise let GU scan
    // the earlier samples once, never the expired position itself.
    let mut retire = |ctx: &MonsterContext<'_>, id: Option<u32>, advanced: bool| {
        if let Some(id) = id {
            if advanced {
                bugs.retire_after_scan.push(id);
            } else {
                ctx.cancel_world_attack(id);
            }
        }
    };
    bugs.shots.retain_mut(|shot| {
        let before = shot.ticks;
        if !shot.advance(ctx, delta, &mut impact) {
            retire(ctx, shot.contact, shot.ticks != before);
            return false;
        }
        if !ctx.in_active_area() {
            shot.particles = OwnedEffect::default();
        } else if shot.ticks != before {
            // Vita 81E1978E turns the shell that owns the 1230:3 effect and its attached 1230:4 child.
            shot.particles.move_to(shot.position, Some(shot.heading));
        }
        true
    });
    if let Some(position) = impact
        && ctx.in_active_area()
    {
        crate::sound::plus(ctx, 14, position);
    }
    bugs.scatter.retain_mut(|bug| {
        let before = bug.ticks;
        if !bug.advance(ctx, delta) {
            retire(ctx, bug.contact, bug.ticks != before);
            return false;
        }
        if ctx.in_active_area() {
            bug.particles.move_to(bug.position, None);
        } else {
            bug.particles = OwnedEffect::default();
        }
        true
    });
    state(ctx, |s| s.bugs = bugs);
}

pub(super) const fn marked(frame: u32) -> bool {
    matches!(frame, 0 | 60)
}

// 81B3FB88 first tests the tick start against [60, 90) (817333AA).
// 81733142 then fires *all* markers crossed by that tick. The 2.5-frame
// step cannot be represented by the integer pose marker track.
pub(crate) fn pairs(ctx: &mut MonsterContext<'_>, first: u32) {
    if ctx.entering_action() {
        state(ctx, |s| s.next_pair = Some(60));
        return;
    }
    let now = ctx.character().motion_sample();
    if !now.is_finite() || now < 60. || ctx.health().0 == 0 {
        return;
    }
    let Some(mut frame) = state(ctx, |s| s.next_pair).flatten() else {
        return;
    };
    let speed = clip_speed(193);
    while frame <= 90 {
        let start = tick_start(193, first, frame);
        if start > now {
            break;
        }
        if (60.0..90.0).contains(&start) {
            launch_volley(ctx, 193, frame, ctx.yaw(), (now - start) / speed);
        }
        frame += PAIR_INTERVAL as u32;
    }
    state(ctx, |s| s.next_pair = (frame <= 90).then_some(frame));
}

pub(super) fn marker(ctx: &mut MonsterContext<'_>, clip: u16, frame: u32, late: f32) {
    if ctx.health().0 == 0 || !late.is_finite() || late < 0. {
        return;
    }
    if (clip, frame) == (177, 148) {
        stationary(ctx, port::CHILDREN_1231_30, ctx.simulation_position(), late);
        return;
    }
    if matches!((clip, frame), (151, 0) | (156, 60) | (178, 0)) {
        // 81B3A0C6 / 81B44518 save +86 before the spin. Handle a
        // sample that crosses the heading capture and launch together.
        state(ctx, |s| s.bug_yaw = Some((clip, ctx.yaw())));
        fire_pending(ctx, clip, frame as f32 + late * clip_speed(clip));
    }
}

fn fire_pending(ctx: &mut MonsterContext<'_>, clip: u16, now: f32) {
    let frame = match clip {
        151 => 72,
        156 => 88,
        164 => 64,
        178 => 168,
        _ => return,
    };
    let late = (now - tick_start(clip, 0, frame)) / clip_speed(clip);
    if !late.is_finite() || late < 0. {
        return;
    }
    let Some(yaw) = state(ctx, |s| {
        let (_, yaw) = s.bug_yaw.filter(|&(pose, _)| pose == clip)?;
        // 81D9724E shifts the turn window by 2 and truncates after
        // multiplying by 1.25. 81B44BB4 captures +86 at 25, before
        // 164 turns, inheriting all 15 steps of 156 in [62,100).
        s.bug_yaw = (clip == 156).then(|| (164, yaw.wrapping_add(15 * 646)));
        Some(yaw)
    })
    .flatten() else {
        return;
    };
    if clip == 178 {
        scatter(ctx, late);
    } else {
        launch_volley(ctx, clip, frame, yaw, late);
    }
}

fn launch_volley(ctx: &mut MonsterContext<'_>, clip: u16, frame: u32, yaw: u16, late: f32) {
    let joint = if clip == 151 {
        port::JOINT_25
    } else {
        port::JOINT_4
    };
    let Some(mut origin) = ctx.character().joint_position(joint as u16) else {
        return;
    };
    if clip != 151 {
        origin[1] = ctx
            .character()
            .floor_at([origin[0], 1000., origin[2]])
            .unwrap_or(ctx.ground_height())
            + 150.;
    }
    // Vita 818DC95A coalesces a source's identical requests within a tick.
    if late < 2.
        && ctx.in_active_area()
        && state(ctx, |s| {
            !core::mem::replace(&mut s.bugs.launch_queued, true)
        }) == Some(true)
    {
        crate::sound::plus(ctx, 12, origin);
    }
    let mut shots = Vec::new();
    let mut impact = None;
    let mut launch = |position, offset: i32, speed, vertical, clockwise, ticks_left| {
        let heading = yaw.wrapping_add(offset as u16);
        if late >= 2. * f32::from(ticks_left) {
            return;
        }
        let (sin, cos) = Angle::from_units(heading).sin_cos();
        // 1.5 degrees from SDT. The Vita adds 0.5 before truncating either sign.
        let turn = ((if clockwise { -1. } else { 1. }) * port::TURN_FLYING_BUG * 65536. / 360.
            + 0.5) as i16;
        // 81E19760 zero-extends the turn. At 65264 the Vita sinf
        // (81006034 -> 81FFE1FA) differs from libm by 95 ulps. Repeated
        // rotations otherwise shift the end of the 164 arc by >0.1.
        let (turn_sin, turn_cos) = match turn {
            -272 => (f32::from_bits(0xbcd59ace), f32::from_bits(0x3f7fe9b8)),
            _ => Angle::from_units(turn as u16).sin_cos(),
        };
        let mut shot = Shot {
            particles: Default::default(),
            contact: None,
            position,
            heading,
            horizontal_step: [speed * sin, speed * cos],
            vertical,
            ticks_left,
            ticks: 0,
            turn,
            turn_basis: [turn_sin, turn_cos],
            remainder: 0.,
        };
        // 81E18C98 falls through to 81EC71DA and 81E19708 on the creation tick.
        if !shot.advance(ctx, late + 2., &mut impact) {
            if let Some(id) = shot.contact {
                ctx.cancel_world_attack(id);
            }
            return;
        }
        if ctx.in_active_area() {
            shot.particles = OwnedEffect::emit_routes(
                &port::FLYING_BUG_PARTICLES,
                Anchor::World(shot.position, shot.heading),
            )
            .0;
        }
        shots.push(shot);
    };
    match clip {
        151 => {
            // 81B3F126, vectors at 82C5715C.
            for i in 0..8 {
                let alternate = i % 2 != 0;
                launch(
                    origin,
                    3641 - 1091 * i,
                    200.,
                    if alternate { -5. } else { -3. },
                    alternate,
                    150,
                );
            }
        }
        156 | 164 => {
            // 81B3F39E / 81B3F79A, level 3, variant 11. Each group has its own yaw and origin.
            let right = clip == 164;
            let [_, vertical, speed, _] = if right {
                port::EMD[164]
            } else {
                port::EMD[156]
            }
            .floats;
            let (outer, inner) = if right {
                ([-3640, -6371, -1819, -9101], [-7281, -12742, -3640, -18203])
            } else {
                ([-5460, -8191, -3640, -10922], [-2730, -4004, -1819, -5460])
            };
            for offset in outer {
                launch(origin, offset, speed, vertical, right, 120);
            }
            for offset in inner {
                launch(origin, offset, 2. * speed, vertical, right, 120);
            }
            // 81B44594 rotates before firing at 87.5, 81B44C20 after
            // firing at 62.5. Only the rear group's origin uses this yaw.
            let facing = Angle::from_units(yaw).offset(if right { -13 * 1293 } else { 11 * 646 });
            let (sin, cos) = facing.sin_cos();
            origin[0] -= 500. * sin;
            origin[2] -= 500. * cos;
            for offset in inner {
                launch(
                    origin,
                    offset,
                    speed * if right { 1.8 } else { 2.2 },
                    30.,
                    right,
                    120,
                );
            }
        }
        193 => {
            // Keep the original pair index even when the frame-60 pair is skipped.
            let [_, dy, speed, _] = port::EMD[193].floats;
            let pair = ((frame - 60) / PAIR_INTERVAL as u32) as i32;
            for (degrees, vertical) in [(150 - 25 * pair, dy), (162 - 25 * pair, -dy)] {
                let offset = (degrees as f32 * 65536. / 360. + 0.5) as i32;
                launch(origin, offset, speed, vertical, true, 120);
            }
        }
        _ => unreachable!(),
    }
    if let Some(position) = impact
        && ctx.in_active_area()
    {
        crate::sound::plus(ctx, 14, position);
    }
    state(ctx, |s| s.bugs.shots.append(&mut shots));
}
