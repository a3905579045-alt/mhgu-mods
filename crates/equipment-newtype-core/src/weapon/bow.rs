use super::{Feature, Result, Table, array, number, require, schema::*};

pub const CHARGE: &str = "bow:charge";
pub const COATING: &str = "bow:coating";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bow {
    pub arc: u8,
    pub charges: u8,
    pub shots: [u8; 4],
    pub coatings: [u8; 12],
}

pub(super) fn charge_schema() -> Fields {
    fields([
        ("arc", int(0, 2)),
        ("levels", int(2, 4)),
        ("shots", array_field(int(0, 20), 4)),
    ])
}

pub(super) fn coating_schema() -> Fields {
    fields([("bottles", array_field(int(0, 2), 12))])
}

pub(super) fn resolve(features: &Table<Feature>) -> Result<Bow> {
    let f = require(features, CHARGE)?;
    let bow = Bow {
        arc: number(&f["arc"])?,
        charges: number(&f["levels"])?,
        shots: array(&f["shots"])?,
        coatings: array(&require(features, COATING)?["bottles"])?,
    };
    if bow
        .shots
        .get(..usize::from(bow.charges))
        .is_none_or(|shots| shots.contains(&0))
    {
        return Err("蓄力段缺少箭种".into());
    }
    Ok(bow)
}
