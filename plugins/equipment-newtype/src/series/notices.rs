//! Only sustained effects need start/end notices. Instant procs have their own
//! feedback. Latent Power keeps its ordinary notice even when granted by armor.
use super::{SECOND, Snapshot, State, condition::Sample};

type Active = fn(&State, &Sample) -> bool;
const TIMED: &[(&str, Active)] = &[
    ("s924", |s, _| s.bubbles > 0.),
    ("s926", |s, _| s.gear.chain && s.chain.count != 0),
    ("s932", |s, _| {
        s.gear.antivirus && s.frenzy == super::Frenzy::Overcome
    }),
    ("s934", |s, _| s.gear.kirin && s.power > 0.),
    ("s982", |s, _| s.scales),
    ("s990", State::dragon),
    ("s996", |s, _| s.wind > 0.),
    ("s1000", |s, _| s.gear.haze && s.veil > 0.),
    ("s1048", |s, _| s.gear.fury && s.power > 0.),
    ("s1060", |s, _| s.seamless()),
    ("s627", |s, _| s.gear.gust != 0 && s.veil > 0.),
    ("s639", |s, _| s.cinder > 0.),
    ("s1112", |s, _| s.counter_window > 0.),
    ("s1114", |s, _| s.gear.charge != 0 && s.power > 0.),
    ("s1116", |s, _| s.steady >= 2. * SECOND),
    ("s1118", |s, _| s.rage() != 0),
];

// The low bits belong to the shared condition flags. These are local HUD
// transitions only. They are never included in outfits or saved data.
fn bit(index: usize) -> u32 {
    1 << (12 + index)
}

pub(crate) fn timed(s: &Snapshot) -> impl Iterator<Item = (u32, &'static str)> + '_ {
    TIMED
        .iter()
        .enumerate()
        .filter_map(|(i, &(id, _))| (s.set_level(id) != 0).then_some((bit(i), id)))
}

impl State {
    pub(super) fn active_effects(&self, h: &Sample) -> u32 {
        let mut bits = 0;
        for (i, (_, active)) in TIMED.iter().enumerate() {
            if active(self, h) {
                bits |= bit(i);
            }
        }
        bits
    }
}

// Actual skill points and their sources stay unchanged. Only the explanatory
// text on personal, fitted and remote cards follows the active armor bonus.
#[cfg(target_arch = "arm")]
pub(crate) fn skill_description(
    catalog: &equipment_newtype_core::content::Catalog,
    counts: &equipment_newtype_core::content::Table<u16>,
    id: &str,
    level: u16,
) -> Option<alloc::string::String> {
    use alloc::format;
    let tier = |key: &str| Some(catalog.series.get(key)?.level(*counts.get(key)?));
    match id {
        "heroics" if (1..=5).contains(&level) && tier("s1074")? != 0 => {
            let (attack, defense) = crate::skills::condition::heroics_bonus(level as u8);
            let line = super::HEROICS_LINE;
            Some(if attack == 0 {
                format!("体力不超过 {line}% 时防御力 +{defense}。")
            } else {
                format!("体力不超过 {line}% 时攻击力 +{attack}%，防御力 +{defense}。")
            })
        }
        "latent_power" if level != 0 => {
            let (minimum, cost) = super::latent_power(tier("s635")? as u8)?;
            let effect = catalog
                .skills
                .get(id)?
                .levels
                .get(&level.max(u16::from(minimum)))?;
            Some(format!(
                "{}交战中累计耗耐 {cost} 点也可发动。",
                effect.description
            ))
        }
        _ => None,
    }
}
