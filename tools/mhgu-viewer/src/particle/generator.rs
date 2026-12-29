//! Shared EFL emitter clock and per-particle channels. See GU A9958C (birth), A9A280 (tick),
//! AEB390 (emitter transform) and the model writers in mhgu-resource and
//! mhfz-resource. All integration is offline, never on the viewer's clock.
use super::curves::{Curve, Uv, range, rgba};
use super::{Atlas, Blocks, Effect, Key, Layer, Periods, Reference, half, number, path, word};
use anyhow::{Result, ensure};
use glam::{EulerRot, Mat3, Quat, Vec3};

fn vector(block: &[u8], offset: usize) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|i| number(block, offset + 4 * i)))
}

fn ranges(block: &[u8], offset: usize) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|i| range(block, offset + 8 * i)))
}

// 321694 uses extrinsic rotations. Return XYZ components in the same
// convention (apply X, then Y, then Z) even for other authored orders.
fn rotation(order: u8, v: Vec3) -> Quat {
    let x = Quat::from_rotation_x(v.x);
    let y = Quat::from_rotation_y(v.y);
    let z = Quat::from_rotation_z(v.z);
    match order {
        1 => y * z * x,
        2 => z * x * y,
        3 => x * z * y,
        4 => y * x * z,
        5 => x * y * z,
        _ => z * y * x,
    }
}

fn xyz(basis: Quat, order: u8, angles: Vec3, previous: Option<&Key>) -> [f32; 3] {
    if order == 0 && basis == Quat::IDENTITY {
        return angles.to_array();
    }
    euler(basis * rotation(order, angles), previous)
}

fn euler(q: Quat, previous: Option<&Key>) -> [f32; 3] {
    let (z, y, x) = q.to_euler(EulerRot::ZYX);
    let mut value = [x, y, z];
    // Avoid full turns when equivalent angles straddle the atan2 cut.
    if let Some(key) = previous {
        for (v, last) in value.iter_mut().zip(key.rotation) {
            *v += ((last - *v) / std::f32::consts::TAU).round() * std::f32::consts::TAU;
        }
    }
    value
}

// GU AEB390 initializes +110 as Euler velocity controls. AEBA88 advances
// them, and AEBCE0 gives explicit S/T/R curves precedence over those defaults.
struct Joint {
    scale: Curve<3>,
    translation: Curve<3>,
    angles: Curve<3>,
    default_scale: Vec3,
    offset: Vec3,
    basis: Quat,
    order: u8,
    euler: Vec3,
    spin: Vec3,
    damping: f32,
}

impl Joint {
    fn read(j: &[u8], effect: &mut Effect) -> Self {
        let mut joint = Self {
            scale: Curve::field(j, 104, 112, effect),
            translation: Curve::field(j, 106, 112, effect),
            angles: Curve::field(j, 108, 112, effect),
            default_scale: ranges(j, 8),
            offset: vector(j, 32),
            basis: Quat::IDENTITY,
            order: j[1] & 15,
            euler: Vec3::ZERO,
            spin: Vec3::ZERO,
            damping: 1.,
        };
        let at = usize::from(half(j, 110));
        if at != 0 && !joint.angles.active() {
            if let Some(b) = j.get(at..at + 56).filter(|_| at >= 112) {
                joint.euler = ranges(b, 0);
                joint.spin = ranges(b, 24);
                joint.damping = number(b, 48);
                return joint;
            }
            effect.warn("Ignored invalid EFL joint spin block");
        }
        let q = Quat::from_xyzw(number(j, 48), number(j, 52), number(j, 56), number(j, 60));
        if q.length_squared().is_finite() && q.length_squared() > 1e-10 {
            joint.basis = q.normalize();
        } else if !joint.angles.active() {
            effect.warn("Invalid EFL joint rotation, using identity");
        }
        joint
    }

    fn sample(&mut self, age: u32) -> (Vec3, Quat, Vec3) {
        let scale = self.scale.at(age, self.default_scale.to_array()).into();
        let position = self.translation.at(age, self.offset.to_array()).into();
        let q = if self.angles.active() || self.euler != Vec3::ZERO {
            rotation(
                self.order,
                self.angles.at(age, self.euler.to_array()).into(),
            )
        } else {
            self.basis
        };
        self.euler += self.spin;
        self.spin *= self.damping;
        (position, q, scale)
    }
}

#[derive(Default)]
struct Travel {
    direction: Curve<3>,
    speed: Curve<1>,
    axis: Vec3,
    angles: Vec3,
    velocity: f32,
    damping: f32,
    gravity: f32,
}

impl Travel {
    fn read(blocks: &Blocks<'_>, row: &[u8], effect: &mut Effect) -> Self {
        match row[12] {
            0 => return Self::default(),
            1 | 2 => (),
            _ => {
                effect.warn("Unsupported EFL travel, using the emitter position");
                return Self::default();
            }
        }
        let Ok(b) = blocks.get((word(row, 12) >> 8) as usize, 80) else {
            effect.warn("Ignored incomplete EFL travel block");
            return Self::default();
        };
        // 9BD8E0 chooses signed X/Y/Z before A64DD8 integrates velocity.
        let axis = match b[5] & 15 {
            0 => Vec3::X,
            1 => Vec3::NEG_X,
            2 => Vec3::Y,
            3 => Vec3::NEG_Y,
            5 => Vec3::NEG_Z,
            _ => Vec3::Z,
        };
        Self {
            direction: Curve::field(b, 56, 80, effect),
            speed: Curve::field(b, 58, 80, effect),
            axis,
            angles: ranges(b, 16),
            velocity: range(b, 40),
            damping: if row[12] == 2 { number(b, 64) } else { 1. },
            gravity: range(b, 48),
        }
    }

    fn step(&mut self, age: u32) -> Vec3 {
        let angles = self.direction.at(age, self.angles.to_array());
        let speed = self.speed.at(age, [self.velocity])[0];
        self.velocity *= self.damping;
        rotation(0, angles.into()) * self.axis * speed - Vec3::Y * (age as f32 * self.gravity)
    }
}

// AED7E0 stores fade-in, hold and fade-out as (frames, random span).
fn frames(block: &[u8], at: usize) -> u32 {
    u32::from(half(block, at)) + u32::from(half(block, at + 2)) / 2
}

/// A9C558 and AA0CDC pass two independent half-extents and the local
/// plane axes to 9B6B10. Unlike a type 0 billboard the EAN contributes
/// only UVs here. Its pixel resolution does not control the world size.
struct Plane {
    extents: [Curve<1>; 2],
    axes: Quat,
    center: Vec3,
    corner_scale: f32,
    quarter_turn: bool,
}

impl Plane {
    fn read(m: &[u8], effect: &mut Effect) -> Result<Self> {
        let (x, y) = match m[416] & 15 {
            0 => (Vec3::Y, Vec3::Z),
            1 => (Vec3::NEG_Y, Vec3::Z),
            2 => (Vec3::NEG_X, Vec3::Z),
            3 => (Vec3::X, Vec3::Z),
            4 | 6 => (Vec3::X, Vec3::Y),
            5 => (Vec3::NEG_X, Vec3::Y),
            _ => anyhow::bail!("unknown quad axis"),
        };
        let center = match m[418] & 15 {
            0 => Vec3::ZERO,
            1 => Vec3::new(1., -1., 0.),
            2 => Vec3::new(-1., -1., 0.),
            3 => Vec3::new(1., 1., 0.),
            4 => Vec3::new(-1., 1., 0.),
            5 => Vec3::NEG_Y,
            6 => Vec3::Y,
            7 => Vec3::X,
            8 => Vec3::NEG_X,
            _ => {
                effect.warn("Nonstandard EFL quad pivot approximated at center");
                Vec3::ZERO
            }
        };
        if m[417] & 15 != 6 {
            effect.warn("Velocity-oriented quad uses its local axes");
        }
        let corner_scale = number(m, 480);
        if [484, 488, 492]
            .iter()
            .any(|&at| number(m, at) != corner_scale)
        {
            effect.warn("Nonuniform corner deformation approximated by a rectangular quad");
        }
        if word(m, 424) != 0 {
            effect.warn("Secondary quad UV animation omitted");
        }
        Ok(Self {
            extents: std::array::from_fn(|i| {
                Curve::offset(m, word(m, 432 + i * 4) as usize, 496, effect)
            }),
            axes: Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y))),
            center,
            corner_scale,
            quarter_turn: half(m, 80) & 0x1000 != 0,
        })
    }

    fn pose(
        &self,
        age: u32,
        basis: Quat,
        scale: Vec3,
        factor: Vec3,
        position: Vec3,
        previous: Option<&Key>,
    ) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let mut axes = basis * self.axes;
        let mut half_size = Vec3::new(
            self.extents[0].at(age, [scale.x])[0].max(0.),
            self.extents[1].at(age, [scale.y])[0].max(0.),
            0.5,
        ) * self.corner_scale
            * factor;
        let center = position + axes * (half_size * self.center);
        if self.quarter_turn {
            axes *= Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
            std::mem::swap(&mut half_size.x, &mut half_size.y);
        }
        (
            center.to_array(),
            euler(axes, previous),
            (2. * half_size).to_array(),
        )
    }
}

pub(super) fn layer(
    blocks: &Blocks<'_>,
    row: &[u8],
    common: &[u8],
    reference: Option<&Reference>,
    effect: &mut Effect,
    remaining: usize,
) -> Result<Layer> {
    let model = row[4] == 5;
    let min = match row[4] {
        0 => 416,
        2 => 496,
        _ => 320,
    };
    let m = blocks.get((word(row, 4) >> 8) as usize, min)?;
    let (name, texture, animation) = if model {
        let name = path(&m[80..144])?;
        ensure!(!name.is_empty(), "empty MOD name");
        (name, None, None)
    } else {
        let tex = path(&m[112..176])?;
        let ean = path(&m[304..368])?;
        ensure!(
            !tex.is_empty() && !ean.is_empty(),
            "missing sprite TEX or EAN path"
        );
        (String::new(), Some(tex), Some(ean))
    };
    let j = blocks.joint(row[0])?;
    let flags = if model { word(m, 256) } else { 0 };
    let plane = (row[4] == 2).then(|| Plane::read(m, effect)).transpose()?;
    let order = if plane.is_some() {
        m[416] >> 4
    } else {
        (flags & 15) as u8
    };
    let facing = if model {
        ((flags >> 8) & 15) as u8
    } else {
        u8::from(row[4] == 0)
    };
    let blend = match m[3] {
        0 => "add",
        1 => "alpha",
        6 => "subtract",
        _ => {
            effect.warn("Unknown EFL blend, using alpha");
            "alpha"
        }
    };
    // A7D870 / A7DE94 share color and scalar size with MOD, but +304
    // is an EAN path. Sprite rotation is about the camera's forward axis.
    let (rot, scl, mut uv) = if model {
        (
            Curve::<3>::field(m, 304, min, effect),
            Curve::<3>::field(m, 306, min, effect),
            Uv::read(m, effect),
        )
    } else if plane.is_some() {
        (
            Curve::<3>::offset(m, word(m, 428) as usize, min, effect),
            Curve::default(),
            Uv::default(),
        )
    } else {
        Default::default()
    };
    let roll = if row[4] != 0 {
        Curve::default()
    } else {
        Curve::<1>::offset(m, word(m, 408) as usize, min, effect)
    };
    let size = Curve::<1>::field(m, 58, min, effect);
    let color = Curve::color(m, min, effect);
    let mut travel = Travel::read(blocks, row, effect);
    let life = blocks.get((word(row, 8) >> 8) as usize, 16);
    let [fade_in, hold, fade_out] = match life {
        Ok(b) => [frames(b, 0), frames(b, 4), frames(b, 8)],
        Err(_) => {
            effect.warn("No fixed EFL lifetime, previewing the curve span or one second");
            let end = rot
                .end()
                .max(roll.end())
                .max(scl.end())
                .max(color.end())
                .max(size.end());
            [
                0,
                if end == 0 {
                    effect.fps.ceil() as u32
                } else {
                    end
                },
                0,
            ]
        }
    };
    let lifetime = (fade_in + hold + fade_out).max(1);
    let mut joint = Joint::read(j, effect);
    let mut position = Vec3::ZERO;
    let (mut angles, mut spin, mut scale, mut growth) = if model {
        (
            ranges(m, 208),
            ranges(m, 232),
            ranges(m, 144),
            ranges(m, 168),
        )
    } else if plane.is_some() {
        (
            ranges(m, 368),
            ranges(m, 392),
            Vec3::new(range(m, 448), range(m, 456), 1.),
            Vec3::new(range(m, 464), range(m, 472), 0.),
        )
    } else {
        if half(m, 80) & 0x1000 != 0 {
            effect.warn("Special billboard UV layout approximated by its EAN rectangle");
        }
        if range(m, 384) != 1. || range(m, 392) != 0. {
            effect.warn("Special sprite vertex stretching omitted");
        }
        (
            Vec3::Z * range(m, 368),
            Vec3::Z * range(m, 376),
            Vec3::ONE,
            Vec3::ZERO,
        )
    };
    let mut scalar = range(m, 40);
    let mut increment = range(m, 48);
    let tint = rgba(&m[72..80], false);
    // Frontier auras can last 65,535 frames. If only linear or periodic
    // channels remain, store the initial animation and its trailing endpoints.
    // Never skip ticks needed to integrate velocity, spin or acceleration.
    let limit = 4096.min((remaining - 1) as u32);
    let mut last_tick = lifetime.min(limit);
    let mut duration = last_tick;
    let mut periods = None;
    let mut rotation_stop = None;
    if model
        && lifetime > limit
        && lifetime <= u16::MAX as u32
        && j[104..112] == [0; 8]
        && fade_in == 0
        && fade_out == 0
        && growth == Vec3::ZERO
        && spin == Vec3::ZERO
        && increment == 0.
        && !size.active()
        && rot.period() == 0
        && travel.gravity == 0.
        && travel.speed.period() == 0
        && travel.speed.at(lifetime, [travel.velocity])[0] == 0.
    {
        let mut end = scl
            .end()
            .max(color.end())
            .max(uv.end())
            .max(travel.speed.end())
            .max(1);
        if order != 0 || joint.basis != Quat::IDENTITY || !rot.linear_span() {
            end = end.max(rot.end());
        }
        let stop = (end < rot.end() && rot.end() < lifetime).then_some(rot.end());
        if end < limit.saturating_sub(u32::from(stop.is_some())) {
            rotation_stop = stop;
            last_tick = end;
            duration = lifetime;
            periods = Some(Periods {
                scale: scl.period(),
                color: color.period(),
                uv: uv.periods(),
            });
        }
    }
    if duration != lifetime {
        effect.warn("Long EFL lifetime clipped to preview key budget");
    }
    let tail = (last_tick < duration).then_some(duration);
    let ticks = (0..=last_tick).chain(rotation_stop).chain(tail);
    let mut keys = Vec::with_capacity(ticks.size_hint().0);
    for age in ticks {
        let (offset, basis, joint_scale) = joint.sample(age);
        let mut channels = color.at(age, tint);
        let opacity = if age < fade_in {
            (age + 1) as f32 / (fade_in + 1) as f32
        } else if age > fade_in + hold {
            (lifetime - age) as f32 / fade_out as f32
        } else {
            1.
        };
        // A9A280: the high nibble selects alpha (odd) or RGB (even).
        let fade = (opacity * 256.).floor() / 256.;
        match row[8] >> 4 {
            1 | 3 | 5 | 7 => channels[3] = channels[3].floor() * fade,
            2 | 4 | 6 | 8 => {
                for c in &mut channels[..3] {
                    *c = c.floor() * fade;
                }
            }
            _ => (),
        }
        let factor = joint_scale * size.at(age, [scalar])[0].max(0.);
        let origin = offset * joint_scale + basis * (position * joint_scale);
        let turns = rot.at(age, angles.to_array()).into();
        let (translation, rotation, dimensions) = if let Some(plane) = &plane {
            plane.pose(
                age,
                basis * rotation(order, turns),
                scale,
                factor,
                origin,
                keys.last(),
            )
        } else if model {
            (
                origin.to_array(),
                xyz(basis, order, turns, keys.last()),
                (Vec3::from_array(scl.at(age, scale.to_array())) * factor).to_array(),
            )
        } else {
            (
                origin.to_array(),
                [0., 0., roll.at(age, [angles.z])[0]],
                factor.to_array(),
            )
        };
        let key = Key {
            frame: age as f32,
            position: translation,
            rotation,
            scale: dimensions,
            color: channels.map(|c| c as u8),
            uv: uv.sample(age),
        };
        ensure!(
            key.position
                .iter()
                .chain(&key.rotation)
                .chain(&key.scale)
                .chain(&key.uv)
                .all(|x| x.is_finite()),
            "non-finite particle transform"
        );
        keys.push(key);
        position += travel.step(age);
        angles += spin;
        scale += growth;
        if plane.is_some() {
            spin *= number(m, 420);
        } else if !model {
            spin *= number(m, 400);
        } else if m[271] & 0x80 != 0 {
            growth *= vector(m, 192);
        }
        scalar += increment;
        increment *= number(m, 28);
    }

    let spread = if common.get(120) == Some(&1) {
        ranges(common, 96).abs()
    } else {
        Vec3::ZERO
    };
    ensure!(spread.is_finite(), "non-finite emitter spread");
    Ok(Layer {
        kind: row[4],
        texture,
        animation,
        atlas: if model {
            None
        } else {
            Some(Atlas::read(m, min, duration, effect)?)
        },
        model: name,
        joint: reference.and_then(|r| r.joint),
        start: frames(j, 100) as f32,
        duration: duration as f32,
        first_age: 1,
        blend: blend.to_owned(),
        billboard: facing != 0 || (model && &m[136..139] == b"FZF" && m[139] & 4 != 0),
        keys,
        emitter_joint: row[0],
        mask: word(common, 0),
        surface_mask: word(common, 4),
        group: ((flags >> 12) & 1023) as u16,
        group_range: (flags >> 22) as u16,
        facing,
        count: half(common, 72),
        repeats: half(common, 76),
        interval: (frames(common, 80) + frames(common, 84)).max(1) as f32,
        capacity: half(common, 12),
        spread: spread.to_array(),
        uv_step: uv.steps(),
        joint_mode: j[1] >> 4,
        periods,
    })
}
