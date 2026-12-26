//! Stable content IDs bind to GU's shell indices, independent of schema map order.
use alloc::{format, string::String, vec::Vec};
use equipment_newtype_core::{
    view::Row,
    weapon::{Gun, SHELL_KEYS},
};
use mhgu_sdk::weapon::native::SpecialShot;

const NAMES: [&str; SHELL_KEYS.len()] = [
    "通常弹1",
    "通常弹2",
    "通常弹3",
    "贯通弹1",
    "贯通弹2",
    "贯通弹3",
    "散弹1",
    "散弹2",
    "散弹3",
    "穿甲榴弹1",
    "穿甲榴弹2",
    "穿甲榴弹3",
    "扩散弹1",
    "扩散弹2",
    "扩散弹3",
    "火炎弹",
    "水冷弹",
    "电击弹",
    "冰结弹",
    "灭龙弹",
    "毒弹1",
    "毒弹2",
    "麻痹弹1",
    "麻痹弹2",
    "睡眠弹1",
    "睡眠弹2",
    "减气弹1",
    "减气弹2",
    "回复弹1",
    "回复弹2",
    "染色弹",
    "捕获麻醉弹",
    "炼金狩技弹药",
];

pub(super) fn name(key: &str) -> &str {
    equipment_newtype_core::weapon::shell_id(key).map_or(key, |i| NAMES[i])
}

pub(super) fn shell_name(id: usize) -> String {
    match id {
        0..=32 => NAMES[id].into(),
        // GU 18E8E8: internal ammunition items 164..204.
        33..=73 => {
            mhgu_sdk::item::name(164 + id as u16 - 33).unwrap_or_else(|| format!("内藏弹 #{id}"))
        }
        _ => "—".into(),
    }
}

fn shot(heavy: bool, row: u8) -> Option<SpecialShot> {
    if heavy {
        SpecialShot::siege(row)
    } else {
        SpecialShot::rapid(row)
    }
}

pub(super) fn shot_count(heavy: bool, count: u8) -> String {
    match count {
        0 => "—".into(),
        n if heavy => format!("{n}发"),
        n => format!("×{n}"),
    }
}

pub(super) fn shot_value(heavy: bool, row: u8) -> String {
    match shot(heavy, row) {
        Some(shot) => format!(
            "{}{}",
            shell_name(shot.shell.into()),
            shot_count(heavy, shot.count)
        ),
        None if row == 0 => "—".into(),
        None => format!("#{row}"),
    }
}

pub(super) fn special(gun: &Gun) -> [u8; 74] {
    let mut counts = [0; 74];
    for shot in gun.special.iter().filter_map(|&row| shot(gun.heavy, row)) {
        counts[shot.shell as usize] = shot.count;
    }
    counts
}

pub(super) fn details(gun: &Gun, rows: &mut Vec<Row>) {
    let counts = special(gun);
    let extra = |id: usize| match counts[id] {
        0 => String::new(),
        n => format!(
            " {}{}",
            if gun.heavy { "蹲射" } else { "速射" },
            shot_count(gun.heavy, n)
        ),
    };
    for (i, &cap) in gun.capacity.iter().enumerate() {
        if cap != 0 {
            let locked = if gun.enabled[i] == 0 {
                " 未解锁"
            } else {
                ""
            };
            rows.push(Row::Text(format!(
                "{}  {cap}发{}{locked}",
                shell_name(i),
                extra(i)
            )));
        }
    }
    for (i, &shell) in gun.internal.iter().enumerate() {
        if shell < 74 {
            let id = usize::from(shell);
            rows.push(Row::Text(format!(
                "{}  {}发 / {}{}",
                shell_name(id),
                gun.magazine[i],
                gun.carry[i],
                extra(id)
            )));
        }
    }
}
