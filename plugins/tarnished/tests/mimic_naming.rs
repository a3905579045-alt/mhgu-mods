//! Exercise the real component through the same callback used by a resident plugin.
extern crate alloc;
#[path = "../src/newtype/mimic.rs"]
mod mimic;
use equipment_newtype_api::feature::{self, Hook, Output, Query, ui};

const BASE: &str = "仿身泪滴·穿龙棍";

fn run(current: &str, input: Option<&str>, mut check: impl FnMut(Output<'_>)) {
    let Hook::Augment { binding, .. } = ui::augment::<mimic::Rename>(1, c"赐名") else {
        panic!("expected a customization entry")
    };
    assert_eq!(binding.value.get(), Some("name"));
    let mut calls = 0;
    feature::dispatch(
        3,
        |query| match query {
            Query::Get(key) => match key.get()? {
                "name" => Some(current),
                "base.name" => Some(BASE),
                _ => None,
            },
            _ => None,
        },
        |output| {
            calls += 1;
            check(output)
        },
        |model, out| (binding.render)(model, &ui::Frame::new(7, false, false, input), out),
    );
    assert_eq!(calls, 1);
}

#[test]
fn prefill_is_always_the_current_copy() {
    for current in [BASE, "星见", BASE] {
        run(current, None, |out| {
            let Output::Keyboard(title, initial, 12) = out else {
                panic!("expected the shared keyboard")
            };
            assert_eq!(title.get(), Some("武器赐名"));
            assert_eq!(initial.get(), Some(current));
        });
    }
}

#[test]
fn submitting_renames_or_removes_the_override() {
    for (input, expected) in [("  月隐  ", Some("月隐")), (BASE, None)] {
        run("星见", Some(input), |out| {
            let Output::Write(key, value) = out else {
                panic!("expected a single edit")
            };
            assert_eq!(key.get(), Some("name"));
            assert_eq!(value.get(), expected);
        });
    }
}
