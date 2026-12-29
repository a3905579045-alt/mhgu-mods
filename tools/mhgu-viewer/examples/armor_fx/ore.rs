use super::*;

pub(super) fn gilt(fx: &mut Fx) {
    // 偏心的断口分成五个切面，V 从隆起的矿心指向碎边。
    let rim = [
        vec3(-0.41, 0.19, 0.),
        vec3(0.13, 0.55, -0.07),
        vec3(0.39, 0.12, 0.03),
        vec3(0.24, -0.21, -0.08),
        vec3(-0.28, -0.48, 0.),
    ];
    let faces = (0..5).map(|i| {
        let u = i as f32 * 0.2;
        vec![
            (rim[i], vec2(u + 0.01, 1.)),
            (rim[(i + 1) % 5], vec2(u + 0.19, 1.)),
            (vec3(0.08, 0.04, 0.21), vec2(u + 0.1, 0.)),
        ]
    });
    fx.mesh("ore", faces.collect(), |u, v| {
        let face = [0.83, 0.36, 0.64, 0.12, 0.48][(u * 5.) as usize];
        let l = face + 0.28 * (1. - v) + 0.44 * ridge(v - 0.95, 0.09);
        rgba(vec3(0.68 + l, 0.19 + 0.78 * l, 0.04 + 0.63 * l * l), 1.)
    });
    let source = vec3(50., -12., 100.);
    for i in 0..12 {
        let angle = i as f32 * 2.4;
        let (s, c) = angle.sin_cos();
        let fan = vec3(21. * c, 27. * s + 8., 9. * (2. * angle).cos());
        let seat = vec3(12. * c, 9. * s - 2., 27.);
        let size = vec3(0.62 + 0.52 * rand(i), 1., 1.) * (5. + 6. * rand(i + 38));
        let keys = (0..=8).map(|j| {
            let t = j as f32 / 8.;
            let p = source.lerp(seat, t * t) + fan * ((PI * t).sin() + 0.26 * (1. - t));
            let rot = vec3(0.56 * (angle + 5. * t).sin(), 0.65 * c, angle + 4. * s * t);
            let a = smooth(5. * t) * smooth(5. * (1. - t));
            key(j * 2, p, rot, size * (0.32 + 0.68 * a), 0xfffadb, a)
        });
        fx.emit("碎金", Chest, "ore", Alpha, false, 18 + i, keys.collect());
    }

    // 三道甲片贴住胸口，错开一帧掠过同一道斜光。
    let mut shell = grid(12, 4, |u, v| {
        let x = 2. * u - 1.;
        let z = 1.6 * (PI * v).sin() - 7. * x * x;
        vec3(x * (1. - 0.18 * v), 0.5 - v + 0.62 * x.abs(), z)
    });
    for (_, uv) in shell.iter_mut().flatten() {
        uv.x = 0.32 + 0.36 * uv.x;
    }
    fx.mesh("shell", shell, |u, v| {
        let d = u - 0.5 + 0.05 * (v - 0.5);
        let shine = ridge(d, 0.066) + 0.46 * ridge(d + 0.085, 0.014);
        let edge = ridge(v - 0.89, 0.1) + 0.6 * ridge(v - 0.09, 0.07);
        let light = 0.52 * edge + 0.78 * shine;
        rgba(
            vec3(1., 0.49 + 0.44 * light, 0.06 + 0.52 * light),
            0.14 + light,
        )
    });
    for row in 0..3 {
        let pos = vec3(0., -13. + 10. * row as f32, 29.);
        let size = vec3(17. + 3.5 * row as f32, 9., 1.);
        // EFL 的 UV 偏移按阶梯采样，甲片保持不动，逐帧移动反光。
        let sweep = (0..=17).map(|f| {
            let t = f as f32;
            let a = smooth(t / 3.) * smooth((17. - t) / 10.);
            Key {
                uv: [((5. - t) * 0.045).max(-0.26), 0.],
                ..key(f, pos, Vec3::ZERO, size, 0xffffff, a)
            }
        });
        fx.emit(
            "宝甲",
            Chest,
            "shell",
            Add,
            false,
            38 + row,
            sweep.collect(),
        );
    }
    fx.emit(
        "金芒",
        Chest,
        "spark",
        Add,
        true,
        38,
        vec![
            card(0, vec3(-18., -10., 25.), -0.46, vec2(5., 8.), 0xffab25, 0.),
            card(6, vec3(0., -3., 32.), -0.21, vec2(37., 52.), 0xffeb99, 1.),
            card(
                10,
                vec3(19., 12., 26.),
                0.12,
                vec2(24., 32.),
                0xffcf53,
                0.83,
            ),
            card(15, vec3(22., 14., 24.), 0.37, vec2(3., 5.), 0xff981b, 0.),
        ],
    );
}

pub(super) fn hunger(fx: &mut Fx) {
    // 滴头沿面片 +X 指向胸口，尖尾后留一粒断珠。朱红透光边勾出暗芯。
    fx.sprite("drop", |u, v| {
        let y = v - 0.46 - 0.19 * (1. - u).powi(2);
        let body = ((u - 0.6) / 0.37).hypot(y / (0.05 + 0.53 * u));
        let bead = ((u - 0.11) / 0.08).hypot((v - 0.65) / 0.115);
        let d = body.min(bead);
        let rim = ridge(d - 0.78, 0.24);
        let wet = ridge(vec2(u - 0.73, y + 0.18).length(), 0.115);
        let red = vec3(0.49 + 0.45 * rim, 0.018 + 0.08 * rim, 0.084 + 0.06 * rim);
        rgba(red + vec3(0.68, 0.4, 0.27) * wet, smooth((1. - d) * 8.))
    });
    let core = vec3(0., -4., 28.);
    for i in 0..14 {
        let side = if i % 2 == 0 { -1. } else { 1. };
        let y = -45. + 11. * (i / 2) as f32 + rand(i + 61) * 8.;
        let x = side * (34. + 26. * rand(i + 26) - 0.38 * y.abs());
        let from = vec3(x, y, 4. + 36. * rand(i + 74));
        let spin = (core.y - y).atan2(-x);
        let start = 24 + (3 * i) % 7;
        let size = 4.2 + 3.2 * rand(i + 15);
        let mut drops = Vec::new();
        let mut light = Vec::new();
        for j in 0..=5 {
            let t = j as f32 / 5.;
            let p = from.lerp(core, t * t) + Vec3::Z * (13. * (PI * t).sin());
            let a = smooth(t * 4.) * smooth((1. - t) * 5.);
            let extent = vec2(0.93 + 1.85 * t, 1. - 0.34 * t) * size;
            drops.push(card(j * 3, p, spin, extent, 0xffffff, a));
            if matches!(i % 4, 0 | 3) {
                light.push(spot(j * 3, p, size * 3.6, 0xff0c24, 0.38 * a));
            }
        }
        fx.emit("龙血", Chest, "drop", Alpha, true, start, drops);
        if !light.is_empty() {
            fx.emit("血光", Chest, "glow", Add, true, start, light);
        }
    }
    fx.emit(
        "脉动",
        Chest,
        "glow",
        Add,
        true,
        33,
        vec![
            spot(0, core, 12., 0x930519, 0.),
            spot(4, core, 22., 0xf21526, 0.46),
            spot(6, core, 47., 0xff2433, 0.86),
            spot(9, core, 25., 0xc80822, 0.51),
            spot(15, core, 7., 0x930519, 0.),
        ],
    );
}
