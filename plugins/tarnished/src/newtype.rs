//! The preview and roster read only the candidate's resolved feature values.
use crate::{
    armament::{ASH_BYTE, BLEED_BYTE, MOVESET_BYTE, ash_for},
    bleed, equipment, infusion,
};
use alloc::{format, string::ToString};
use core::fmt::Write;
use equipment_newtype_api::{
    feature::{self, ui},
    panel::{self, Region},
};
use mhgu_sdk::weapon::customization::PROJECTION_KEYS;

mod mimic;

pub fn register() {
    if !feature::register(
        c"tarnished:mimic",
        &[
            feature::Hook::Crafted(mimic::craft),
            ui::augment::<mimic::Rename>(1, c"赐名"),
        ],
    ) {
        forge::log::prelude::warn!("Mimic Tear item extension unavailable");
    }
    panel::register(
        c"tarnished:mimic",
        panel::SUMMARY | panel::PAGE,
        c"仿身泪滴",
        draw_mimic,
    );
    panel::register(
        c"tarnished:weapon",
        panel::SUMMARY | panel::PAGE,
        c"褪色者",
        draw,
    );
}

extern "C" fn draw(area: &mut Region<'_>) {
    let params = PROJECTION_KEYS.map(|key| {
        area.parameter(key)
            .and_then(|x| u8::try_from(x).ok())
            .unwrap_or_default()
    });
    if params[MOVESET_BYTE] == 0 {
        return;
    }
    let Some(binding) = equipment::Binding::for_panel(area.row, params) else {
        return;
    };
    render(
        area,
        binding.category.label(),
        infusion::resolve(params),
        Some(binding),
    );
}

extern "C" fn draw_mimic(area: &mut Region<'_>) {
    let (Some(original), Some(key)) = (area.get("base.name"), area.get("feature.infusion")) else {
        return;
    };
    let infusion = infusion::INFUSIONS
        .iter()
        .find(|i| i.key == key)
        .unwrap_or(&infusion::STANDARD);
    let title = if area.position != panel::PAGE && area.get("name") == Some(original) {
        "仿身泪滴"
    } else {
        original
    };
    render(area, title, infusion, None);
}

fn render(
    area: &mut Region<'_>,
    title: &str,
    infusion: &infusion::Infusion,
    binding: Option<equipment::Binding>,
) {
    let ash = binding.and_then(|b| ash_for(b.category, u16::from(b.params[ASH_BYTE])));
    let bleed = binding
        .filter(|b| b.params[BLEED_BYTE] == 1)
        .map(|_| bleed::base(area.weapon_attack));
    let width = area.width;
    if area.position != panel::PAGE {
        let mut line = format!("{title} · {}", infusion.name);
        if let Some(ash) = ash {
            let _ = write!(line, " · {}", ash.name);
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
    if let Some(binding) = binding {
        row("武器类型", title);
        row("专属战技", binding.set.armament.skill);
        row("战灰", ash.map_or("无", |a| a.name));
    } else {
        row("原名", title);
    }
    row("质变", infusion.name);
    if infusion.art_gauge_bonus {
        row("狩技与炼金", "积累速度 ×1.2");
    }
    if let Some(n) = bleed {
        row("出血基础值", &n.to_string());
    }
}
