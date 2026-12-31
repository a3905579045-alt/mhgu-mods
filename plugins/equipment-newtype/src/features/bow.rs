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

fn arrow(id: u8) -> Option<(&'static str, usize)> {
    let n = usize::from(id.checked_sub(1)?);
    let family = *["连射", "扩散", "贯穿", "重射"].get(n / 5)?;
    Some((family, n % 5 + 1))
}

fn shot(id: u8) -> Option<String> {
    arrow(id).map(|(family, level)| format!("{family} Lv.{level}"))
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

pub(super) fn available(bow: &Bow) -> usize {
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

pub(super) fn compact(c: &mut Canvas, Rect(x, y, w, _): Rect, bow: &Bow) -> i32 {
    let cell = (w + 4) / 4;
    for (i, &id) in bow.shots.iter().enumerate() {
        let unlocked = i < usize::from(bow.charges);
        let left = x + cell * i as i32;
        let (title, text, tint) = match arrow(id) {
            Some((family, level)) => (
                if unlocked {
                    format!("{}段", i + 1)
                } else {
                    format!("{}段 锁", i + 1)
                },
                format!("{family}{level}"),
                if unlocked { WHITE } else { DIM },
            ),
            None => (format!("{}段", i + 1), "—".into(), DIM),
        };
        let rect = Rect(left, y + 4, cell - 4, 51);
        well(c, rect);
        c.label(
            Rect(left, y + 6, cell - 4, 21),
            15,
            if unlocked { GOLD } else { DIM },
            Center,
            &title,
        );
        c.label(Rect(left, y + 26, cell - 4, 26), 17, tint, Center, &text);
    }
    y + 58
}

pub(super) fn page(c: &mut Canvas, r: Rect, bow: &Bow, counter: &str) {
    let Rect(x, y, w, _) = page_body(c, r, "蓄力箭种", counter);
    c.label(Rect(x, y, 66, 32), 18, GOLD, Left, "曲射");
    c.label(Rect(x + 66, y, 100, 32), 19, WHITE, Left, arc(bow.arc));
    c.label(
        Rect(x + 166, y, w - 166, 32),
        18,
        MINT,
        Right,
        &format!("可用蓄力  {} 段", bow.charges),
    );
    rule(c, x, y + 35, w);
    for (i, &id) in bow.shots.iter().enumerate() {
        let top = y + 39 + i as i32 * 47;
        let unlocked = i < usize::from(bow.charges);
        let highest = i + 1 == usize::from(bow.charges);
        let tint = if !unlocked {
            DIM
        } else if highest {
            GOLD_MAX
        } else {
            WHITE
        };
        if highest {
            c.gradient(Rect(x - 4, top, w + 8, 46), 0x6053411b, 0x2253411b);
            c.fill(Rect(x - 4, top, 3, 46), GOLD_MAX);
        } else if i % 2 == 1 {
            c.fill(Rect(x - 4, top, w + 8, 46), ROW_ALT);
        }
        c.label(
            Rect(x + 8, top, 95, 46),
            19,
            tint,
            Left,
            &format!("蓄力 {}", i + 1),
        );
        for j in 0..4 {
            let pr = Rect(x + 102 + j * 22, top + 17, 17, 12);
            let filled = j <= i as i32;
            c.fill(
                pr,
                if !filled {
                    PIP_EMPTY
                } else if unlocked {
                    GOLD_MAX
                } else {
                    DIM
                },
            );
            c.border(pr, PIP_EDGE, 1.);
        }
        let name = shot(id);
        c.label(
            Rect(x + 215, top, w - 345, 46),
            21,
            tint,
            Left,
            name.as_deref().unwrap_or("—"),
        );
        let state = if name.is_none() {
            "无此段"
        } else if !unlocked {
            "未解锁"
        } else if highest {
            "最高蓄力"
        } else {
            "可用"
        };
        c.label(Rect(x + w - 125, top, 117, 46), 17, tint, Right, state);
        rule(c, x, top + 46, w);
    }
    let top = y + 239;
    heading(c, x, top, w, "可用瓶种");
    c.label(
        Rect(x + w - 120, top, 120, 30),
        17,
        PALE,
        Right,
        &format!("{} 种", available(bow)),
    );
    let width = (w - 16) / 3;
    for (i, (slot, &state)) in bow
        .coatings
        .iter()
        .enumerate()
        .filter(|(_, v)| **v != 0)
        .enumerate()
    {
        let left = x + i as i32 % 3 * (width + 8);
        let top = top + 36 + i as i32 / 3 * 53;
        let card = Rect(left, top, width, 45);
        well(c, card);
        let enhanced = state == 2;
        let color = if enhanced { MINT } else { WHITE };
        marker(c, left + 13, top + 22, if enhanced { MINT } else { GOLD });
        let reserved = if enhanced { 52 } else { 0 };
        c.label(
            Rect(left + 26, top, width - 31 - reserved, 45),
            18,
            color,
            Left,
            COATINGS[slot],
        );
        if enhanced {
            c.border(card, 0x906ed6bc, 1.1);
            pill(
                c,
                Rect(left + width - 52, top + 10, 45, 25),
                "强化",
                MINT,
                0xd0182b24,
                MINT,
            );
        }
    }
}
