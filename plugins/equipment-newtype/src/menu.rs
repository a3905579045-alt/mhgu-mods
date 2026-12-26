//! Newtype panel labels, scene restrictions and the emergency Classic exit.
use crate::game::Game;
use alloc::{format, string::String};
use equipment_newtype_core::{
    character::{Id, System},
    content::Catalog,
    session::{Command, Place, Session},
    stat::{Ailment, Channel, Element, Stat},
};
use mhgu_sdk::equipment_session as host;

pub(crate) mod panels;

pub(super) const SWITCH_LABEL: &str = "切换装备系统";

fn place(flags: u32) -> Place {
    if flags & host::ONLINE != 0 {
        Place::OnlineHub
    } else if flags & (host::BLOCKED | host::QUEST_READY) != 0 {
        Place::Preparing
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
        panels::overlay::show(panels::warning_frame(title, message));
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
        let reason = if place == Place::OnlineHub {
            "请先退出联机"
        } else {
            "请先取消出发准备"
        };
        return warning(page, false, keys, true, "暂时无法切换", reason);
    }
    if keys & B != 0 {
        return host::PASS;
    }
    if !changed && keys & A != 0 {
        match session
            .preview(Command::Switch(System::Classic), &Game)
            .and_then(|preview| session.confirm(&preview, &mut Game))
        {
            Ok(()) => return host::DISMISS,
            Err(reason) => page.push(error_text(&reason)),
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

fn weapon_kind(session: &Session, catalog: &Catalog, id: Id) -> u16 {
    session
        .saved()
        .and_then(|save| catalog.definition(save.instances.get(&id)?).ok()?.model)
        .filter(|m| !m.registered)
        .map_or(0, |m| m.kind)
}

fn stat_name(stat: &Stat) -> String {
    let hand = |ch: &Channel| {
        if ch == &Channel::Secondary {
            "副手"
        } else {
            ""
        }
    };
    let element = |e: &Element| match e {
        Element::Fire => "火",
        Element::Water => "水",
        Element::Thunder => "雷",
        Element::Dragon => "龙",
        Element::Ice => "冰",
    };
    match stat {
        Stat::Attack => "攻击力".into(),
        Stat::Defense => "防御力".into(),
        Stat::Affinity => "会心率".into(),
        Stat::Skill(name) => name.clone(),
        Stat::Element(ch, e) => format!("{}{}属性", hand(ch), element(e)),
        Stat::Resistance(e) => format!("{}耐性", element(e)),
        Stat::Ailment(ch, a) => format!(
            "{}{}",
            hand(ch),
            match a {
                Ailment::Poison => "毒",
                Ailment::Paralysis => "麻痹",
                Ailment::Sleep => "睡眠",
                Ailment::Blast => "爆破",
            }
        ),
        Stat::SocketLevel(id) => format!("孔{id} 等级"),
        Stat::Feature(key) => key.feature.clone(),
    }
}

fn error_text(reason: &str) -> &str {
    match reason {
        "incompatible decoration" => "珠子与孔位不符",
        "missing socket" => "孔位已失效",
        "expired preview" => "预览已过期",
        "recipe locked" => "尚未解锁配方",
        "box full" => "装备箱已满",
        "missing or incompatible appearance" => "外观缺失或类型不符",
        msg if msg.starts_with("not enough ") => "珠子数量不足",
        msg if msg.starts_with("missing instance") => "找不到这件装备",
        msg if msg.contains("does not fit socket") => "组合中的孔位已失效",
        msg if msg.starts_with("missing definition")
            || msg.starts_with("missing template")
            || msg.starts_with("incompatible feature") =>
        {
            "缺少匹配的装备内容包"
        }
        _ => reason,
    }
}
