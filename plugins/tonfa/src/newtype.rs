use alloc::format;
use equipment_newtype_api::{
    Percent,
    panel::{self, Region},
};

pub(super) const EX: Percent = Percent::new(*b"TFEX", "EX");
pub(super) const COMBO: Percent = Percent::new(*b"TFCB", "连携");

pub(super) fn register() {
    panel::register(
        c"tonfa:ex",
        panel::SUMMARY | panel::PAGE,
        c"穿龙棍 · 连携",
        draw,
    );
}

extern "C" fn draw(area: &mut Region<'_>) {
    if area.percent_pair(EX, COMBO) && area.position == panel::PAGE {
        let w = area.width;
        // Read the same tier boundaries and bonuses used on contact.
        let max = crate::program::param(1422);
        area.text([0, 64, w / 2, 36], 19, panel::GOLD, "连携等级");
        area.text([w - 128, 64, 128, 36], 19, panel::GOLD, "威力加成");
        for tier in 0..=max {
            let y = 108 + i32::from(tier) * 54;
            let bonus = crate::program::bonus(tier);
            area.text([0, y, 76, 42], 20, panel::WHITE, &format!("Lv.{tier}"));
            for i in 0..max {
                let step = (w - 208) / i32::from(max);
                let color = if i < tier { panel::MINT } else { 0xff4d493c };
                area.fill([87 + i32::from(i) * step, y + 14, step - 5, 13], color);
            }
            area.text(
                [w - 106, y, 106, 42],
                20,
                panel::WHITE,
                &format!("+{bonus}%"),
            );
        }
    }
}
