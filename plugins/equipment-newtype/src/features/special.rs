use super::*;
use weapon::special::{Skill, Special};

pub(super) fn project(data: Special, w: &mut host::WeaponData) {
    w.named = data.named.into();
    w.special = match data.skill {
        Skill::None => 0,
        Skill::EvadeSharpen => 1,
        Skill::EvadeReload => 2,
        Skill::ChaoticAffinity(n) => {
            w.negative_affinity = n;
            3
        }
    };
}

fn affixes(data: Special) -> [Option<String>; 2] {
    let named = data.named.then(|| String::from("二名狩技槽加成"));
    let skill = match data.skill {
        Skill::None => None,
        Skill::EvadeSharpen => Some("回避磨刀".into()),
        Skill::EvadeReload => Some("回避装填".into()),
        Skill::ChaoticAffinity(0) => Some("狂龙双会心".into()),
        Skill::ChaoticAffinity(n) => Some(format!("狂龙双会心 -{n}%")),
    };
    [named, skill]
}

pub(super) fn rows(out: &mut Vec<Row>, data: Special, before: Option<Special>) {
    let active = affixes(data);
    if let Some(before) = before {
        let old = affixes(before);
        for (from, to) in old.into_iter().zip(active) {
            match (from, to) {
                (None, Some(name)) => out.push(Row::Text(format!("+ {name}"))),
                (Some(name), None) => out.push(Row::Text(format!("- {name}"))),
                (Some(a), Some(b)) if a != b => out.push(Row::Text(format!("{a} → {b}"))),
                _ => {}
            }
        }
    } else {
        let names = active.into_iter().flatten().collect::<Vec<_>>();
        if !names.is_empty() {
            out.push(Row::Text(format!("词条  {}", names.join(" · "))));
        }
    }
}
