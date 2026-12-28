use super::*;

fn radial(a: f32) -> Vec3 {
    vec3(a.cos(), 0.0, a.sin())
}

// 喷流和电弧的轴线均为局部 +Y，先绕 X 俯仰，再绕世界 Y 转向。
fn aim(d: Vec3) -> Vec3 {
    vec3(-d.x.hypot(d.z).atan2(d.y), (-d.x).atan2(-d.z), 0.0)
}

fn axial(f: u32, p: Vec3, r: Vec3, width: f32, length: f32, rgb: u32, a: f32) -> Key {
    key(f, p, r, vec3(width, length, width), rgb, a)
}

// x 为带宽方向的两边，t 从根部走到末端。各条带可以共享脊线或分叉。
fn strips(count: u32, steps: u32, point: impl Fn(u32, f32, f32) -> Vec3) -> Vec<Vec<(Vec3, Vec2)>> {
    (0..count)
        .map(|i| {
            let mut strip = Vec::with_capacity(2 * (steps + 1) as usize);
            for j in 0..=steps {
                let t = j as f32 / steps as f32;
                for u in [0.0, 1.0] {
                    strip.push((point(i, 2.0 * u - 1.0, t), vec2(u, t)));
                }
            }
            strip
        })
        .collect()
}

fn bell(x: f32) -> f32 {
    (-x * x).exp()
}

fn noise(x: f32, y: f32) -> f32 {
    let ix = x.floor();
    let iy = y.floor();
    let seed = ((iy + 64.0) as u32) * 257 + (ix + 64.0) as u32;
    let u = smooth(x - ix);
    let row = |i| rand(i) * (1.0 - u) + rand(i + 1) * u;
    let v = smooth(y - iy);
    row(seed) * (1.0 - v) + row(seed + 257) * v
}

fn turbulence(x: f32, y: f32) -> f32 {
    0.56 * noise(x, y) + 0.28 * noise(2.2 * y, 2.2 * x) + 0.16 * noise(4.7 * x, 4.7 * y)
}

// 两片相交的窄带使电弧从侧面仍有亮芯。两段旁枝从主脊的实际折点长出。
fn lightning(fx: &mut Fx, thickness: f32) {
    for (seed, name) in [(43, "fork"), (91, "fork2")] {
        let bend = |i: u32| {
            let t = i as f32 / 12.0;
            let envelope = (PI * t).sin();
            vec3(
                (rand(seed + i) - 0.5) * 0.66 * envelope,
                t,
                (rand(seed + i + 13) - 0.5) * 0.4 * envelope,
            )
        };
        let mesh = strips(4, 12, |i, x, t| {
            let j = (12.0 * t).round() as u32;
            let (center, side) = match i {
                0 => (bend(j), Vec3::X * 0.135),
                1 => (bend(j), Vec3::Z * 0.115),
                _ => {
                    let sign = if i == 2 { 1.0 } else { -1.0 };
                    let spur = vec3(0.54 * sign, 0.30, -0.24 * sign) * t;
                    (
                        bend(4 * (i - 1)) + spur + (bend(j) - Vec3::Y * t) * 0.46,
                        Vec3::X * 0.076,
                    )
                }
            };
            center + side * x * (1.0 - 0.78 * t) * thickness
        });
        fx.mesh(name, mesh, |u, t| {
            let x = 2.0 * u - 1.0;
            let hot = bell(4.6 * x);
            let glow = 0.34 * bell(1.9 * x) + 0.66 * hot;
            [
                1.0,
                0.57 + 0.43 * hot,
                0.45 + 0.55 * hot,
                glow * smooth((1.0 - t) * 8.0),
            ]
        });
    }
}

fn bolt(fx: &mut Fx, start: u32, from: Vec3, to: Vec3, hot: u32, tail: u32) {
    let d = to - from;
    let r = aim(d);
    let w = d.length() * 0.45;
    let strike = |f, size, len, color, a| axial(f, from, r, size * w, len * d.length(), color, a);
    let name = if rand(start) < 0.5 { "fork" } else { "fork2" };
    fx.emit(
        "电弧",
        Chest,
        name,
        Add,
        false,
        start,
        vec![
            strike(0, 0.64, 0.44, tail, 0.42),
            strike(1, 1.10, 1.0, hot, 0.98),
            strike(2, 0.92, 1.0, hot, 0.52),
            strike(3, 1.18, 1.04, hot, 0.80),
            strike(5, 0.48, 1.08, tail, 0.0),
        ],
    );
}

// 龙气激活：暗红外鞘包着交叉的激波亮芯，肩后各有一长两短三束。
pub(super) fn dragon(fx: &mut Fx) {
    lightning(fx, 1.0);
    let sheath = strips(6, 22, |i, x, t| {
        let a = (i as f32 + 0.56 * x) * TAU / 6.0 + 0.36 * t;
        let ripple = 0.09 * (27.0 * t + 2.0 * a).sin();
        let radius = (0.38 + 0.82 * smooth(t * 7.0) + ripple) * (1.0 - t).powf(0.82);
        radial(a) * radius + Vec3::Y * t
    });
    fx.mesh("sheath", sheath, |u, t| {
        let x = 2.0 * u - 1.0;
        let grain = turbulence(8.0 * u + 0.9 * t, 3.4 * t);
        let edge = bell((x.abs() - 0.73 + 0.10 * grain) * 8.0);
        let cut = smooth((grain + 0.26 - t * 0.76 - x.abs() * 0.28) * 4.5);
        let a = cut * smooth(t * 20.0) * smooth((1.0 - t) * 5.0);
        [
            0.22 + 0.51 * edge + 0.19 * grain,
            0.012,
            0.07 + 0.09 * edge,
            a,
        ]
    });
    let lance = strips(3, 24, |i, x, t| {
        let radius = (0.56 + 0.45 * smooth(t * 9.0)) * (1.0 - t);
        radial(i as f32 * PI / 3.0) * (x * radius) + Vec3::Y * t
    });
    fx.mesh("lance", lance, |u, t| {
        let x = (2.0 * u - 1.0).abs();
        let shock = (1.0 - ((t * 4.6 + 0.05).fract() * 2.0 - 1.0).abs()) * (1.0 - t);
        let hot = bell(x / (0.068 + 0.26 * shock));
        let line = bell((x - 0.45 - 0.27 * shock) * 15.0);
        let a = (0.62 * hot + 0.25 * bell(1.9 * x) + 0.32 * line) * smooth((1.0 - t) * 6.0);
        [
            1.0,
            hot * (0.24 + 0.75 * shock),
            0.14 + hot * 0.34,
            a.min(1.0),
        ]
    });
    // 一圈断开的红色气纹顺轴冲出，在束外扯成长短不齐的尖丝。
    let wake = strips(5, 16, |i, x, t| {
        let a = (i as f32 + 0.48 * x + 0.23 * t) * TAU / 5.0;
        let flare = 0.38 + 0.63 * smooth(t * 3.0) - 0.42 * t;
        radial(a) * flare + Vec3::Y * (t * (0.69 + 0.31 * rand(i + 51)))
    });
    fx.mesh("wake", wake, |u, t| {
        let grain = turbulence(9.0 * u + 1.4 * t, 3.0 * t);
        let x = 2.0 * u - 1.0 + 0.24 * (grain - 0.5);
        let line = bell((x.abs() - 0.54 * (1.0 - t)) * 8.0);
        let fade = smooth(6.0 * t) * smooth((1.0 - t) * 3.0);
        let a = smooth((grain + 0.32 - t * 0.55 - x.abs() * 0.56) * 5.0);
        [
            1.0,
            0.08 * line,
            0.17 + 0.14 * line,
            a * fade * (0.23 + 0.73 * line),
        ]
    });
    fx.mesh(
        "cinder",
        strips(2, 1, |i, x, t| {
            radial(i as f32 * PI * 0.5) * x + Vec3::Y * (t - 0.5)
        }),
        |u, t| {
            let blade = bell((u - 0.5) * 4.0 / (1.1 - 0.8 * t));
            [
                1.0,
                1.0 - 0.7 * t,
                1.0 - 0.8 * t,
                blade * (PI * t).sin().max(0.0),
            ]
        },
    );

    for (side, s) in [(0, -1.0), (1, 1.0)] {
        let shoulder = vec3(23.0 * s, 22.0, -12.0);
        let axis = vec3(0.54 * s, 0.56, -0.72).normalize();
        let beams = [
            (shoulder, axis, 124.0, 12.0),
            (
                shoulder + vec3(4.0 * s, -4.0, 0.0),
                vec3(0.86 * s, 0.27, -0.71),
                93.0,
                6.2,
            ),
            (
                shoulder + vec3(-6.0 * s, 1.0, -2.0),
                vec3(0.23 * s, 0.85, -0.69),
                76.0,
                5.0,
            ),
        ];
        for (i, (p, dir, length, width)) in beams.into_iter().enumerate() {
            let r = aim(dir);
            let delay = 2 * i as u32;
            let mut shell = Vec::new();
            let mut core = Vec::new();
            for (f, power, a) in [
                (0, 0.04, 0.0),
                (4, 0.14, 0.68),
                (8, 1.16, 1.0),
                (13, 0.92, 0.87),
                (18, 0.78, 0.78),
                (26, 1.01, 0.95),
                (34, 0.81, 0.78),
                (42, 0.97, 0.92),
                (50, 0.77, 0.74),
                (58, 1.07, 0.98),
                (66, 0.83, 0.80),
                (74, 1.01, 0.94),
                (82, 0.76, 0.77),
                (90, 0.95, 0.86),
                (96, 1.09, 1.0),
                (102, 0.52, 0.66),
                (108, 0.05, 0.0),
            ] {
                let jitter = rand(71 * side + f + delay * 9) - 0.5;
                let l = length * power * (1.0 + 0.18 * jitter);
                let w = width * (0.52 + 0.55 * power - 0.20 * jitter);
                let rot = r + vec3(0.04, -0.06 * s, 0.0) * jitter;
                shell.push(axial(f, p, rot, w, l, 0xffffff, 0.84 * a));
                core.push(axial(f, p, rot, w * 0.87, l * 1.08, 0xffb6cb, 0.70 * a));
            }
            fx.emit("龙气喷流", Chest, "sheath", Alpha, false, delay, shell);
            fx.emit("龙气喷流", Chest, "lance", Add, false, delay, core);
        }
        for i in 0..16 {
            let drift = axis + radial(i as f32 * 4.0) * 0.09;
            let trail = |f, d, width, len, a| {
                axial(f, shoulder + drift * d, aim(drift), width, len, 0xff5e90, a)
            };
            fx.emit(
                "尾迹",
                Chest,
                "wake",
                Add,
                false,
                4 + i * 6 + side,
                vec![
                    trail(0, 0.0, 4.0, 8.0, 0.0),
                    trail(3, 2.0, 22.0, 65.0, 0.89),
                    trail(7, 25.0, 24.0, 86.0, 0.57),
                    trail(12, 82.0, 10.0, 59.0, 0.0),
                ],
            );
        }
        let glow = |f, d, a| card(f, shoulder, 0.0, Vec2::splat(d), 0xff173a, a);
        fx.emit(
            "点燃",
            Chest,
            "glow",
            Add,
            true,
            0,
            vec![
                glow(0, 16.0, 0.0),
                glow(5, 63.0, 0.63),
                glow(12, 53.0, 0.48),
                glow(87, 42.0, 0.37),
                glow(97, 58.0, 0.54),
                glow(109, 9.0, 0.0),
            ],
        );
        for f in [4, 23, 35, 55, 71, 93] {
            fx.emit(
                "点燃",
                Chest,
                "spark",
                Add,
                true,
                f,
                vec![
                    card(0, shoulder, s, vec2(9.0, 20.0), 0xff1838, 0.0),
                    card(2, shoulder, s * 1.2, vec2(24.0, 59.0), 0xffb2a1, 0.84),
                    card(6, shoulder, s * 1.5, vec2(8.0, 25.0), 0xff2542, 0.0),
                ],
            );
            let base = shoulder + axis * (8.0 + 21.0 * rand(f + side));
            bolt(
                fx,
                f + 1 + side,
                base,
                base + vec3(s * 41.0, 4.0, -49.0),
                0xff829e,
                0xe21947,
            );
            bolt(
                fx,
                f + 3,
                base,
                base + vec3(s * 13.0, 53.0, -23.0),
                0xffb0bb,
                0xff2048,
            );
        }
        for i in 0..58 {
            let n = 700 * side + i * 7;
            let start = 4 + i * 5 / 3 + side;
            let scatter = radial(TAU * rand(n + 1)) * 0.48 + Vec3::Y * (rand(n + 2) - 0.6);
            let d = (axis + scatter).normalize();
            let p = shoulder + axis * (rand(n + 3) * 39.0);
            let travel = d * (59.0 + 90.0 * rand(n + 4));
            let r = aim(d);
            let w = 1.04 + rand(n + 5) * 1.5;
            fx.emit(
                "火屑",
                Chest,
                "cinder",
                Add,
                false,
                start,
                vec![
                    axial(0, p, r, 0.3, 2.0, 0xff1732, 0.0),
                    axial(2, p + travel * 0.27, r, w, w * 8.0, 0xffbd84, 0.94),
                    axial(6, p + travel * 0.68, r, w * 0.81, w * 6.0, 0xff2331, 0.91),
                    axial(15, p + travel - Vec3::Y * 13.0, r, 0.13, 1.0, 0xa90931, 0.0),
                ],
            );
        }
    }
}

// 斗气激昂：长焰沿胸廓两侧升起，腕焰独立跟手。正前方只留短而淡的焰尖。
pub(super) fn fury(fx: &mut Fx) {
    lightning(fx, 1.65);
    let mane = strips(2, 28, |i, x, t| {
        let fork = i as f32;
        let phase = 8.2 * t + fork * 2.4 + 0.45 * (17.0 * t).sin();
        let spread = (0.51 + 0.56 * (PI * t).sin()) * (1.0 - 0.92 * t * t);
        let out = 1.19 * t + 0.27 * phase.sin() + fork * 0.36;
        let curl = 0.62 * t + 0.32 * (phase + t * t * 3.0).cos() - fork * 0.68;
        let cross = radial(1.34 + 0.96 * (phase * 0.6).sin()) * x * spread;
        vec3(out, t * (1.0 - 0.25 * fork), curl) + cross
    });
    fx.mesh("mane", mane, |u, t| {
        let wave = (8.0 * t + 0.56 * (18.0 * t).cos()).sin();
        let grain = turbulence(7.2 * u + wave, t * 3.9);
        let x = 2.0 * u - 1.0 + 0.10 * wave + 0.24 * (grain - 0.5);
        let edge = bell((x.abs() - 0.59 + 0.16 * wave) * 8.5);
        let core = bell(3.4 * x) * (0.72 + 0.28 * wave);
        let tears = smooth((grain + 0.25 - t * 0.30 - x.abs() * 0.50) * 4.2);
        let fade = smooth(t * 6.0) * smooth((1.0 - t) * 4.0) * smooth((1.0 - x.abs()) * 5.0);
        let heat = (core + 0.78 * edge).min(1.0);
        [
            1.0,
            0.48 + heat * 0.48,
            0.025 + 0.37 * heat * heat,
            fade * tears * (0.19 + 0.75 * heat),
        ]
    });
    // 仅在发动和收势时掠过腰侧，随即上翻消散。
    let flare = strips(6, 20, |i, x, t| {
        let a = (i as f32 + 0.86 * t) * TAU / 6.0;
        let h = t * t * (0.84 + x * 0.16);
        radial(a) * (0.69 + 0.31 * t + x * 0.17 * (1.0 - t)) + Vec3::Y * h
    });
    fx.mesh("rush", flare, |u, t| {
        let x = u - 0.54 + 0.12 * (t * 8.0).sin();
        let hot = bell(x * 9.0);
        let fade = smooth(t * 6.0) * smooth(4.0 * (1.0 - t));
        [
            1.0,
            0.58 + 0.39 * hot,
            0.14 + 0.57 * hot,
            fade * (0.38 * bell(4.0 * x) + 0.61 * hot),
        ]
    });
    for start in [0, 91] {
        let k = |f, turn, w, h, a| {
            axial(
                f,
                Vec3::Y * (-50.0 + f as f32 * 2.3),
                Vec3::Y * turn,
                w,
                h,
                0xffed91,
                a,
            )
        };
        fx.emit(
            "斗气爆发",
            Chest,
            "rush",
            Add,
            false,
            start,
            vec![
                k(0, 0.0, 17.0, 6.0, 0.0),
                k(4, 0.6, 38.0, 17.0, 0.58),
                k(9, 1.0, 56.0, 44.0, 0.36),
                k(17, 1.4, 66.0, 75.0, 0.0),
            ],
        );
    }
    for i in 0..10 {
        let angle = (i as f32 + 0.5) * TAU / 10.0;
        let front = smooth(angle.sin());
        let reach = 1.0 - 0.66 * front;
        let drift = if i % 2 == 0 { 1.0 } else { -1.0 };
        for wave in 0..5 {
            let n = 60 * i + 9 * wave;
            let start = 21 * wave + (i * 5) % 9;
            let a = angle + 0.18 * (rand(n + 1) - 0.5);
            let radius = 27.0 + 12.0 * rand(n + 2);
            let h = reach * (107.0 + 31.0 * rand(n + 3));
            let w = 14.0 + 7.0 * rand(n + 4);
            let base = -45.0 + 27.0 * rand(n + 5);
            let flame = |f, progress: f32, height, width, alpha| {
                let yaw = a + 0.47 * drift * (progress - 0.4);
                let p = radial(yaw) * vec3(1.0, 1.0, 0.70) * (radius + 9.0 * progress)
                    + Vec3::Y * (base + 39.0 * progress.powi(2));
                let turn = -yaw + drift * 0.38 * (progress * TAU).sin();
                let fade = smooth((114.0 - (start + f) as f32) / 18.0);
                axial(
                    f,
                    p,
                    Vec3::Y * turn,
                    width * w,
                    height * h,
                    0xffffbd,
                    alpha * reach * 0.86 * fade,
                )
            };
            fx.emit(
                "升腾金焰",
                Chest,
                "mane",
                Add,
                false,
                start,
                vec![
                    flame(0, 0.0, 0.20, 0.50, 0.0),
                    flame(5, 0.16, 0.80, 1.12, 0.54),
                    flame(10, 0.34, 1.05, 0.95, 0.76),
                    flame(16, 0.54, 0.84, 1.13, 0.57),
                    flame(21, 0.73, 0.97, 0.75, 0.43),
                    flame(28, 1.0, 0.77, 0.32, 0.0),
                ],
            );
        }
    }

    for (side, s, wrist, group) in [
        (0, -1.0, LeftHand, "左腕斗气"),
        (1, 1.0, RightHand, "右腕斗气"),
    ] {
        let heat = |f, d, a| card(f, Vec3::Z * 7.0, 0.0, Vec2::splat(d), 0xffb119, a);
        fx.emit(
            group,
            wrist,
            "glow",
            Add,
            true,
            0,
            vec![
                heat(0, 9.0, 0.0),
                heat(6, 47.0, 0.66),
                heat(13, 36.0, 0.33),
                heat(88, 42.0, 0.37),
                heat(96, 53.0, 0.64),
                heat(112, 11.0, 0.0),
            ],
        );
        // 每只手的两股短焰交替向腕外翻卷，从掌边升到上臂。
        for i in 0..13 {
            let n = side * 121 + i * 3;
            let angle = if i % 2 == 0 { 0.24 } else { PI - 0.24 };
            let h = 59.0 + 34.0 * rand(n + 1);
            let w = 9.0 + 4.0 * rand(n + 2);
            let hand = |f, y, turn, size, a| {
                let p = radial(angle) * 6.0 + vec3(0.0, y, 6.0);
                axial(
                    f,
                    p,
                    Vec3::Y * (turn - angle),
                    w * size,
                    h * size,
                    0xffeb8c,
                    a,
                )
            };
            fx.emit(
                group,
                wrist,
                "mane",
                Add,
                false,
                7 * i + 2 * side,
                vec![
                    hand(0, -8.0, -0.48, 0.19, 0.0),
                    hand(4, -5.0, -0.17, 0.76, 0.49),
                    hand(9, 1.0, 0.23, 1.07, 0.55),
                    hand(14, 15.0, 0.36, 0.85, 0.31),
                    hand(20, 39.0, -0.31, 0.55, 0.0),
                ],
            );
        }
        for (i, start) in [3, 7, 16, 23, 34, 44, 54, 60, 68, 77, 90, 96]
            .into_iter()
            .enumerate()
        {
            let n = 71 * side + 5 * i as u32;
            let p = vec3(
                37.0 * s,
                16.0 - 46.0 * rand(n + 1),
                22.0 - 15.0 * rand(n + 2),
            );
            let d = vec3(
                s * (19.0 + 23.0 * rand(n + 3)),
                47.0,
                27.0 * rand(n + 4) - 18.0,
            );
            bolt(fx, start + 2 * side, p, p + d, 0xfff888, 0xff9d12);
        }
    }
    for i in 0..96 {
        let n = 9 * i;
        let a = TAU * rand(n + 1);
        let p = radial(a) * (32.0 + 19.0 * rand(n + 2)) + Vec3::Y * (-43.0 + 62.0 * rand(n + 3));
        let drift = radial(a + 0.55) * (10.0 + 23.0 * rand(n + 4));
        let lift = Vec3::Y * (36.0 + 56.0 * rand(n + 5));
        let size = 1.5 + 2.9 * rand(n + 6);
        let spin = 0.34 * a.cos();
        let (mesh, dims) = if i % 5 == 0 {
            ("spark", vec2(4.0, 6.0) * size)
        } else {
            ("fleck", vec2(1.0, 4.5) * size)
        };
        fx.emit(
            "金色微粒",
            Chest,
            mesh,
            Add,
            true,
            i + 2,
            vec![
                card(0, p, -spin, dims * 0.2, 0xff9415, 0.0),
                card(4, p + lift * 0.23, -spin, dims, 0xffe477, 0.9),
                card(
                    10,
                    p + lift * 0.63 + drift * 0.52,
                    spin,
                    dims * 0.68,
                    0xffbd23,
                    0.82,
                ),
                card(22, p + lift + drift, 2.0 * spin, dims * 0.12, 0xff6b08, 0.0),
            ],
        );
    }
}

// 暴走：由肋侧、肩后到背心依次开阀，前两层在下一层到来时继续排汽。
pub(super) fn rage(fx: &mut Fx) {
    // 扭曲采样坐标，把云团卷进涡心。亮边沿密度等值线断续出现。
    fx.sprite("boil", |u, v| {
        let x = 2.0 * u - 1.0;
        let y = 2.0 * v - 1.0;
        let r = x.hypot(y);
        let twist = 1.36 * bell(1.9 * r);
        let (s, c) = twist.sin_cos();
        let q = 4.3 * (c * x - s * y) + noise(x * 4.0, y * 4.0);
        let k = 4.3 * (s * x + c * y) + noise(y * 5.0, x * 5.0);
        let cloud = turbulence(q, k);
        let eddy = turbulence(2.0 * q + cloud, 2.1 * k - cloud);
        let density = 0.69 - r + 0.98 * (cloud - 0.5) + 0.32 * (eddy - 0.5);
        let lip = bell((density - 0.13) * 7.4) * (0.48 + 0.52 * eddy);
        let light = (0.56 * cloud + 0.43 * lip + 0.25 * eddy - 0.13 * y).clamp(0.0, 1.0);
        let a = smooth((density + 0.18) * 2.5) * smooth((1.0 - r) * 5.0);
        [
            0.28 + 0.72 * light,
            0.021 + 0.57 * light.powi(3),
            0.06 + 0.27 * light * light,
            a,
        ]
    });
    let vents = strips(4, 24, |i, x, t| {
        let a = i as f32 * PI * 0.5 + 1.2 * t;
        let offset = 0.13 + 0.67 * t * t + 0.11 * (t * 9.0).sin();
        let width = (0.22 + t) * (1.0 + 0.19 * (t * 13.0 + a).cos());
        radial(a) * offset + radial(a + 1.25) * (width * x) + Vec3::Y * t
    });
    fx.mesh("spout", vents, |u, t| {
        let grain = turbulence(8.0 * u + 2.6 * t * t, 2.9 * t);
        let x = 2.0 * u - 1.0 + 0.38 * (grain - 0.5);
        let streak = bell(3.8 * x) * (1.0 - t);
        let fade = smooth(15.0 * t) * smooth((1.0 - t) * 2.3) * smooth(6.0 * u.min(1.0 - u));
        let a = smooth((grain + 0.37 - t * 0.54 - x.abs() * 0.57) * 3.8);
        [
            1.0,
            0.14 + 0.61 * streak,
            0.09 + 0.43 * streak,
            fade * a * (0.49 + 0.5 * streak),
        ]
    });
    let shock = strips(7, 13, |i, x, t| {
        let a = (i as f32 + t * 0.96) * TAU / 7.0;
        let wave = (a * 5.0).sin() + 0.47 * (a * 11.0).cos();
        radial(a) * (1.0 + 0.09 * wave + 0.26 * x) + Vec3::Y * (0.14 * wave - 0.32 * x)
    });
    fx.mesh("shock", shock, |u, t| {
        let cloud = turbulence(u * 3.0, t * 5.0);
        let lip = bell((u - 0.48 + 0.25 * (cloud - 0.5)) * 8.0);
        let fade = smooth(t * 5.0) * smooth((1.0 - t) * 3.0);
        [
            1.0,
            0.28 + 0.49 * lip,
            0.19 + 0.35 * lip,
            fade * cloud * (0.27 + 0.72 * lip),
        ]
    });

    let levels = [
        (0, vec3(18.0, -21.0, -10.0), vec3(29.0, 34.0, -23.0), 13.0),
        (28, vec3(23.0, 7.0, -12.0), vec3(54.0, 46.0, -50.0), 17.0),
        (56, vec3(13.0, 19.0, -15.0), vec3(51.0, 74.0, -82.0), 20.0),
    ];
    for (level, (start, origin, thrust, radius)) in levels.into_iter().enumerate() {
        let back = level == levels.len() - 1;
        for (side, s) in [(0, -1.0), (1, 1.0)] {
            let mirror = vec3(s, 1.0, 1.0);
            let p = origin * mirror;
            let d = thrust * mirror;
            let r = aim(d);
            let length = d.length();
            let blast =
                |f, pressure, a| axial(f, p, r, radius * pressure, length * pressure, 0xffb39a, a);
            let mut keys = vec![
                blast(0, 0.11, 0.0),
                blast(2, 0.74, 0.64),
                blast(5, 1.13, 0.89),
            ];
            // 满层维持后先收窄，再由背心喷出最后一股高压蒸汽。
            let hold = if back { 83 } else { 96 };
            for f in (9..=hold - start).step_by(4) {
                let pressure = 0.61 + 0.28 * rand(f + start * 3 + side * 91);
                keys.push(blast(f, pressure, 0.46 * pressure));
            }
            if back {
                keys.extend([
                    blast(86 - start, 0.42, 0.43),
                    blast(92 - start, 1.29, 0.95),
                    blast(97 - start, 0.95, 0.59),
                ]);
            }
            keys.push(blast(106 - start, 0.09, 0.0));
            fx.emit("红热气流", Chest, "spout", Add, false, start, keys);
            let heat = |f, size, a| card(f, p + d * 0.12, 0.0, Vec2::splat(size), 0xff3419, a);
            fx.emit(
                "红热气流",
                Chest,
                "glow",
                Add,
                true,
                start,
                vec![
                    heat(0, radius, 0.0),
                    heat(3, radius * 4.8, 0.68),
                    heat(12, radius * 3.2, 0.31),
                    heat(96 - start, radius * 3.8, 0.36),
                    heat(108 - start, radius, 0.0),
                ],
            );
            let wave = |f, travel, scale, a| {
                axial(
                    f,
                    p + d * travel,
                    r,
                    radius * scale,
                    radius * scale,
                    0xffad87,
                    a,
                )
            };
            for onset in [Some(start), back.then_some(86)].into_iter().flatten() {
                fx.emit(
                    "高压喷发",
                    Chest,
                    "shock",
                    Add,
                    false,
                    onset,
                    vec![
                        wave(0, 0.04, 0.27, 0.0),
                        wave(3, 0.30, 0.92, 0.93),
                        wave(7, 0.61, 1.45, 0.71),
                        wave(15, 0.88, 2.07, 0.0),
                    ],
                );
            }

            // 先喷出一道窄而亮的汽柱，再减速卷起，末端留下较暗的红云。
            for f in (0..=94 - start).step_by(6) {
                let n = start * 21 + side * 317 + f;
                let surge = f == 0 || (back && start + f == 86);
                let burst = if surge {
                    1.26
                } else {
                    0.76 + rand(n + 1) * 0.26
                };
                let opacity: f32 = if surge { 1.0 } else { 0.65 };
                let jet = d * burst;
                let spin = s * (0.74 + rand(n + 2));
                let drift =
                    radial(TAU * rand(n + 3)) * radius + Vec3::Y * (22.0 + 18.0 * rand(n + 5));
                let size = radius * (3.2 + rand(n + 4));
                let cloud = |t, depth, lift, turn, scale, color, a| {
                    let pos = p + jet * depth + drift * lift;
                    card(
                        t,
                        pos,
                        spin * turn + TAU * rand(n + 6),
                        vec2(1.0, 1.14) * (size * scale),
                        color,
                        a * opacity,
                    )
                };
                fx.emit(
                    "背部蒸汽",
                    Chest,
                    "boil",
                    Alpha,
                    true,
                    start + f,
                    vec![
                        cloud(0, 0.06, 0.0, 0.0, 0.23, 0xffcbaf, 0.0),
                        cloud(4, 0.36, 0.02, 0.26, 0.53, 0xffe5c5, 0.65),
                        cloud(9, 0.65, 0.16, 0.52, 0.83, 0xffbaa8, 0.74),
                        cloud(16, 0.84, 0.55, 0.84, 1.13, 0xde808e, 0.54),
                        cloud(26, 0.97, 1.0, 1.12, 1.36, 0x9d5369, 0.0),
                    ],
                );
                fx.emit(
                    "卷涌烟雾",
                    Chest,
                    "boil",
                    Add,
                    true,
                    start + f,
                    vec![
                        cloud(0, 0.05, 0.0, 0.0, 0.13, 0xff9167, 0.0),
                        cloud(4, 0.28, 0.0, -0.25, 0.59, 0xffbd83, 0.39),
                        cloud(8, 0.50, 0.23, -0.52, 0.82, 0xff8661, 0.29),
                        cloud(18, 0.69, 0.75, -0.97, 1.21, 0xff4029, 0.0),
                    ],
                );
            }
        }
    }
}
