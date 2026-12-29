//! Dual blades have a second, independent element or ailment.
use super::{Feature, Result, Table, number, schema::*};
use crate::stat::{Ailment, Element, Stat};

pub const ID: &str = "dual_blades:offhand";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub stat: Stat,
    pub amount: i16,
}

fn attributes() -> impl Iterator<Item = (&'static str, Stat)> {
    Element::NAMED
        .iter()
        .map(|&(name, e)| (name, Stat::Element(e)))
        .chain(
            Ailment::NAMED
                .iter()
                .map(|&(name, a)| (name, Stat::Ailment(a))),
        )
}

pub(super) fn schema() -> Fields {
    attributes()
        .map(|(name, _)| {
            let mut amount = int(1, i16::MAX.into());
            amount.required = false;
            (name.into(), amount)
        })
        .collect()
}

pub(super) fn resolve(features: &Table<Feature>) -> Result<Option<Attribute>> {
    let Some(f) = features.get(ID) else {
        return Ok(None);
    };
    let mut selected =
        attributes().filter_map(|(name, stat)| f.data.get(name).map(|value| (stat, value)));
    let (Some((stat, value)), None) = (selected.next(), selected.next()) else {
        return Err("双剑副手须指定一种属性或异常".into());
    };
    Ok(Some(Attribute {
        stat,
        amount: number(value)?,
    }))
}
