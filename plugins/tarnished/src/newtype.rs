//! The preview and roster read only the candidate's resolved feature values.
use crate::{
    armament::{ASH_BYTE, BLEED_BYTE, INFUSION_BYTE, ash_for},
    bleed, equipment, infusion,
};
use alloc::{format, string::ToString};
use core::fmt::Write;
use equipment_newtype_api::panel::{self, Region};
use mhgu_sdk::weapon::customization::PROJECTION_KEYS;

pub fn register() {
    panel::register(
        c"tarnished:weapon",
        panel::SUMMARY | panel::PAGE,
        c"褪色者",
        draw,
    );
}

extern "C" fn draw(area: &mut Region<'_>) {
    let Some(binding) = equipment::resolve_id(area.row) else {
        return;
    };
    let param = |index: usize| area.parameter(PROJECTION_KEYS[index]);
    let (Some(ash_id), Some(infusion_id)) = (param(ASH_BYTE), param(INFUSION_BYTE)) else {
        return;
    };
    let ash = ash_for(binding.category, ash_id as u16).map_or("无", |a| a.name);
    let infusion = infusion::by_id(infusion_id as u8);
    let name = infusion.name;
    let kind = binding.category.label();
    let bleed = (param(BLEED_BYTE) == Some(1)).then(|| bleed::base(area.weapon_attack));
    let width = area.width;
    if area.position != panel::PAGE {
        let mut line = format!("{kind} · {name}");
        if ash_id != 0 {
            let _ = write!(line, " · {ash}");
        }
        if let Some(n) = bleed {
            let _ = write!(line, " · 出血 {n}");
        }
        area.text([0, 0, width, area.height], 16, panel::MINT, &line);
        return;
    }
    let mut y = 0;
    let mut row = |title: &str, value: &str| {
        area.text([0, y, 140, 40], 20, panel::GOLD, title);
        area.text([145, y, width - 145, 40], 20, panel::WHITE, value);
        y += 50;
    };
    row("武器类型", kind);
    row("专属战技", binding.set.armament.skill);
    row("战灰", ash);
    row("质变", name);
    if infusion.art_gauge_bonus {
        row("狩技与炼金", "积累速度 ×1.2");
    }
    if let Some(n) = bleed {
        row("出血基础值", &n.to_string());
    }
}
