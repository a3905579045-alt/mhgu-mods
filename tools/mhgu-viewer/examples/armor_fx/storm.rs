use super::*;

type Strips = Vec<Vec<(Vec3, Vec2)>>;
pub(super) const ARMS: [(&str, Anchor, f32); 2] =
    [("左臂电弧", LeftHand, -1.), ("右臂电弧", RightHand, 1.)];

fn radial(angle: f32, radius: f32) -> Vec3 {
    vec3(angle.sin(), 0., angle.cos()) * radius
}

// Cross two ribbons on the same spine. Transport the transverse axis through
// each kink so even a bolt viewed along one sheet keeps a continuous core.
pub(super) fn trace(strips: &mut Strips, points: &[Vec3], width: f32, tip: f32) {
    let last = points.len() - 1;
    let mut side = (points[1] - points[0]).normalize().any_orthonormal_vector();
    let mut sheets: [Vec<_>; 4] = std::array::from_fn(|_| Vec::with_capacity(2 * points.len()));
    for (i, &p) in points.iter().enumerate() {
        let t = i as f32 / last as f32;
        let tangent = (points[(i + 1).min(last)] - points[i.saturating_sub(1)]).normalize();
        let up = tangent
            .cross(side)
            .normalize_or(tangent.any_orthonormal_vector());
        side = up.cross(tangent);
        let w = width * (1. - (1. - tip) * t * t) * (0.87 + 0.25 * rand(i as u32 + 84));
        // Pin u=0.5 to the spine. A single quad across the full width would
        // cut the luminous centre across its diagonal at tight turns.
        for (sheet, axis) in sheets.iter_mut().zip([-side, side, -up, up]) {
            sheet.push((p, vec2(0.5, t)));
            sheet.push((p + axis * w, vec2(1., t)));
        }
    }
    strips.extend(sheets);
}

// Preserve the authored junctions exactly. Only fracture the spans between them.
pub(super) fn bolt(strips: &mut Strips, knots: &[Vec3], width: f32, tip: f32, seed: u32) {
    let mut path = vec![knots[0]];
    for (i, pair) in knots.windows(2).enumerate() {
        let delta = pair[1] - pair[0];
        let n = (delta.length() / (3. + width * 0.5)).round().clamp(2., 9.) as u32;
        for j in 1..n {
            let s = seed + 37 * i as u32 + 3 * j;
            let jitter = vec3(rand(s), rand(s + 1), rand(s + 2)) - Vec3::splat(0.5);
            path.push(pair[0] + (delta * j as f32 + jitter * delta.length() * 0.76) / n as f32);
        }
        path.push(pair[1]);
    }
    trace(strips, &path, width, tip);
}

// Straight alpha. A white filament inside a coloured sheath, with a much
// thinner intermittent return channel that separates at the hottest spots.
pub(super) fn plasma(u: f32, v: f32, edge: Vec3) -> [f32; 4] {
    let wave = (v * 73.).sin() * (v * 19.).cos();
    let x = 2. * u - 1. + 0.018 * wave;
    let hot = (-x * x * (84. + 24. * wave)).exp();
    let echo = (-520. * (x - 0.28 - 0.13 * wave).powi(2)).exp() * smooth(wave + 0.34);
    let haze = (-5.8 * x * x).exp();
    let rgb = edge.lerp(Vec3::ONE, (hot * 1.45 + 0.4 * echo).min(1.));
    let alpha = 0.64 * hot + 0.31 * haze + 0.32 * echo;
    [rgb.x, rgb.y, rgb.z, alpha.min(1.)]
}

pub(super) fn kirin(fx: &mut Fx) {
    // 前臂局部 +X 从肘指向腕。让细丝分开一小段再汇回主线，保留圈间空隙。
    let path: Vec<_> = (0..=50)
        .map(|i| {
            let t = i as f32 / 50.;
            let angle = TAU * 1.68 * t + 0.13 * (21. * t).sin() + 0.16 * rand(710 + i);
            let r = 12.4 + 2.1 * rand(810 + i);
            vec3(
                26. * t + 1.6 * rand(910 + i),
                r * angle.cos(),
                r * angle.sin(),
            )
        })
        .collect();
    let mut strips = Vec::new();
    trace(&mut strips, &path, 3.9, 0.77);
    for i in [4, 19, 36] {
        let mut thread = path[i..=i + 8].to_vec();
        for (j, p) in thread.iter_mut().enumerate() {
            let lift = (PI * j as f32 / 8.).sin();
            *p += vec3(2.6, p.y * 0.2, p.z * 0.2) * lift;
        }
        trace(&mut strips, &thread, 2.4, 0.38);
    }
    fx.mesh("silk", strips, |u, v| {
        let mut texel = plasma(u, v, vec3(0.052, 0.43, 1.));
        let pulse = (v * 45. + (v * 23.).sin()).cos();
        texel[3] *= (1.08 + 0.16 * pulse) * smooth(24. * v.min(1. - v));
        texel
    });
    fx.sprite("dew", |u, v| {
        let p = vec2(2. * u - 1., 2. * v - 1.).abs();
        let core = ridge(p.x + 0.56 * p.y, 0.32);
        let ray = ridge(p.x, 0.055) * ridge(p.y, 1.) + ridge(p.y, 0.07) * ridge(p.x, 0.67);
        let halo = (-5. * p.length_squared()).exp();
        rgba(
            vec3(0.24, 0.62, 1.).lerp(Vec3::ONE, core),
            core + ray + 0.32 * halo,
        )
    });

    let blue = 0x479eff;
    let white = 0xe3faff;
    for (coil, arm, glints, hand, phase, lag) in [
        ("左臂螺旋电丝", LeftArm, "左手电光", LeftHand, 0., 0),
        ("右臂螺旋电丝", RightArm, "右手电光", RightHand, PI, 2),
    ] {
        let spin = |frame: u32| phase - 0.066 * frame as f32;
        let strand = |f, color, a| key(f, Vec3::ZERO, Vec3::X * spin(f), Vec3::ONE, color, a);
        let mut winding = vec![strand(0, blue, 0.34)];
        for i in 0..7 {
            let start = 15 * i + lag;
            winding.extend([
                strand(start + 3, white, 0.96),
                strand(start + 6, 0x82caff, 0.58),
                strand(start + 8, 0xe3fcff, 0.85),
                strand(start + 13, 0x87ceff, 0.54),
            ]);

            // 电光沿旋转中的螺旋传到腕部，手边只留一颗短暂游离的光点。
            let run = (0..=10)
                .map(|f| {
                    let p = glam::Quat::from_rotation_x(spin(start + f)) * path[5 * f as usize];
                    let a = 0.67 * ridge(f as f32 - 5., 5.);
                    spot(f, p, 19., 0x6ccfff, a)
                })
                .collect();
            fx.emit(coil, arm, "glow", Add, true, start, run);

            let angle = phase + 2.4 * i as f32;
            let p = radial(angle, 13.) + Vec3::Y * (5. * (angle * 1.7).sin());
            let drift = radial(angle + 0.87, 5.) + Vec3::Y * 4.;
            let keys = vec![
                spot(0, p, 4., blue, 0.),
                spot(2, p + drift * 0.35, 13., white, 0.92),
                spot(4, p + drift * 0.7, 8., 0x8adfff, 0.61),
                spot(8, p + drift, 3., blue, 0.),
            ];
            fx.emit(glints, hand, "dew", Add, true, start + 10, keys);
        }
        winding.push(strand(108, blue, 0.));
        fx.emit(coil, arm, "silk", Add, false, 0, winding);
    }
}

fn spray(fx: &mut Fx, anchor: Anchor, start: u32, origin: Vec3, span: f32, tint: u32) {
    let i = start * 109 + (span * 27.) as u32;
    let d = radial(TAU * rand(i), 1.) + Vec3::Y * (rand(i + 1) * 1.65 - 0.51);
    let rot = Vec3::Z * (-d.x).atan2(d.y);
    let extent = vec3(0.041, 0.25, 0.01) * span;
    let spark = |f, t, size, color, a| {
        let p = origin + (d * t - Vec3::Y * 0.45 * t * t) * span;
        key(f, p, rot, extent * size, color, a)
    };
    let keys = vec![
        spark(0, 0.04, 0.45, 0xffffff, 0.18),
        spark(2, 0.39, 1., 0xffffcf, 0.98),
        spark(5, 0.7, 0.5, tint, 0.8),
        spark(9 + (rand(i + 2) * 10.) as u32, 1., 0.08, tint, 0.),
    ];
    fx.emit("电火花", anchor, "fleck", Add, true, start, keys);
}

pub(super) fn charge(fx: &mut Fx) {
    let mint = |u, v| {
        let mut texel = plasma(u, v, vec3(0.01, 1., 0.52));
        let tooth = (v * 5.).fract();
        texel[0] *= 0.32 + 0.62 * tooth.powi(3);
        texel[3] *= (1.04 + 0.23 * tooth) * smooth(9. * (1. - v));
        texel
    };

    // 三簇锯齿从掌缘向不同高度分叉，中心留空。两手错开半圈，只放电一次。
    let mut strips = Vec::new();
    for (i, tilt) in [0.56, -0.82, 0.19].into_iter().enumerate() {
        let angle = TAU * i as f32 / 3.;
        let out = (radial(angle, 1.) + Vec3::Y * tilt).normalize();
        let side = radial(angle + PI * 0.5, 1.);
        let up = out.cross(side);
        let joint = out * 19. + side * 5.;
        let spike = [
            out * 12. - side * 2.,
            joint,
            out * 16. + up * 4.,
            out * 34. - side * 7. + up * 9.,
        ];
        let tine = [joint, joint - up * 6., out * 29. + side * 12. - up * 11.];
        let seed = 110 + 100 * i as u32;
        bolt(&mut strips, &spike, 5.4, 0.24, seed);
        bolt(&mut strips, &tine, 3.9, 0.08, seed + 42);
    }
    fx.mesh("crown", strips, mint);

    let mut strips = Vec::new();
    let joint = vec3(9., 15., 4.);
    let path = [
        vec3(0., 11., -5.),
        joint,
        vec3(7., 13., -3.),
        vec3(17., 10., -10.),
        vec3(23., 12., -4.),
    ];
    let fork = [joint, vec3(14., 11., 10.), vec3(19., 4., 15.)];
    bolt(&mut strips, &path, 4.5, 0.25, 374);
    bolt(&mut strips, &fork, 3.4, 0.08, 406);
    // A shorter return below the wrist keeps the flicker visible when the arm rolls.
    let underside = [
        vec3(2., -9., -12.),
        vec3(7., -15., -6.),
        vec3(12., -13., -10.),
        vec3(20., -15., 1.),
    ];
    bolt(&mut strips, &underside, 3.1, 0.14, 436);
    fx.mesh("prong", strips, mint);

    let green = 0x21ffae;
    let lime = 0xcaff6b;
    for (burst, hand, arcs, arm, phase, lag) in [
        ("左手放电", LeftHand, "左臂分叉电弧", LeftArm, 0., 0),
        ("右手放电", RightHand, "右臂分叉电弧", RightArm, PI, 7),
    ] {
        let flash = |f, turn, size, color, a| {
            key(
                f,
                Vec3::ZERO,
                Vec3::Y * (phase + turn),
                Vec3::splat(size),
                color,
                a,
            )
        };
        let keys = vec![
            flash(0, 0., 0.86, green, 0.66),
            flash(2, 0.11, 1., 0xf3ffdc, 1.),
            flash(4, 0.19, 1.04, lime, 0.73),
            flash(9, 0.24, 1.08, green, 0.),
        ];
        fx.emit(burst, hand, "crown", Add, false, 0, keys);
        fx.emit(
            burst,
            hand,
            "glow",
            Add,
            true,
            0,
            vec![
                spot(0, Vec3::ZERO, 38., green, 0.44),
                spot(2, Vec3::ZERO, 64., 0x64ffd2, 0.93),
                spot(6, Vec3::ZERO, 24., green, 0.),
            ],
        );

        // 短弧沿前臂跳向腕部。暗下去时换到另一侧，再收成一截叉尖。
        for (i, start) in [0, 15 + lag, 33 + lag, 59 + lag, 76 + lag, 92 + lag]
            .into_iter()
            .enumerate()
        {
            let angle = phase + 2.4 * i as f32;
            let jump = |f, x, len, turn, color, a| {
                key(
                    f,
                    Vec3::X * x,
                    Vec3::X * (angle + turn),
                    vec3(len, 1.17, 1.17),
                    color,
                    a,
                )
            };
            let keys = vec![
                jump(0, 1., 0.33, 0., green, 0.),
                jump(2, 2., 0.93, 0.14, 0xbaffec, 0.93),
                jump(4, 5., 0.87, 0.22, green, 0.17),
                jump(5, 7., 0.78, 1.96, green, 0.07),
                jump(6, 9., 0.74, 2.02, lime, 0.82),
                jump(10, 22., 0.22, 2.18, green, 0.),
            ];
            fx.emit(arcs, arm, "prong", Add, false, start, keys);
        }
    }
}

// One trunk with four primary forks at different depths. Keep the branches
// in a separate mesh so their far tips can die before the trunk cools.
fn thunderhead(fx: &mut Fx) {
    let red = |u, v| plasma(u, v, vec3(1., 0.023, 0.056));
    let a = vec3(21., 311., -27.);
    let b = vec3(-19., 241., 34.);
    let c = vec3(35., 167., 8.);
    let d = vec3(-24., 111., -7.);
    let path = [
        vec3(-38., 448., 6.),
        vec3(-57., 389., 28.),
        vec3(5., 347., 9.),
        a,
        vec3(43., 319., -18.),
        b,
        vec3(4., 212., 24.),
        vec3(-4., 191., 21.),
        c,
        vec3(14., 169., 7.),
        d,
        vec3(-18., 76., 24.),
        vec3(13., 44., -3.),
        vec3(2., 48., 1.),
        Vec3::ZERO,
    ];
    let mut strips = Vec::new();
    bolt(&mut strips, &path, 28., 0.78, 3201);
    bolt(
        &mut strips,
        &[b, vec3(-35., 210., 29.), vec3(8., 178., 27.), c],
        6.,
        0.22,
        2136,
    );
    fx.mesh("stroke", strips, red);

    let mut strips = Vec::new();
    for (i, (root, reach)) in [
        (a, vec3(142., -217., -73.)),
        (b, vec3(-137., -184., -82.)),
        (c, vec3(82., -155., 97.)),
        (d, vec3(-55., -121., 81.)),
    ]
    .into_iter()
    .enumerate()
    {
        let side = vec3(reach.z, 0., -reach.x);
        let p = root + reach * 0.29 + side * 0.12;
        let q = root + reach * 0.65 - side * 0.16;
        let end = root + reach;
        let seed = 1700 + 200 * i as u32;
        let arm = [
            root,
            p,
            p - Vec3::Y * 27.,
            q,
            q - reach * 0.09 + side * 0.19,
            end,
        ];
        bolt(&mut strips, &arm, 13. - i as f32, 0.045, seed);
        let split = [p, p + side * 0.24, p + reach * 0.42 + side * 0.32];
        bolt(&mut strips, &split, 6.8, 0.07, seed + 41);
        let barb = [q, q - side * 0.2 - Vec3::Y * 25., end - side * 0.5];
        bolt(&mut strips, &barb, 5.2, 0.04, seed + 72);
    }
    fx.mesh("bough", strips, red);

    let mut strips = Vec::new();
    let joint = vec3(-6., 16., 47.);
    let arc = [
        Vec3::ZERO,
        vec3(3., -2., 24.),
        joint,
        vec3(7., 11., 66.),
        vec3(2., 0., 111.),
    ];
    bolt(&mut strips, &arc, 9., 0.065, 1001);
    bolt(
        &mut strips,
        &[joint, vec3(-25., 7., 56.), vec3(-39., 24., 77.)],
        5.1,
        0.05,
        1030,
    );
    fx.mesh("crawl", strips, red);
}

pub(super) fn thunder(fx: &mut Fx) {
    thunderhead(fx);
    let zero = Vec3::ZERO;
    let scarlet = 0xff172c;
    let hot = 0xffebdf;

    // F0–51. Thin red leaders climb from the wound. The knot of light
    // contracts for a single dark beat before the main stroke connects.
    for i in 0..24 {
        let start = i * 2;
        let p = radial(i as f32 * 2.4, 18. + 54. * rand(681 + i));
        let height = Vec3::Y * (16. + 82. * rand(731 + i));
        let keys = vec![
            spot(0, height + p, 7., scarlet, 0.),
            spot(4, height * 0.8 + p, 19., 0xff6649, 0.91),
            spot(10, zero, 6., scarlet, 0.),
        ];
        fx.emit("前导电弧", Target, "spark", Add, true, start, keys);
    }
    for i in 0..10 {
        let rot = vec3(-0.61 - rand(900 + i) * 0.92, i as f32 * 2.4, 0.);
        let size = 0.24 + i as f32 * 0.067;
        let lead = |f, h, a| key(f, zero, rot, vec3(0.46, 0.43, h * size), 0xff615b, a);
        let keys = vec![
            lead(0, 0.1, 0.),
            lead(2, 1., 0.88),
            lead(5, 0.74, 0.51),
            lead(7, 0.2, 0.),
        ];
        fx.emit("前导电弧", Target, "crawl", Add, false, 9 + i * 4, keys);
    }
    fx.emit(
        "前导电弧",
        Target,
        "glow",
        Add,
        true,
        0,
        vec![
            spot(0, zero, 26., scarlet, 0.08),
            spot(29, zero, 67., scarlet, 0.37),
            spot(45, zero, 103., scarlet, 0.63),
            spot(50, zero, 42., 0xff6651, 0.87),
            spot(51, zero, 24., scarlet, 0.),
        ],
    );

    // Hold the upper end in the sky. Both meshes share the same transform,
    // leaving a 121 cm gap at F51 and closing it exactly at F52.
    for (mesh, peak, tail) in [("stroke", 0.98, 0.48), ("bough", 0.85, 0.13)] {
        let strike = |f, h: f32, w, color, alpha| {
            let origin = Vec3::Y * (448. * (1. - h));
            key(f, origin, zero, vec3(w, h, w), color, alpha)
        };
        let keys = vec![
            strike(0, 0.1, 0.4, scarlet, 0.),
            strike(3, 0.46, 0.62, 0xff5052, 0.42),
            strike(4, 0.73, 0.8, 0xff7566, 0.66),
            strike(5, 1., 1., 0xffffff, peak),
            strike(7, 1., 1., hot, peak * 0.86),
            strike(9, 1., 0.96, 0xff3f42, tail),
            strike(10, 1., 1.05, 0xffb298, peak * 0.73),
            strike(13, 1., 1., scarlet, tail * 0.53),
            strike(17, 1., 1., scarlet, 0.),
        ];
        fx.emit("主雷与分支", Target, mesh, Add, false, 47, keys);
    }

    // Impact is centred on the struck part, with no assumed ground plane.
    fx.emit(
        "命中闪光",
        Target,
        "glow",
        Add,
        true,
        52,
        vec![
            spot(0, zero, 92., hot, 1.),
            spot(2, zero, 157., 0xff664a, 0.86),
            spot(5, zero, 111., scarlet, 0.63),
            spot(16, zero, 66., scarlet, 0.),
        ],
    );
    let flash = |f, w, h, color, a| key(f, zero, Vec3::Z * -0.17, vec3(w, h, 1.), color, a);
    fx.emit(
        "命中闪光",
        Target,
        "spark",
        Add,
        true,
        52,
        vec![
            flash(0, 203., 87., hot, 1.),
            flash(2, 285., 55., 0xffc6ab, 0.91),
            flash(7, 126., 24., scarlet, 0.),
        ],
    );
    for i in 0..16 {
        let rot = vec3(0.38 - rand(821 + i) * 0.87, i as f32 * 2.4, 0.);
        let size = if i < 8 {
            0.86 + 0.37 * rand(i)
        } else {
            0.3 + 0.46 * rand(i)
        };
        let fork = |f, r, color, a| key(f, zero, rot, vec3(size, size, r * size), color, a);
        let keys = vec![
            fork(0, 0.14, hot, 0.22),
            fork(2, 0.82, hot, 0.94),
            fork(4, 1., 0xff7259, 0.72),
            fork(8, 1.1, scarlet, 0.),
        ];
        let delay = if i < 8 { i % 3 } else { i * 2 - 12 };
        fx.emit("残留电弧", Target, "crawl", Add, false, 52 + delay, keys);
    }
    for i in 0..64 {
        spray(
            fx,
            Target,
            52 + i % 9,
            zero,
            43. + 109. * rand(321 + i),
            scarlet,
        );
    }
}
