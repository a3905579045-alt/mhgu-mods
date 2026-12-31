use core::ffi::c_void;
use equipment_newtype_api::{
    Percent,
    feature::Text,
    panel::{DETAIL, Region},
};

const COST: Percent = Percent::new(*b"COST", "消耗");
const GAIN: Percent = Percent::new(*b"GAIN", "回复");

#[derive(Default)]
struct Preview {
    values: [Option<i32>; 2],
    labels: Vec<([i32; 4], String)>,
}

unsafe extern "C" fn read(ctx: *mut c_void, key: u32, out: *mut i32) -> bool {
    let preview = unsafe { &*ctx.cast::<Preview>() };
    let value = match &key.to_le_bytes() {
        b"COST" => preview.values[0],
        b"GAIN" => preview.values[1],
        _ => None,
    };
    let Some(value) = value else { return false };
    unsafe { out.write(value) };
    true
}

unsafe extern "C" fn emit(
    ctx: *mut c_void,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    _: u32,
    _: u32,
    text: *const u8,
    len: u32,
) {
    let preview = unsafe { &mut *ctx.cast::<Preview>() };
    let bytes = unsafe { std::slice::from_raw_parts(text, len as usize) };
    preview
        .labels
        .push(([x, y, w, h], String::from_utf8_lossy(bytes).into_owned()));
}

fn draw(preview: &mut Preview) -> bool {
    unsafe extern "C" fn get(_: *const c_void, _: Text<'_>) -> Text<'static> {
        Text::new(None)
    }
    let mut region = unsafe {
        Region::new(
            preview,
            emit,
            read,
            get,
            DETAIL,
            [201, 26],
            (0, 0, true),
            90,
        )
    };
    region.percent_pair(COST, GAIN)
}

#[test]
fn missing_candidate_does_not_draw_a_partial_or_default_summary() {
    for values in [[None, Some(100)], [Some(100), None]] {
        let mut preview = Preview {
            values,
            ..Default::default()
        };
        assert!(!draw(&mut preview));
        assert!(preview.labels.is_empty());
    }
}

#[test]
fn complete_pair_uses_candidate_values_and_the_whole_odd_width() {
    let mut preview = Preview {
        values: [Some(80), Some(150)],
        ..Default::default()
    };
    assert!(draw(&mut preview));
    assert_eq!(
        preview.labels,
        [
            ([0, 0, 100, 26], "消耗 80%".into()),
            ([100, 0, 101, 26], "回复 150%".into()),
        ]
    );
    preview.values = [Some(-1), Some(999)];
    assert!(draw(&mut preview));
    assert_eq!(preview.labels[2].1, "消耗 1%");
    assert_eq!(preview.labels[3].1, "回复 500%");
}
