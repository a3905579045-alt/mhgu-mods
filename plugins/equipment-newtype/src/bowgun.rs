//! Stable content IDs bind to GU's shell indices, independent of schema map order.
use alloc::{format, string::String, vec::Vec};
use equipment_newtype_core::{content::Table, feature::Feature, view::Row};
use mhgu_ui::{
    ColumnSpec, CompareDirection, RowSortOrder, TableComparison, TableRow, TableSnapshot,
};

const AMMO: &str = "bowgun:ammo";
fn table(features: &Table<Feature>) -> TableSnapshot {
    features
        .get(AMMO)
        .and_then(|feature| feature.data["ammo"].as_object())
        .into_iter()
        .flatten()
        .map(|(key, row)| {
            TableRow::new(key).with_field("capacity", row["capacity"].as_i64().unwrap_or_default())
        })
        .collect()
}

pub(super) fn name(key: &str) -> &str {
    const NAMES: [&str; 33] = [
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
    equipment_newtype_core::weapon::shell_id(key).map_or(key, |i| NAMES[i])
}

pub(super) fn compare(old: &Table<Feature>, new: &Table<Feature>) -> Vec<Row> {
    let columns = [
        ColumnSpec::field("capacity", "capacity").with_compare(CompareDirection::HigherIsBetter)
    ];
    let result = TableComparison::compare(
        &table(old),
        &table(new),
        &columns,
        RowSortOrder::ChangedFirst,
    );
    result
        .rows()
        .iter()
        .filter(|row| row.cells[0].is_changed())
        .map(|row| {
            let cap = &row.cells[0];
            Row::Change {
                label: name(&row.key).into(),
                before: cap.display_current(),
                after: cap.display_candidate(),
            }
        })
        .collect()
}

pub(super) fn details(
    features: &Table<Feature>,
    include_locked: bool,
) -> impl Iterator<Item = String> {
    features
        .get(AMMO)
        .and_then(|feature| feature.data["ammo"].as_object())
        .into_iter()
        .flatten()
        .filter(move |(_, row)| include_locked || row["enabled"] != 0)
        .map(|(key, row)| {
            let rapid = if row["rapid_fire"] == true {
                format!(" 速射×{}", row["burst_count"])
            } else {
                String::new()
            };
            let locked = if row["enabled"] == 0 {
                " 未解锁"
            } else {
                ""
            };
            format!("{}  {}发{rapid}{locked}", name(key), row["capacity"])
        })
}
