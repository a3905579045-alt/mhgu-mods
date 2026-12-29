use super::{Feature, Result, Table, number, require, schema::*};

pub const SWITCH_AXE: &str = "switch_axe:phial";
pub const CHARGE_BLADE: &str = "charge_blade:phial";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Phial {
    pub kind: PhialType,
    pub value: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhialType {
    Power,
    Element,
    Paralysis,
    Dragon,
    Exhaust,
    Poison,
    Impact,
}

pub(super) fn switch_axe_schema() -> Fields {
    schema(5)
}

pub(super) fn charge_blade_schema() -> Fields {
    schema(1)
}

fn schema(max: i64) -> Fields {
    fields([("type", int(0, max)), ("value", default(int(0, 32767), 0))])
}

pub(super) fn resolve(id: &str, features: &Table<Feature>) -> Result<Phial> {
    let f = require(features, id)?;
    let kind = match (id, number::<u8>(&f["type"])?) {
        (SWITCH_AXE, 0) => PhialType::Power,
        (CHARGE_BLADE, 0) => PhialType::Impact,
        (_, 1) => PhialType::Element,
        (SWITCH_AXE, 2) => PhialType::Paralysis,
        (SWITCH_AXE, 3) => PhialType::Dragon,
        (SWITCH_AXE, 4) => PhialType::Exhaust,
        (SWITCH_AXE, 5) => PhialType::Poison,
        _ => return Err("无效瓶种".into()),
    };
    Ok(Phial {
        kind,
        value: number(&f["value"])?,
    })
}
