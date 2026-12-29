use super::*;
use weapon::phial::{Phial, PhialType};

pub(super) fn project(data: &Phial, w: &mut host::WeaponData) {
    w.extra = match data.kind {
        PhialType::Power | PhialType::Impact => 0,
        PhialType::Element => 1,
        PhialType::Paralysis => 2,
        PhialType::Dragon => 3,
        PhialType::Exhaust => 4,
        PhialType::Poison => 5,
    };
    w.level.element_value2_or_extra = data.value;
}

fn name(kind: PhialType) -> &'static str {
    match kind {
        PhialType::Power => "强击",
        PhialType::Element => "强属性",
        PhialType::Paralysis => "麻痹",
        PhialType::Dragon => "灭龙",
        PhialType::Exhaust => "减气",
        PhialType::Poison => "毒",
        PhialType::Impact => "榴弹",
    }
}

pub(super) fn summary(c: &mut Canvas, r: Rect, data: &Phial) -> i32 {
    let mut text = format!("{}瓶", name(data.kind));
    if data.value > 0 {
        text.push_str(&format!(" {}", data.value));
    }
    field(c, r, "瓶种", &text, WHITE);
    r.1 + r.3
}

pub(super) fn rows(out: &mut Vec<Row>, data: &Phial, old: Option<&WeaponKind>) {
    let old = match old {
        Some(WeaponKind::Phial(prev)) => Some(prev),
        _ => None,
    };
    formatted(out, "瓶种", data.kind, old.map(|v| v.kind), name);
    entry(out, "瓶属性值", data.value, old.map(|v| v.value));
}
