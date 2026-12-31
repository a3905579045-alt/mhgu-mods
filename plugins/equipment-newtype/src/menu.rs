//! Newtype panel labels, scene restrictions and the emergency Classic exit.
use crate::game::Game;
use alloc::{format, string::String};
use equipment_newtype_core::{
    character::System,
    content::Catalog,
    session::{Command, Place, Session},
    stat::{Ailment, Element, Stat},
};
use mhgu_sdk::equipment_session as host;

pub(crate) mod panels;
pub(crate) mod widgets;

pub(super) const SWITCH_LABEL: &str = "切换装备系统";

fn place(flags: u32) -> Place {
    if flags & (host::BLOCKED | host::QUEST_READY) != 0 {
        Place::Preparing
    } else if flags & host::ONLINE != 0 {
        if flags & host::HUB != 0 {
            Place::OnlineHub
        } else {
            Place::Preparing
        }
    } else if flags & host::HUB != 0 {
        Place::OfflineHub
    } else {
        Place::Village
    }
}

const A: u32 = 0x2000;
const B: u32 = 0x4000;

pub(super) fn warning(
    page: &mut host::Page,
    ready: bool,
    keys: u32,
    newtype: bool,
    title: &str,
    message: &str,
) -> u32 {
    let back = ready && panels::overlay::pointer(keys != 0).is_some_and(panels::pointer::back);
    if back || keys & B != 0 || !newtype && keys & A != 0 {
        panels::overlay::hide();
        return if !newtype {
            host::DISMISS
        } else if back {
            host::BACK
        } else {
            host::PASS
        };
    }
    if ready {
        panels::overlay::show(panels::warning_frame(title, message), None);
        return host::OVERLAY;
    }
    page.push(title);
    page.push(message);
    page.selected = page.count;
    page.push("B 返回");
    host::DISPLAY
}

/// Without Forge the only permitted operation is returning to Classic.
/// Use the normal session transaction so the saved preference and GU agree.
pub(super) fn unavailable(
    session: &mut Session,
    keys: u32,
    flags: u32,
    page: &mut host::Page,
) -> u32 {
    let newtype = session.active() == System::Newtype;
    if !newtype {
        return warning(
            page,
            false,
            keys,
            false,
            "Newtype 界面不可用",
            "请检查绘制与字体",
        );
    }
    let place = place(flags);
    let changed = session.place() != place;
    session.set_place(place);
    if !place.may_edit() {
        return warning(page, false, keys, true, "暂时无法切换", "请先取消出发准备");
    }
    if keys & B != 0 {
        return host::PASS;
    }
    if !changed && keys & A != 0 {
        let mut game = Game::default();
        match session
            .preview(Command::Switch(System::Classic), &game)
            .and_then(|preview| session.confirm(&preview, &mut game))
        {
            Ok(()) => return host::DISMISS,
            Err(reason) => page.push(&reason),
        }
    } else {
        page.push("Newtype 界面不可用");
    }
    page.selected = page.count;
    page.push("A 切回 Classic");
    page.push("B 返回");
    host::DISPLAY
}

fn jewel_name<'a>(catalog: &'a Catalog, id: &'a str) -> &'a str {
    catalog
        .decorations
        .get(id)
        .map(|d| d.name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(id)
}
fn skill_name<'a>(catalog: &'a Catalog, id: &'a str) -> &'a str {
    catalog
        .skills
        .get(id)
        .map(|d| d.name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(id)
}
fn material(id: u16) -> String {
    mhgu_sdk::item::name(id).unwrap_or_else(|| format!("素材 #{id}"))
}

pub(crate) fn element_name(e: Element) -> &'static str {
    match e {
        Element::Fire => "火",
        Element::Water => "水",
        Element::Thunder => "雷",
        Element::Dragon => "龙",
        Element::Ice => "冰",
    }
}

pub(crate) fn stat_name(stat: &Stat) -> String {
    match stat {
        Stat::Attack => "攻击力".into(),
        Stat::Defense => "防御力".into(),
        Stat::Affinity => "会心率".into(),
        Stat::Skill(name) => name.clone(),
        Stat::Element(e) => element_name(*e).into(),
        Stat::Resistance(e) => format!("{}耐性", element_name(*e)),
        Stat::Ailment(a) => match a {
            Ailment::Poison => "毒",
            Ailment::Paralysis => "麻痹",
            Ailment::Sleep => "睡眠",
            Ailment::Blast => "爆破",
        }
        .into(),
        Stat::SocketLevel(id) => format!("孔{id} 等级"),
        Stat::Name => "名称".into(),
        Stat::Model => "模型".into(),
        Stat::Feature(key) => key.feature.clone(),
    }
}
