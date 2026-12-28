use super::*;

// U runs with the current. The two ends of the cross-section can turn out
// of the screen independently of the path traced by the centre.
fn ribbon(n: u32, section: impl Fn(f32) -> (Vec3, Vec3)) -> Vec<(Vec3, Vec2)> {
    let mut strip = Vec::with_capacity(2 * (n as usize + 1));
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let (p, w) = section(u);
        strip.push((p - w, vec2(u, 0.0)));
        strip.push((p + w, vec2(u, 1.0)));
    }
    strip
}

fn band(d: f32, width: f32) -> f32 {
    (-(d / width).powi(2)).exp()
}

// Split the brush at its trailing end. A few broken bristles sit outside
// the translucent wash, with a tight white ridge on the advancing edge.
fn brush(u: f32, v: f32) -> [f32; 4] {
    let y = 2.0 * v - 1.0 + 0.09 * (11.0 * u).sin() + 0.03 * (27.0 * u).cos();
    let tip = smooth(u * 4.0) * smooth((1.0 - u) * 9.0);
    let grain = 0.5 + 0.5 * (81.0 * y + 4.0 * (9.0 * u + y).sin()).sin();
    let ridge = band(y - 0.16 * u, 0.11 + 0.04 * (14.0 * u).sin());
    let split = band(y + 0.16 + 0.47 * (1.0 - u).powi(2), 0.047)
        + band(y - 0.43 - 0.14 * (7.0 * u).cos(), 0.032);
    let shine = (ridge + split * 0.76).min(1.0);
    let wash = band(y, 0.48) * (0.14 + 0.25 * grain);
    [
        0.45 + 0.55 * shine,
        0.88 + 0.12 * shine,
        1.0,
        tip * (shine + wash).min(1.0),
    ]
}

pub(super) fn wind(fx: &mut Fx) {
    let quills = [-1.0, 0.0, 1.0].map(|lane| {
        ribbon(64, |u| {
            let a = 4.9 * (u - 1.0) - 0.38 * lane;
            let r = 59.0 + 13.0 * (PI * u).sin() + 6.0 * (2.0 * a).sin() + 7.0 * lane;
            let y = 76.0 * (u - 0.5) + 7.0 * (1.7 * a).sin() + 14.0 * lane * (PI * u).sin();
            let width = if lane == 0.0 { 12.0 } else { 3.5 };
            let w = Vec3::Y + radial(a) * (2.2 * a).cos() * 0.85;
            (
                radial(a) * r + Vec3::Y * y,
                w * width * (0.12 + (PI * u).sin()),
            )
        })
    });
    fx.mesh("quill", quills.into(), brush);
    fx.mesh(
        "slip",
        vec![ribbon(54, |u| {
            let a = 10.8 * u;
            let tail = (1.0 - u).powi(4);
            let p = radial(a) * (12.0 + 3.0 * u) + vec3(11.0 * tail, 26.0 * u, -98.0 * tail);
            (
                p,
                (Vec3::Y + radial(a) * 0.7) * (3.0 + 5.0 * (PI * u).sin()),
            )
        })],
        brush,
    );

    // 0–12 gather from the ground, 12–90 sustain, 90–114 lift clear on sheathing.
    for i in 0..3 {
        let k = i as f32;
        let keys = (0..=114)
            .step_by(3)
            .map(|f| {
                let t = f as f32;
                let rise = smooth((t - 1.5 * k) / 10.0);
                let out = smooth((t - 90.0) / 24.0);
                let beat = (t * 0.16 + k * 2.1).sin();
                let y = 12.0 + (33.0 + 43.0 * k + 7.0 * beat) * rise + 54.0 * out;
                let yaw = k * 2.25 + t * (0.158 - 0.014 * k) + 1.6 * rise + 1.8 * out;
                let r = 0.5 + (0.53 - 0.08 * k + 0.06 * beat) * rise + 0.68 * out;
                let scale = vec3(r, 0.2 + 0.69 * rise, r);
                let tint = [0x91edfc, 0xe1ffff, 0xbdfff4][i];
                key(
                    f,
                    Vec3::Y * y,
                    vec3(0.1 * beat, yaw, 0.0),
                    scale,
                    tint,
                    rise * (1.0 - out) * (0.69 + 0.12 * beat),
                )
            })
            .collect();
        fx.emit("风带", Root, "quill", Add, false, 0, keys);
    }

    // A tight wrist/ankle loop opens into a long wake in world -Z.
    for pass in 0..2 {
        let joints = [
            ("左腕气流", LeftHand),
            ("右腕气流", RightHand),
            ("左踝气流", LeftFoot),
            ("右踝气流", RightFoot),
        ];
        for (i, (group, joint)) in joints.into_iter().enumerate() {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let k = i as f32 * 1.7 + pass as f32 * PI;
            let keys = (0..=110)
                .step_by(5)
                .map(|f| {
                    let t = f as f32;
                    let beat = (t * 0.23 + k).sin();
                    let out = smooth((t - 90.0) / 20.0);
                    let open = smooth((t - i as f32) / 8.0);
                    let p = vec3(3.0 * beat, 4.0 + 5.0 * pass as f32, -58.0 * out);
                    let rot = vec3(0.08 * beat, -side * 0.29 + 0.19 * beat, 0.12 * side);
                    let r = 1.0 - pass as f32 * 0.32;
                    let scale = vec3(r, r, (0.24 + open * (0.86 + 0.32 * beat) + out) * r);
                    key(
                        f,
                        p,
                        rot,
                        scale,
                        0xb8fff9,
                        (0.68 + 0.16 * beat) * r * open * (1.0 - out),
                    )
                })
                .collect();
            fx.emit(group, joint, "slip", Add, false, 0, keys);
        }
    }

    // The long axis follows the tangent in 3D, including in side views.
    for i in 0..64 {
        let start = i * 98 / 64;
        let a = TAU * rand(i + 17);
        let h = 7.0 + 122.0 * rand(i + 140);
        let r = 50.0 + 40.0 * rand(i + 67);
        let keys = (0..=18)
            .step_by(3)
            .map(|f| {
                let u = f as f32 / 18.0;
                let angle = a + 2.7 * u;
                let p = radial(angle) * (r + u * 12.0) + Vec3::Y * (h + 51.0 * u);
                let size = vec3(2.8, 14.0 + 19.0 * u, 1.0);
                key(
                    f,
                    p,
                    vec3(1.31, angle + PI * 0.5, 0.0),
                    size,
                    0xc0fff7,
                    0.87 * (PI * u).sin().max(0.0),
                )
            })
            .collect();
        fx.emit("风迹", Root, "fleck", Add, false, start, keys);
    }
}

fn curve(points: &[Vec3], u: f32) -> Vec3 {
    let n = (points.len() - 1) / 3;
    let x = u.clamp(0.0, 1.0) * n as f32;
    let i = (x as usize).min(n - 1);
    let t = x - i as f32;
    let p = &points[3 * i..];
    p[0] * (1.0 - t).powi(3)
        + p[1] * (3.0 * t * (1.0 - t).powi(2))
        + p[2] * (3.0 * t * t * (1.0 - t))
        + p[3] * t.powi(3)
}

// Back of the collar, high crest, deep fold in front of the hip, upturned tip.
fn stream(side: f32, u: f32) -> Vec3 {
    let p = curve(
        &[
            vec3(12.0, 15.0, -16.0),
            vec3(51.0, 72.0, -46.0),
            vec3(106.0, 55.0, -43.0),
            vec3(91.0, 4.0, -9.0),
            vec3(79.0, -26.0, 14.0),
            vec3(39.0, -25.0, 17.0),
            vec3(56.0, -60.0, 28.0),
            vec3(73.0, -94.0, 36.0),
            vec3(131.0, -86.0, 6.0),
            vec3(106.0, -43.0, -16.0),
        ],
        u,
    );
    vec3(side * p.x, p.y + 6.0 * side * (8.0 * u).sin(), p.z)
}

fn water(u: f32, v: f32) -> [f32; 4] {
    let y = 2.0 * v - 1.0 + 0.07 * (27.0 * u).sin() + 0.03 * (53.0 * u).cos();
    let rim = band(y.abs() - 0.77, 0.06);
    let fold = band(y + 0.42 * (14.0 * u).cos(), 0.26);
    let ray = (30.0 * u + 3.0 * y + 2.3 * (16.0 * u + 3.0 * y).sin()).sin();
    let foam = band(ray + 0.7 * (11.0 * y + 7.0 * u).cos(), 0.23);
    let light = (0.84 * rim + 0.34 * fold + 0.51 * foam).min(1.0);
    let edge = smooth((0.87 - y.abs()) * 13.0) * smooth(9.0 * u) * smooth(12.0 * (1.0 - u));
    [
        0.08 + 0.92 * light,
        0.57 + 0.43 * light,
        0.9 + 0.1 * light,
        edge * (0.4 + 0.6 * light),
    ]
}

fn pearl(u: f32, v: f32) -> [f32; 4] {
    let p = vec2(u - 0.5, v - 0.5) * 2.25;
    let r = p.length();
    let rim = band(r - 0.83, 0.09);
    let glint = band(p.distance(vec2(-0.32, -0.44)), 0.23);
    let lens = band(r - 0.59, 0.19) * smooth(p.y * 1.7);
    let light = (0.74 * rim + glint + lens).min(1.0);
    [
        0.22 + 0.78 * light,
        0.74 + 0.26 * light,
        1.0,
        smooth(9.0 * (1.0 - r)) * (0.37 + 0.63 * light),
    ]
}

// Use the same moving cross-section for the cloth and the beads it sheds.
fn sleeve(side: f32, layer: f32, t: f32) -> (Vec3, f32, Vec3) {
    let wave = (0.105 * t + 1.4 * side - 0.84 * layer).sin();
    let grow = smooth((t - 3.0 * layer) / 14.0);
    let snap = smooth((t - 82.0) / 12.0);
    let pos = vec3(
        side * 37.0 * snap,
        6.0 * wave - 12.0 * layer - 31.0 * snap,
        -8.0 * layer,
    );
    let yaw = side * (0.08 - 0.24 * layer + 0.48 * snap) + 0.16 * wave;
    let r = 0.25 + grow * (0.75 - 0.19 * layer + 0.056 * wave);
    (
        pos,
        yaw,
        vec3(r, 0.2 + grow * (0.8 - 0.13 * layer) - 0.38 * snap, r),
    )
}

fn bead_pos(side: f32, u: f32, t: f32) -> Vec3 {
    let (pos, yaw, scale) = sleeve(side, 0.0, t);
    let p = stream(side, u) * scale;
    pos + radial(yaw + PI * 0.5) * p.x + Vec3::Y * p.y + radial(yaw) * p.z
}

pub(super) fn tempest(fx: &mut Fx) {
    fx.sprite("pearl", pearl);
    for (name, side) in [("west", -1.0), ("east", 1.0)] {
        let silk = ribbon(84, |u| {
            let d = stream(side, u + 0.003) - stream(side, u - 0.003);
            let normal = vec3(-d.y, d.x, 0.0).normalize_or_zero() * side;
            let twist = 1.22 * (10.0 * u - 1.0).sin();
            let width = (7.0 + 10.0 * (PI * u).sin()) * (1.0 - smooth((u - 0.8) * 5.0) * 0.89);
            (
                stream(side, u),
                (normal * twist.cos() + Vec3::Z * twist.sin()) * width,
            )
        });
        fx.mesh(name, vec![silk], water);
        for layer in [0.0, 1.0] {
            let keys = (0..=80)
                .step_by(4)
                .chain([82, 85, 89, 94])
                .map(|f| {
                    let t = f as f32;
                    let (p, yaw, scale) = sleeve(side, layer, t);
                    let hit = band(t - 82.0, 2.5);
                    let alpha = smooth((t - 3.0 * layer) / 12.0) * smooth((94.0 - t) / 12.0);
                    let tint = if f == 82 { 0xffefbe } else { 0xe9fffd };
                    key(
                        f,
                        p,
                        Vec3::Y * yaw,
                        scale,
                        tint,
                        alpha * (0.84 - 0.46 * layer + 0.14 * hit),
                    )
                })
                .collect();
            let blend = if layer == 0.0 { Alpha } else { Add };
            fx.emit("水衣", Chest, name, blend, false, 0, keys);
        }

        for i in 0..19 {
            let seed = i + if side > 0.0 { 61 } else { 3 };
            let start = 4 + i * 3;
            let u = 0.06 + 0.53 * rand(seed);
            let offset = radial(TAU * rand(seed + 47)) * 14.0;
            let size = 3.5 + 5.3 * rand(seed + 99);
            let keys = (0..=24)
                .step_by(3)
                .map(|f| {
                    let t = f as f32 / 24.0;
                    let p = bead_pos(side, u + 0.38 * t, (start + f) as f32) + offset;
                    card(
                        f,
                        p,
                        0.0,
                        Vec2::splat(size),
                        0xe9ffff,
                        smooth(6.0 * t) * smooth(4.0 * (1.0 - t)),
                    )
                })
                .collect();
            fx.emit("凝露", Chest, "pearl", Add, true, start, keys);
        }

        // Direct damage at 82. Break the full length of each sleeve into
        // parabolic sprays rather than launching a burst from the origin.
        for i in 0..36 {
            let seed = i + if side > 0.0 { 232 } else { 174 };
            let u = (i as f32 + rand(seed)) / 36.0;
            let p = bead_pos(side, u, 82.0);
            let life = 22 + ((p.y + 100.0) * 0.08) as u32;
            let drift = radial(2.5 * rand(seed + 110) - 1.0) * (36.0 + 58.0 * rand(seed + 73));
            let delta = vec3(drift.z * side, -114.0 - p.y, drift.x);
            let size = 3.0 + 7.5 * rand(seed + 201);
            let lift = 56.0 + 111.0 * rand(seed + 307);
            let keys = [0, 3, 8, 13, 18, life - 2, life].map(|f| {
                let t = f as f32 / life as f32;
                let point = p + delta * t + Vec3::Y * (lift * t * (1.0 - t));
                let whorl = vec2(0.8, 1.1 + 1.7 * t * t) * size * (1.0 - 0.45 * t);
                card(
                    f,
                    point,
                    side * (t - 0.7),
                    whorl,
                    0xd2fff7,
                    smooth((1.0 - t) * 3.0),
                )
            });
            fx.emit("水珠飞溅", Chest, "pearl", Add, true, 82, keys.into());
            if i % 6 == 2 {
                fx.emit(
                    "水珠飞溅",
                    Chest,
                    "spark",
                    Add,
                    true,
                    81,
                    vec![
                        card(0, p, -0.25, Vec2::splat(5.0), 0xffdc8e, 0.0),
                        card(2, p, 0.0, vec2(22.0, 39.0), 0xfff6ce, 0.95),
                        card(10, p + delta * 0.17, 0.46, Vec2::splat(2.0), 0xbdefff, 0.0),
                    ],
                );
            }
        }
    }

    for i in 0..32 {
        let start = i * 80 / 32;
        let dir = radial(TAU * rand(503 + i));
        let p = dir * (46.0 + 33.0 * rand(600 + i)) + Vec3::Y * (12.0 + 22.0 * rand(730 + i));
        let size = vec2(96.0, 54.0) * (0.8 + rand(866 + i) * 0.46);
        fx.emit(
            "云气",
            Root,
            "mist",
            Add,
            true,
            start,
            vec![
                card(0, p, -0.2, size * 0.4, 0x549bc9, 0.0),
                card(12, p + dir * 11.0, 0.0, size, 0x91dce8, 0.28),
                card(
                    38,
                    p + dir * 38.0 + Vec3::Y * 45.0,
                    0.41,
                    size * 1.26,
                    0xc9f6ff,
                    0.0,
                ),
            ],
        );
    }
}

// Warped, overlapping eddies break up both the smoke and the displaced outline.
fn eddy(mut p: Vec2) -> f32 {
    let mut value = 0.0;
    for weight in [0.54, 0.26, 0.13, 0.07] {
        let bend = (p.y + p.x.cos()).sin();
        value += weight * (p.x + 2.1 * bend).sin();
        p = vec2(1.76 * p.x + 1.22 * p.y, 1.76 * p.y - 1.22 * p.x) + Vec2::splat(bend);
    }
    value
}

// Freehand contours in centimetres. Separate the catching edges from the
// fainter seams, leaving gaps for the smoke to pass through.
fn line_distance(p: Vec2, paths: &[&[(i16, i16)]]) -> f32 {
    let mut d2 = 64.0_f32;
    for path in paths {
        for pair in path.windows(2) {
            let [(x, y), (xx, yy)] = [pair[0], pair[1]];
            let dy = p.y - p.y.clamp(y.min(yy) as f32, y.max(yy) as f32);
            if dy * dy > d2 {
                continue;
            }
            let v = vec2((xx - x) as f32, (yy - y) as f32);
            let q = p - vec2(x as f32, y as f32);
            let t = (q.dot(v) / v.length_squared()).clamp(0.0, 1.0);
            d2 = d2.min((q - v * t).length_squared());
        }
    }
    d2.sqrt()
}

const ECHO_SIZE: Vec2 = vec2(120.0, 192.0);
const ECHO_MID: f32 = 89.0;

fn shade(u: f32, v: f32) -> [f32; 4] {
    let fog = eddy(vec2(15.0 * u, 25.0 * v));
    let wisp = eddy(vec2(8.0 * u, 33.0 * v + fog));
    let p = vec2(u - 0.5, 0.5 - v) * ECHO_SIZE + vec2(0.72 * fog, ECHO_MID + 0.32 * wisp);
    let rim = line_distance(
        p,
        &[
            // Windblown fringe, mask and split standing collar.
            &[(0, 161), (-2, 165), (-1, 169), (-5, 172), (2, 172)],
            &[(2, 172), (6, 176), (12, 178), (18, 177), (22, 174)],
            &[(22, 174), (25, 171), (26, 166), (22, 169)],
            &[(22, 169), (21, 165), (24, 161), (23, 157), (19, 153)],
            &[(-9, 165), (2, 161), (14, 150), (23, 155)],
            &[(23, 155), (28, 161), (24, 150), (15, 142)],
            &[(-9, 165), (-7, 155), (-2, 150), (-15, 147)],
            // Upswept shoulder, plated sleeve and wide cuff on the trailing hand.
            &[(-2, 146), (-10, 140), (-20, 143), (-31, 153)],
            &[(-31, 153), (-26, 142), (-21, 136), (-15, 131)],
            &[(-20, 134), (-19, 127), (-23, 119), (-29, 116)],
            &[(-25, 116), (-32, 116), (-36, 107), (-45, 95)],
            &[(-45, 95), (-37, 90), (-23, 87), (-19, 104)],
            &[(-19, 104), (-20, 110), (-15, 114), (-6, 128)],
            &[(-38, 90), (-39, 83), (-37, 78), (-33, 77)],
            &[(-33, 77), (-32, 80), (-29, 83), (-29, 88)],
            // Breastplate and the far hand raised into the sidestep.
            &[(23, 148), (32, 139), (33, 133), (28, 124), (36, 118)],
            &[(36, 118), (38, 129), (43, 132), (52, 129)],
            &[(52, 129), (50, 118), (43, 104), (35, 101), (21, 111)],
            &[(42, 132), (42, 138), (46, 142), (52, 142), (54, 139)],
            &[(54, 139), (52, 135), (48, 133), (47, 131)],
            &[(24, 139), (25, 128), (21, 119), (16, 116)],
            &[(16, 116), (14, 105), (17, 101), (10, 97), (-8, 95)],
            &[(-9, 121), (-10, 110), (-16, 99), (-8, 95)],
            // Split skirt, bell-shaped trouser legs, pointed greaves.
            &[(-16, 99), (-25, 83), (-31, 65), (-19, 69)],
            &[(-19, 69), (-9, 79), (-5, 94)],
            &[(5, 96), (2, 72), (8, 55), (15, 68), (18, 83), (16, 99)],
            &[(17, 96), (28, 72), (33, 66), (34, 56), (30, 47)],
            &[(30, 47), (22, 43), (14, 51), (5, 60)],
            &[(29, 46), (31, 32), (28, 16), (31, 9), (43, 4)],
            &[(43, 4), (44, 1), (21, 0), (18, 4), (19, 13)],
            &[(19, 13), (14, 30), (15, 47)],
            &[(-1, 75), (-7, 54), (-17, 42), (-25, 42)],
            &[(-25, 42), (-30, 50), (-31, 57), (-27, 66)],
            &[(-26, 42), (-33, 35), (-35, 26), (-42, 12)],
            &[(-42, 12), (-41, 5), (-24, 1), (-19, 3), (-28, 11)],
            &[(-28, 11), (-25, 20), (-16, 32), (-16, 42)],
        ],
    );
    let seam = line_distance(
        p,
        &[
            &[(4, 166), (2, 162), (6, 161), (8, 164), (5, 165)],
            &[(2, 171), (8, 169), (12, 165), (10, 171)],
            &[(9, 175), (15, 171), (18, 166)],
            &[(15, 174), (21, 168)],
            &[(8, 161), (17, 163), (23, 161)],
            &[(7, 157), (15, 155), (22, 160)],
            &[(-6, 156), (4, 147), (15, 138), (24, 148)],
            &[(-17, 145), (-9, 144), (-4, 147), (5, 143)],
            &[(5, 143), (7, 135), (-4, 126), (-14, 128)],
            &[(-21, 138), (-11, 133), (-4, 134), (0, 139)],
            &[(-7, 142), (-10, 138), (-5, 135), (-7, 142)],
            &[(-20, 124), (-14, 119), (-9, 119)],
            &[(-32, 109), (-28, 113), (-20, 109)],
            &[(-39, 98), (-31, 94), (-24, 93), (-22, 100)],
            &[(-22, 100), (-29, 104), (-34, 100), (-30, 97)],
            &[(-31, 87), (-32, 83), (-36, 82)],
            &[(-36, 80), (-35, 84)],
            &[(1, 129), (10, 124), (17, 122), (24, 131)],
            &[(8, 131), (15, 126), (21, 133)],
            &[(-7, 115), (3, 110), (12, 110), (17, 114)],
            &[(11, 119), (8, 111), (7, 102)],
            &[(43, 135), (46, 138), (51, 137)],
            &[(48, 140), (53, 139)],
            &[(38, 125), (44, 123), (50, 125)],
            &[(28, 115), (36, 108), (45, 113)],
            &[(-14, 103), (-2, 100), (14, 103)],
            &[(-8, 94), (-18, 88), (-24, 72), (-15, 78)],
            &[(9, 94), (7, 76), (10, 66), (14, 80)],
            &[(20, 78), (28, 64), (26, 54), (20, 52)],
            &[(-25, 61), (-23, 51), (-17, 47), (-10, 55)],
            &[(-28, 39), (-23, 34), (-17, 38)],
            &[(15, 42), (24, 35), (30, 43)],
            &[(20, 32), (23, 20), (28, 26)],
            &[(-34, 27), (-31, 20), (-25, 26)],
            &[(20, 11), (28, 8), (32, 4)],
        ],
    );

    let bright = smooth(0.65 + 0.52 * wisp + 0.24 * fog + 0.09 * smooth(p.y / 140.0));
    let thread = (band(rim, 0.60) + 0.65 * band(seam, 0.45)).min(1.0) * bright;
    let halo = band(rim, 3.1) + 0.5 * band(seam, 1.6);
    let margin = u.min(1.0 - u).min(v.min(1.0 - v));
    let vapor = band(p.x - 0.12 * (p.y - 102.0) + 7.0 * fog, 25.0)
        * band(p.y - 104.0, 65.0)
        * smooth(0.42 + fog - 0.42 * wisp)
        * smooth(12.0 * margin);
    let glint = band(p.y - 165.0 + 0.18 * (p.x - 18.0), 0.8) * band(p.x - 18.0, 3.2);
    let light = (thread + 0.21 * halo + glint).min(1.0);
    let alpha = (thread * 0.84 + 0.16 * halo * bright + 0.44 * vapor + glint).min(1.0);
    [
        0.41 + 0.59 * light,
        0.15 + 0.63 * light,
        0.81 + 0.19 * light - 0.41 * glint,
        alpha * smooth(36.0 * margin),
    ]
}

pub(super) fn haze(fx: &mut Fx) {
    fx.sprite("shade", shade);
    fx.sprite("plume", |u, v| {
        let p = vec2(2.0 * u - 1.0, 2.0 * v - 1.0);
        let r = p.length();
        let twist = 4.6 * (1.0 - r);
        let q = vec2(twist.cos(), twist.sin());
        let w = eddy(vec2(q.dot(p), q.perp_dot(p)) * 4.6);
        let edge = band(r - 0.58 - 0.2 * w, 0.09);
        let smoke = smooth(0.56 + 0.56 * w) * smooth((0.98 - r) * 2.4);
        [
            0.55 + 0.43 * edge,
            0.17 + 0.35 * edge,
            0.94,
            (0.74 * smoke + 0.34 * edge).min(1.0),
        ]
    });

    // The trailing fog runs past the ankles and doubles back into a fiddlehead.
    let spiral = [
        vec3(-159.0, 15.0, -50.0),
        vec3(-95.0, 5.0, 1.0),
        vec3(-16.0, 26.0, 69.0),
        vec3(38.0, 49.0, 29.0),
        vec3(93.0, 72.0, -11.0),
        vec3(80.0, 131.0, -36.0),
        vec3(45.0, 106.0, -16.0),
        vec3(10.0, 81.0, 4.0),
        vec3(62.0, 64.0, 24.0),
        vec3(61.0, 97.0, 13.0),
    ];
    let curl = ribbon(80, |u| {
        let d = curve(&spiral, u + 0.004) - curve(&spiral, u - 0.004);
        let n = vec3(-d.y, d.x, 0.0).normalize_or_zero() + Vec3::Z * 0.56;
        let width = (6.0 + 25.0 * (PI * u).sin()) * (1.0 - 0.74 * smooth((u - 0.44) / 0.19));
        (curve(&spiral, u), n * width)
    });
    fx.mesh("curl", vec![curl], |u, v| {
        let swirl = eddy(vec2(22.0 * u, 4.0 * v));
        let y = 2.0 * v - 1.0 + 0.32 * swirl;
        let rim = band(y - 0.29, 0.075);
        let soft = band(y, 0.4) * (0.47 + 0.42 * swirl);
        let fade = smooth(u * 5.0) * smooth((1.0 - u) * 6.0);
        [
            0.62 + 0.37 * rim,
            0.24 + 0.39 * rim,
            1.0,
            fade * (soft + 0.52 * rim).min(1.0),
        ]
    });

    for i in 0..3 {
        let side = if i == 1 { -1.0 } else { 1.0 };
        let start = [0, 13, 46][i];
        let yaw = if i == 1 { PI } else { 0.0 };
        let keys = [0, 8, 19, 36, 57, 74].map(|f| {
            let t = f as f32 / 74.0;
            let rot = Vec3::Y * (yaw + side * (1.75 * t - 0.34));
            let size = 1.0 - 0.5 * t - 0.12 * i as f32;
            let scale = vec3(size, size + 0.13, size);
            let opacity = smooth(t * 6.0) * smooth((1.0 - t) * 1.4);
            key(
                f,
                Vec3::Y * (59.0 * t),
                rot,
                scale,
                0xefadff,
                opacity * 0.82,
            )
        });
        fx.emit("霞雾", Root, "curl", Add, false, start, keys.into());
    }

    // Keep the 178 cm profile at full height at both stops. Only the
    // horizontal drift and the amount of light change between impressions.
    let origin = Vec3::Y * ECHO_MID;
    let trail = vec3(-0.89, 0.0, -0.456);
    // The shadow side unravels before the silver edges disappear.
    for (i, h) in [134.0, 78.0, 109.0, 46.0].into_iter().enumerate() {
        let p = trail * (96.0 + 6.5 * i as f32) + Vec3::Y * h;
        let spin = i as f32 * 1.6;
        fx.emit(
            "回避残影",
            Root,
            "plume",
            Add,
            true,
            3 + i as u32 * 2,
            vec![
                card(0, p, spin, vec2(37.0, 42.0), 0x794bd8, 0.0),
                card(10, p, spin + 0.57, vec2(72.0, 85.0), 0xc889ff, 0.36),
                card(
                    29,
                    p + trail * 24.0 + Vec3::Y * 30.0,
                    spin + 1.8,
                    vec2(101.0, 87.0),
                    0xa276f7,
                    0.0,
                ),
            ],
        );
    }
    for (start, distance, alpha) in [(0, 96.0, 1.0), (3, 48.0, 0.38)] {
        let p = origin + trail * distance;
        fx.emit(
            "回避残影",
            Root,
            "shade",
            Add,
            true,
            start,
            vec![
                card(0, origin, 0.0, ECHO_SIZE, 0xc88bff, 0.0),
                card(6, p - trail * 5.0, 0.0, ECHO_SIZE, 0xffe3ff, alpha),
                card(14, p, 0.0, ECHO_SIZE, 0xe7c9ff, 0.93 * alpha),
                card(
                    23,
                    p + Vec3::Y * 3.0,
                    0.0,
                    ECHO_SIZE,
                    0xb87aff,
                    0.41 * alpha,
                ),
                card(35, p + vec3(-8.0, 17.0, 0.0), 0.0, ECHO_SIZE, 0x8849ca, 0.0),
            ],
        );
    }

    // A brief smokescreen along the evasion path gives way to sparse,
    // independently curling wisps which climb and vanish around the hunter.
    for i in 0..48 {
        let wake = i < 14;
        let start = if wake { i / 2 } else { 9 + 2 * (i - 14) };
        let a = rand(i + 20) * TAU;
        let dir = radial(a);
        let p = if wake {
            vec3(
                -8.7 * i as f32,
                16.0 + 52.0 * rand(i + 178),
                -1.6 * i as f32,
            )
        } else {
            dir * (38.0 + 27.0 * rand(i + 62)) + Vec3::Y * (13.0 + 72.0 * rand(i + 135))
        };
        let flow = dir * 24.0 + vec3(-10.0, 66.0 + 38.0 * rand(i + 210), 0.0);
        let spin = if i % 2 == 0 { 1.0 } else { -1.0 };
        let size = vec2(99.0, 89.0) * (0.61 + 0.56 * rand(i + 300));
        let (name, blend, strength) = if i % 3 == 0 {
            ("mist", Alpha, 0.64)
        } else {
            ("plume", Add, if wake { 0.31 } else { 0.48 })
        };
        fx.emit(
            "薄雾",
            Root,
            name,
            blend,
            true,
            start,
            vec![
                card(0, p, a, size * 0.36, 0x712195, 0.0),
                card(9, p + flow * 0.09, a + 0.4 * spin, size, 0xb472fd, strength),
                card(
                    24,
                    p + flow * 0.46,
                    a + spin,
                    size * 1.21,
                    0xf4a0ff,
                    0.64 * strength,
                ),
                card(44, p + flow, a + 1.83 * spin, size * 1.53, 0x8e79ff, 0.0),
            ],
        );
    }
}
