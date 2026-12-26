use super::*;

pub(super) fn tones(c: &mut Canvas, Rect(x, y, w, h): Rect, notes: [u8; 3]) {
    c.label(Rect(x, y, 64, h), 19, PALE, Left, "音色");
    for (i, id) in notes.into_iter().enumerate() {
        let (text, color) = features::note(id);
        let left = x + w - 114 + i as i32 * 40;
        c.label(Rect(left, y, 34, h), 19, color, Center, text);
        c.fill(Rect(left + 4, y + h - 4, 26, 2), color);
    }
    rule(c, x, y + h, w);
}

pub(super) fn melodies(c: &mut Canvas, Rect(x, y, w, h): Rect, s: &Snapshot, rows: &[HornMelody]) {
    if let Some(notes) = horn_notes(s.weapon.value as u8) {
        tones(c, Rect(x, y, w, 40), notes);
    }
    c.label(Rect(x, y + 44, 230, 36), 17, GOLD, Left, "吹奏顺序");
    c.label(
        Rect(x + 230, y + 44, w - 230, 36),
        17,
        GOLD,
        Right,
        "旋律效果",
    );
    let height = (h - 82) / PER_COLUMN as i32;
    for (i, row) in rows.iter().take(PER_COLUMN).enumerate() {
        let top = y + 82 + i as i32 * height;
        for (j, &id) in row.notes.iter().filter(|&&v| v != 0).enumerate() {
            let left = x + j as i32 * 58;
            if j != 0 {
                c.label(Rect(left - 27, top, 23, height), 16, PALE, Center, "→");
            }
            let (text, color) = features::note(id);
            c.label(Rect(left, top, 27, height), 21, color, Center, text);
        }
        let name = row
            .name()
            .unwrap_or_else(|| format!("旋律 #{}", row.effect));
        c.label(Rect(x + 230, top, w - 230, height), 20, WHITE, Right, &name);
        rule(c, x, top + height, w);
    }
}

pub(super) fn kinsect(c: &mut Canvas, Rect(x, y, w, _): Rect, s: &Snapshot) {
    let insect = &s.weapon.insect;
    field(
        c,
        Rect(x, y, w, 48),
        "当前猎虫",
        &features::kinsect(insect[0]),
        WHITE,
    );
    field(
        c,
        Rect(x, y + 48, w, 48),
        "初始种",
        &features::kinsect(s.weapon.extra),
        WHITE,
    );
    field(
        c,
        Rect(x, y + 96, w, 48),
        "猎虫等级",
        &format!("Lv.{}", insect[1] + 1),
        WHITE,
    );

    for (i, key) in ["力量", "耐力", "速度"].into_iter().enumerate() {
        let top = y + 159 + i as i32 * 51;
        let value = insect[2 + i] + 1;
        c.label(Rect(x, top, 80, 51), 19, PALE, Left, key);
        let step = (w - 155) / 20;
        for j in 0..20 {
            let color = if j < i32::from(value) {
                MINT
            } else {
                0xff4e4838
            };
            c.fill(Rect(x + 90 + j * step, top + 20, step - 3, 11), color);
        }
        c.label(
            Rect(x + w - 60, top, 60, 51),
            21,
            WHITE,
            Right,
            &value.to_string(),
        );
    }
    heading(c, x, y + 329, w, "属性等级");
    let width = w / 5;
    use equipment_newtype_core::stat::Element::*;
    let elements = [Fire, Water, Thunder, Dragon, Ice];
    for (i, (key, element)) in features::KINSECT_ELEMENTS
        .into_iter()
        .zip(elements)
        .enumerate()
    {
        let left = x + width * i as i32;
        let value = insect[5 + i];
        let color = if value == 0 { DIM } else { WHITE };
        icons::element(c, element, left + width / 2 - 24, y + 381, 21);
        c.label(
            Rect(left + width / 2 + 4, y + 374, 24, 35),
            19,
            color,
            Center,
            key,
        );
        c.label(
            Rect(left, y + 409, width, 40),
            21,
            color,
            Center,
            &value.to_string(),
        );
    }
}
