use super::{Feature, Result, Table, array, number, require, schema::*};

pub const ID: &str = "insect_glaive:kinsect";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kinsect {
    pub base: u8,
    pub id: u8,
    pub level: u8,
    pub power: u8,
    pub stamina: u8,
    pub speed: u8,
    /// Fire, water, thunder, dragon, ice.
    pub elements: [u8; 5],
}

pub(super) fn schema() -> Fields {
    fields([
        ("base", int(1, 31)),
        ("id", int(1, 31)),
        ("level", int(1, 18)),
        ("power", int(1, 20)),
        ("stamina", int(1, 20)),
        ("speed", int(1, 20)),
        ("elements", array_field(int(0, 7), 5)),
    ])
}

pub(super) fn resolve(features: &Table<Feature>) -> Result<Kinsect> {
    let f = require(features, ID)?;
    Ok(Kinsect {
        base: number(&f["base"])?,
        id: number(&f["id"])?,
        level: number(&f["level"])?,
        power: number(&f["power"])?,
        stamina: number(&f["stamina"])?,
        speed: number(&f["speed"])?,
        elements: array(&f["elements"])?,
    })
}
