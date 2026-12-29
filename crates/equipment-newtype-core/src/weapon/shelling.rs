use super::{Feature, Result, Table, number, require, schema::*};

pub const ID: &str = "gunlance:shelling";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shelling {
    pub kind: ShellingType,
    pub level: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellingType {
    Normal,
    Wide,
    Long,
}

pub(super) fn schema() -> Fields {
    fields([("type", int(0, 2)), ("level", int(1, 5))])
}

pub(super) fn resolve(features: &Table<Feature>) -> Result<Shelling> {
    let f = require(features, ID)?;
    let kind = match number::<u8>(&f["type"])? {
        0 => ShellingType::Normal,
        1 => ShellingType::Wide,
        2 => ShellingType::Long,
        _ => return Err("无效炮击类型".into()),
    };
    Ok(Shelling {
        kind,
        level: number(&f["level"])?,
    })
}
