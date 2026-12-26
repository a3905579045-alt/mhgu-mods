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
    /// Fire, water, thunder, ice, dragon.
    pub elements: [u8; 5],
}

impl Kinsect {
    /// GU 0x5838E0 shows the six special growth rows as levels 8 and 9.
    pub fn display_level(&self) -> u8 {
        match self.level {
            13..=15 => 8,
            16..=18 => 9,
            level => level,
        }
    }
}

pub(super) fn schema() -> Fields {
    // A fixed kinsect has no writable current-species field for tuning.
    let mut id = int(1, 31);
    id.required = false;
    fields([
        ("base", int(1, 31)),
        ("id", id),
        ("level", int(1, 18)),
        ("power", int(1, 20)),
        ("stamina", int(1, 20)),
        ("speed", int(1, 20)),
        ("elements", array_field(int(0, 36), 5)),
    ])
}

pub(super) fn resolve(features: &Table<Feature>) -> Result<Kinsect> {
    let f = require(features, ID)?;
    Ok(Kinsect {
        base: number(&f["base"])?,
        id: number(f.get("id").unwrap_or(&f["base"]))?,
        level: number(&f["level"])?,
        power: number(&f["power"])?,
        stamina: number(&f["stamina"])?,
        speed: number(&f["speed"])?,
        elements: array(&f["elements"])?,
    })
}
