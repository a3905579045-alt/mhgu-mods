use super::*;

fn card(t: u32, p: Vec3, roll: f32, w: f32, h: f32, color: u32, a: f32) -> Key {
    key(t, p, Vec3::Z * roll, vec3(w, h, 1.0), color, a)
}

// 天眼。透明泡壁保留倒影的暗部，内焰与水冠另外叠光。
pub(super) fn bubble(fx: &mut Fx) {
    fx.sprite("film", |u, v| {
        let p = vec2(u, v) * 2.0 - Vec2::ONE;
        let r = p.length();
        let z = (0.81 - r * r).max(0.0).sqrt();
        let phase = 2.6 * z + 4.2 * p.y - 2.2 * p.x + 0.63 * (4.0 * p.x + 2.3 * p.y).sin();
        let rainbow = vec3(phase.cos(), (phase - 2.1).cos(), (phase + 2.1).cos());
        let rim = ridge(r - 0.865, 0.081);
        let pearl = ridge(r - 0.81, 0.29) * smooth((0.97 - r) * 12.0);
        let crescent = ridge(r - 0.71, 0.065) * smooth((-p.x - p.y - 0.55) * 3.0);
        let sun = ridge((p - vec2(-0.33, -0.44)).length(), 0.105);
        let light = crescent + sun + ridge(r - 0.80, 0.032) * smooth(p.y * 2.0);
        let film = vec3(0.64, 0.68, 0.88) + rainbow * 0.56;
        let c = vec3(0.03, 0.18, 0.62).lerp(film, pearl) + vec3(0.12, 0.18, 0.20) * rim;
        rgba(
            c + Vec3::splat(light),
            0.10 * smooth((0.9 - r) * 8.0) + 0.56 * pearl + 0.64 * rim + light,
        )
    });
    fx.sprite("wisp", |u, v| {
        let h = 1.0 - v;
        let x = 2.0 * u - 1.0 + 0.28 * h * (9.0 * h).sin();
        let body = ridge(x, 0.045 + 0.82 * v * smooth(h * 4.5));
        let fork =
            ridge(x + 0.40 - 0.15 * (13.0 * h).sin(), 0.02 + 0.18 * v) * ridge(h - 0.45, 0.34);
        let fire = body.max(fork) * smooth(h * 7.0) * smooth(v * 5.0);
        let hot = fire * ridge(h - 0.28, 0.53);
        rgba(
            vec3(0.15, 0.10, 1.0)
                + vec3(0.02, 0.70, 0.0) * fire
                + vec3(0.93, 0.37, 0.0) * hot.powi(3),
            fire,
        )
    });
    let crown = grid(96, 3, |u, v| {
        let a = TAU * u;
        let crest = (0.5 + 0.5 * (7.0 * a + (3.0 * a).sin()).sin()).powi(3);
        let r = 0.72 + 0.27 * v + 0.04 * (5.0 * a).cos() + 0.035 * crest;
        radial(a + 0.12 * v) * r
            + Vec3::Y * (v * v * (0.055 + 0.26 * crest) + 0.04 * (4.0 * a).sin())
    });
    fx.mesh("tide", crown, |u, v| {
        let a = u * TAU;
        let wave = v + 0.07 * (9.0 * a + v * 3.0).sin() + 0.04 * (21.0 * a).sin();
        let foam = ridge(wave - 0.80, 0.11) + 0.7 * ridge(wave - 0.28, 0.045);
        let froth = (a * 43.0 + v * 15.0).sin() * (a * 19.0 - v * 33.0).cos();
        let alpha = 0.28 + foam + 0.32 * froth;
        rgba(
            vec3(0.1, 0.44, 1.0) + vec3(0.64, 0.62, 0.0) * foam,
            alpha * smooth(v * 8.0) * smooth((1.0 - v) * 9.0),
        )
    });
    for (name, anchor, start, tilt, bank, radius) in [
        ("回避水环", Root, 0, 0.0, 0.0, 89.0),
        ("引爆水冠", Target, 74, 0.22, 0.46, 124.0),
        ("引爆水冠", Target, 77, -0.85, -0.93, 88.0),
    ] {
        let origin = Vec3::Y * if start == 0 { 6.0 } else { 0.0 };
        let swell = |t, size: f32, yaw, color, a| {
            key(
                t,
                origin,
                vec3(tilt, yaw, bank),
                Vec3::splat(radius * size),
                color,
                a,
            )
        };
        fx.emit(
            name,
            anchor,
            "tide",
            Add,
            false,
            start,
            vec![
                swell(0, 0.18, 0.0, 0xd5ffff, 0.15),
                swell(4, 0.64, 0.35, 0x93faff, 0.92),
                swell(10, 0.9, 0.65, 0x86beff, 0.64),
                swell(23, 1.17, 1.02, 0xc475ff, 0.0),
            ],
        );
    }

    // 五团狐火先绕身升起，细泡沿原轨迹滞后，最后向猎人前方聚拢。
    for i in 0..5 {
        let phase = TAU * i as f32 / 5.0 + 0.36;
        let diameter = 27.0 + 10.0 * rand(i + 3);
        let mut flames = Vec::new();
        let mut halos = Vec::new();
        for j in 0..3 {
            let mut bubbles = Vec::new();
            for f in [0, 4, 9, 15, 21, 27, 33, 39, 45, 51, 57, 62, 66, 69, 72] {
                let t = f as f32;
                let lift = smooth(t / 20.0);
                let aim = smooth((t - 60.0) / 12.0);
                let lag = t - 4.6 * j as f32;
                let a = phase + 0.056 * lag + 0.7 * lift;
                let y = -84.0 + lift * (72.0 + 44.0 * (phase * 2.0 + 0.09 * lag).sin())
                    - 9.0 * j as f32;
                let orbit = radial(a) * (36.0 + lift * 34.0 + 5.0 * (2.0 * a).cos()) + Vec3::Y * y;
                // 跟随地面原点，避免翻滚时胸骨朝下把气泡带到脚底。
                let p = Vec3::Y * 112.0 + orbit.lerp(vec3(0.0, -9.0, 145.0), aim);
                let alpha = smooth(t / 5.0) * (1.0 - smooth((t - 66.0) / 6.0));
                let d = diameter * (0.45 + 0.55 * lift) * (1.0 + 0.08 * (0.33 * t + phase).sin());
                let size = d * [1.0, 0.36, 0.18][j];
                bubbles.push(spot(f, p, size, 0xffffff, alpha));
                if j == 0 {
                    let flicker = (0.51 * t + phase).sin();
                    halos.push(spot(f, p, d * 1.9, 0x1654ff, 0.29 * alpha));
                    flames.push(card(
                        f,
                        p + Vec3::Y * d * 0.17,
                        0.21 * flicker,
                        d * 0.78,
                        d * (1.17 + 0.18 * flicker),
                        0xa0efff,
                        0.94 * alpha,
                    ));
                }
            }
            fx.emit("狐火泡沫", Root, "film", Alpha, true, 0, bubbles);
        }
        fx.emit("狐火泡沫", Root, "glow", Add, true, 0, halos);
        fx.emit("狐火泡沫", Root, "wisp", Add, true, 0, flames);
    }

    let o = Vec3::ZERO;
    fx.emit(
        "引爆水冠",
        Target,
        "film",
        Alpha,
        true,
        65,
        vec![
            spot(0, o, 12.0, 0x96acff, 0.0),
            spot(5, o, 54.0, 0xffffff, 0.92),
            spot(8, o, 31.0, 0x94faff, 1.0),
            spot(11, o, 94.0, 0xf7c9ff, 0.0),
        ],
    );
    fx.emit(
        "引爆水冠",
        Target,
        "glow",
        Add,
        true,
        69,
        vec![
            spot(0, o, 46.0, 0x3a55ff, 0.0),
            spot(5, o, 88.0, 0xacffff, 0.88),
            spot(9, o, 155.0, 0x238dff, 0.48),
            spot(22, o, 188.0, 0x8142ff, 0.0),
        ],
    );
    splash(fx);
    for i in 0..44 {
        let a = (i as f32 + rand(120 + i) * 0.55) * 2.4;
        let dir = radial(a);
        let reach = dir * (50.0 + rand(220 + i) * 73.0);
        let rise = Vec3::Y * (rand(320 + i) * 131.0 - 46.0);
        let start = 74 + i % 4;
        let d = 7.0 + rand(420 + i) * 16.0;
        if i < 7 {
            let p = dir * 61.0 + Vec3::Y * (i % 3) as f32 * 11.0;
            fx.emit(
                "引爆水冠",
                Target,
                "wisp",
                Add,
                true,
                start,
                vec![
                    card(0, dir * 9.0, -dir.x, 9.0, 18.0, 0xeeffff, 0.46),
                    card(5, p, -dir.x * 0.59, 36.0, 69.0, 0x94ffff, 0.96),
                    card(12, p + Vec3::Y * 27.0, 0.2, 26.0, 48.0, 0x5c84ff, 0.8),
                    card(23, p + Vec3::Y * 67.0, -0.25, 7.0, 39.0, 0xd378ff, 0.0),
                ],
            );
        }
        if i % 2 == 0 {
            fx.emit(
                "水花",
                Target,
                "film",
                Alpha,
                true,
                start,
                vec![
                    spot(0, dir * 13.0, d * 0.3, 0xacffff, 0.0),
                    spot(5, reach * 0.71 + rise * 0.74, d, 0xffffff, 1.0),
                    spot(16, reach + rise, d * 0.86, 0xd7e9ff, 0.94),
                    spot(
                        26 + i % 18,
                        reach * 1.12 + rise + Vec3::Y * 24.0,
                        d * 1.3,
                        0xd8acff,
                        0.0,
                    ),
                ],
            );
        } else {
            fx.emit(
                "水花",
                Target,
                "fleck",
                Add,
                true,
                start,
                vec![
                    card(0, dir * 12.0, -dir.x, 3.0, 7.0, 0xffffff, 0.2),
                    card(
                        5,
                        reach * 0.63 + rise * 0.76,
                        -dir.x * 1.3,
                        4.0,
                        d,
                        0x8ffaff,
                        1.0,
                    ),
                    card(13, reach + rise, dir.x, 3.0, 7.0, 0x6acfff, 0.76),
                    card(
                        23,
                        reach * 1.15 + rise - Vec3::Y * 62.0,
                        0.0,
                        1.0,
                        12.0,
                        0x765aff,
                        0.0,
                    ),
                ],
            );
        }
    }
}

// 水舌先拉出分叉的薄膜，浪尖的大泡与两颗碎泡脱离后减速上浮。
fn splash(fx: &mut Fx) {
    let sheet = grid(20, 4, |u, v| {
        let s = (v - 0.5) * (0.25 + 0.86 * u);
        vec3(
            s + 0.18 * (u * PI).sin(),
            u * (1.62 - 0.62 * u) + 0.38 * s,
            u - 0.28 * s * s,
        )
    });
    fx.mesh("splash", sheet, |u, v| {
        let stream = v + 0.067 * (9.0 * u + v * 3.0).sin() + 0.034 * (u * 21.0 - v * 8.0).sin();
        let tip = 0.76 + 0.16 * (v * 15.0).sin() + 0.08 * (v * 37.0).cos();
        let lip = ridge(stream - 0.22, 0.065) + ridge(stream - 0.81, 0.09) + ridge(tip - u, 0.07);
        let glint = ridge(stream - 0.56, 0.045) + 0.53 * ridge(stream - 0.39, 0.028);
        let mask =
            smooth(u * 6.0) * smooth((tip - u) * 24.0) * smooth(v * 9.0) * smooth((1.0 - v) * 9.0);
        let c = vec3(0.06, 0.60, 0.95) + vec3(0.84, 0.4, 0.05) * (lip + glint);
        rgba(c, mask * (0.21 + 0.83 * lip + 0.69 * glint))
    });
    for i in 0..8 {
        let yaw = (i as f32 + 0.28 + 0.25 * rand(i + 510)) * TAU / 8.0;
        let start = 74 + i % 2;
        let dir = radial(yaw);
        let reach = 59.0 + rand(i + 580) * 43.0;
        let height = 27.0 + rand(i + 660) * 53.0;
        let tip = dir * reach + Vec3::Y * height;
        let fan = |f, travel: f32, scale: f32, width, c, opacity| {
            key(
                f,
                tip * travel,
                Vec3::Y * yaw,
                vec3(width, height * scale, reach * scale),
                c,
                opacity,
            )
        };
        fx.emit(
            "虹彩气泡",
            Target,
            "splash",
            Add,
            false,
            start,
            vec![
                fan(0, 0.0, 0.06, 6.0, 0xe8ffff, 0.0),
                fan(4, 0.08, 0.87, 32.0, 0xaeffff, 0.79),
                fan(8, 0.41, 0.64, 37.0, 0x74eaff, 0.57),
                fan(15, 0.93, 0.22, 18.0, 0x6c7aff, 0.0),
            ],
        );
        for j in 0..3 {
            let n = i * 3 + j;
            let size = [31.0, 14.0, 8.0][j as usize] * (0.78 + 0.42 * rand(810 + n));
            let spread = vec3(
                rand(n + 950) - 0.5,
                rand(n + 980) - 0.5,
                rand(n + 1030) - 0.5,
            ) * j as f32
                * 22.0;
            let p = tip + spread;
            let bubble = |f, travel: f32, rise, scale: f32, a| {
                card(
                    f,
                    p * travel + Vec3::Y * rise,
                    0.38 * (yaw - PI),
                    size * scale,
                    size * scale,
                    0xffffff,
                    a,
                )
            };
            fx.emit(
                "虹彩气泡",
                Target,
                "film",
                Alpha,
                true,
                start + j,
                vec![
                    bubble(0, 0.14, 0.0, 0.14, 0.0),
                    bubble(4, 0.97, 0.0, 1.0, 1.0),
                    bubble(10, 1.20, 4.0, 0.95, 0.96),
                    bubble(21, 1.27, 13.0, 0.84, 0.72),
                    bubble(29 + n % 14, 1.32, 36.0, 1.32, 0.0),
                ],
            );
        }
    }
}

// 粒子长轴为局部 +Z。绕世界 Y 分布，仰角同时决定飞行方向与粒子姿态。
fn burst_axis(yaw: f32, elevation: f32) -> (Vec3, Vec3) {
    let dir = radial(yaw) * elevation.cos() + Vec3::Y * elevation.sin();
    (dir, vec3(-elevation, yaw, 0.0))
}

// 两个最近晶核的等距线是裂口。沿前臂三格、环向八格，首尾接缝共用晶核。
fn fissure(u: f32, v: f32) -> [f32; 4] {
    let a = TAU * v;
    let shear = 0.10 * (19.0 * u + 3.0 * a).sin() + 0.05 * (43.0 * u - 7.0 * a).cos();
    let p = vec2(3.0 * u + 0.17 * (a * 6.0 + 8.0 * u).sin(), 8.0 * v + shear);
    let mut d = [9.0, 9.0];
    for x in -1..=1 {
        for y in -1..=1 {
            let cell = p.floor() + vec2(x as f32, y as f32);
            let seed = (cell.x + 4.0) as u32 * 16 + 2 * (cell.y as i32).rem_euclid(8) as u32;
            let center = cell + vec2(0.13, 0.13) + vec2(rand(seed), rand(seed + 1)) * 0.74;
            let r = p.distance(center);
            if r < d[0] {
                d = [r, d[0]];
            } else if r < d[1] {
                d[1] = r;
            }
        }
    }
    let gap = d[1] - d[0];
    let crust = ridge(gap, 0.31);
    let melt = ridge(gap, 0.14);
    let heat = 0.56 + 0.44 * (3.0 * a - u * 9.0 + shear).cos();
    let core = ridge(gap, 0.085) * heat;
    let color = vec3(0.23, 0.016, 0.045) * crust
        + vec3(1.08, 0.12, 0.024) * melt
        + vec3(0.42, 0.78, 0.14) * core;
    let edge = smooth(9.0 * u - 0.7 - shear * 5.0) * smooth(9.0 * (1.0 - u) - 0.5 + shear * 4.0);
    rgba(color, edge * (0.48 * crust + 0.82 * melt))
}

// 烬灭刃。裂隙从腕部向肘侧蔓延，火屑从同一段熔壳上剥落。
pub(super) fn cinder(fx: &mut Fx) {
    let shell = grid(14, 32, |u, v| {
        let a = TAU * v + 0.18 * u;
        let r = 14.1 - 1.7 * u + 0.41 * (5.0 * a + 8.0 * u).sin();
        vec3(u - 1.0, r * a.cos(), r * a.sin())
    });
    fx.mesh("crust", shell, fissure);
    for (name, arm, phase) in [("左臂熔纹", LeftArm, 0.0), ("右臂熔纹", RightArm, PI)] {
        let crust = |f, length, c, alpha| {
            key(
                f,
                Vec3::X * 30.0,
                Vec3::ZERO,
                vec3(length, 1.0, 1.0),
                c,
                alpha,
            )
        };
        let keys = vec![
            crust(0, 6.0, 0xff542a, 0.38),
            crust(6, 17.0, 0xffb760, 0.95),
            crust(12, 22.0, 0xffefae, 1.0),
            crust(26, 22.0, 0xc65a51, 0.81),
            crust(39, 22.0, 0xffcd82, 1.0),
            crust(57, 22.0, 0xdb5340, 0.87),
            crust(72, 22.0, 0xffda92, 1.0),
            crust(87, 22.0, 0xc25646, 0.86),
            crust(98, 22.0, 0xff9e66, 0.94),
            crust(110, 14.0, 0x9a3434, 0.0),
        ];
        fx.emit(name, arm, "crust", Add, false, 0, keys);
        for i in 0..11 {
            let a = phase + i as f32 * 2.4;
            let out = vec3(0.0, a.cos(), a.sin());
            let x = if i == 0 {
                25.0
            } else {
                11.0 + 14.0 * rand(i + 31)
            };
            let p = Vec3::X * x + out * 13.5;
            let drift = out * (14.0 + 13.0 * rand(i + 51)) + Vec3::X * (rand(i + 71) * 19.0 - 9.0);
            let ember = |f, travel: f32, size, color, alpha| {
                card(
                    f,
                    p + drift * travel,
                    a + travel,
                    size,
                    size * 1.8,
                    color,
                    alpha,
                )
            };
            let keys = vec![
                ember(0, 0.0, 2.0, 0xff711c, 0.42),
                ember(3, 0.34, 5.7, 0xffdb81, 1.0),
                ember(9, 0.77, 3.8, 0xff5413, 0.90),
                ember(18, 1.0, 1.1, 0xbf1610, 0.0),
            ];
            fx.emit(name, arm, "fleck", Add, true, i * 9, keys);
        }
    }
    cinder_burst(fx);
}

fn cinder_burst(fx: &mut Fx) {
    // 半透明的粗粒灰烬先散开，粒间留孔，后面只叠窄小的白热火芯。
    fx.sprite("powder", |u, v| {
        let p = vec2(u, v) * 2.0 - Vec2::ONE;
        let grit = rand(1700 + (u * 47.0) as u32 + 47 * (v * 47.0) as u32);
        let eddy = (15.0 * p.x + (8.0 * p.y).sin()).sin() * (12.0 * p.y - 3.0 * p.x).cos();
        let heat = 0.75 - p.length() + 0.20 * eddy + 0.57 * (grit - 0.5);
        let color = vec3(0.61, 0.095, 0.044) + vec3(0.56, 0.52, 0.12) * smooth(heat * 1.6);
        rgba(
            color,
            smooth(heat * 4.0) * smooth(grit * 2.7) * smooth(6.0 * (1.0 - p.length())),
        )
    });
    for i in 0..8 {
        let a = 2.4 * i as f32;
        let (dir, _) = burst_axis(a, 0.85 - i as f32 * 0.22);
        let drift = dir * (26.0 + 18.0 * rand(i + 100));
        let size = 29.0 + 20.0 * rand(i + 64);
        let dust = |f, t: f32, lift, scale: f32, c, alpha| {
            let p = drift * t + Vec3::Y * lift;
            card(
                f,
                p,
                a + 0.62 * t,
                size * scale,
                size * scale * 0.78,
                c,
                alpha,
            )
        };
        let keys = vec![
            dust(0, 0.0, 0.0, 0.16, 0xffc955, 0.36),
            dust(3, 0.51, 0.0, 0.82, 0xffffad, 0.72),
            dust(7, 0.79, 2.0, 1.05, 0xff9d60, 0.59),
            dust(14, 0.94, 7.0, 1.25, 0x983e3b, 0.34),
            dust(25, 1.0, 16.0, 1.32, 0x54272e, 0.0),
        ];
        fx.emit("爆燃粉尘", Impact, "powder", Alpha, true, 0, keys);
    }
    let flash = vec![
        spot(0, Vec3::ZERO, 19.0, 0xff7521, 0.81),
        spot(2, Vec3::ZERO, 58.0, 0xffb947, 0.97),
        spot(6, Vec3::ZERO, 44.0, 0xff4a13, 0.52),
        spot(12, Vec3::ZERO, 22.0, 0xbe1710, 0.0),
    ];
    fx.emit("爆燃粉尘", Impact, "glow", Add, true, 0, flash);

    // 带棱的炭粒拖出尖尾。飞离后尾迹缩短，重力使粒尖逐渐向下。
    let coal = grid(10, 4, |u, v| {
        let a = TAU * v;
        let r = (u * u).min(3.0 * (1.0 - u));
        vec3(r * a.cos(), r * a.sin(), u - 0.75)
    });
    fx.mesh("coal", coal, |u, v| {
        let hot = ridge(u - 0.76, 0.24) * (0.7 + 0.3 * (TAU * 4.0 * v).cos());
        rgba(
            vec3(1.0, 0.27 + 0.71 * hot, 0.04 + 0.55 * hot),
            0.24 + 0.33 * u,
        )
    });
    for i in 0..23 {
        let a = 2.4 * i as f32 + 0.34 * rand(i + 108);
        let (dir, rot) = burst_axis(a, 1.08 - 0.08 * i as f32 + 0.2 * rand(i + 35));
        let reach = 50.0 + 25.0 * rand(i + 209);
        let width = 1.1 + rand(i + 318) * 1.3;
        let ember = |f, travel: f32, drop, fall: f32, size: f32, len, c, alpha| {
            let p = dir * (reach * travel) - Vec3::Y * drop;
            let angle = rot + Vec3::X * ((PI * 0.5 - rot.x) * fall);
            let r = width * size;
            key(f, p, angle, vec3(r, r, len), c, alpha)
        };
        let keys = vec![
            ember(0, 0.0, 0.0, 0.0, 0.65, 3.0, 0xffba56, 0.57),
            ember(3, 0.52, 0.3, 0.02, 1.0, 24.0, 0xfff6b6, 1.0),
            ember(7, 0.81, 1.4, 0.08, 0.87, 13.0, 0xffb32f, 0.98),
            ember(14, 0.96, 6.0, 0.36, 0.81, 7.0, 0xff6016, 0.87),
            ember(
                20 + i % 10,
                1.0,
                16.0 + (i % 10) as f32,
                1.0,
                0.39,
                4.0,
                0xd32b14,
                0.0,
            ),
        ];
        fx.emit("迸射火星", Impact, "coal", Add, false, 0, keys);
    }
}

fn vane(u: f32, v: f32) -> [f32; 4] {
    let x = 2.0 * v - 1.0;
    let r = x.abs();
    // 羽丝从轴上斜出，外侧沿羽丝裂开；左右羽片的缺口错位。
    let root = u - r * (0.18 - 0.10 * u) - 0.055 * x * x;
    let strand = TAU * (32.0 * root + 0.14 * (28.0 * root).sin());
    let silk = 0.5 + 0.5 * strand.cos();
    let split = ridge((root * 22.0 + x.signum() * 1.2).sin(), 0.20) * smooth(r * 3.0);
    let outline = (PI * ((u - 0.12) / 0.88).clamp(0.0, 1.0))
        .sin()
        .max(0.0)
        .powf(0.66);
    let width = outline * (0.85 - 0.09 * x + 0.06 * silk - 0.34 * split);
    let edge = smooth((width - r) * 25.0);
    let shaft = ridge(x, 0.082 - 0.059 * u);
    let eye = vec2((u - 0.74) * 9.5, (x - 0.10) * 2.45).length();
    let moon = ridge(eye - 0.88, 0.18) * smooth(0.8 + 2.5 * x);
    let iridescence = ridge(u - 0.57 + 0.17 * x * x + 0.07 * x, 0.34);
    let base = vec3(0.17, 0.055, 0.36) + vec3(0.44, 0.19, 0.61) * iridescence;
    let barb = base * (0.64 + 0.50 * silk) + vec3(0.29, 0.20, 0.38) * ridge(width - r, 0.12);
    let c = barb
        .lerp(vec3(0.99, 0.64, 0.85), moon)
        .lerp(vec3(0.92, 0.81, 1.0), shaft);
    rgba(
        c,
        shaft.max(edge * (0.72 + 0.28 * silk)) * smooth(40.0 * u) * smooth(50.0 * (1.0 - u)),
    )
}

// 胧隐。背羽从肩胛后展开，分离时保留各自的弯曲和羽轴。
pub(super) fn feather(fx: &mut Fx) {
    let plume = grid(22, 6, |u, v| {
        let bow = (PI * u).sin();
        let s = v - 0.5;
        vec3(
            s + 0.12 * bow,
            u - 0.5,
            0.19 * bow - 0.38 * s.abs() + 0.29 * u * s,
        )
    });
    fx.mesh("plume", plume, vane);
    for (name, side) in [("左翼蓄势", 1.0), ("右翼蓄势", -1.0)] {
        let shoulder = vec3(23.0 * side, 14.0, -15.0);
        for i in 0..4 {
            let k = i as f32;
            let length = 60.0 - 5.0 * k;
            let root = shoulder + vec3(0.0, -3.0 * k, -1.5 * k);
            let fold = |f, open: f32, shed: f32, scale: f32, c, alpha| {
                let tilt = 1.65 + 0.13 * k - (1.16 - 0.25 * k) * open;
                let lean = -0.20 - 0.09 * k;
                let axis = vec3(
                    side * tilt.sin() * lean.cos(),
                    tilt.cos() * lean.cos(),
                    lean.sin(),
                );
                let drift = vec3(side * (17.0 + 3.0 * k), 10.0 - 8.0 * k, -15.0);
                let p = root + axis * (length * (0.46 * scale + 0.34 * shed)) + drift * shed;
                let rot = vec3(lean + 0.51 * shed, side * shed, -side * (tilt + 0.6 * shed));
                key(
                    f,
                    p,
                    rot,
                    vec3(0.39, 1.0, 0.39) * (length * scale),
                    c,
                    alpha,
                )
            };
            let keys = vec![
                fold(0, 0.0, 0.0, 0.28, 0x8f63cb, 0.0),
                fold(5 + i, 0.29, 0.0, 0.67, 0xb98afb, 0.63),
                fold(14 + i, 0.94, 0.0, 0.98, 0xe5caff, 0.91),
                fold(19, 1.0, 0.0, 1.0, 0xffefff, 0.96),
                fold(24, 1.04, 0.49, 0.74, 0xe4b4ff, 0.73),
                fold(30, 1.06, 1.0, 0.38, 0xa576ff, 0.0),
            ];
            fx.emit(name, Back, "plume", Alpha, false, 0, keys);
        }
    }
    feather_wrap(fx);
    feather_burst(fx);
}

fn feather_wrap(fx: &mut Fx) {
    // 羽轴贴着前臂螺旋前行，羽片横向斜切，羽尖在腕部向外挑起。
    let wrap = grid(24, 6, |u, v| {
        let s = v - 0.5;
        let a = 1.95 * u + 0.96 * s;
        let r = 13.4 + 4.8 * u.powi(3) - 2.0 * s.abs();
        vec3(u - 0.36 * s, r * a.cos(), r * a.sin())
    });
    fx.mesh("wrap", wrap, |u, v| {
        let [r, g, b, a] = vane(u, v);
        let glint = ridge(v - 0.5, 0.14) * (u * PI).sin();
        rgba(
            vec3(r + 0.48 * glint, g + 0.37 * glint, b) + vec3(0.12, 0.032, 0.16),
            a * 1.2,
        )
    });
    for (name, arm, phase) in [("左臂缠羽", LeftArm, 0.0), ("右臂缠羽", RightArm, PI)] {
        for i in 0..3 {
            let a = phase + TAU * i as f32 / 3.0;
            let curl = |f, x, turn, len, radius, color, alpha| {
                key(
                    f,
                    Vec3::X * x,
                    Vec3::X * (a + turn),
                    vec3(len, radius, radius),
                    color,
                    alpha,
                )
            };
            let keys = vec![
                curl(0, 8.0, 0.0, 9.0, 0.94, 0xd5aeff, 0.68),
                curl(5, 7.0, 0.82, 21.0, 1.0, 0xffffff, 0.97),
                curl(13, 8.0, 1.78, 20.0, 1.04, 0xe1bfff, 0.88),
                curl(21, 10.0, 2.53, 19.0, 1.0, 0xffefff, 0.93),
                curl(26, 15.0, 3.35, 15.0, 1.12, 0xd0a2ff, 0.68),
                curl(30, 20.0, 4.1, 11.0, 1.32, 0xa675f9, 0.0),
            ];
            fx.emit(name, arm, "wrap", Alpha, false, 0, keys);
        }
        let wrist = Vec3::X * 24.0;
        let keys = vec![
            spot(0, wrist, 16.0, 0x7a25ff, 0.21),
            spot(5, wrist, 38.0, 0xd08aff, 0.58),
            spot(13, wrist, 46.0, 0x9d58ff, 0.54),
            spot(22, wrist, 34.0, 0xb774ff, 0.51),
            spot(30, wrist, 18.0, 0x9534ff, 0.0),
        ];
        fx.emit(name, arm, "glow", Add, true, 0, keys);
    }
}

fn feather_burst(fx: &mut Fx) {
    // 短刃的两侧绕羽轴扭转，发亮的细脊一路收尖，外侧仍可看见分叉的羽丝。
    let quill = grid(24, 8, |u, v| {
        let s = (v - 0.5) * (1.26 - 0.67 * u);
        let twist = 1.72 * u - 0.66;
        let bow = (PI * u).sin();
        vec3(
            0.34 * bow + s * twist.cos(),
            0.15 * bow + s * twist.sin() - 0.41 * s.abs(),
            u,
        )
    });
    fx.mesh("quill", quill, |u, v| {
        let [r, g, b, alpha] = vane(u, v);
        let edge = ridge(v - 0.50 - 0.24 * (u * PI).sin(), 0.035);
        let spine = ridge(v - 0.5, 0.11 - 0.07 * u);
        let c = vec3(r, g, b) + vec3(0.41, 0.52, 0.69) * (edge + spine);
        rgba(
            c,
            alpha.max(edge * smooth(14.0 * u) * smooth(23.0 * (1.0 - u))),
        )
    });
    let flash = vec![
        spot(0, Vec3::ZERO, 21.0, 0xb469ff, 0.73),
        spot(2, Vec3::ZERO, 49.0, 0xedbcff, 0.91),
        spot(5, Vec3::ZERO, 37.0, 0x9333ff, 0.56),
        spot(10, Vec3::ZERO, 19.0, 0x6d2ada, 0.0),
    ];
    fx.emit("紫羽刃绽放", Impact, "glow", Add, true, 0, flash);
    for i in 0..7 {
        let (dir, rot) = burst_axis(2.4 * i as f32, 1.08 - 0.36 * i as f32);
        let reach = 55.0 + 17.0 * rand(i + 46);
        let cut = |f, origin: f32, len: f32, width, color, alpha| {
            let size = vec3(width, width, len * reach);
            key(f, dir * (origin * reach), rot, size, color, alpha)
        };
        let keys = vec![
            cut(0, 0.0, 0.19, 5.0, 0xb471ff, 0.71),
            cut(2, 0.02, 0.83, 16.0, 0xffebff, 1.0),
            cut(4, 0.13, 0.90, 19.0, 0xe6baff, 0.95),
            cut(7, 0.55, 0.54, 11.0, 0xba73ff, 0.72),
            cut(11, 0.94, 0.19, 3.0, 0x893aff, 0.0),
        ];
        fx.emit("紫羽刃绽放", Impact, "quill", Add, false, 0, keys);
    }

    for i in 0..9 {
        let yaw = 2.4 * i as f32 + 0.59;
        let elevation = 0.96 - 0.21 * i as f32;
        let (dir, _) = burst_axis(yaw, elevation);
        let reach = 46.0 + 20.0 * rand(i + 120);
        let size = 15.0 + 10.0 * rand(i + 183);
        let flutter = 0.77 + 0.46 * rand(i + 227);
        let spin = if i % 2 == 0 { 1.0 } else { -1.0 };
        let loose = |f, travel: f32, lift, turn: f32, scale: f32, color, alpha| {
            let turn = turn * flutter;
            let drift = radial(yaw + PI * 0.5) * (spin * 7.0 * turn.sin());
            let p = dir * (reach * travel) + Vec3::Y * lift + drift;
            let rot = vec3(
                PI * 0.5 - elevation + turn,
                yaw + 0.46 * turn,
                spin * 0.68 * turn,
            );
            key(
                f,
                p,
                rot,
                vec3(0.47, 1.0, 0.35) * (size * scale),
                color,
                alpha,
            )
        };
        let keys = vec![
            loose(0, 0.0, 0.0, 0.0, 0.13, 0xa966f7, 0.0),
            loose(4, 0.46, 2.0, 0.21, 0.77, 0xe9cfff, 0.84),
            loose(9, 0.78, 6.0, 0.93, 1.0, 0xffffff, 0.98),
            loose(16, 0.91, 5.0, 1.89, 0.96, 0xe9c3ff, 0.89),
            loose(23, 0.97, -3.0, 2.65, 0.84, 0xcd90ff, 0.69),
            loose(30, 1.0, -17.0, 3.92, 0.62, 0x954bdf, 0.0),
        ];
        fx.emit("散羽", Impact, "plume", Alpha, false, 0, keys);
    }
}
