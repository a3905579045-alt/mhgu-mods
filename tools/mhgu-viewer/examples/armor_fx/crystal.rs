use super::*;

fn glint(fx: &mut Fx, group: &str, anchor: Anchor, start: u32, p: Vec3, size: f32, tint: u32) {
    let s = vec3(0.72, 1., 1.) * size;
    let ray = |t, angle, k, a| key(t, p, Vec3::Z * angle, s * k, tint, a);
    fx.emit(
        group,
        anchor,
        "spark",
        Add,
        true,
        start,
        vec![
            ray(0, -0.42, 0.1, 0.),
            ray(3, -0.15, 1., 0.94),
            ray(11, 0.4, 0.12, 0.),
        ],
    );
}

// 光鳞。四簇长短不同的鳞共用一条倾斜的轨道，弧线与领鳞同速。
const TILT: f32 = 0.53;
const RADIUS: f32 = 65.;
const HEART: Vec3 = vec3(0., 5., 40.);

// 收束时把整个鳞环翻到胸甲前方，后半圈从腰侧翻上来，避免穿入躯干。
fn orbit(a: f32, radius: f32, front: f32) -> Vec3 {
    let p = radial(a) * radius;
    let (sin, cos) = (front * PI * 0.5).sin_cos();
    let y = p.z * sin;
    let center = (-7. * Vec3::Y).lerp(HEART, front);
    center
        + vec3(
            p.x * TILT.cos() - y * TILT.sin(),
            p.x * TILT.sin() + y * TILT.cos(),
            p.z * cos,
        )
}

fn scale_tex(u: f32, v: f32) -> [f32; 4] {
    let x = (2. * u - 1.).abs();
    let rib = (v + x * (0.24 - 0.09 * v) + 0.028 * (x * PI).sin()) * 5.;
    let flute = (TAU * rib).cos();
    let vein = ridge(rib - rib.round(), 0.105);
    let lip = ridge(x - 0.94, 0.06) + ridge(x, 0.095) + ridge(v - 0.06, 0.045);
    let inlay = ridge((x - 0.53).abs() + 4. * (v - 0.29).abs() - 0.16, 0.053);
    let pearl =
        (0.26 + 0.42 * v + 0.13 * flute + 0.2 * u + 0.48 * (vein + lip + inlay)).clamp(0., 1.);
    let gold = vec3(0.83, 0.33, 0.045).lerp(vec3(1., 1., 0.90), pearl);
    rgba(
        gold * (1. - 0.36 * ridge(x - 0.8, 0.085)),
        0.84 + 0.16 * lip,
    )
}

pub(super) fn scales(fx: &mut Fx) {
    let scale = grid(12, 10, |u, v| {
        let x = 2. * u - 1.;
        let w = (0.21 + 0.33 * smooth(v / 0.26)) * (1. - 0.98 * v.powf(1.45));
        let edge = 0.085 * x.abs() * (1. - v) + 0.024 * (TAU * x).cos();
        vec3(
            x * w,
            0.5 - v - edge,
            w * (0.34 - 0.36 * x.abs()) + 0.14 * v * v,
        )
    });
    fx.mesh("gilt", scale, scale_tex);
    let trail = grid(24, 2, |u, v| {
        radial((u - 1.) * 1.36) * (RADIUS + 3. * (v - 0.5)) + Vec3::Y * (v - 0.5) * 7.
    });
    fx.mesh("silk", trail, |u, v| {
        let d = v - 0.5 - 0.18 * (TAU * u).sin();
        let lace = ridge(d, 0.075) + 0.42 * ridge(d + 0.19, 0.04) + 0.28 * ridge(d, 0.32);
        rgba(
            vec3(1., 0.69 + 0.25 * u, 0.31 + 0.45 * u),
            lace * u * smooth((1. - u) * 6.),
        )
    });
    for i in 0..12 {
        let rank = i % 3;
        let phase = (i / 3) as f32 * PI * 0.5 - rank as f32 * 0.31;
        let facing = ((phase + 5.7) / TAU).round() * TAU;
        let length = [24., 17., 12.][rank as usize];
        let mut plates = Vec::new();
        let mut haloes = Vec::new();
        let mut threads = Vec::new();
        for f in (0..=102).step_by(3) {
            let t = f as f32;
            let gather = smooth((t - 3. * rank as f32) / 17.);
            let front = smooth((t - 75.) / 12.);
            let spend = smooth((t - 80. - 3. * rank as f32) / 16.);
            let a = phase + 0.064 * t - 0.87 * (1. - gather) + 0.68 * spend;
            let flutter = (t * 0.19 + phase * 3.).sin();
            let r = RADIUS + 41. * (1. - gather) + flutter * rank as f32 * 1.7;
            let lift = (1. - gather) * (phase * 2.2 + 1.).cos() * 49. + 3. * flutter;
            let pos = orbit(a, r * (1. - 0.32 * front) * (1. - spend), front)
                + Vec3::Y * lift * (1. - front);
            let spin = vec3(
                0.36 * flutter,
                a + 0.52 + 0.4 * flutter,
                TILT + 0.31 * a.cos(),
            );
            let rot = spin.lerp(vec3(0.1 * flutter, facing, TILT + facing - a), front);
            let size = length * (0.28 + 0.72 * gather) * (1. - 0.9 * spend.powi(2));
            let alpha = smooth((t - rank as f32 * 3.) / 6.) * smooth((1. - spend) * 3.8);
            let shimmer = 0.5 + 0.5 * (2. * a + 0.14 * t).sin();
            plates.push(key(
                f,
                pos,
                rot,
                vec3(0.64, 1., 0.8) * size,
                0xfff9de,
                alpha,
            ));
            haloes.push(key(
                f,
                pos,
                Vec3::ZERO,
                Vec3::splat(size * 1.84),
                0xffb637,
                alpha * (0.21 + 0.22 * shimmer),
            ));
            if rank == 0 {
                threads.push(key(
                    f,
                    -7. * Vec3::Y,
                    vec3(0., a, TILT),
                    Vec3::splat(r / RADIUS),
                    0xffdb86,
                    0.85 * gather * alpha * (1. - front),
                ));
            }
        }
        fx.emit("光鳞", Chest, "gilt", Alpha, false, 0, plates);
        fx.emit("光鳞", Chest, "glow", Add, true, 0, haloes);
        if rank == 0 {
            fx.emit("金丝", Chest, "silk", Add, false, 0, threads);
        }
    }

    // 金粉先从上下两侧汇入，最后一批和光鳞一起收至胸前。
    for i in 0..112 {
        let start = i * 17 % 78;
        let a = rand(1100 + i) * TAU;
        let h = 116. * (rand(1200 + i) - 0.5);
        let size = 1.6 + 3.8 * rand(1300 + i);
        let mut keys = Vec::new();
        for j in 0..=6 {
            let t = j as f32 / 6.;
            let angle = a + t * 1.26;
            let frame = (start + j * 4) as f32;
            let spend = smooth((frame - 79.) / 20.);
            let p = orbit(
                angle,
                RADIUS + 32. * (1. - t).powi(2),
                smooth((frame - 75.) / 12.),
            ) + Vec3::Y * h * (1. - t);
            let s = vec3(0.54, 1., 1.) * size * (1. + spend);
            let color = if j < 3 { 0xffac29 } else { 0xffef9c };
            keys.push(key(
                j * 4,
                p.lerp(HEART, spend),
                Vec3::Z * angle,
                s,
                color,
                (PI * t).sin().max(0.) * (1. - spend),
            ));
        }
        let mote = if i % 4 == 0 { "spark" } else { "fleck" };
        fx.emit("鳞粉", Chest, mote, Add, true, start, keys);
    }
    mend(fx);
}

fn mend(fx: &mut Fx) {
    // 双线花瓣随最后一圈光鳞缩入，再向外舒展一次，白芯只占胸口一小块。
    fx.sprite("corona", |u, v| {
        let p = vec2(u - 0.5, v - 0.5) * 2.;
        let r = p.length();
        let turn = p.y.atan2(p.x) * 8. / TAU + 0.28 * r;
        let x = (turn - turn.round()).abs();
        let petal = ridge(x - 0.24 * (PI * r).sin(), 0.069);
        let ray = ridge(x, 0.17) * ridge(r - 0.52, 0.47);
        let glow = ridge(r, 0.82) * 0.35 + ridge(r, 0.24) * 0.46;
        let amber = vec3(1., 0.95 - 0.31 * r, 0.72 - 0.58 * r);
        rgba(
            amber,
            glow + (0.8 * petal + 0.51 * ray) * smooth((1. - r) * 3.),
        )
    });
    let bloom = |f, angle, size, a| key(f, HEART, Vec3::Z * angle, Vec3::splat(size), 0xfffce0, a);
    fx.emit(
        "回复光辉",
        Chest,
        "corona",
        Add,
        true,
        83,
        vec![
            bloom(0, -0.78, 118., 0.),
            bloom(8, -0.24, 92., 0.69),
            bloom(12, 0.05, 49., 0.92),
            bloom(15, 0.14, 74., 0.83),
            bloom(26, 0.51, 98., 0.),
        ],
    );
    glint(fx, "回复光辉", Chest, 0, HEART, 33., 0xffdd72);
    glint(fx, "回复光辉", Chest, 94, HEART, 79., 0xfff6b5);
    for i in 0..18 {
        let a = i as f32 * TAU / 18.;
        let d = vec3(43. * a.cos(), 31. * a.sin(), 5. + 5. * (a * 3.).sin());
        let speck = |f, p, s, alpha| key(f, p, Vec3::Z * a, Vec3::splat(s), 0xffec9a, alpha);
        fx.emit(
            "回复光辉",
            Chest,
            "spark",
            Add,
            true,
            93 + i % 5,
            vec![
                speck(0, HEART, 1., 0.),
                speck(5, HEART + d * 0.65, 13., 0.91),
                speck(23, HEART + d + Vec3::Y * 24., 1., 0.),
            ],
        );
    }
}

// 锯齿状的主裂缝带两道侧枝。x 横跨一片晶面，y 沿断裂方向。
fn fissure(x: f32, y: f32) -> f32 {
    let fold = |t: f32| (t - t.round()).abs() - 0.25;
    let bend = |t| 0.58 * fold(2.6 * t) + 0.19 * fold(7.7 * t);
    let mut line = ridge(x - bend(y), 0.047);
    for (joint, slope) in [(0.26, 1.6), (0.57, -2.1)] {
        let t = y - joint;
        if (0.0..0.29).contains(&t) {
            let d = x - bend(joint) - slope * t - 0.27 * (fold(8. * t) - fold(0.));
            line = line.max(ridge(d, 0.035) * (1. - smooth(t / 0.29)));
        }
    }
    line
}

// 断口与侧壁分开着色，六个晶面共用一幅展开图。原点在晶柱底部。
fn prism(fx: &mut Fx, cracks: bool) {
    let mut faces = Vec::new();
    for i in 0..6 {
        let mut strip = Vec::new();
        for (v, y, r) in [(1., 0., 0.31), (0.82, 0.18, 0.5), (0.3, 0.69, 0.43)] {
            for edge in [i, i + 1] {
                let u = edge as f32 / 6.;
                let a = u * TAU;
                let h = y + 0.16 * y * (a + 0.6).sin();
                strip.push((radial(a) * r + Vec3::Y * h, vec2(u, v)));
            }
        }
        strip.push((vec3(0.12, 1., 0.05), vec2((i as f32 + 0.5) / 6., 0.)));
        faces.push(strip);
    }
    if cracks {
        fx.mesh("shiver", faces.clone(), |u, v| {
            let x = (u * 6.).fract();
            let d = fissure(x - 0.5, v);
            rgba(vec3(0.68, 0.95, 1.), d + 0.42 * ridge(v - 0.3, 0.034))
        });
    }
    fx.mesh("prism", faces, |u, v| {
        let x = (u * 6.).fract();
        let face = [0.68, 0.32, 0.51, 0.78, 0.23, 0.57][(u * 6.) as usize % 6];
        let seam = ridge(x.min(1. - x), 0.068) + ridge(v - 0.30, 0.022);
        let glint = ridge(v + u * 0.51 - 0.82, 0.068) + 0.45 * ridge(v - u * 0.33 - 0.23, 0.018);
        let facet = if v < 0.3 { 0.92 - face * 0.56 } else { face };
        let l = facet + 0.36 * (0.64 - v) + 0.45 * seam + 0.29 * glint;
        let ice = vec3(0.06, 0.33, 0.65).lerp(vec3(0.97, 1., 1.), l.clamp(0., 1.));
        rgba(
            ice * (1. - 0.42 * fissure(x - 0.5, v)),
            0.64 + 0.31 * seam + 0.18 * glint,
        )
    });
}

fn chip(fx: &mut Fx, anchor: Anchor, start: u32, p: Vec3, dir: Vec3, seed: u32, tint: u32) {
    let speed = 21. + 38. * rand(seed + 11);
    let arc = 12. + 32. * rand(seed + 37);
    let size = vec3(0.49, 1., 0.41) * (4. + 9. * rand(seed + 61));
    let spin = vec3(2. - 6. * rand(seed + 74), 4., 6. * rand(seed + 98) - 3.);
    let mut keys = Vec::new();
    for j in 0..=5 {
        let t = j as f32 * 0.2;
        let pos = p + dir * speed * t + Vec3::Y * t * (arc * 2. - (arc * 2. + 23.) * t);
        let fade = smooth((1. - t) * 2.);
        keys.push(key(
            j * 4,
            pos,
            spin * (t + 0.32),
            size * (0.2 + 0.8 * fade),
            tint,
            fade,
        ));
    }
    let group = match anchor {
        LeftFoot => "左脚碎冰",
        RightFoot => "右脚碎冰",
        _ => "甲壳碎片",
    };
    fx.emit(group, anchor, "prism", Alpha, false, start, keys);
}

// 重盾。背甲正中突起，左右各三节。外缘收成倒钩，中心留一条向下的长脊。
fn dome(x: f32, y: f32) -> Vec3 {
    vec3(x, y - 9., 74. - 0.0065 * x * x - 0.0036 * y * y)
}

fn shell(side: f32, row: u32, u: f32, v: f32) -> Vec3 {
    let width = |t: f32| 24. * (1. - 0.98 * t * t);
    if side == 0. {
        let x = 2. * u - 1.;
        let top = (6. * x.abs() - 6.).min(0.) * (1. - v).powi(3);
        return dome(x * width(v), 48. - v * 110. + top) + Vec3::Z * (1. - x.abs()) * 6.;
    }
    let t = (row as f32 + 0.022 + 0.956 * v) / 3.;
    let hook = u.powi(4) * (1. - v).powi(3);
    let x = width(t) + 1.2 + u * (52. - 42. * t * t) + 9. * hook;
    let y = 48. - t * 110. + u * (14. * t - 11.) + 15. * hook - 5. * (u * PI).sin();
    dome(side * x, y) + Vec3::Z * (PI * v).sin() * 4.
}

fn shell_tex(u: f32, v: f32, center: bool) -> [f32; 4] {
    let x = if center { (u * 2. - 1.).abs() } else { u };
    let edge = x.min(1. - x).min(v).min(1. - v);
    let lip = ridge(edge, 0.053) + 0.54 * ridge(edge - 0.094, 0.019);
    let arc = v + if center {
        x * 0.22
    } else {
        0.23 * (x * PI).sin()
    };
    let band = arc * if center { 5. } else { 3. };
    let flute = ridge(band - band.round(), 0.087);
    let pore = vec2(((x * 6.5).fract() - 0.5) * 0.19, arc - 0.36).length();
    let pearl = ridge(pore, 0.032) * smooth((x - 0.16) * 6.);
    let depth = 0.36 + 0.29 * (band * TAU).sin() + 0.22 * x;
    let blue = vec3(0.035, 0.10, 0.39).lerp(vec3(0.045, 0.63, 0.85), depth);
    let enamel = blue + vec3(0.39, 0.75, 0.93) * (lip + 0.38 * flute);
    rgba(
        enamel.lerp(vec3(1., 0.82, 0.38), pearl),
        0.26 + 0.14 * depth + 0.64 * lip + 0.25 * flute + 0.7 * pearl,
    )
}

pub(super) fn shield(fx: &mut Fx) {
    prism(fx, false);
    for (side, names) in [
        (-1., &["lobeL", "ribL", "finL"][..]),
        (1., &["lobeR", "ribR", "finR"][..]),
        (0., &["keel"][..]),
    ] {
        let center = side == 0.;
        for (index, &name) in names.iter().enumerate() {
            let row = index as u32;
            let p = shell(side, row, 0.5, 0.5);
            let surface = grid(12, 8, |u, v| shell(side, row, u, v) - p);
            fx.mesh(name, surface, move |u, v| shell_tex(u, v, center));
            let ready = vec3(side * 21., 24., 2.) + p * 0.34;
            let turn = vec3(-0.21, side * 0.31, side * 0.13);
            let pose = |f, pos, rot, s, tint, a| key(f, pos, rot, Vec3::splat(s), tint, a);
            let mut keys = if center {
                vec![
                    pose(0, p, Vec3::ZERO, 0.01, 0xffffff, 0.),
                    pose(60, p, Vec3::ZERO, 0.01, 0xffffff, 0.),
                ]
            } else {
                vec![
                    pose(0, ready - Vec3::Y * 9., turn, 0.12, 0x5889ff, 0.),
                    pose(9 + row * 2, ready, turn, 0.37, 0xc5ffff, 1.),
                    pose(24, ready, turn, 0.34, 0x6cbfff, 0.81),
                    pose(46, ready, turn, 0.34, 0xc8faff, 1.),
                    pose(60, ready, turn, 0.34, 0xffffff, 1.),
                ]
            };
            let split = 85 + row * 2;
            let dir = vec3(
                side,
                if center {
                    -0.75
                } else {
                    0.62 - row as f32 * 0.6
                },
                0.38,
            );
            let spin = vec3(1.2, side * 1.9, side * -0.82);
            keys.extend([
                pose(67 + row, p * 1.055, Vec3::ZERO, 1.055, 0xcaffff, 1.),
                pose(73, p, Vec3::ZERO, 1., 0xb8e9ff, 0.86),
                pose(split, p, Vec3::ZERO, 1., 0xeaffff, 1.),
                pose(split + 6, p + dir * 27., spin * 0.38, 0.73, 0x94dcff, 0.82),
                pose(
                    split + 18,
                    p + dir * 62. - Vec3::Y * 42.,
                    spin,
                    0.09,
                    0x467dff,
                    0.,
                ),
            ]);
            fx.emit("甲壳盾面", Chest, name, Alpha, false, 0, keys);
            if !center {
                glint(fx, "肩甲闪光", Chest, 6 + row * 3, ready, 22., 0x96f4ff);
                glint(fx, "肩甲闪光", Chest, 42 + row * 2, ready, 16., 0x8ceaff);
            }
            for j in 0..7 {
                let seed = 2300 + 50 * (side + 1.) as u32 + 10 * row + j;
                let point = shell(side, row, rand(seed), rand(seed + 200));
                let fly = vec3(point.x * 0.018, point.y * 0.012, 0.68 - rand(seed + 400));
                chip(fx, Chest, split + j % 4, point, fly, seed, 0x74cbff);
            }
        }
    }
    let contact = dome(0., 0.) + Vec3::Z * 8.;
    glint(fx, "受击波纹", Chest, 60, contact, 87., 0xb5f6ff);
    let wave = |f, s, a| key(f, contact, Vec3::ZERO, Vec3::splat(s), 0x83e7ff, a);
    fx.emit(
        "受击波纹",
        Chest,
        "ring",
        Add,
        false,
        60,
        vec![wave(0, 9., 0.), wave(3, 57., 0.76), wave(13, 173., 0.)],
    );
    let fault = grid(24, 14, |u, v| {
        let x = (u - 0.5) * 146.;
        let y = (0.5 - v) * 100.;
        dome(x, y) + Vec3::Z * 7.
    });
    fx.mesh("fault", fault, |u, v| {
        let p = vec2(u - 0.5, v - 0.5) * 2.;
        let a = p.y.atan2(p.x) * 9. / TAU;
        let r = p.length();
        let t = (48. + 50. * p.y) / 110.;
        let edge = 74. - 66. * t * t - 73. * p.x.abs();
        let line = fissure(a - a.round(), r) * smooth(edge / 6.) * smooth((p.y + 0.83) * 9.);
        rgba(
            vec3(0.59, 0.93, 1.),
            (line + 0.22 * ridge(r, 0.4)) * smooth((1. - r) * 4.),
        )
    });
    let crack = |f, s, a| key(f, Vec3::ZERO, Vec3::ZERO, Vec3::splat(s), 0xd1ffff, a);
    fx.emit(
        "受击波纹",
        Chest,
        "fault",
        Add,
        false,
        73,
        vec![
            crack(0, 1., 0.),
            crack(3, 1., 0.44),
            crack(10, 1., 0.69),
            crack(13, 1.015, 1.),
            crack(18, 1.18, 0.),
        ],
    );
}

// 不动如山。每片霜叶由一条渐细的主茎和两级镜像的侧枝组成。
fn rime(u: f32, v: f32) -> [f32; 4] {
    let p = vec2((u - 0.5).abs() * 0.68, v);
    let needle = |base: Vec2, d: Vec2, w: f32| {
        let t = ((p - base).dot(d) / d.length_squared()).clamp(0., 1.);
        (p - base - t * d).length() / (w * (1. - 0.84 * t))
    };
    let mut dist = needle(vec2(0., 0.03), vec2(0., 0.96), 0.023);
    for (i, length) in [0.10, 0.17, 0.28, 0.23, 0.16, 0.08].into_iter().enumerate() {
        let base = vec2(0., 0.13 + 0.134 * i as f32);
        let branch = vec2(0.866, 0.5) * length;
        dist = dist.min(needle(base, branch, 0.014));
        for t in [0.4, 0.65, 0.8] {
            let twig = vec2(0., length * (1. - t) * 0.69);
            dist = dist.min(needle(base + t * branch, twig, 0.008));
        }
    }
    let grain = 0.84 + 0.16 * (p.x * 374. + (v * 92.).sin() * 7.).cos();
    let core = ridge(dist, 1.2);
    let ice = vec3(0.21, 0.59, 0.97).lerp(vec3(0.84, 1., 1.), core);
    rgba(
        ice,
        (0.78 * core + 0.32 * ridge(dist, 4.3)) * grain * smooth(v * 9.),
    )
}

fn snowfield(fx: &mut Fx) {
    fx.mesh(
        "fern",
        grid(1, 1, |u, v| vec3((u - 0.5) * 0.68, 0., v)),
        rime,
    );
    for i in 0..12 {
        let a = PI * i as f32 / 6. + 0.21;
        let d = radial(a);
        let radius = if i % 2 == 0 { 84. } else { 52. };
        let axis = Vec3::Y * a;
        let base = Vec3::Y * 1.2;
        let leaf = |f, k, alpha| key(f, base, axis, Vec3::splat(k * radius), 0xcbfaff, alpha);
        fx.emit(
            "霜纹",
            Root,
            "fern",
            Add,
            false,
            0,
            vec![
                leaf(0, 0.08, 0.),
                leaf(12 + i % 4, 0.41, 0.54),
                leaf(49, 0.89, 0.68),
                leaf(60, 1., 0.96),
                leaf(73, 1., 0.71),
                leaf(91, 1., 0.74),
                leaf(101 + i % 6, 1.09, 0.),
            ],
        );
        glint(
            fx,
            "霜纹",
            Root,
            56 + i % 6,
            base + d * radius * 0.84,
            15.,
            0xd9ffff,
        );
        for start in [30 + i * 2, 89 + i % 5] {
            let drift = |f, r, h, s, alpha| {
                key(
                    f,
                    d * r + Vec3::Y * h,
                    Vec3::Z * (a * 0.1),
                    vec3(1.6, 0.67, 1.) * s,
                    0x93dfff,
                    alpha,
                )
            };
            fx.emit(
                "寒雾",
                Root,
                "mist",
                Add,
                true,
                start,
                vec![
                    drift(0, 12., 6., 16., 0.),
                    drift(9, radius * 0.58, 9., 37., 0.24),
                    drift(27, radius * 1.23, 18., 54., 0.),
                ],
            );
        }
    }
}

pub(super) fn frost(fx: &mut Fx) {
    snowfield(fx);
    prism(fx, true);
    for (foot, group, side, seed) in [
        (LeftFoot, "左脚结晶", 1., 3100),
        (RightFoot, "右脚结晶", -1., 3400),
    ] {
        for i in 0..9 {
            let a = side * (TAU * i as f32 / 9. + 0.24);
            let d = radial(a);
            let p = d * (14. + 3. * rand(seed + i)) - Vec3::Y * 5.;
            let tilt = 0.12 + 0.35 * rand(seed + i + 12);
            let rot = vec3(tilt, a, 0.);
            let height = 22. + 21. * rand(seed + i + 24) + 11. * a.sin().abs();
            let size = vec3(11. + 4. * rand(seed + i + 36), height, 11.);
            let axis = (d * tilt.sin() + Vec3::Y * tilt.cos()) * height;
            let start = 14 + i * 7 % 19;
            let split = 94 + i * 3 % 5;
            let ice =
                |f, k, tint, alpha| key(f - start, p, rot, size * vec3(1., k, 1.), tint, alpha);
            let release = radial(a + 0.36) * 16. + Vec3::Y * 7.;
            fx.emit(
                group,
                foot,
                "prism",
                Alpha,
                false,
                start,
                vec![
                    ice(start, 0.03, 0x4978b8, 0.),
                    ice(44, 0.57, 0x76d6ff, 0.78),
                    ice(52, 0.91, 0xabe3ff, 0.92),
                    ice(60, 1.05, 0xf3ffff, 1.),
                    ice(67, 1., 0xadf3ff, 0.93),
                    ice(split, 1., 0xe4ffff, 1.),
                    key(
                        split + 6 - start,
                        p + release,
                        rot + Vec3::X,
                        size * 0.53,
                        0x90cdff,
                        0.74,
                    ),
                    key(
                        split + 13 - start,
                        p + 2. * release - Vec3::Y * 12.,
                        rot + Vec3::X * 2.,
                        size * 0.08,
                        0x649bfa,
                        0.,
                    ),
                ],
            );
            let fracture = |f, alpha| key(f, p, rot, size * 1.004, 0xd3ffff, alpha);
            fx.emit(
                group,
                foot,
                "shiver",
                Add,
                false,
                split - 8,
                vec![
                    fracture(0, 0.),
                    fracture(5, 0.83),
                    fracture(8, 1.),
                    fracture(10, 0.),
                ],
            );
            glint(fx, group, foot, 58 + i % 5, p + axis, 16., 0xccffff);
            for j in 0..4 {
                let n = seed + 90 + i * 4 + j;
                let origin = p + axis * (0.27 + 0.57 * rand(n));
                let dir = radial(a + rand(n + 100) - 0.5);
                chip(fx, foot, split + j % 3, origin, dir, n, 0xc5f6ff);
            }
        }
    }
}
