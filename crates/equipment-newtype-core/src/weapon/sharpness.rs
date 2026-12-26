//! The curve remains available even when a weapon overrides its colour ends.
use super::{Feature, Result, Table, array, number, schema::*};

pub const ID: &str = "melee:sharpness";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sharpness {
    pub curve: u8,
    pub level: u8,
    pub ends: Option<[u16; 7]>,
}

impl Sharpness {
    pub fn limit(self, extra: u16) -> u16 {
        (150 + 25 * u16::from(self.level))
            .saturating_add(extra)
            .min(450)
    }
}

pub(super) fn schema() -> Fields {
    fields([
        ("curve", default(int(0, 163), 0)),
        ("level", int(0, 12)),
        (
            "ends",
            default(array_field(int(0, 450), 7), alloc::vec![0; 7]),
        ),
    ])
}

pub(super) fn resolve(features: &Table<Feature>) -> Result<Option<Sharpness>> {
    let Some(f) = features.get(ID) else {
        return Ok(None);
    };
    let ends = array(&f.data["ends"])?;
    let ends = if ends == [0; 7] {
        None
    } else if ends.is_sorted() && ends[6] == 450 {
        Some(ends)
    } else {
        return Err("锋利度边界须递增至 450".into());
    };
    Ok(Some(Sharpness {
        curve: number(&f.data["curve"])?,
        level: number(&f.data["level"])?,
        ends,
    }))
}
