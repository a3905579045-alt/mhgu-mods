use super::{Feature, Result, Table, number, require, schema::*};

pub const ID: &str = "hunting_horn:melody";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Melody {
    pub song: u8,
}

pub(super) fn schema() -> Fields {
    fields([("song", int(0, 49))])
}

pub(super) fn resolve(features: &Table<Feature>) -> Result<Melody> {
    let f = require(features, ID)?;
    Ok(Melody {
        song: number(&f["song"])?,
    })
}
