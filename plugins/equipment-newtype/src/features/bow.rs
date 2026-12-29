use super::*;
use weapon::bow::{Bow, CHARGE};

pub(super) fn project(bow: &Bow, w: &mut host::WeaponData) {
    w.level.arc_shot = bow.arc;
    w.level.charge_levels = bow.charges;
    w.level.charge_shots = bow.shots;
    w.level.coatings = bow.coatings;
}

fn arc(id: u8) -> &'static str {
    ["集中", "放射", "爆裂"][usize::from(id)]
}

const COATINGS: [&str; 12] = [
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

fn shot(id: u8) -> Option<String> {
    let n = usize::from(id.checked_sub(1)?);
    let family = ["连射", "扩散", "贯穿", "重射"].get(n / 5)?;
    Some(format!("{family} Lv.{}", n % 5 + 1))
}

pub(super) fn rows(out: &mut Vec<Row>, id: &str, bow: &Bow, old: Option<&WeaponKind>) {
    let old = match old {
        Some(WeaponKind::Bow(prev)) => Some(prev),
        _ => None,
    };
    if id == CHARGE {
        formatted(out, "曲射类型", bow.arc, old.map(|v| v.arc), arc);
        entry(out, "蓄力段数", bow.charges, old.map(|v| v.charges));
        for (i, &value) in bow.shots.iter().enumerate() {
            formatted(
                out,
                &format!("{}段箭种", i + 1),
                value,
                old.map(|v| v.shots[i]),
                |v| shot(v).unwrap_or_else(|| v.to_string()),
            );
        }
    } else {
        let state = |n: u8| ["不可用", "可用", "强化"][usize::from(n)];
        for (i, &value) in bow.coatings.iter().enumerate() {
            formatted(out, COATINGS[i], value, old.map(|v| v.coatings[i]), state);
        }
    }
}

fn available(bow: &Bow) -> usize {
    bow.coatings.iter().filter(|&&n| n != 0).count()
}

pub(super) fn summary(c: &mut Canvas, Rect(x, mut y, w, h): Rect, bow: &Bow, full: bool) -> i32 {
    field(c, Rect(x, y, w, h), "曲射", arc(bow.arc), WHITE);
    y += h;
    if full {
        field(
            c,
            Rect(x, y, w, h),
            "蓄力阶段",
            &bow.charges.to_string(),
            WHITE,
        );
        field(
            c,
            Rect(x, y + h, w, h),
            "可用瓶种",
            &available(bow).to_string(),
            WHITE,
        );
        y += 2 * h;
    }
    y
}

pub(super) fn pages(bow: &Bow) -> usize {
    1 + usize::from(available(bow) != 0)
}

pub(super) fn page(c: &mut Canvas, r: Rect, bow: &Bow, page: usize, counter: &str) {
    if page == 0 {
        let r = page_body(c, r, "蓄力箭种", counter);
        arrows(c, r, bow);
    } else {
        let r = page_body(c, r, "可用瓶种", counter);
        coatings(c, r, bow);
    }
}

fn arrows(c: &mut Canvas, Rect(x, y, w, _): Rect, bow: &Bow) {
    field(c, Rect(x, y, w, 46), "曲射", arc(bow.arc), WHITE);
    for (i, &id) in bow.shots.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let top = y + 62 + i as i32 * 85;
        let unlocked = i < usize::from(bow.charges);
        if i % 2 == 1 {
            c.fill(Rect(x - 4, top, w + 8, 77), ROW_ALT);
        }
        let tint = if unlocked { WHITE } else { DIM };
        c.label(
            Rect(x, top, 128, 78),
            20,
            tint,
            Left,
            &format!("蓄力 {}", i + 1),
        );
        for j in 0..4 {
            let pr = Rect(x + 138 + j * 30, top + 32, 23, 13);
            if j <= i as i32 {
                c.fill(pr, if unlocked { GOLD_MAX } else { DIM });
                if unlocked {
                    c.fill(Rect(pr.0 + 1, pr.1 + 1, pr.2 - 2, 2), 0x70ffffff);
                }
                c.border(pr, if unlocked { 0xffb89238 } else { PIP_EDGE }, 1.);
            } else {
                c.fill(pr, PIP_EMPTY);
                c.border(pr, PIP_EDGE, 1.);
            }
        }
        let Some(name) = shot(id) else {
            continue;
        };
        c.label(Rect(x + w - 180, top, 180, 78), 22, tint, Right, &name);
        rule(c, x, top + 78, w);
    }
}

fn coatings(c: &mut Canvas, Rect(x, y, w, _): Rect, bow: &Bow) {
    let width = (w - 22) / 2;
    for (i, (slot, &state)) in bow
        .coatings
        .iter()
        .enumerate()
        .filter(|(_, v)| **v != 0)
        .enumerate()
    {
        let left = x + i as i32 % 2 * (width + 22);
        let top = y + i as i32 / 2 * 66;
        let card = Rect(left, top + 4, width, 56);
        well(c, card);
        if state == 2 {
            c.border(card, 0x906ed6bc, 1.1);
        }
        let color = if state == 2 { MINT } else { WHITE };
        let name = COATINGS[slot];
        marker(c, left + 18, top + 32, if state == 2 { MINT } else { GOLD });
        c.label(Rect(left + 36, top + 4, width - 102, 56), 19, color, Left, name);
        if state == 2 {
            pill(
                c,
                Rect(left + width - 62, top + 19, 50, 26),
                "强化",
                MINT,
                0xd0182b24,
                MINT,
            );
        }
    }
}
