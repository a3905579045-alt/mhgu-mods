//! Weapon feature display. Both views consume the settled instance, never its skin.
use super::bowgun;
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use equipment_newtype_core::{
    content::{Catalog, Panel, Table},
    feature::Feature,
    view::{self, Row},
};
use mhgu_sdk::weapon::native;

pub const KINSECT_ELEMENTS: [&str; 5] = ["火", "水", "雷", "龙", "冰"];

// GU 560F94 indexes the note palette initialized by 562060.
pub fn note(id: u8) -> (&'static str, u32) {
    match id {
        1 => ("白", 0xfffaf6ea),
        2 => ("紫", 0xffe593ff),
        3 => ("红", 0xffff8075),
        4 => ("蓝", 0xff739fff),
        5 => ("绿", 0xff86e992),
        6 => ("黄", 0xffffe267),
        7 => ("青", 0xff80eaff),
        8 => ("橙", 0xffffa953),
        _ => ("?", 0xff928c7c),
    }
}

pub fn kinsect(id: u8) -> String {
    native::kinsect_name(id).unwrap_or_else(|| format!("#{id}"))
}

pub fn coating(slot: usize) -> Option<&'static str> {
    const NAMES: &[&str] = &[
        "强击瓶1",
        "强击瓶2",
        "属性强化瓶1",
        "属性强化瓶2",
        "接击瓶",
        "毒瓶",
        "麻痹瓶",
        "睡眠瓶",
        "减气瓶",
        "爆破瓶",
        "染色瓶",
        "炼金狩技瓶",
    ];
    NAMES.get(slot).copied()
}

pub fn shot(id: usize) -> Option<String> {
    let n = id.checked_sub(1)?;
    let family = ["连射", "扩散", "贯穿", "重射"].get(n / 5)?;
    Some(format!("{family} Lv.{}", n % 5 + 1))
}

fn label(id: &str, p: &[&str]) -> String {
    let i = |s: &str| s.parse::<usize>().unwrap_or(0);
    let named = |s: &str, names: &[&str]| String::from(names.get(i(s)).copied().unwrap_or(s));
    match (id, p) {
        ("melee:sharpness", ["curve"]) => "锋利度表".into(),
        ("melee:sharpness", ["level"]) => "锋利度等级".into(),
        ("melee:sharpness", ["ends", n]) => format!(
            "{}色锋利度上限",
            named(n, &["红", "橙", "黄", "绿", "蓝", "白", "紫"])
        ),
        ("bowgun:ammo", ["ammo", key, "capacity"]) => bowgun::name(key).into(),
        ("bowgun:ammo", ["ammo", key, "enabled"]) => format!("{} 可用", bowgun::name(key)),
        ("bowgun:ammo", ["deviation"]) => "偏移".into(),
        ("bowgun:ammo", ["reload_speed"]) => "装填速度".into(),
        ("bowgun:ammo", ["recoil"]) => "基础反动".into(),
        ("bowgun:mods", ["barrel"]) => "枪口改造".into(),
        ("bowgun:mods", ["scope"]) => "瞄准镜".into(),
        ("bowgun:internal", [key, n]) => format!(
            "内藏弹{} {}",
            i(n) + 1,
            match *key {
                "shell" => "弹种",
                "carry" => "携带",
                "capacity" => "弹仓",
                _ => key,
            }
        ),
        ("bowgun:rapid", ["rows", _]) => "速射".into(),
        ("bowgun:siege", ["rows", _]) => "蹲射".into(),
        ("bow:charge", ["arc"]) => "曲射类型".into(),
        ("bow:charge", ["levels"]) => "蓄力段数".into(),
        ("bow:charge", ["shots", n]) => format!("{}段箭种", i(n) + 1),
        ("bow:coating", ["bottles", n]) => coating(i(n)).unwrap_or(n).into(),
        ("gunlance:shelling", ["type"]) => "炮击类型".into(),
        ("gunlance:shelling", ["level"]) => "炮击等级".into(),
        ("switch_axe:phial" | "charge_blade:phial", ["type"]) => "瓶种".into(),
        ("switch_axe:phial" | "charge_blade:phial", ["value"]) => "瓶属性值".into(),
        ("hunting_horn:melody", ["song"]) => "音色".into(),
        ("insect_glaive:kinsect", ["elements", n]) => {
            format!("猎虫{}属性", named(n, &KINSECT_ELEMENTS))
        }
        ("insect_glaive:kinsect", [key]) => format!(
            "猎虫{}",
            match *key {
                "id" => "种类",
                "base" => "初始种",
                "level" => "等级",
                "power" => "力量",
                "stamina" => "耐力",
                "speed" => "速度",
                _ => key,
            }
        ),
        _ => format!("{id} {}", p.join(".")),
    }
}

pub fn type_name(id: &str, index: usize) -> String {
    let values: &[&str] = match id {
        "bow:charge" => &["集中", "放射", "爆裂"],
        "gunlance:shelling" => &["通常", "扩散", "放射"],
        "switch_axe:phial" => &["强击", "强属性", "麻痹", "灭龙", "减气", "毒"],
        "charge_blade:phial" => &["榴弹", "强属性"],
        _ => &[],
    };
    values
        .get(index)
        .map_or_else(|| index.to_string(), |v| (*v).into())
}

fn display(heavy: bool, id: &str, p: &[&str], raw: String) -> String {
    let Ok(n) = raw.parse::<usize>() else {
        return raw;
    };
    let values: &[&str] = match (id, p) {
        ("bowgun:mods", ["scope"]) | ("bowgun:ammo", ["ammo", _, "enabled"]) => &["关", "开"],
        ("bowgun:rapid" | "bowgun:siege", ["rows", _]) => {
            return bowgun::shot_value(heavy, n as u8);
        }
        ("bowgun:internal", ["shell", _]) => return bowgun::shell_name(n),
        ("bowgun:mods", ["barrel"]) if heavy => &["无", "盾牌", "动力枪管"],
        ("bowgun:mods", ["barrel"]) => &["无", "消音器", "长枪管"],
        ("bow:charge", ["arc"])
        | ("gunlance:shelling" | "switch_axe:phial" | "charge_blade:phial", ["type"]) => {
            return type_name(id, n);
        }
        ("bow:charge", ["shots", _]) => return shot(n).unwrap_or(raw),
        ("bow:coating", ["bottles", _]) => &["不可用", "可用", "强化"],
        ("hunting_horn:melody", ["song"]) => {
            return u8::try_from(n)
                .ok()
                .and_then(native::horn_notes)
                .map(|notes| notes.map(|id| note(id).0).join(" · "))
                .unwrap_or(raw);
        }
        ("insect_glaive:kinsect", ["base" | "id"]) => {
            return u8::try_from(n).map(kinsect).unwrap_or(raw);
        }
        _ => return raw,
    };
    values.get(n).map(|name| String::from(*name)).unwrap_or(raw)
}

// One visible entry per active effect. The affinity magnitude belongs to
// Chaotic affinity, and the deviant bonus can coexist with any of them.
fn affixes(feature: &Feature) -> [Option<String>; 2] {
    let data = &feature.data;
    let named = (data["named"] == 1).then(|| String::from("二名狩技槽加成"));
    let special = match data["skill"].as_u64() {
        Some(1) => Some("回避磨刀".into()),
        Some(2) => Some("回避装填".into()),
        Some(3) => Some(match data["negative_affinity"].as_u64() {
            Some(n) if n > 0 => format!("狂龙双会心 -{n}%"),
            _ => "狂龙双会心".into(),
        }),
        _ => None,
    };
    [named, special]
}

fn affix_rows(out: &mut Vec<Row>, feature: &Feature, before: Option<&Table<Feature>>) {
    let active = affixes(feature);
    if let Some(before) = before {
        let old = before
            .get("native:special")
            .map(affixes)
            .unwrap_or_default();
        for (from, to) in old.into_iter().zip(active) {
            match (from, to) {
                (None, Some(name)) => out.push(Row::Text(format!("+ {name}"))),
                (Some(name), None) => out.push(Row::Text(format!("- {name}"))),
                (Some(a), Some(b)) if a != b => out.push(Row::Text(format!("{a} → {b}"))),
                _ => {}
            }
        }
    } else {
        let names = active.into_iter().flatten().collect::<Vec<_>>();
        if !names.is_empty() {
            out.push(Row::Text(format!("词条  {}", names.join(" · "))));
        }
    }
}

pub fn rows(catalog: &Catalog, panel: &Panel, before: Option<&Panel>) -> Vec<Row> {
    let mut result = Vec::new();
    let gun = panel.weapon.as_ref().and_then(|w| w.gun.as_ref());
    if before.is_none()
        && let Some(gun) = gun
    {
        bowgun::details(gun, &mut result);
    }
    let before = before.map(|p| &p.features);
    for (id, f) in &panel.features {
        let old = before.and_then(|table| table.get(id)).map(|o| &o.data);
        if old == Some(&f.data)
            || before.is_none()
                && matches!(
                    id.as_str(),
                    "bowgun:internal" | "bowgun:rapid" | "bowgun:siege"
                )
        {
            continue;
        }
        if id == "native:special" {
            affix_rows(&mut result, f, before);
            continue;
        }
        let rows = view::rows(
            &f.data,
            old,
            |path| {
                if id == "dual_blades:offhand"
                    && let Some((stat, _)) = panel.weapon.as_ref().and_then(|w| w.offhand.as_ref())
                {
                    return format!("副手{}", crate::menu::stat_name(stat));
                }
                if old.is_none() {
                    match (id.as_str(), path) {
                        ("bowgun:ammo", ["ammo", ..]) => return String::new(),
                        ("melee:sharpness", ["ends", _]) if f.data["ends"][6] == 0 => {
                            return String::new();
                        }
                        ("melee:sharpness", ["curve"]) if f.data["ends"][6] != 0 => {
                            return String::new();
                        }
                        _ => {}
                    }
                }
                if let [key] = path
                    && let Some(field) = catalog.templates.get(id).and_then(|t| t.fields.get(*key))
                    && let Some(text) = &field.label
                {
                    return text.clone();
                }
                label(id, path)
            },
            |p, val| display(gun.is_some_and(|g| g.heavy), id, p, val),
        );
        result.extend(rows);
    }
    result
}
