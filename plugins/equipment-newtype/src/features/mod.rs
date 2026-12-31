//! Built-in features own their GU projection, workshop rows and weapon panels.
mod bow;
mod bowgun;
mod kinsect;
mod melody;
mod offhand;
mod phial;
pub(crate) mod sharpness;
mod shelling;
mod special;

use crate::menu::{panels::icons, widgets::*};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use equipment_newtype_api::panel as region;
use equipment_newtype_core::{
    Result,
    content::{Catalog, Panel},
    view::{self, Row},
    weapon::{self, Weapon, WeaponKind},
};
use mhgu_sdk::equipment_session as host;
use mhgu_ui::canvas::{
    Align::{Center, Left, Right},
    Canvas, Rect,
};

pub(crate) fn project(weapon: &Weapon, loadout: &mut host::Loadout) -> Result<()> {
    let w = &mut loadout.weapon;
    special::project(weapon.special, w);
    if let Some(edge) = weapon.sharpness {
        sharpness::project(edge, w);
    }
    match &weapon.kind {
        WeaponKind::Normal => {}
        WeaponKind::Shelling(data) => shelling::project(data, w),
        WeaponKind::Phial(data) => phial::project(data, w),
        WeaponKind::Melody(data) => melody::project(data, w),
        WeaponKind::Kinsect(data) => kinsect::project(data, w),
        WeaponKind::Bow(data) => bow::project(data, w),
        WeaponKind::Bowgun(data) => bowgun::project(data, w),
    }
    for (out, (tag, value)) in w.parameters.iter_mut().zip(&weapon.parameters) {
        out.key = u32::from_le_bytes(tag.as_bytes().try_into().map_err(|_| "无效武器参数")?);
        out.value = *value;
    }
    if let Some(attr) = &weapon.offhand {
        offhand::project(attr, loadout)?;
    }
    Ok(())
}

pub(crate) fn summary(c: &mut Canvas, weapon: &Weapon, position: u32, r: Rect) -> i32 {
    let full = matches!(position, region::STATS | region::STATUS);
    match &weapon.kind {
        WeaponKind::Normal => r.1,
        WeaponKind::Shelling(data) => shelling::summary(c, r, data),
        WeaponKind::Phial(data) => phial::summary(c, r, data),
        WeaponKind::Melody(data) => melody::summary(c, r, data),
        WeaponKind::Kinsect(data) => kinsect::summary(c, r, data),
        WeaponKind::Bow(data) => bow::summary(c, r, data, full),
        WeaponKind::Bowgun(data) => bowgun::summary(c, r, data, full),
    }
}

pub(crate) fn ranged_title(weapon: &Weapon) -> Option<&'static str> {
    match &weapon.kind {
        WeaponKind::Bow(_) => Some("蓄力箭种"),
        WeaponKind::Bowgun(_) => Some("弹种表"),
        _ => None,
    }
}

pub(crate) fn ranged_summary(
    c: &mut Canvas,
    weapon: &Weapon,
    r: Rect,
    tree: bool,
) -> Option<(i32, String)> {
    match &weapon.kind {
        WeaponKind::Bow(bow) => {
            let top = if tree { r.1 } else { bow::compact(c, r, bow) };
            Some((top, format!("蓄力箭种  ·  {} 种瓶", bow::available(bow))))
        }
        WeaponKind::Bowgun(gun) => {
            let (regular, internal) = bowgun::counts(gun);
            let label = if internal == 0 {
                format!("弹种表  {regular}种")
            } else {
                format!("弹种表  {regular}种 · 内藏{internal}种")
            };
            Some((r.1, label))
        }
        _ => None,
    }
}

// Keep the native melody lookup for the selected page and its page count together.
pub(crate) enum Pages<'a> {
    None,
    Bow(&'a weapon::bow::Bow),
    Bowgun(&'a weapon::bowgun::Bowgun),
    Kinsect(&'a weapon::kinsect::Kinsect),
    Melody(melody::Score),
}

impl<'a> Pages<'a> {
    pub(crate) fn new(weapon: &'a Weapon) -> Self {
        match &weapon.kind {
            WeaponKind::Bow(bow) => Self::Bow(bow),
            WeaponKind::Bowgun(gun) => Self::Bowgun(gun),
            WeaponKind::Kinsect(insect) => Self::Kinsect(insect),
            WeaponKind::Melody(song) => Self::Melody(melody::Score::new(song)),
            _ => Self::None,
        }
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::None => 0,
            Self::Bow(_) | Self::Bowgun(_) | Self::Kinsect(_) => 1,
            Self::Melody(score) => score.pages(),
        }
    }

    pub(crate) fn draw(&self, c: &mut Canvas, r: Rect, n: usize, counter: &str) {
        match self {
            Self::None => {}
            Self::Bow(bow) => bow::page(c, r, bow, counter),
            Self::Bowgun(gun) => bowgun::page(c, r, gun, counter),
            Self::Kinsect(insect) => kinsect::page(c, r, insect, counter),
            Self::Melody(score) => score.draw(c, r, n, counter),
        }
    }
}

fn entry<T: core::fmt::Display + PartialEq>(
    out: &mut Vec<Row>,
    name: &str,
    value: T,
    old: Option<T>,
) {
    formatted(out, name, value, old, core::convert::identity);
}

// Compare IDs before looking up localized names. Different rows may share a label.
fn formatted<T: PartialEq, D: core::fmt::Display>(
    out: &mut Vec<Row>,
    name: &str,
    value: T,
    old: Option<T>,
    display: impl Fn(T) -> D,
) {
    match old {
        Some(before) if before != value => {
            out.push(Row::change(name, display(before), display(value)))
        }
        None => out.push(Row::Text(format!("{name} {}", display(value)))),
        _ => {}
    }
}

pub(crate) fn rows(catalog: &Catalog, panel: &Panel, before: Option<&Panel>) -> Vec<Row> {
    use weapon::{
        bow::{CHARGE, COATING},
        bowgun::{AMMO, INTERNAL, MODS, RAPID, SIEGE},
        phial::{CHARGE_BLADE, SWITCH_AXE},
    };
    let mut result = Vec::new();
    let weapon = panel.weapon.as_ref();
    let previous = before.and_then(|p| p.weapon.as_ref());
    let kind = weapon.map(|w| &w.kind);
    if before.is_none()
        && let Some(gun) = weapon.and_then(Weapon::bowgun)
    {
        bowgun::details(gun, &mut result);
    }
    for (key, f) in &panel.features {
        let old = before.and_then(|p| p.features.get(key));
        if old == Some(f) {
            continue;
        }
        let id = key.as_str();
        let prev = previous.filter(|_| old.is_some()).map(|w| &w.kind);
        match (id, kind) {
            (weapon::special::ID, _) => {
                if let Some(w) = weapon {
                    special::rows(&mut result, w.special, previous.map(|v| v.special));
                }
            }
            (weapon::offhand::ID, _) => {
                if let Some(attr) = weapon.and_then(|w| w.offhand.as_ref()) {
                    offhand::rows(&mut result, attr, previous.and_then(|w| w.offhand.as_ref()));
                }
            }
            (weapon::sharpness::ID, _) => {
                if let Some(edge) = weapon.and_then(|w| w.sharpness) {
                    sharpness::rows(&mut result, edge, previous.and_then(|w| w.sharpness));
                }
            }
            (weapon::shelling::ID, Some(WeaponKind::Shelling(data))) => {
                shelling::rows(&mut result, data, prev)
            }
            (weapon::melody::ID, Some(WeaponKind::Melody(data))) => {
                melody::rows(&mut result, data, prev)
            }
            (weapon::kinsect::ID, Some(WeaponKind::Kinsect(data))) => {
                kinsect::rows(&mut result, data, prev)
            }
            (SWITCH_AXE | CHARGE_BLADE, Some(WeaponKind::Phial(data))) => {
                phial::rows(&mut result, data, prev)
            }
            (CHARGE | COATING, Some(WeaponKind::Bow(data))) => {
                bow::rows(&mut result, id, data, prev)
            }
            (AMMO | INTERNAL | RAPID | SIEGE | MODS, Some(WeaponKind::Bowgun(gun))) => {
                bowgun::rows(&mut result, id, gun, panel, before);
            }
            _ => result.extend(view::rows(
                &f.data,
                old.map(|v| &v.data),
                |path| {
                    if let [key] = path
                        && let Some(field) =
                            catalog.templates.get(id).and_then(|t| t.fields.get(*key))
                        && let Some(text) = &field.label
                    {
                        return text.clone();
                    }
                    format!("{id} {}", path.join("."))
                },
                |path, raw| match path {
                    [key] => match catalog.templates.get(id).and_then(|t| t.fields.get(*key)) {
                        Some(field) => field.display_value(&raw).into(),
                        None => raw,
                    },
                    _ => raw,
                },
            )),
        }
    }
    result
}
