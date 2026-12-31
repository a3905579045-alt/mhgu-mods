//! Detached fan waves, the sustained dome and its falling bolts.
use super::{OwnedEffect, fx, fx_yaw, port, state};
use alloc::vec::Vec;
use mhgu_sdk::{
    geometry::Angle,
    monster::{context::MonsterContext, world::WorldAttack},
    particle::Anchor,
};

const DROP: port::ActionRow = port::EMD[192];
pub(super) const DROP_FRAME: u32 = DROP.shorts[0] as u32;
const FAN: port::ActionRow = port::EMD[199];

#[derive(Clone, Copy)]
pub(super) struct Fan {
    origin: [f32; 3],
    yaw: u16,
    second: bool,
    age: f32,
    next: u32,
}
impl Fan {
    pub(super) fn advance(&mut self, ctx: &mut MonsterContext<'_>, delta: f32) -> bool {
        self.age += delta;
        let fan = *self;
        let [spacing, first_life, second_life, _] = FAN.floats;
        let [rays, interval, _, arc] = FAN.shorts;
        let interval = interval.max(1) as u32;
        let life = if fan.second { second_life } else { first_life } as u32;
        let effective = life.saturating_sub(1);
        let total = effective / interval;
        let first_age = 2 * (effective % interval);
        let end = if fan.age < first_age as f32 {
            0
        } else {
            ((fan.age as u32 - first_age) / (2 * interval) + 1).min(total)
        };
        self.next = end;
        let rays = rays.max(2);
        // 81E19D50 rounds the half-angle and step independently, then
        // accumulates the step in the engine's 16-bit angle units.
        let arc = arc.max(1);
        let units = |degrees: i16| (i32::from(degrees) * 65536 + 180) / 360;
        let start = Angle::from_units(fan.yaw).offset(-units(arc / 2));
        let stride = units(arc / (rays - 1));
        let (row, delay, route, step) = if fan.second {
            (
                port::ATTACK_FAN_35,
                port::DELAY_FAN_35,
                port::FX_1233_14,
                2.,
            )
        } else {
            (
                port::ATTACK_FAN_33,
                port::DELAY_FAN_33,
                port::FX_1233_13,
                1.,
            )
        };
        for wave in fan.next..end {
            let fire_age = first_age + 2 * wave * interval;
            let late = fan.age - fire_age as f32;
            // 81DBAEAA visits the new SDT 33/35 on the next tick.
            if late >= 2. + delay + 2. * row.1 as f32 {
                continue;
            }
            for ray in 0..rays {
                let angle = start.offset(i32::from(ray) * stride);
                let (sin, cos) = angle.sin_cos();
                let distance = spacing * step * wave as f32;
                let mut p = [
                    fan.origin[0] + distance * sin,
                    1000.,
                    fan.origin[2] + distance * cos,
                ];
                if let Some(floor) = ctx.character().floor_at(p) {
                    p[1] = floor;
                    super::delayed_strike(ctx, row, p, delay, late - 2.);
                    if late < 2. {
                        fx_yaw(ctx, route, p, 1., fan.yaw);
                        if fan.second {
                            crate::sound::one_of(ctx, [32, 33], p);
                            crate::sound::one_of(ctx, [37, 34], p);
                        } else {
                            crate::sound::one_of(ctx, [35, 36], p);
                        }
                    }
                }
            }
        }
        end < total
    }
}

#[derive(Default)]
pub(super) struct Storm {
    wall: Vec<u32>,
    wall_wait: Option<(f32, u16)>,
    dome: Option<(OwnedEffect, super::thunderbugs::Cloud)>,
    center: [f32; 3],
    drops: Vec<FallingBolt>,
}
struct FallingBolt {
    trail: OwnedEffect,
    position: [f32; 3],
    speed: f32,
    wait: u32,
    activation: u32,
    remainder: f32,
    handle: Option<u32>,
}

fn ground(ctx: &MonsterContext<'_>, mut p: [f32; 3]) -> Option<[f32; 3]> {
    p[1] = ctx.character().floor_at(p)?;
    Some(p)
}
pub(super) fn marker(ctx: &mut MonsterContext<'_>, clip: u16, frame: u32, late: f32) {
    if clip == 199 && matches!(frame, 110 | 206) {
        // 81B479A2 uses actor+172, which can be ahead of the displayed root.
        let yaw = ctx.yaw();
        let p = crate::turn::offset(
            ctx.simulation_position(),
            Angle::from_units(yaw),
            FAN.floats[3],
        );
        let mut fan = Fan {
            origin: p,
            yaw,
            second: frame == 206,
            age: late,
            next: 0,
        };
        if fan.advance(ctx, 0.) {
            state(ctx, |s| s.fans.push(fan));
        }
    }
    if clip == 191 && frame == 70 {
        let [x, _, z] = ctx.simulation_position();
        let Some(center) = ground(ctx, [x, 500., z]) else {
            return;
        };
        // 81E17F8C copies actor +160 to shell +44. 81E18212 replaces only
        // yaw, so both SDT 26 capsules retain the pitch at wall creation.
        let pitch = ctx.pitch();
        let dome = (late < 2. && ctx.in_active_area()).then(|| {
            let (parent, _) = OwnedEffect::emit(
                port::FX_1233_0,
                Anchor::ScaledWorld {
                    position: center,
                    angles: [0; 3],
                    scale: 1.,
                },
            );
            let mut cloud = super::thunderbugs::Cloud::new(center, port::CHILDREN_1233_0, false);
            cloud.advance(ctx, late);
            (parent, cloud)
        });
        let Some(mut storm) = state(ctx, |s| core::mem::take(&mut s.storm)) else {
            return;
        };
        storm.clear_wall(ctx);
        storm.dome = dome;
        storm.center = center;
        storm.wall_wait = Some((port::DELAY_WALL + 2., pitch));
        storm.advance_wall(ctx, late);
        state(ctx, |s| s.storm = storm);
    }
    if clip == 192 && frame == 20 {
        // update() normally retired the wall before this marker.
        // Also cover a late entry directly on the release pose.
        if let Some(mut storm) = state(ctx, |s| core::mem::take(&mut s.storm)) {
            storm.clear_wall(ctx);
            state(ctx, |s| s.storm = storm);
        }
    }
    if clip == 192 && frame == DROP_FRAME {
        let origin = ctx.simulation_position();
        let yaw = ctx.yaw();
        let mut drops = Vec::new();
        for (i, (radius, delay)) in port::PLACEMENT_STORM.into_iter().enumerate() {
            let angle = yaw.wrapping_add(((i * 65536 + 5) / 10) as u16);
            let (sin, cos) = Angle::from_units(angle).sin_cos();
            let Some(mut position) = ground(
                ctx,
                [
                    origin[0] + sin * radius as f32,
                    1000.,
                    origin[2] + cos * radius as f32,
                ],
            ) else {
                continue;
            };
            position[1] += DROP.floats[0];
            let mut drop = FallingBolt {
                trail: OwnedEffect::default(),
                position,
                speed: DROP.floats[1],
                wait: delay as u32,
                activation: delay as u32 + 1,
                remainder: 0.,
                handle: None,
            };
            // 81E1B136 dispatches 81E19116 on the creation tick.
            if drop.tick(ctx, late + 2.) {
                drop.trail = if ctx.in_active_area() {
                    OwnedEffect::emit_routes(
                        &port::FALLING_PARTICLES,
                        Anchor::ScaledWorld {
                            position: drop.position,
                            angles: [0, angle, 0],
                            scale: 1.,
                        },
                    )
                    .0
                } else {
                    OwnedEffect::default()
                };
                drops.push(drop);
            }
        }
        state(ctx, |s| s.storm.drops.extend(drops));
    }
}
impl FallingBolt {
    fn tick(&mut self, ctx: &mut MonsterContext<'_>, delta: f32) -> bool {
        self.remainder += delta;
        let ticks = (self.remainder / 2.) as u32;
        self.remainder -= 2. * ticks as f32;
        // 81E19116 copies the original wait into +104. The hit clock
        // sees it one tick later than the movement countdown.
        let active = ticks > self.activation;
        self.activation = self.activation.saturating_sub(ticks);
        for tick in 0..ticks {
            if self.wait > 0 {
                self.wait -= 1;
                // 81E19C36 integrates the first step as soon as the wait reaches zero.
                if self.wait > 0 {
                    continue;
                }
            }
            // 81E19C36 probes from the pre-step height. A downward step
            // can cross the surface used to place the SDT 31 impact.
            let floor = ctx
                .character()
                .floor_at(self.position)
                .unwrap_or(ctx.ground_height());
            self.position[1] += self.speed;
            self.speed += DROP.floats[2];
            if self.position[1] <= floor {
                self.position[1] = floor;
                if let Some(id) = self.handle {
                    ctx.cancel_world_attack(id);
                }
                let late = 2. * (ticks - tick - 1) as f32 + self.remainder;
                // 81E19C36 allocates a separate SDT 31 for the next tick.
                super::delayed_strike(ctx, port::ATTACK_IMPACT, self.position, 0., late - 2.);
                if late < 2. {
                    fx(ctx, port::FX_1233_10, self.position, 1.);
                    crate::sound::one_of(ctx, [32, 33], self.position);
                    crate::sound::one_of(ctx, [35, 36], self.position);
                }
                return false;
            }
        }
        if !ctx.in_active_area() {
            self.trail = OwnedEffect::default();
        } else {
            self.trail.move_to(self.position, None);
        }
        if let Some(id) = self.handle {
            ctx.sustain_world_attack(id, self.position);
        } else if active {
            self.handle = ctx.spawn_world_attack(&WorldAttack {
                row: port::ATTACK_FALLING.0,
                yaw: 0,
                position: self.position,
                scale: port::shell_scale(port::ATTACK_FALLING),
                delay: 0.,
                elapsed: 0.,
                damage_flags: 0,
            });
        }
        true
    }
}
impl Storm {
    fn clear_wall(&mut self, ctx: &MonsterContext<'_>) {
        self.dome = None;
        self.wall_wait = None;
        for id in self.wall.drain(..) {
            ctx.cancel_world_attack(id);
        }
    }

    fn advance_wall(&mut self, ctx: &mut MonsterContext<'_>, delta: f32) {
        let Some((wait, pitch)) = self.wall_wait else {
            return;
        };
        if wait > delta {
            self.wall_wait = Some((wait - delta, pitch));
            return;
        }
        self.wall_wait = None;
        for i in 0..36 {
            let yaw = ((i * 65536 + 18) / 36) as u16;
            let wall = WorldAttack {
                row: port::ATTACK_WALL.0,
                yaw,
                position: self.center,
                scale: port::shell_scale(port::ATTACK_WALL),
                delay: 0.,
                elapsed: port::DELAY_WALL,
                damage_flags: 0,
            };
            if let Some(id) = ctx.spawn_world_attack_with_pitch(&wall, pitch) {
                self.wall.push(id);
            }
        }
    }

    pub(super) fn update(
        &mut self,
        ctx: &mut MonsterContext<'_>,
        clip: Option<u16>,
        delta: f32,
    ) -> bool {
        if ctx.health().0 == 0 {
            for id in self
                .wall
                .drain(..)
                .chain(self.drops.drain(..).filter_map(|d| d.handle))
            {
                ctx.cancel_world_attack(id);
            }
            return false;
        }
        let keep_wall = clip == Some(191)
            || (clip == Some(192)
                && (ctx.entering_action() || ctx.character().motion_sample() < 20.));
        if keep_wall {
            if !ctx.in_active_area() {
                self.dome = None;
            } else if let Some((_, cloud)) = &mut self.dome {
                cloud.advance(ctx, delta);
            }
            self.advance_wall(ctx, delta);
            for &id in &self.wall {
                ctx.sustain_world_attack(id, self.center);
            }
        } else {
            self.clear_wall(ctx);
        }
        self.drops.retain_mut(|d| d.tick(ctx, delta));
        true
    }
}
