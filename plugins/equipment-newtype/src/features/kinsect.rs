use super::*;
use crate::menu::element_name;
use equipment_newtype_core::stat::Element;
use weapon::kinsect::Kinsect;

const ELEMENTS: [Element; 5] = [
    Element::Fire,
    Element::Water,
    Element::Thunder,
    Element::Ice,
    Element::Dragon,
];

pub(super) fn project(insect: &Kinsect, w: &mut host::WeaponData) {
    w.extra = insect.base;
    w.insect[0] = insect.id;
    // GU stores the four growth rows as zero-based indices.
    w.insect[1..5].copy_from_slice(
        &[insect.level, insect.power, insect.stamina, insect.speed].map(|n| n - 1),
    );
    w.insect[5..].copy_from_slice(&insect.elements);
}

fn name(id: u8) -> String {
    mhgu_sdk::weapon::native::kinsect_name(id).unwrap_or_else(|| format!("#{id}"))
}

pub(super) fn rows(out: &mut Vec<Row>, insect: &Kinsect, old: Option<&WeaponKind>) {
    let old = match old {
        Some(WeaponKind::Kinsect(prev)) => Some(prev),
        _ => None,
    };
    formatted(out, "猎虫初始种", insect.base, old.map(|v| v.base), name);
    for (i, element) in ELEMENTS.into_iter().enumerate() {
        let key = element_name(element);
        entry(
            out,
            &format!("猎虫{key}属性"),
            insect.elements[i],
            old.map(|v| v.elements[i]),
        );
    }
    formatted(out, "猎虫种类", insect.id, old.map(|v| v.id), name);
    entry(
        out,
        "猎虫等级",
        insect.display_level(),
        old.map(Kinsect::display_level),
    );
    entry(out, "猎虫力量", insect.power, old.map(|v| v.power));
    entry(out, "猎虫速度", insect.speed, old.map(|v| v.speed));
    entry(out, "猎虫耐力", insect.stamina, old.map(|v| v.stamina));
}

pub(super) fn summary(c: &mut Canvas, Rect(x, y, w, h): Rect, insect: &Kinsect) -> i32 {
    let name = name(insect.id);
    c.label(Rect(x, y, 48, h), 18, PALE, Left, "猎虫");
    c.label(
        Rect(x + 48, y, w - 48, h),
        18,
        WHITE,
        Right,
        &format!("{name} Lv.{}", insect.display_level()),
    );
    rule(c, x, y + h, w);
    y + h
}

pub(super) fn page(c: &mut Canvas, r: Rect, insect: &Kinsect, counter: &str) {
    let Rect(x, y, w, _) = page_body(c, r, "猎虫信息", counter);
    field(c, Rect(x, y, w, 48), "当前猎虫", &name(insect.id), WHITE);
    field(
        c,
        Rect(x, y + 48, w, 48),
        "初始种",
        &name(insect.base),
        WHITE,
    );
    field(
        c,
        Rect(x, y + 96, w, 48),
        "猎虫等级",
        &format!("Lv.{}", insect.display_level()),
        WHITE,
    );

    for (i, (key, value, bar_color)) in [
        ("力量", insect.power, 0xfff0925c),
        ("耐力", insect.stamina, MINT),
        ("速度", insect.speed, GOLD_MAX),
    ]
    .into_iter()
    .enumerate()
    {
        let top = y + 159 + i as i32 * 51;
        c.label(Rect(x, top, 80, 51), 19, PALE, Left, key);
        let step = (w - 155) / 20;
        for j in 0..20 {
            let pr = Rect(x + 90 + j * step, top + 19, step - 3, 13);
            if j < i32::from(value) {
                c.fill(pr, bar_color);
                c.fill(Rect(pr.0, pr.1, pr.2, 2), 0x60ffffff);
            } else {
                c.fill(pr, PIP_EMPTY);
                c.border(pr, PIP_EDGE, 0.8);
            }
        }
        c.label(
            Rect(x + w - 60, top, 60, 51),
            21,
            bar_color,
            Right,
            &value.to_string(),
        );
    }
    heading(c, x, y + 329, w, "属性等级");
    let gap = 8;
    let width = (w - gap * 4) / 5;
    for (i, element) in ELEMENTS.into_iter().enumerate() {
        let key = element_name(element);
        let left = x + (width + gap) * i as i32;
        let value = insect.elements[i];
        let color = if value == 0 { DIM } else { WHITE };
        let card = Rect(left, y + 368, width, 86);
        well(c, card);
        if value > 0 {
            c.border(card, 0x90a88f5a, 1.);
        }
        icons::element(c, element, left + width / 2 - 24, y + 382, 21);
        c.label(
            Rect(left + width / 2 + 4, y + 375, 24, 35),
            19,
            color,
            Center,
            key,
        );
        c.label(
            Rect(left, y + 412, width, 38),
            21,
            if value > 0 { GOLD_MAX } else { DIM },
            Center,
            &value.to_string(),
        );
    }
}
