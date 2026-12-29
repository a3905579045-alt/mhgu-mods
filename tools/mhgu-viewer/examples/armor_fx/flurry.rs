use super::*;

pub(super) fn gust(fx: &mut Fx) {
    // 刃尖沿翻滚方向越过肩背，外缘薄而亮，内侧向刃尾削开。
    let blade = grid(36, 3, |u, v| {
        let a = 2.08 * u - 1.16;
        let bow = 4.0 * u * (1.0 - u);
        let r = 74.0 - 24.0 * bow * (1.0 - v);
        vec3(r * a.sin(), r * a.cos(), bow * (7.0 + 9.0 * v))
    });
    fx.mesh("blade", blade, |u, v| {
        let edge = ridge(v - 0.8, 0.19);
        let veil = ridge(v - 0.69, 0.5) * smooth(v * 6.0) * smooth((1.0 - v) * 5.0);
        let notch = ridge(v - 0.73 * (1.0 - u), 0.08);
        let ink = edge + 0.55 * veil * (1.0 - notch);
        let tip = smooth(u * 3.0) * smooth((1.0 - u) * 9.0);
        rgba(vec3(0.56, 0.81, 1.0).lerp(Vec3::ONE, edge), ink * tip)
    });
    for (start, z, size, span) in [
        (8, 23.0, 1.0, 1.0),
        (10, 49.0, 0.77, 0.82),
        (13, 6.0, 1.17, 0.71),
    ] {
        let pivot = vec3(0.46 * z - 12.0, 44.0, z);
        let sweep = |f, angle, reach: f32, alpha| {
            let p = pivot + Vec3::X * (f as f32 - 6.0);
            let scale = vec3(span * reach, size, 1.0);
            key(f, p, Vec3::NEG_Z * angle, scale, 0xf6fcff, alpha)
        };
        fx.emit(
            "白色风刃",
            Root,
            "blade",
            Add,
            false,
            start,
            vec![
                sweep(0, -1.32, 0.45, 0.0),
                sweep(3, -0.64, 0.90, 0.96),
                sweep(6, 0.06, 1.06, 1.0),
                sweep(10, 0.81, 0.96, 0.65),
                sweep(17, 1.53, 0.38, 0.0),
            ],
        );
        for i in 0..2 {
            let r = size * (80.0 + 11.0 * i as f32);
            let keys = (0..=10)
                .map(|f| {
                    let t = f as f32 / 10.0;
                    let a = -0.96 + 2.46 * t + 0.41 * i as f32;
                    let p = pivot + vec3(r * a.sin(), r * a.cos(), 11.0);
                    let flash = 4.0 * t * (1.0 - t);
                    let dims = vec2(3.6, 8.0 + 23.0 * flash);
                    card(f, p, PI * 0.5 - a, dims, 0xdbf6ff, 0.88 * flash)
                })
                .collect();
            fx.emit("碎风", Root, "fleck", Add, true, start + 1 + i, keys);
        }
    }
}

pub(super) fn snow(fx: &mut Fx) {
    // 折到六分之一扇区，粗主晶和一对侧枝在小尺寸下仍能分开。
    fx.sprite("flake", |u, v| {
        let p = vec2(u, v) * 2.0 - Vec2::ONE;
        let a = (p.y.atan2(p.x) + PI / 6.0).rem_euclid(PI / 3.0) - PI / 6.0;
        let r = p.length();
        let x = r * a.cos();
        let y = r * a.sin().abs();
        let stem = ridge(y, 0.16 - 0.06 * x) * smooth((0.99 - x) * 7.0);
        let fork = ridge(x - 0.42 - 0.72 * y, 0.13) * smooth((0.34 - y) * 11.0);
        let ice = stem.max(fork);
        rgba(vec3(0.44, 0.82, 1.0).lerp(Vec3::ONE, ice), ice * 1.55)
    });
    let foot = vec3(-24.0, 8.0, -14.0);
    fx.emit(
        "踏雪",
        Root,
        "mist",
        Add,
        true,
        5,
        vec![
            spot(0, foot, 24.0, 0xffffff, 0.0),
            spot(3, foot, 63.0, 0xd7faff, 0.79),
            spot(12, foot + vec3(-8.0, 18.0, -51.0), 94.0, 0x8ddaff, 0.0),
        ],
    );
    for i in 0..7 {
        let spread = vec3(-18.0 * rand(i), 0.0, 25.0 * i as f32 - 99.0);
        let height = [35.0, 65.0, 27.0, 84.0, 48.0, 24.0, 57.0][i as usize];
        let size = 12.0 + 10.0 * rand(20 + i);
        let keys = (0..=24)
            .step_by(2)
            .map(|f| {
                let t = f as f32 / 24.0;
                let lift = 4.0 * t * (1.0 - t);
                let p = foot + spread * (2.0 - t) * t + Vec3::Y * height * lift;
                let spin = i as f32 + (rand(40 + i) - 0.5) * 4.0 * t;
                let alpha = smooth(t * 7.0) * smooth((1.0 - t) * 2.0);
                card(f, p, spin, Vec2::splat(size), 0xf3ffff, alpha)
            })
            .collect();
        fx.emit("踏雪", Root, "flake", Add, true, 5 + i % 3, keys);
    }

    // 贴近头部朝向镜头的一侧，命中当帧亮起，碎冰飞得比雪花远。
    let hit = vec3(-16.0, 2.0, 5.0);
    for (mesh, size, end) in [("glow", 85.0, 7), ("mist", 115.0, 13)] {
        fx.emit(
            "雪爆",
            Target,
            mesh,
            Add,
            true,
            73,
            vec![
                spot(0, hit, 12.0, 0xffffff, 0.0),
                spot(1, hit, size * 0.49, 0xffffff, 0.92),
                spot(4, hit, size, 0x83dcff, 0.65),
                spot(end, hit + Vec3::Y * 16.0, size * 1.28, 0x75beff, 0.0),
            ],
        );
    }
    for i in 0..12 {
        let a = (i as f32 + 0.54 * rand(i + 60)) * PI / 6.0;
        let dir = vec3(-0.17 - 0.28 * rand(i + 80), a.cos(), a.sin());
        let shard = i % 2 == 0;
        let (mesh, radius) = if shard {
            ("fleck", 97.0)
        } else {
            ("flake", 68.0)
        };
        let reach = radius + 31.0 * rand(i + 100);
        let keys = (0..=14)
            .step_by(2)
            .map(|f| {
                let t = f as f32 / 14.0;
                let travel = reach * (1.0 - (1.0 - t).powi(3));
                let p = hit + dir * travel + Vec3::Y * t * (36.0 - 68.0 * t);
                let (spin, dims) = if shard {
                    (-a, vec2(9.0, 49.0 - 44.0 * t))
                } else {
                    (a + 1.55 * t, Vec2::splat(17.0 + 12.0 * rand(i + 120)))
                };
                let alpha = smooth(t * 8.0) * smooth((1.0 - t) * 1.8);
                card(f, p, spin, dims, 0xd1f6ff, alpha)
            })
            .collect();
        fx.emit("冰雪迸散", Target, mesh, Add, true, 74, keys);
    }
}
