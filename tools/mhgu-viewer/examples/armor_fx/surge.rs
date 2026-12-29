use super::storm::{ARMS, bolt, plasma, trace};
use super::*;

pub(super) fn gold(fx: &mut Fx) {
    let amber = |u, v| plasma(u, v, vec3(1., 0.29, 0.015));
    let hot = 0xffdf80;
    let orange = 0xff7b14;
    let mut strips = Vec::new();
    let joint = vec3(22., 20., 3.);
    let horn = vec3(14., 37., -8.);
    let path = [
        Vec3::ZERO,
        vec3(12., 9., 4.),
        vec3(8., 12., 3.),
        joint,
        vec3(9., 19., -1.),
        horn,
        vec3(-3., 51., -13.),
    ];
    bolt(&mut strips, &path, 12., 0.35, 831);
    let fork = [
        joint,
        vec3(37., 30., 1.),
        vec3(33., 24., 4.),
        vec3(51., 32., 7.),
    ];
    bolt(&mut strips, &fork, 8.5, 0.04, 1240);
    let tine = [horn, vec3(26., 43., -5.), vec3(30., 55., -9.)];
    bolt(&mut strips, &tine, 6., 0.06, 1801);
    fx.mesh("horn", strips, amber);

    let mut strips = Vec::new();
    let path = [
        Vec3::ZERO,
        vec3(9., 7., 3.),
        vec3(6., 17., 2.),
        vec3(13., 15., 1.),
        vec3(4., 31., -5.),
    ];
    bolt(&mut strips, &path, 6.8, 0.09, 2130);
    fx.mesh("snap", strips, amber);

    for (group, hand, inward) in ARMS {
        let side = -inward;
        let palm = vec3(side * 5., 0., 13.);
        let arc = |f, turn: f32, w, h, color, a| {
            let rot = Vec3::Z * (-side * turn);
            key(f, palm, rot, vec3(side * w, h, 1.), color, a)
        };
        let burst = vec![
            arc(0, 0., 0.14, 0.32, orange, 0.),
            arc(1, 0., 0.39, 0.74, orange, 0.76),
            arc(4, 0.03, 1., 1., hot, 1.),
            arc(6, 0.08, 1.08, 1., orange, 0.34),
            arc(7, 0.12, 0.93, 0.98, 0xffbc40, 0.81),
            arc(11, 0.18, 0.64, 0.8, orange, 0.),
        ];
        fx.emit(group, hand, "horn", Add, false, 22, burst);
        let flash = vec![
            spot(0, palm, 15., orange, 0.),
            spot(2, palm, 52., 0xffab21, 0.79),
            spot(5, palm, 42., orange, 0.48),
            spot(11, palm, 12., orange, 0.),
        ];
        fx.emit(group, hand, "glow", Add, true, 22, flash);

        // 首次沿掌外炸开，随后两次贴臂回跳，左右手交替先亮。
        let lag = if side < 0. { 0 } else { 2 };
        for (start, turn, size) in [
            (24, 1.68, 1.2),
            (43 + lag, 0.08, 0.94),
            (64 - lag, -0.25, 0.76),
        ] {
            let strike = vec![
                arc(0, turn, 0.32, 0.28, orange, 0.),
                arc(2, turn, size, size, hot, 0.96),
                arc(4, turn, 0.74, size, 0xffb52b, 0.57),
                arc(7, turn, 0.38, 0.54, orange, 0.),
            ];
            fx.emit(group, hand, "snap", Add, false, start, strike);
            let glint = vec![
                spot(0, palm, 5., orange, 0.),
                spot(2, palm, 29. * size, hot, 0.95),
                spot(6, palm, 8., orange, 0.),
            ];
            fx.emit(group, hand, "spark", Add, true, start, glint);
        }
        for (start, tilt) in [(24, 0.84), (25, 1.4), (26, 2.15)] {
            let angle: f32 = -side * tilt;
            let dir = vec3(-angle.sin(), angle.cos(), 0.12);
            let chip =
                |f, d, w, color, a| card(f, palm + dir * d, angle, vec2(w, 3.6 * w), color, a);
            let keys = vec![
                chip(0, 9., 1., hot, 0.),
                chip(2, 27., 3.4, hot, 0.96),
                chip(7, 46., 0.5, orange, 0.),
            ];
            fx.emit(group, hand, "fleck", Add, true, start, keys);
        }
    }
}

pub(super) fn chain(fx: &mut Fx) {
    let lime = 0xaaff23;
    let flash = 0xeaff89;
    let elbow = vec3(9., 34., 12.);
    let palm = vec3(-2., -5., 17.);
    let span = palm - elbow;
    let mut strips = Vec::new();
    let path = [Vec3::ZERO, vec3(-16., -17., 5.), vec3(-4., -13., 4.), span];
    bolt(&mut strips, &path, 6., 0.21, 127);
    let barb = [vec3(-7., -3., 2.), vec3(-22., -19., 6.), path[1]];
    trace(&mut strips, &barb, 3.1, 0.05);
    fx.mesh("zip", strips, |u, v| plasma(u, v, vec3(0.39, 1., 0.02)));

    // 先伸到掌心，再固定尖端，让尾端追上来。
    let zip = |f, tail, len, color, a| spot(f, elbow + span * tail, len, color, a);
    let keys = vec![
        zip(0, 0., 0.1, lime, 0.),
        zip(1, 0., 0.63, lime, 0.88),
        zip(2, 0., 1., flash, 1.),
        zip(4, 0.06, 0.94, lime, 0.96),
        zip(7, 0.94, 0.06, lime, 0.),
    ];
    fx.emit("前臂电闪", LeftHand, "zip", Add, false, 32, keys);
    let keys = vec![
        spot(0, elbow, 10., lime, 0.),
        spot(1, elbow + span * 0.63, 24., lime, 0.65),
        spot(2, palm, 36., lime, 0.82),
        spot(8, palm, 9., 0x73ed17, 0.),
    ];
    fx.emit("前臂电闪", LeftHand, "glow", Add, true, 32, keys);
    let keys = vec![
        card(0, palm, 0.32, vec2(8., 5.), lime, 0.),
        card(2, palm, 0.32, vec2(53., 27.), flash, 1.),
        card(6, palm, 0.32, vec2(12., 3.), lime, 0.),
    ];
    fx.emit("掌心迸光", LeftHand, "spark", Add, true, 33, keys);
    for (i, tilt) in [-1.12_f32, -0.71, -0.4, 0.08, 0.55].into_iter().enumerate() {
        let reach = if i % 2 == 0 { 19. } else { 28. };
        let travel = vec3(tilt.sin(), -tilt.cos(), 0.18) * reach;
        let shard =
            |f, t, w, color, a| card(f, palm + travel * t, tilt, vec2(w, 4.2 * w), color, a);
        let keys = vec![
            shard(0, 0., 0.5, lime, 0.),
            shard(2, 0.46, 2.7, flash, 0.98),
            shard(5, 0.8, 1.6, lime, 0.78),
            shard(9 + i as u32, 1., 0.3, lime, 0.),
        ];
        fx.emit("掌心迸光", LeftHand, "fleck", Add, true, 33, keys);
    }
}
