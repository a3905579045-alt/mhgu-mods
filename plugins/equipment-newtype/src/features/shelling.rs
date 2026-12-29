use super::*;
use weapon::shelling::{Shelling, ShellingType};

pub(super) fn project(data: &Shelling, w: &mut host::WeaponData) {
    w.extra = match data.kind {
        ShellingType::Normal => 0,
        ShellingType::Wide => 1,
        ShellingType::Long => 2,
    };
    w.level.element_value2_or_extra = i16::from(data.level) - 1;
}

fn name(kind: ShellingType) -> &'static str {
    match kind {
        ShellingType::Normal => "通常",
        ShellingType::Wide => "扩散",
        ShellingType::Long => "放射",
    }
}

pub(super) fn summary(c: &mut Canvas, r: Rect, data: &Shelling) -> i32 {
    field(
        c,
        r,
        "炮击",
        &format!("{}型 Lv.{}", name(data.kind), data.level),
        WHITE,
    );
    r.1 + r.3
}

pub(super) fn rows(out: &mut Vec<Row>, data: &Shelling, old: Option<&WeaponKind>) {
    let old = match old {
        Some(WeaponKind::Shelling(prev)) => Some(prev),
        _ => None,
    };
    entry(out, "炮击等级", data.level, old.map(|v| v.level));
    formatted(out, "炮击类型", data.kind, old.map(|v| v.kind), name);
}
