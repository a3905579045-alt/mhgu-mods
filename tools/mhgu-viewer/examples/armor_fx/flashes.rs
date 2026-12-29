use super::*;

// 百战。三次怒态各闪一次，保留同一个起点，余光沿眼角向外拉长。
pub(super) fn glare(fx: &mut Fx) {
    fx.sprite("glint", |u, v| {
        let x = 2. * u - 1.;
        let y = 2. * v - 1. - 0.32 * x * x;
        let taper = 1. - x.abs();
        let slit = ridge(y, 0.03 + 0.14 * taper.powi(4));
        let fringe = ridge(y, 0.15 + 0.53 * taper);
        let c = vec3(0.87, 0.01, 0.51).lerp(vec3(1., 0.77, 0.88), slit * slit);
        rgba(c, (slit + 0.36 * fringe) * smooth(taper * 1.6))
    });
    for stage in 0..3 {
        let frame = 11 + stage * 26;
        let span = 1. + 0.14 * stage as f32;
        let sweep =
            |f, x, w, h, a| card(f, vec3(x, 0., 0.8), -0.12, vec2(w * span, h), 0xffffff, a);
        fx.emit(
            "眼角流光",
            Eye,
            "glint",
            Add,
            true,
            frame,
            vec![
                sweep(0, 0., 3., 2., 0.),
                sweep(2, -3., 16., 5., 0.88),
                sweep(3, -9., 43., 6., 1.),
                sweep(6, -15., 48., 3., 0.72),
                sweep(11, -25., 21., 1., 0.),
            ],
        );
        let eye = vec3(0., 0., 0.6);
        for (mesh, size, c) in [("glow", 17., 0xf60070), ("spark", 24., 0xff77dd)] {
            fx.emit(
                "紫红眼光",
                Eye,
                mesh,
                Add,
                true,
                frame,
                vec![
                    spot(0, eye, 2., c, 0.),
                    spot(2, eye, size * 0.72, c, 0.95),
                    spot(3, eye, size * span, c, 1.),
                    spot(5, eye, size * 0.55, c, 0.79),
                    spot(10, eye, 1., c, 0.),
                ],
            );
        }
    }
}

// 英雄守护。短暂亮起的岩甲纹路与脱落的岩屑共用同一块棱面。
pub(super) fn guard(fx: &mut Fx) {
    let mut pieces = Vec::new();
    let corner = |i: u32| {
        let i = i % 6;
        let a = i as f32 * TAU / 6. + rand(91 + i) * 0.49;
        let r = 0.44 + 0.19 * rand(40 + i);
        vec3(r * a.cos(), r * 0.76 * a.sin(), 0.)
    };
    for i in 0..6 {
        let u = i as f32 / 6.;
        pieces.push(vec![
            (corner(i), vec2(u + 0.01, 1.)),
            (corner(i + 1), vec2(u + 0.15, 1.)),
            (vec3(0.06, 0.13, 0.15), vec2(u + 0.08, 0.)),
        ]);
    }
    fx.mesh("basalt", pieces, |u, v| {
        let rock = [0.6, 0.33, 0.46, 0.18, 0.24, 0.51][(6. * u) as usize];
        let hot = ridge(v - 0.91, 0.125) * (0.51 + 0.49 * (u * 31.).sin().abs());
        let split = ridge((6. * u).fract() - 0.5, 0.035) * smooth(2. * v - 0.85);
        let faces = vec3(0.7, 0.44, 0.31) * rock;
        rgba(
            faces + vec3(1., 0.58, 0.17) * (hot + 0.33 * split),
            0.91 + hot,
        )
    });
    let hit = vec3(-21., 8., 22.);
    for (i, off) in [
        Vec3::ZERO,
        vec3(-12., 7., -6.),
        vec3(1., 13., -1.),
        vec3(13., 6., 2.),
        vec3(10., -7., 2.),
    ]
    .into_iter()
    .enumerate()
    {
        let p = hit + off;
        let face = |f, k, a| {
            key(
                f,
                p,
                vec3(0.04, -0.38, -0.12 + i as f32 * 0.73),
                vec3(17., 15., 17.) * k,
                0xffe8ce,
                a,
            )
        };
        fx.emit(
            "岩甲",
            Chest,
            "basalt",
            Alpha,
            false,
            30 + i as u32 % 3,
            vec![
                face(0, 0.65, 0.),
                face(2, 1., 0.88),
                face(5, 1.02, 0.76),
                face(10, 0.78, 0.),
            ],
        );
    }
    for (mesh, size, c) in [("glow", 54., 0xff6823), ("spark", 81., 0xffdb82)] {
        let p = hit + Vec3::Z * 5.;
        fx.emit(
            "卸力火花",
            Chest,
            mesh,
            Add,
            true,
            30,
            vec![
                spot(0, p, 2., c, 0.),
                spot(1, p, size * 0.56, c, 1.),
                spot(4, p, size, c, 0.98),
                spot(7, p, size * 0.35, c, 0.),
            ],
        );
    }
    for i in 0..13 {
        let a = (i as f32 + 0.38 * rand(i + 72)) * TAU / 13.;
        let d = vec3(0.84 * a.cos() - 0.22, a.sin(), 0.45 + 0.3 * rand(i + 29));
        let speed = 2.4 + rand(53 + i) * 2.7;
        let stone = i % 3 == 0;
        let scale = if stone {
            vec3(9., 7., 6.)
        } else {
            vec3(19., 2.5, 1.)
        };
        let keys = (0..=8)
            .map(|n| {
                let t = n as f32 * 2.;
                let pos =
                    hit + d * (speed * t * (1. - 0.029 * t)) + Vec3::Y * (1.3 * t - 0.17 * t * t);
                let rot = if stone {
                    vec3(0.2 * t, 0.14 * t, a + 0.32 * t)
                } else {
                    Vec3::Z * a
                };
                let k = smooth(t / 3.) * smooth((16. - t) / 11.);
                key(
                    2 * n,
                    pos,
                    rot,
                    scale * (0.33 + 0.67 * k),
                    if stone {
                        0xffdfb0
                    } else if n < 3 {
                        0xffdd79
                    } else {
                        0xff6912
                    },
                    k,
                )
            })
            .collect();
        let (group, mesh, blend) = if stone {
            ("岩屑", "basalt", Alpha)
        } else {
            ("卸力火花", "fleck", Add)
        };
        fx.emit(group, Chest, mesh, blend, !stone, 31 + i % 3, keys);
    }
}

// 研刃。纳刀完成时双腕同时迸光，四棱火星的短尖朝外，长尾收回棱肩。
pub(super) fn hone(fx: &mut Fx) {
    let steel = grid(4, 4, |u, v| {
        let r = 0.5 * (u / 0.75).min((1. - u) * 4.);
        let (s, c) = (TAU * v).sin_cos();
        vec3(u - 0.75, r * c, r * s)
    });
    fx.mesh("steel", steel, |u, v| {
        let face = v * 4.;
        let edge = ridge(face - face.round(), 0.23);
        let glint = ridge(u - 0.69 - 0.12 * face.fract(), 0.18);
        // 双面加光，单面只给棱线和斜切的高光留足亮度。
        let shine = (edge + glint).min(1.);
        rgba(
            vec3(0.19, 0.61, 1.).lerp(Vec3::ONE, shine),
            smooth(u * 2.5) * (0.32 + 0.34 * shine),
        )
    });
    for (group, hand, phase) in [
        ("左手研刃", LeftHand, 0.),
        ("右手研刃", RightHand, TAU / 4.),
    ] {
        fx.emit(
            group,
            hand,
            "glow",
            Add,
            true,
            0,
            vec![
                spot(0, Vec3::ZERO, 32., 0x60caff, 0.78),
                spot(1, Vec3::ZERO, 54., 0xe5ffff, 1.),
                spot(3, Vec3::ZERO, 43., 0x68d9ff, 0.72),
                spot(6, Vec3::ZERO, 12., 0x398bff, 0.),
            ],
        );
        // 按黄金角铺满球面，错开两腕的方向，合掌时也能分清棱尖。
        for i in 0..8 {
            let a = phase + i as f32 * PI * (3. - 5_f32.sqrt());
            let y = (i as f32 - 3.5) * 0.25;
            let dir = radial(a) * (1. - y * y).sqrt() + Vec3::Y * y;
            let rot = vec3(a, -dir.z.asin(), dir.y.atan2(dir.x));
            let reach = 34. + 16. * rand(53 + i);
            let spark = |f, dist: f32, len, width, color, alpha| {
                let fall = (f as f32 - 4.).max(0.);
                let pos = dir * (reach * dist) - Vec3::Y * (0.06 * fall * fall);
                key(f, pos, rot, vec3(len, width, width), color, alpha)
            };
            fx.emit(
                group,
                hand,
                "steel",
                Add,
                false,
                i % 2,
                vec![
                    spark(0, 0.24, 10., 2.4, 0xd5faff, 0.78),
                    spark(2, 0.55, 0.67 * reach, 4.8, 0xffffff, 1.),
                    spark(5, 0.81, 0.38 * reach, 3., 0xa2e8ff, 0.95),
                    spark(9, 0.94, 7., 2.1, 0x59cfff, 0.72),
                    spark(13 + i % 4, 1., 1., 0.6, 0x398bff, 0.),
                ],
            );
        }
    }
}
