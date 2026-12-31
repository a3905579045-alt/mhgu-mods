//! Howling's HP gates, delayed strikes and ground-space emitters.
mod detached;
mod effects;
mod motion_fx;
mod owned_effect;
mod storm;
#[path = "thunderbugs.rs"]
pub(crate) mod thunderbugs;
use crate::{network::Charge, port};
use alloc::vec::Vec;
use effects::{aura, telegraph_marker as effect_telegraph_marker, visual_marker, visuals};
use mhgu_sdk::monster::world::WorldAttack;
pub(super) use motion_fx::{advance_lights, begin_lights, sample_lights};
pub(crate) use owned_effect::OwnedEffect;
use storm::{Fan, Storm};

use mhgu_sdk::{
    combat::collision::hurt::MonsterSpawn, geometry::Angle, monster::context::MonsterContext,
    particle::Anchor, sync::Shared,
};

struct State {
    actor: u32,
    spawn: MonsterSpawn,
    area: u8,
    phase_estimated: bool,
    fans: Vec<Fan>,
    strikes: Vec<TimedStrike>,
    attached: Vec<BodyStart>,
    attack_sample: Option<(u16, f32)>,
    bugs: thunderbugs::Swarm,
    bug_yaw: Option<(u16, u16)>,
    next_pair: Option<u32>,
    storm: Storm,
    guard_clocks: Vec<f32>,
    pulses: Vec<([f32; 3], f32)>,
    aura_age: f32,
    audio: crate::sound::Cursor,
    lights: motion_fx::Lights,
    eyelids: crate::breaks::Eyelids,
    reaction: crate::reaction::Playback,
    protection: f32,
    active_frames: u8,
    outgoing_blend: u8,
    aim: crate::turn::Tracking,
    detected: u8,
    logged_combat_clip: bool,
    trace_remaining: u8,
    contacts_logged: u8,
    bursts_logged: u8,
    aftershock: Option<[f32; 3]>,
}
static ACTORS: Shared<[Option<State>; 10]> = Shared::new([const { None }; 10]);
pub extern "C" fn created(ctx: &mut MonsterContext<'_>) {
    forge::log::prelude::info!(
        "em057_11 created: set={} area={}",
        ctx.spawn().set_id,
        ctx.character().area()
    );
    ACTORS.with(|actors| {
        for slot in actors {
            if slot
                .as_ref()
                .is_some_and(|s| s.actor == ctx.actor_address())
            {
                *slot = None;
            }
        }
    });
}
fn state<R>(ctx: &MonsterContext<'_>, f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let i = ctx.roster_slot()?;
    ACTORS.with(|v| {
        let slot = &mut v[i];
        if slot
            .as_ref()
            .is_none_or(|s| s.actor != ctx.actor_address() || s.spawn != ctx.spawn())
        {
            *slot = Some(State {
                actor: ctx.actor_address(),
                spawn: ctx.spawn(),
                area: ctx.character().area(),
                phase_estimated: false,
                aftershock: None,
                fans: Vec::new(),
                strikes: Vec::new(),
                attached: Vec::new(),
                attack_sample: None,
                bugs: Default::default(),
                bug_yaw: None,
                next_pair: None,
                storm: Storm::default(),
                guard_clocks: Vec::new(),
                pulses: Vec::new(),
                aura_age: 0.,
                audio: Default::default(),
                lights: Default::default(),
                eyelids: crate::breaks::Eyelids::new(ctx.spawn().set_id),
                reaction: Default::default(),
                protection: 0.,
                active_frames: 0,
                outgoing_blend: 0,
                aim: Default::default(),
                detected: 0,
                logged_combat_clip: false,
                trace_remaining: 32,
                contacts_logged: 0,
                bursts_logged: 0,
            });
        }
        if let Some(s) = slot
            && s.area != ctx.character().area()
        {
            s.area = ctx.character().area();
            s.aim.changed_area();
            s.protection = 0.;
            s.lights = Default::default();
            s.pulses.clear();
            s.fans.clear();
            s.strikes.clear();
            s.attached.clear();
            s.bugs = Default::default();
            s.bug_yaw = None;
            s.next_pair = None;
            s.aftershock = None;
            s.storm = Storm::default();
        }
        slot.as_mut().map(f)
    })
}
pub(super) fn eyelids_closed(ctx: &MonsterContext<'_>, forced: bool) -> bool {
    let frames = mhgu_sdk::combat::collision::scene_frames();
    state(ctx, |s| s.eyelids.advance(frames, forced)).unwrap_or(forced)
}

pub(super) fn with_reaction<R>(
    ctx: &MonsterContext<'_>,
    f: impl FnOnce(&mut crate::reaction::Playback) -> R,
) -> Option<R> {
    state(ctx, |s| f(&mut s.reaction))
}

pub(super) fn with_protection<R>(
    ctx: &MonsterContext<'_>,
    f: impl FnOnce(&mut f32) -> R,
) -> Option<R> {
    state(ctx, |s| f(&mut s.protection))
}

pub(super) fn with_audio<R>(
    ctx: &MonsterContext<'_>,
    f: impl FnOnce(&mut crate::sound::Cursor) -> R,
) -> Option<R> {
    state(ctx, |s| f(&mut s.audio))
}

pub(super) fn with_tracking<R>(
    ctx: &MonsterContext<'_>,
    f: impl FnOnce(&mut crate::turn::Tracking) -> R,
) -> Option<R> {
    state(ctx, |s| f(&mut s.aim))
}

// 81695980 carries the previous row's exit blend into a request with no entry blend.
pub fn blend_frames(ctx: &MonsterContext<'_>, incoming: u8, outgoing: u8) -> f32 {
    let previous = state(ctx, |s| core::mem::replace(&mut s.outgoing_blend, outgoing)).unwrap_or(0);
    let ticks = if incoming != 0 { incoming } else { previous } / 2;
    if ticks == 0 {
        0.
    } else {
        2. * f32::from(ticks + 1)
    }
}
pub(super) fn log_motion(ctx: &MonsterContext<'_>, clip: u16) {
    let trace = state(ctx, |s| {
        if s.trace_remaining == 0 {
            return false;
        }
        s.trace_remaining -= 1;
        true
    });
    if trace == Some(true) {
        forge::log::prelude::info!(
            "em057_11 motion emc={}:{} clip={} yaw={} pos={:?} target={:?}",
            ctx.emc_table(),
            ctx.emc_state(),
            clip,
            ctx.yaw(),
            ctx.simulation_position().map(|n| n as i32),
            ctx.primary_target_position().map(|p| p.map(|n| n as i32))
        );
    }
}
// Keep the accepted contacts separate from the animation-entry trace budget.
pub(super) fn trace_contact(ctx: &MonsterContext<'_>, hit: &mhgu_sdk::monster::hit::HunterHit<'_>) {
    let Some(Some(clip)) = state(ctx, |s| {
        if s.contacts_logged >= 64 {
            return None;
        }
        s.contacts_logged += 1;
        Some(s.audio.clip)
    }) else {
        return;
    };
    let (group, slot) = hit.hunter_action();
    let protection = hit.evade_invulnerability_remaining();
    forge::log::prelude::info!(
        "em057_11 contact clip={clip} sample={} hunter={group}:{slot} evade={protection} serial={} power={} reaction={} incoming_yaw={} hunter_yaw={} hunter_pos={:?}",
        ctx.character().motion_sample(),
        hit.hit_serial(),
        hit.hit_power(),
        hit.hit_reaction(),
        hit.incoming_yaw(),
        hit.hunter_yaw(),
        hit.hunter_position(),
    );
}
// 81B41862 checks EMD 46 in order. Crossing the second gate starts the special phase.
const HP_GATES: [f32; 4] = port::EMD[46].floats;
const GUARD_RANGE: f32 = port::EMD[182].floats[1];

// Decide before CB330 serializes 3:15. Do not consume the gate until the
// action actually enters, and keep a skipped action skipped on guest ticks.
fn decide(ctx: &MonsterContext<'_>, charge: Charge, select: bool) -> Charge {
    let (hp, max) = ctx.health();
    let mut choice = Charge {
        perform: false,
        ..charge
    };
    if select && ctx.kind() == port::SPECIES && hp > 0 && max > 0 {
        for (bit, &limit) in [1, 2, 4].into_iter().zip(&HP_GATES) {
            if (hp as f32) < max as f32 * limit
                && (charge.flags & bit == 0 || bit == 2 && !charge.special)
            {
                choice.flags |= bit;
                choice.perform = true;
                break;
            }
        }
    }
    choice
}

pub(super) fn preview_charge(ctx: &MonsterContext<'_>, select: bool) -> Option<Charge> {
    with_tracking(ctx, |s| decide(ctx, s.synced.charge, select))
}

pub(super) fn enter_charge(ctx: &mut MonsterContext<'_>, select: bool, received: Option<Charge>) {
    let zones = state(ctx, |s| {
        // With no action payload a late observer has only HP to go on.
        // Never guess a phase for a tagged entry or during the opening.
        let charge = &mut s.aim.synced.charge;
        let was_special = charge.special;
        if received.is_none()
            && s.active_frames == 0
            && !ctx.locally_owned()
            && port::source_action(ctx.current_action()) != Some((0, 18))
        {
            let (hp, max) = ctx.health();
            let below = |n: usize| hp > 0 && (hp as f32) < max as f32 * HP_GATES[n];
            if below(0) && (!select || below(1)) {
                charge.flags |= 1;
                s.phase_estimated = true;
            }
            if below(1) && !select {
                charge.flags |= 2;
                charge.special = true;
            }
        }
        let choice = received.unwrap_or_else(|| decide(ctx, *charge, select));
        // A snapshot of HP can arrive before the action that establishes
        // whether 314 actually ran. Only estimated gates can be rolled back.
        if received.is_some() && s.phase_estimated {
            s.phase_estimated = false;
            charge.flags = choice.flags;
            charge.special = choice.special;
        } else {
            charge.flags |= choice.flags;
            charge.special |= choice.special;
        }
        charge.perform = choice.perform;
        if charge.special == was_special {
            return None;
        }
        if charge.special {
            s.guard_clocks.push(0.);
        } else {
            s.guard_clocks.clear();
            s.pulses.clear();
            for strike in &mut s.strikes {
                if strike.attack.row == port::ATTACK_PUNISH.0 {
                    strike.expires = 0.;
                }
            }
        }
        Some(charge.special)
    });
    if let Some(alternate) = zones.flatten() {
        ctx.select_alternate_zones(7, alternate);
    }
}

pub(super) fn charging(ctx: &MonsterContext<'_>) -> bool {
    with_tracking(ctx, |s| s.synced.charge.perform).unwrap_or(false)
}

pub const fn telegraph_marker(f: u32) -> bool {
    effect_telegraph_marker(f)
}
pub const fn marked(f: u32) -> bool {
    crate::sound::marked(f)
        || visual_marker(f)
        || thunderbugs::marked(f)
        || detached::marked(f)
        || crate::turn::phase_motion_marker(f)
        || (f >= 24 && f <= 44 || f >= 50 && f <= 70) && f % 2 == 0
        || f == storm::DROP_FRAME
        || matches!(
            f,
            4 | 70 | 20 | 38 | 58 | 76 | 102 | 110 | 122 | 128 | 146 | 154 | 206 | 286 | 314 | 360
        )
}
fn joint_at_simulation_root(ctx: &MonsterContext<'_>, id: i16) -> Option<[f32; 3]> {
    let mut pos = ctx.character().joint_position(id as u16)?;
    let pose = ctx.character().position();
    let origin = ctx.simulation_position();
    for i in 0..3 {
        pos[i] += origin[i] - pose[i];
    }
    Some(pos)
}

fn joint_on_owner_ground(ctx: &MonsterContext<'_>, id: i16) -> Option<[f32; 3]> {
    let mut pos = joint_at_simulation_root(ctx, id)?;
    pos[1] = ctx.ground_height();
    Some(pos)
}
fn fx(ctx: &MonsterContext<'_>, route: usize, p: [f32; 3], scale: f32) {
    fx_yaw(ctx, route, p, scale, 0);
}
fn fx_yaw(ctx: &MonsterContext<'_>, route: usize, p: [f32; 3], scale: f32, yaw: u16) {
    if !ctx.in_active_area() {
        return;
    }
    unsafe {
        port::EFFECTS.emit(
            route,
            Anchor::ScaledWorld {
                position: p,
                angles: [0, yaw, 0],
                scale,
            },
        )
    }
}
// 816D9DB0: 817006A6 advances existing contacts BEFORE 81DBAEAA
// initializes new shells. 816FF410 skips the initialization tick and the
// tick that reduces +104 to zero. GU 16919C/169328 accepts a zero delay
// immediately, so queue the sampled pose until its first eligible scan.
struct TimedStrike {
    attack: WorldAttack,
    pitch: u16,
    heading: u16,
    ready: f32,
    expires: f32,
    handle: Option<u32>,
}

impl TimedStrike {
    fn advance(&mut self, ctx: &mut MonsterContext<'_>, delta: f32) -> bool {
        self.attack.elapsed += delta;
        if self.attack.elapsed >= self.expires {
            if let Some(id) = self.handle {
                ctx.cancel_world_attack(id);
            }
            return false;
        }
        if let Some(id) = self.handle {
            // GU 16919C consumes the *current* delta before the hit test.
            // With uneven steps this can charge a long frame twice. Keep
            // the same serial alive until the source clock reaches expiry.
            if delta > 0. {
                ctx.sustain_world_attack(id, self.attack.position);
            }
        } else if self.attack.elapsed >= self.ready {
            self.handle = ctx.spawn_world_attack_at_pose(&self.attack, self.pitch, self.heading);
            return self.handle.is_some();
        }
        true
    }
}

fn schedule(
    ctx: &mut MonsterContext<'_>,
    attack: WorldAttack,
    pitch: u16,
    hde_delay: f32,
    ticks: u32,
) {
    // 81E190E4 reverses +240 for the tail fan, leaving the geometry's
    // orientation (+48) untouched.
    let heading = if attack.row == port::ATTACK_TAIL_FAN.0 {
        ctx.yaw() ^ 0x8000
    } else {
        ctx.yaw()
    };
    let mut strike = TimedStrike {
        attack,
        pitch,
        heading,
        ready: hde_delay + 2.,
        expires: hde_delay + 2. * ticks as f32,
        handle: None,
    };
    if strike.advance(ctx, 0.) {
        state(ctx, |s| s.strikes.push(strike));
    }
}

pub(super) fn delayed_strike(
    ctx: &mut MonsterContext<'_>,
    row: (u16, u32),
    position: [f32; 3],
    hde_delay: f32,
    age: f32,
) {
    schedule(
        ctx,
        WorldAttack {
            row: row.0,
            position,
            yaw: 0,
            scale: port::shell_scale(row),
            delay: 0.,
            elapsed: age,
            damage_flags: 0,
        },
        0,
        hde_delay,
        row.1,
    );
}

// Mode 8 carries the original heading into the next collision pass,
// even if the clip ended. After opening, GU owns the animated contact.
struct BodyStart {
    row: u16,
    heading: u16,
    age: f32,
    pose: Option<(f32, f32)>,
}

impl BodyStart {
    fn advance(&mut self, ctx: &mut MonsterContext<'_>, delta: f32) -> bool {
        self.age += delta;
        if ctx.entering_action() {
            self.pose = None;
        } else if let Some((birth, speed)) = self.pose {
            self.age = self
                .age
                .max((ctx.character().motion_sample() - birth) / speed);
        }
        if self.age < 2. {
            return true;
        }
        ctx.spawn_attached_attack_at_heading(self.row, self.age, self.heading);
        false
    }
}

pub(super) fn queue_body(ctx: &mut MonsterContext<'_>, row: u16, birth: f32, speed: f32, age: f32) {
    if age >= 2. {
        ctx.spawn_attached_attack(row, age);
    } else {
        let start = BodyStart {
            row,
            heading: ctx.yaw(),
            age,
            pose: Some((birth, speed)),
        };
        state(ctx, |s| s.attached.push(start));
    }
}

pub(super) fn advance_strikes(ctx: &mut MonsterContext<'_>) {
    // Do not refresh state here: thunderbugs must retire the old area's
    // contacts and particles before it is replaced.
    let Some(i) = ctx.roster_slot() else { return };
    let Some((mut strikes, mut attached)) = ACTORS.with(|actors| {
        let s = actors[i].as_mut()?;
        if s.actor != ctx.actor_address()
            || s.spawn != ctx.spawn()
            || s.area != ctx.character().area()
            || ctx.health().0 == 0
        {
            s.strikes.clear();
            s.attached.clear();
        }
        (!s.strikes.is_empty() || !s.attached.is_empty()).then(|| {
            (
                core::mem::take(&mut s.strikes),
                core::mem::take(&mut s.attached),
            )
        })
    }) else {
        return;
    };
    let delta = mhgu_sdk::combat::collision::scene_frames();
    strikes.retain_mut(|strike| {
        // 81B44E8C gives the wave mode 4. The accompanying SDT 13
        // flash has mode 8 and survives the same transition.
        if ctx.entering_action() && strike.attack.row == port::ATTACK_POUNCE_WAVE.0 {
            strike.expires = 0.;
        }
        strike.advance(ctx, delta)
    });
    attached.retain_mut(|hit| hit.advance(ctx, delta));
    state(ctx, |s| {
        s.strikes = strikes;
        s.attached = attached;
    });
}

// A fractional high-water mark shared by body and detached strikes. Preserve
// it on AI handoff and reset only on a new playback, even of the same clip.
pub(super) fn previous_sample(
    ctx: &MonsterContext<'_>,
    clip: u16,
    now: f32,
    entering: bool,
) -> Option<f32> {
    state(ctx, |s| {
        let previous = s
            .attack_sample
            .filter(|&(id, _)| !entering && id == clip)
            .map_or(-1., |(_, last)| last);
        s.attack_sample = Some((clip, previous.max(now)));
        previous
    })
}

// These clip callbacks use 81733142 and can cross a marker between
// integer samples. The 1x air chain keeps its interleaved movement order.
// Clip 19's EMD markers are exact multiples of the 2.5-frame step.
pub(super) fn strike_frames(clip: u16) -> &'static [u32] {
    match clip {
        22 => &[22],
        128 | 149 => &[4],
        130 | 165 => &[58],
        155 => &[84],
        168 => &[76],
        172 | 181 => &[110],
        175 => &[92],
        178 => &[278],
        179 | 180 => &[102],
        190 => &[38],
        199 => &[110, 206],
        _ => &[],
    }
}

pub fn marker(ctx: &mut MonsterContext<'_>, clip: u16, frame: u32, late: f32) {
    detached::marker(ctx, clip, frame, late);
    if clip == 156 {
        crate::turn::clip_motion(ctx, clip, frame);
    }
    thunderbugs::marker(ctx, clip, frame, late);
    if late < 2. {
        visuals(ctx, clip, frame);
        crate::sound::pose(
            ctx,
            clip,
            frame,
            with_tracking(ctx, |s| s.synced.charge.special).unwrap_or(false),
        );
    }
    if clip == 177 && frame == 314 {
        // 81B45F38 reads the bit accepted by 81B41862, never live HP.
        let enable = state(ctx, |s| {
            (s.aim.synced.charge.flags & 2 != 0)
                .then(|| !core::mem::replace(&mut s.aim.synced.charge.special, true))
        })
        .flatten();
        if let Some(first) = enable {
            if first {
                ctx.select_alternate_zones(7, true);
            }
            // 81B45F54 creates SDT 37 before the shell pass on this tick.
            let cooldown = guard_airspace(ctx);
            state(ctx, |s| s.guard_clocks.push(cooldown));
        }
    }
    // Each event owns its serial, clock and world position. A skipped window
    // must not start a fresh hit several frames after the emitter stopped.
    let emit = |ctx: &mut MonsterContext<'_>, row: (u16, u32), position, multiplier: f32| {
        schedule(
            ctx,
            WorldAttack {
                row: row.0,
                yaw: 0,
                position,
                scale: multiplier * port::shell_scale(row),
                delay: 0.,
                elapsed: late,
                damage_flags: if matches!(
                    row,
                    port::ATTACK_AFTERSHOCK | port::ATTACK_POUNCE_FLASH | port::ATTACK_GROUND_BURST
                ) {
                    0x40
                } else {
                    0
                },
            },
            0,
            0.,
            row.1,
        );
    };
    let start = match clip {
        173 => Some(50),
        195 => Some(24),
        _ => None,
    };
    let burst = start.filter(|&start| (start..=start + 20).contains(&frame) && frame % 2 == 0);
    if burst.is_some() {
        if let Some(p) = joint_on_owner_ground(ctx, port::JOINT_9) {
            // 81B450E8 / 81B47694 use the owner's ground Y for both submissions.
            // The pose still has GU's model origin. Rebase it on the current
            // simulation position so each consumed marker gets its own step.
            delayed_strike(ctx, port::ATTACK_STEP_BURST, p, 0., late);
            if ctx.locally_owned()
                && let Some(target) = ctx.primary_target_position()
                && state(ctx, |s| {
                    if s.bursts_logged >= 44 {
                        return false;
                    }
                    s.bursts_logged += 1;
                    true
                }) == Some(true)
            {
                forge::log::prelude::info!(
                    "em057_11 burst clip={clip} frame={frame} center={p:?} target={target:?} late={late}",
                );
            }
            if late < 2. {
                fx_yaw(ctx, port::FX_1231_23, p, 1.5, ctx.yaw());
            }
        }
    }
    if start.is_some() && crate::turn::air_turn_frame(frame) {
        crate::turn::steer_air(ctx);
    }
    // 81B45362 / 81B478B6 advance after emission and steering.
    if burst.is_some_and(|start| frame < start + 20) {
        crate::turn::advance_lunge(ctx);
    }
    if matches!((clip, frame), (173, 146) | (195, 122)) {
        if let Some(mut p) = joint_on_owner_ground(ctx, port::JOINT_21) {
            // 81B45238 / 81B4778A store the same owner ground Y for the tail point.
            let yaw = ctx.yaw();
            let (sin, cos) = Angle::from_units(yaw).sin_cos();
            p[0] += 100. * cos;
            p[2] -= 100. * sin;
            state(ctx, |s| s.aftershock = Some(p));
            if late < 2. {
                fx(ctx, port::FX_1231_25, p, 1.);
            }
        }
    }
    if matches!((clip, frame), (173, 154) | (195, 128)) {
        if let Some(p) = state(ctx, |s| s.aftershock.take()).flatten() {
            emit(ctx, port::ATTACK_AFTERSHOCK, p, 5.75);
        }
    }
    // 81B46DD4 dispatches vtable+960 (clip 149). 81B44120 takes the
    // owner's ground Y at +708, keeping the X/Z sampled from bone 26.
    if matches!(clip, 128 | 149)
        && frame == 4
        && let Some(p) = joint_on_owner_ground(ctx, port::JOINT_26)
    {
        emit(ctx, port::ATTACK_GROUND_BURST, p, 10.);
        if late < 2. {
            fx(ctx, port::FX_1230_26, p, 1.);
        }
    }
    if clip == 168 && frame == 76 {
        // 81B44D98 uses the simulation root (+172) and applies the same
        // forward displacement to the landing visual and both SDT rows.
        let (sin, cos) = Angle::from_units(ctx.yaw()).sin_cos();
        let mut p = ctx.simulation_position();
        p[0] += 400. * sin;
        p[1] = ctx.ground_height();
        p[2] += 400. * cos;
        if late < 2. {
            fx(ctx, port::FX_1230_30, p, 1.);
        }
        emit(ctx, port::ATTACK_POUNCE_FLASH, p, 3.4);
        emit(ctx, port::ATTACK_POUNCE_WAVE, p, 1.);
    }
    if matches!(
        (clip, frame),
        (130 | 165, 58) | (179 | 180, 102) | (190, 38)
    ) {
        let joint = if matches!(clip, 130 | 179 | 190) {
            port::JOINT_16
        } else {
            port::JOINT_9
        };
        let position = if matches!(clip, 179 | 180) {
            // 81B4587C / 81B459AE read the owner's cached ground height.
            joint_on_owner_ground(ctx, joint)
        } else {
            joint_at_simulation_root(ctx, joint).map(|mut p| {
                // 81B43BFA / 81B44C80 / 81B4701E query below the actor,
                // then add the claw X/Z and clamp the resulting height to zero.
                p[1] = ctx
                    .character()
                    .floor_at(ctx.simulation_position())
                    .unwrap_or(0.)
                    .max(0.);
                p
            })
        };
        if let Some(p) = position {
            let special = with_tracking(ctx, |s| s.synced.charge.special).unwrap_or(false);
            if special || matches!(clip, 179 | 180 | 190) {
                delayed_strike(
                    ctx,
                    port::ATTACK_SPECIAL_BOLT,
                    p,
                    port::DELAY_SPECIAL_BOLT,
                    late,
                );
                if late < 2. {
                    fx(ctx, port::FX_1230_18, p, 1.);
                    fx(ctx, port::FX_1230_19, p, 1.);
                }
            } else {
                // SDT 11 re-probes at the claw (81E18E9E / 81E18ED4).
                // The initializer keeps the final height even below zero.
                let mut p = p;
                for _ in 0..2 {
                    p[1] = ctx.character().floor_at(p).unwrap_or(p[1]);
                }
                // 81E18E4A supplies two extra ticks outside the SDT row.
                delayed_strike(ctx, port::ATTACK_LIGHTNING, p, 0., late - 4.);
                if late < 2. {
                    fx(ctx, port::FX_1230_2, p, 1.);
                }
            }
        }
    }
    storm::marker(ctx, clip, frame, late);
    if matches!((clip, frame), (191, 286 | 360) | (192, 20)) {
        let mut p = ctx.simulation_position();
        p[1] = 500.;
        p[1] = ctx.character().floor_at(p).unwrap_or(ctx.ground_height());
        let (row, effect) = match (clip, frame) {
            (191, 286) => (port::ATTACK_RING_27, port::FX_1233_6),
            (191, 360) => (port::ATTACK_RING_28, port::FX_1233_6),
            _ => (port::ATTACK_RING_29, port::FX_1233_7),
        };
        emit(ctx, row, p, 1.);
        if late < 2. {
            fx(ctx, effect, p, 1.);
            thunderbugs::stationary(ctx, port::child_tracks(effect), p, late);
        }
    }
    if clip == 177 && frame == 314 {
        let p = ctx.simulation_position();
        delayed_strike(
            ctx,
            port::ATTACK_PHASE_SHOCK,
            p,
            port::DELAY_PHASE_SHOCK,
            late,
        );
        if late < 2. {
            fx(ctx, port::FX_1231_26, p, 1.);
            thunderbugs::stationary(ctx, port::CHILDREN_1231_26, p, late);
        }
    }
    if clip == 177 {
        crate::turn::phase_motion(ctx, frame);
    }
    if matches!(clip, 148 | 164 | 183 | 198) {
        crate::turn::clip_motion(ctx, clip, frame);
    }
}

pub fn update(ctx: &mut MonsterContext<'_>, clip: Option<u16>) {
    let delta = mhgu_sdk::combat::collision::scene_frames();
    if ctx.entering_action() {
        state(ctx, |s| s.aftershock = None);
    }
    let Some(active_frames) = state(ctx, |s| {
        s.active_frames = s.active_frames.saturating_add(1);
        s.active_frames
    }) else {
        return;
    };
    aura(ctx, clip, delta);
    let Some((mut storm, mut fans, mut guards, mut pulses)) = state(ctx, |s| {
        let detected = ctx.detected_hunters();
        if !s.logged_combat_clip && detected != s.detected {
            forge::log::prelude::info!(
                "em057_11 detected hunters: {detected:#x} area={}",
                ctx.character().area()
            );
            s.detected = detected;
        }
        if ctx.emc_table() == 1
            && !s.logged_combat_clip
            && let Some(clip) = clip
        {
            forge::log::prelude::info!("em057_11 combat macro={} clip={clip}", ctx.emc_state());
            s.logged_combat_clip = true;
        }
        (
            core::mem::take(&mut s.storm),
            core::mem::take(&mut s.fans),
            core::mem::take(&mut s.guard_clocks),
            core::mem::take(&mut s.pulses),
        )
    }) else {
        return;
    };
    if matches!(active_frames, 1 | 60 | 180) {
        let current = ctx.current_action();
        forge::log::prelude::info!(
            "em057_11 frame={active_frames} owner={} action={}:{} emc={}:{} clip={clip:?} sample={}",
            ctx.locally_owned(),
            current.group,
            current.slot,
            ctx.emc_table(),
            ctx.emc_state(),
            ctx.character().motion_sample()
        );
    }
    if !storm.update(ctx, clip, delta) {
        return;
    }
    fans.retain_mut(|fan| fan.advance(ctx, delta));
    pulses.retain_mut(|(pos, age)| {
        let previous = *age;
        *age += delta;
        if *age < 20. && (*age / 8.) as u32 > (previous / 8.) as u32 {
            fx(ctx, port::FX_1231_7, *pos, 1.);
        }
        *age < 20.
    });
    state(ctx, |s| s.pulses = pulses);
    for cool in &mut guards {
        *cool = (*cool - delta).max(0.);
        if *cool == 0. {
            *cool = guard_airspace(ctx);
        }
    }
    state(ctx, |s| {
        s.storm = storm;
        s.fans = fans;
        s.guard_clocks = guards;
    });
}

// 81E1A2B6 tests all local recipients before starting the cooldown.
fn guard_airspace(ctx: &mut MonsterContext<'_>) -> f32 {
    if ctx.current_action().group == 10 {
        return 0.;
    }
    let Some(origin) = ctx.character().joint_position(port::JOINT_4 as u16) else {
        return 0.;
    };
    let mut cooldown = 0.;
    for p in ctx.airborne_hunters().into_iter().flatten() {
        let d: f32 = (0..3)
            .map(|i| (p[i] - origin[i]) * (p[i] - origin[i]))
            .sum();
        if d <= GUARD_RANGE * GUARD_RANGE {
            // 81DBAEAA first visits the SDT 38 child the following tick.
            delayed_strike(ctx, port::ATTACK_PUNISH, p, 0., -2.);
            fx(ctx, port::FX_1231_7, origin, 1.);
            cooldown = 60.;
            state(ctx, |s| s.pulses.push((p, 0.)));
        }
    }
    cooldown
}
