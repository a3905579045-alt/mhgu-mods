use mhgu_ui::{
    canvas::Rect,
    pointer::{Event, HitMap, Pointer, Target, Viewport},
};

#[test]
fn topmost_hit_and_modal_input_are_exclusive() {
    let mut m = HitMap::default();
    m.add(Rect(0, 0, 80, 32), Target::Row(0));
    m.add(Rect(0, 32, 80, 32), Target::Row(1));
    m.add(Rect(60, 8, 20, 16), Target::Button(7));
    assert_eq!(m.at([0., 32.]), Some(Target::Row(1)));
    assert_eq!(m.at([80., 24.]), None);
    assert_eq!(m.at([60., 12.]), Some(Target::Button(7)));
    m.modal();
    m.add(Rect(50, 50, 80, 32), Target::Choice(false));
    assert_eq!(m.at([60., 12.]), None);
    assert_eq!(m.at([60., 50.]), Some(Target::Choice(false)));
}

#[test]
fn stationary_mouse_does_not_steal_focus_or_replay_a_press() {
    let mut m = HitMap::default();
    m.add(Rect(0, 0, 120, 120), Target::Row(2));
    let mut p = Pointer::default();
    let mut poll = |x, buttons, wheel, pad| p.update(&m, Some(([x, 20.], buttons, wheel)), pad);
    assert_eq!(poll(10., 1, 0, false), None);
    assert_eq!(poll(12., 1, 0, false), None);
    assert_eq!(poll(12., 0, 0, false), None);
    assert_eq!(poll(18., 0, 0, false), Some(Event::Hover(Target::Row(2))));
    assert_eq!(poll(19., 0, 0, false), None); // motion within one cell
    assert_eq!(poll(18., 1, 0, false), Some(Event::Click(Target::Row(2))));
    assert_eq!(poll(18., 1, 0, false), None);
    assert_eq!(poll(20., 0, 0, true), None);
    assert_eq!(poll(20., 0, 0, false), None);
    assert_eq!(
        poll(20., 0, 1, false),
        Some(Event::Wheel(1, Some(Target::Row(2))))
    );
    assert_eq!(poll(22., 1, 0, true), None);
    assert_eq!(poll(22., 1, 0, false), None);
    assert_eq!(poll(500., 4, 0, false), Some(Event::Back));
    assert_eq!(p.update(&m, None, false), None);
    assert_eq!(p.update(&m, Some(([10., 20.], 1, 0)), false), None);
}

#[test]
fn pointer_matches_the_hosts_centered_hud_and_ignores_vertical_margins() {
    for (width, height) in [
        (1280., 720.),
        (1920., 1080.),
        (1920., 1200.),
        (2560., 1080.),
    ] {
        let v = Viewport::fit(width, height);
        for [x, y] in [[0., 0.], [260., 242.], [1237., 690.]] {
            let [u, vv] = v.from_hud([x, (y * v.scale + v.origin[1]) * 720. / height]);
            assert!((u - x).abs() < 0.001 && (vv - y).abs() < 0.001);
        }
    }
    assert!(Viewport::fit(1920., 1200.).from_hud([200., 0.])[1] < 0.);
    assert_eq!(
        Viewport::fit(2560., 1080.).from_hud([210., 200.]),
        [210., 200.]
    );
}
