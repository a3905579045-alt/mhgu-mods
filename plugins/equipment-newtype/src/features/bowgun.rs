//! Ordinary ammunition uses stable slot IDs. Empty internal slots have no shell.
use super::*;
use mhgu_sdk::weapon::native::SpecialShot;
use weapon::bowgun::{
    AMMO, Barrel, Bowgun, INTERNAL, MODS, RAPID, SHELL_KEYS, SIEGE, internal_item_id, shell_id,
};

pub(super) fn project(gun: &Bowgun, w: &mut host::WeaponData) {
    let barrel = match gun.barrel {
        Barrel::Standard => 0,
        Barrel::Silencer => 2,
        Barrel::Shield => 16,
        Barrel::Long | Barrel::Power => 4,
    };
    w.modifications = barrel | if gun.scope { 8 } else { 0 };
    let level = &mut w.level;
    level.deviation = gun.deviation;
    level.reload_speed = gun.reload;
    level.recoil = gun.recoil;
    level.special_shots = gun.special_shots;
    level.load_shell_count = gun.ammo.map(|slot| slot.map_or(0, |a| a.capacity));
    level.load_enable_shell = gun
        .ammo
        .map(|slot| u8::from(slot.is_some_and(|a| a.enabled)));
    level.unique_shell = gun.internal.map(|slot| slot.map_or(74, |a| a.shell));
    level.unique_have_shell_count = gun.internal.map(|slot| slot.map_or(0, |a| a.carry));
    level.unique_shell_count = gun.internal.map(|slot| slot.map_or(0, |a| a.capacity));
}

fn barrel_name(barrel: Barrel) -> &'static str {
    match barrel {
        Barrel::Standard => "无",
        Barrel::Silencer => "消音器",
        Barrel::Shield => "盾牌",
        Barrel::Long => "长枪管",
        Barrel::Power => "动力枪管",
    }
}

pub(super) fn summary(c: &mut Canvas, Rect(x, mut y, w, h): Rect, gun: &Bowgun, full: bool) -> i32 {
    let barrel = if gun.barrel == Barrel::Standard {
        "标准"
    } else {
        barrel_name(gun.barrel)
    };
    if full {
        let mut line = |key: &str, text: &str| {
            field(c, Rect(x, y, w, h), key, text, WHITE);
            y += h;
        };
        line("枪口改造", barrel);
        line("瞄准镜", if gun.scope { "已安装" } else { "无" });
        line("装填速度", &gun.reload.to_string());
        line("基础反动", &gun.recoil.to_string());
        line("偏移", &gun.deviation.to_string());
    } else {
        let mods = if gun.scope {
            format!("{barrel} · 瞄准镜")
        } else {
            barrel.into()
        };
        c.label(Rect(x, y, 56, h), 18, PALE, Left, "改造");
        c.label(Rect(x + 56, y, w - 56, h), 18, WHITE, Right, &mods);
        y += h;
        rule(c, x, y, w);
    }
    y
}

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

fn name(key: &str) -> &str {
    shell_id(key).map_or(key, |i| NAMES[i])
}

fn shell_name(id: usize) -> String {
    if let Some(&name) = NAMES.get(id) {
        return name.into();
    }
    let Some(item) = internal_item_id(id) else {
        return "—".into();
    };
    mhgu_sdk::item::name(item).unwrap_or_else(|| format!("内藏弹 #{id}"))
}

fn shot(heavy: bool, row: u8) -> Option<SpecialShot> {
    if heavy {
        SpecialShot::siege(row)
    } else {
        SpecialShot::rapid(row)
    }
}

fn shot_count(heavy: bool, count: u8) -> String {
    match count {
        0 => "—".into(),
        n if heavy => format!("{n}发"),
        n => format!("×{n}"),
    }
}

fn shot_value(heavy: bool, row: u8) -> String {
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

fn special(gun: &Bowgun) -> [u8; 74] {
    let mut counts = [0; 74];
    for shot in gun
        .special_shots
        .iter()
        .filter_map(|&row| shot(gun.heavy, row))
    {
        counts[shot.shell as usize] = shot.count;
    }
    counts
}

pub(super) fn details(gun: &Bowgun, rows: &mut Vec<Row>) {
    let counts = special(gun);
    let extra = |id: usize| match counts[id] {
        0 => String::new(),
        n => format!(
            " {}{}",
            if gun.heavy { "蹲射" } else { "速射" },
            shot_count(gun.heavy, n)
        ),
    };
    for (i, slot) in gun.ammo.iter().enumerate() {
        let Some(ammo) = slot else {
            continue;
        };
        let locked = if ammo.enabled { "" } else { " 未解锁" };
        rows.push(Row::Text(format!(
            "{}  {}发{}{locked}",
            shell_name(i),
            ammo.capacity,
            extra(i)
        )));
    }
    for ammo in gun.internal.iter().flatten() {
        let id = usize::from(ammo.shell);
        rows.push(Row::Text(format!(
            "{}  {}发 / {}{}",
            shell_name(id),
            ammo.capacity,
            ammo.carry,
            extra(id)
        )));
    }
}

fn toggle(on: bool) -> &'static str {
    if on { "开" } else { "关" }
}

pub(super) fn rows(
    out: &mut Vec<Row>,
    id: &str,
    gun: &Bowgun,
    panel: &Panel,
    before: Option<&Panel>,
) {
    let previous = before.filter(|p| p.features.contains_key(id));
    let old = previous.and_then(|p| p.weapon.as_ref()?.bowgun());
    match id {
        AMMO => {
            // Compare the original map keys, including added or removed shell types.
            if let Some(previous) = previous {
                out.extend(view::rows(
                    &panel.features[AMMO].data["ammo"],
                    Some(&previous.features[AMMO].data["ammo"]),
                    |path| match path {
                        [key, "capacity"] => name(key).into(),
                        [key, "enabled"] => format!("{} 可用", name(key)),
                        _ => String::new(),
                    },
                    |path, raw| match path {
                        [_, "enabled"] => toggle(raw == "1").into(),
                        _ => raw,
                    },
                ));
            }
            entry(out, "偏移", gun.deviation, old.map(|g| g.deviation));
            entry(out, "基础反动", gun.recoil, old.map(|g| g.recoil));
            entry(out, "装填速度", gun.reload, old.map(|g| g.reload));
        }
        MODS => {
            formatted(
                out,
                "枪口改造",
                gun.barrel,
                old.map(|g| g.barrel),
                barrel_name,
            );
            formatted(out, "瞄准镜", gun.scope, old.map(|g| g.scope), toggle);
        }
        // On the details page these properties are already attached to their shell.
        INTERNAL if before.is_some() => {
            let f = &panel.features[INTERNAL];
            out.extend(view::rows(
                &f.data,
                previous.map(|p| &p.features[INTERNAL].data),
                |path| {
                    let [key, index] = path else {
                        return String::new();
                    };
                    let label = match *key {
                        "shell" => "弹种",
                        "carry" => "携带",
                        "capacity" => "弹仓",
                        _ => key,
                    };
                    format!("内藏弹{} {label}", index.parse::<usize>().unwrap_or(0) + 1)
                },
                |path, raw| match path {
                    ["shell", _] => raw.parse().map(shell_name).unwrap_or(raw),
                    _ => raw,
                },
            ));
        }
        RAPID | SIEGE if before.is_some() => {
            let label = if gun.heavy { "蹲射" } else { "速射" };
            for (i, &row) in gun.special_shots.iter().enumerate() {
                formatted(out, label, row, old.map(|g| g.special_shots[i]), |r| {
                    shot_value(gun.heavy, r)
                });
            }
        }
        _ => {}
    }
}

fn standard(gun: &Bowgun) -> impl Iterator<Item = (usize, u8)> + '_ {
    gun.ammo
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| slot.filter(|a| a.enabled).map(|a| (i, a.capacity)))
}

pub(super) fn counts(gun: &Bowgun) -> (usize, usize) {
    (standard(gun).count(), gun.internal.iter().flatten().count())
}

// Standard cartridges use up to three columns. The five longer internal
// names share a full-width section below them, including the carry limit.
pub(super) fn page(c: &mut Canvas, r: Rect, gun: &Bowgun, counter: &str) {
    let Rect(x, y, w, h) = page_body(c, r, "弹种表", counter);
    let (regular, internal) = counts(gun);
    let cols = match regular {
        0..=7 => 1,
        8..=22 => 2,
        _ => 3,
    };
    let rows = regular.div_ceil(cols);
    let width = (w + 12) / cols as i32 - 12;
    let heads = if internal == 0 { 31 } else { 70 };
    let height = ((h - heads) / (rows + internal) as i32).min(50);
    let counts = special(gun);
    let burst = |id: usize| {
        let count = counts[id];
        (count != 0).then(|| shot_count(gun.heavy, count))
    };
    let heading = |c: &mut Canvas, left, top, span, inside| {
        let rect = Rect(left, top, span, 30);
        c.gradient(rect, 0x603f341d, 0x243f341d);
        c.fill(Rect(left, top, 2, 30), GOLD);
        let (mag, last) = columns(rect, inside);
        c.label(
            Rect(left + 8, top, mag - left - 8, 30),
            16,
            GOLD,
            Left,
            if inside { "内藏弹" } else { "可用弹药" },
        );
        c.label(Rect(mag, top, last - mag, 30), 16, GOLD, Center, "装填");
        if inside {
            c.label(Rect(mag - 80, top, 80, 30), 16, GOLD, Center, "携带");
        }
        c.label(
            Rect(last, top, left + span - last, 30),
            16,
            GOLD,
            Center,
            if gun.heavy { "蹲射" } else { "速射" },
        );
    };
    for col in 0..cols {
        heading(c, x + col as i32 * (width + 12), y, width, false);
    }
    for (i, (id, capacity)) in standard(gun).enumerate() {
        let left = x + (i / rows) as i32 * (width + 12);
        let line = i % rows;
        let rect = Rect(left, y + 31 + line as i32 * height, width, height);
        ammo_row(c, rect, line, NAMES[id], capacity, None, burst(id));
    }
    if internal > 0 {
        let top = y + 39 + rows as i32 * height;
        heading(c, x, top, w, true);
        for (i, ammo) in gun.internal.iter().flatten().enumerate() {
            let id = usize::from(ammo.shell);
            let rect = Rect(x, top + 31 + i as i32 * height, w, height);
            ammo_row(
                c,
                rect,
                i,
                &shell_name(id),
                ammo.capacity,
                Some(ammo.carry),
                burst(id),
            );
        }
    }
}

fn columns(Rect(x, _, w, _): Rect, inside: bool) -> (i32, i32) {
    let size = if inside || w > 360 {
        80
    } else if w > 220 {
        54
    } else {
        41
    };
    (x + w - 2 * size, x + w - size)
}

fn ammo_row(
    c: &mut Canvas,
    r @ Rect(x, y, w, h): Rect,
    line: usize,
    name: &str,
    capacity: u8,
    carry: Option<u8>,
    burst: Option<String>,
) {
    if line % 2 == 1 {
        c.fill(r, ROW_ALT);
    }
    let size = if w < 220 { 16 } else { 18 };
    let (mag, last) = columns(r, carry.is_some());
    let span = last - mag;
    let end = mag - if carry.is_some() { 80 } else { 0 };
    let color = if burst.is_some() { MINT } else { WHITE };
    if burst.is_some() {
        c.fill(Rect(x, y + 3, 2, h - 6), MINT);
    }
    c.label(Rect(x + 6, y, end - x - 6, h), size, color, Left, name);
    if h >= 37 && i32::from(capacity) * 16 <= end - x - 185 {
        icons::rounds(
            c,
            x + 175,
            y + (h - 30) / 2,
            end - x - 185,
            capacity.into(),
            capacity.into(),
        );
    }
    c.label(
        Rect(mag, y, span, h),
        size,
        WHITE,
        Center,
        &format!("{capacity}发"),
    );
    if let Some(n) = carry {
        c.label(Rect(end, y, 80, h), size, PALE, Center, &n.to_string());
    }
    c.label(
        Rect(last, y, span, h),
        size,
        if burst.is_some() { MINT } else { DIM },
        Center,
        burst.as_deref().unwrap_or("—"),
    );
    rule(c, x, y + h - 1, w);
}
