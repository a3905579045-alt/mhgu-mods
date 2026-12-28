use super::*;

// 沿侧视镜头的视线向近侧抬出，避免亮芯被头部遮住。
const HIT: Vec3 = vec3(-16., 2., 4.);

pub(super) fn blast(fx: &mut Fx) {
    // 鼓起的菌膜有暗红外皮，薄处透出一圈断续的橙光。
    fx.sprite("slime", |u, v| {
        let p = vec2(2. * u - 1., 2. * v - 1.);
        let a = p.y.atan2(p.x);
        let fold = (5. * a + 2. * p.y).sin() + 0.46 * (11. * a + 0.8).cos();
        let noise = (u * 39. + (v * 18.).sin()).sin() * (v * 29. + (u * 47.).sin()).cos();
        let d = 0.76 + 0.102 * fold - p.length() + 0.049 * noise;
        let seam = ridge(d - 0.12, 0.064) * smooth(0.6 + fold);
        let heat = smooth(1.65 * d) + 1.42 * seam + 0.17 * noise;
        rgba(
            vec3(0.45 + 0.55 * smooth(d * 13.), 0.018 + 0.37 * heat, 0.067),
            smooth(d * 18.),
        )
    });
    for i in 0..7 {
        let a = (i as f32 + 0.42 * rand(i + 32)) * TAU / 7.;
        let dir = vec3(0.28 * a.cos(), a.sin(), a.cos());
        let reach = 23. + 20. * rand(i + 66);
        let size = vec2(54. + 18. * rand(i + 96), 39. + 15. * rand(i + 20));
        let lobe = |f, r: f32, y: f32, k: f32, c, alpha| {
            let pos = HIT + dir * (reach * r) + Vec3::Y * y;
            card(f, pos, a + 0.36 * r, size * k, c, alpha)
        };
        let keys = vec![
            lobe(0, 0.1, 0., 0.22, 0xffca69, 0.),
            lobe(2, 0.52, 0., 0.73, 0xffe895, 0.98),
            lobe(4, 0.88, 0., 1., 0xffffff, 0.94),
            lobe(8, 1.18, 2., 0.68, 0xff674e, 0.73),
            lobe(14 + i % 4, 1.38, 9., 0.14, 0xac2443, 0.),
        ];
        fx.emit("赤红黏菌", Target, "slime", Alpha, true, 61 + i % 2, keys);
    }

    for (mesh, size, alpha) in [
        ("glow", 114., 1.),
        ("slime", 72., 0.94),
        ("mist", 86., 0.91),
    ] {
        let keys = vec![
            spot(0, HIT, 8., 0xff941c, 0.),
            spot(1, HIT, size * 0.45, 0xffed93, alpha),
            spot(4, HIT, size, 0xffb323, alpha),
            spot(6, HIT, size * 0.84, 0xff7615, alpha * 0.85),
            spot(11, HIT, size * 0.27, 0xff2407, 0.),
        ];
        fx.emit("金橙爆芯", Target, mesh, Add, true, 60, keys);
    }
    let flash = vec![
        card(0, HIT, 0.28, vec2(9., 6.), 0xff8d23, 0.),
        card(1, HIT, 0.28, vec2(94., 42.), 0xfff9b6, 1.),
        card(4, HIT, 0.28, vec2(152., 85.), 0xffe567, 0.96),
        card(8, HIT, 0.28, vec2(72., 15.), 0xff5c12, 0.),
    ];
    fx.emit("金橙爆芯", Target, "spark", Add, true, 60, flash);

    for i in 0..9 {
        let a = (i as f32 + 0.6 * rand(i + 45)) * TAU / 9.;
        let dir = vec3(0., a.sin(), a.cos()) * (54. + 16. * rand(i + 72));
        let ember = |f, r: f32, drop: f32, size, c, alpha| {
            card(f, HIT + dir * r - Vec3::Y * drop, a, size, c, alpha)
        };
        let keys = vec![
            ember(0, 0.33, 0., vec2(6., 2.), 0xff5b11, 0.),
            ember(3, 0.8, 0., vec2(43., 5.), 0xffca45, 1.),
            ember(7, 0.98, 1., vec2(15., 4.), 0xff7014, 0.94),
            ember(12, 1., 6., vec2(6., 3.), 0xff3414, 0.7),
            ember(18 + i % 3, 1., 12., vec2(2., 1.), 0xe21619, 0.),
        ];
        fx.emit("飞火", Target, "fleck", Add, true, 62 + i % 3, keys);
    }
}

pub(super) fn quake(fx: &mut Fx) {
    // 波前外暗内亮，背后留一层渐薄的气幕。沿刀口压扁后向两侧撑开。
    fx.sprite("shock", |u, v| {
        let p = vec2(2. * u - 1., 2. * v - 1.);
        let d = 0.84 - p.length();
        let crest = ridge(d, 0.036);
        let air = ridge(d - 0.025, 0.22) * smooth((d + 0.025) * 22.);
        let mask = smooth(0.12 + 1.3 * (p.x + 0.32 * p.y).abs());
        let c = vec3(0.08, 0.36, 0.66) + vec3(0.73, 0.59, 0.4) * crest;
        rgba(c, mask * (ridge(d + 0.02, 0.067) + 0.49 * air))
    });
    for (start, blend, roll, k) in [(60, Alpha, -0.29, 1.), (62, Add, -0.13, 0.84)] {
        let wave = |f, w, h, a| card(f, HIT, roll, vec2(w, h) * k, 0xffffff, a);
        let keys = vec![
            wave(0, 8., 4., 0.),
            wave(1, 44., 13., 1.),
            wave(5, 114., 81., 0.96),
            wave(8, 126., 109., 0.63),
            wave(14, 133., 129., 0.),
        ];
        fx.emit("压缩气浪", Target, "shock", blend, true, start, keys);
    }

    let hook = grid(20, 2, |u, v| {
        let width = (1. - u) * (0.12 + 0.24 * smooth(4. * u));
        vec3(
            0.22 + 0.76 * u,
            0.36 * u - 0.54 * u.powi(3) + width * (v - 0.5),
            0.16 * u * (1. - u),
        )
    });
    fx.mesh("fang", hook, |u, v| {
        let edge = ridge(v - 0.78, 0.18);
        let c = vec3(0.12, 0.56, 1.) + vec3(0.85, 0.45, 0.) * edge;
        rgba(c, smooth(u * 4.) * (0.28 + 0.57 * v + edge))
    });
    for (angle, len) in [(-0.37, 46.), (0.26, 55.), (0.89, 43.)] {
        let claw = |f, turn: f32, r: f32, a| {
            let rot = Vec3::Z * (angle + turn);
            key(f, HIT, rot, Vec3::splat(r * len), 0xe3ffff, a)
        };
        let keys = vec![
            claw(0, 0.28, 0.2, 0.),
            claw(2, 0.14, 0.78, 0.95),
            claw(4, 0., 1., 1.),
            claw(10, -0.18, 1.04, 0.),
        ];
        fx.emit("冰蓝钩爪", Target, "fang", Add, true, 61, keys);
    }

    let flash = vec![
        spot(0, HIT, 8., 0x398aff, 0.),
        spot(1, HIT, 54., 0xe4ffff, 1.),
        spot(4, HIT, 73., 0x55caff, 0.78),
        spot(9, HIT, 34., 0x227aff, 0.),
    ];
    fx.emit("震颅闪光", Target, "glow", Add, true, 60, flash);
    for a in [1.68_f32, 2.54, 2.96, 3.74, 4.95] {
        let dir = vec3(0., a.sin(), a.cos());
        let shard = |f, r: f32, size, alpha| card(f, HIT + dir * r, a, size, 0x9beaff, alpha);
        let keys = vec![
            shard(0, 6., vec2(5., 2.), 0.),
            shard(3, 31., vec2(29., 4.), 1.),
            shard(7, 46., vec2(12., 3.), 0.81),
            shard(16, 56., vec2(2., 1.), 0.),
        ];
        fx.emit("震颅闪光", Target, "fleck", Add, true, 62, keys);
    }
}
