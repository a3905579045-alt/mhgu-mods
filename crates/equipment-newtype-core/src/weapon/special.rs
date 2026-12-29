//! Independent native weapon effects. The deviant bonus can coexist with any skill.
use super::{Feature, Result, Table, number, schema::*};

pub const ID: &str = "native:special";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Special {
    pub named: bool,
    pub skill: Skill,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Skill {
    #[default]
    None,
    EvadeSharpen,
    EvadeReload,
    ChaoticAffinity(u8),
}

pub(super) fn schema() -> Fields {
    fields([
        ("skill", default(int(0, 3), 0)),
        ("named", default(int(0, 1), 0)),
        ("negative_affinity", default(int(0, 100), 0)),
    ])
}

pub(super) fn resolve(kind: Option<u16>, features: &Table<Feature>) -> Result<Special> {
    let Some(f) = features.get(ID) else {
        return Ok(Special::default());
    };
    let negative = number(&f.data["negative_affinity"])?;
    let skill = match number::<u8>(&f.data["skill"])? {
        3 => Skill::ChaoticAffinity(negative),
        _ if negative != 0 => return Err("负会心值仅适用于狂龙双会心".into()),
        0 => Skill::None,
        1 if super::is_melee(kind) => Skill::EvadeSharpen,
        2 if super::bowgun::supports(kind) => Skill::EvadeReload,
        _ => return Err("无效武器固有效果".into()),
    };
    Ok(Special {
        named: f.data["named"] == 1,
        skill,
    })
}
