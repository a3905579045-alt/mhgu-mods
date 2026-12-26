//! The schemas are shared by the host compiler and the no_std game plugin.
//! A content pack only needs to declare the features it uses.
use super::{bow, bowgun, is_melee, kinsect, melody, offhand, phial, sharpness, shelling, special};
use crate::{
    Result,
    content::{Catalog, Product, Table, Target},
    feature::{FeatureTemplate, Field, FieldKind},
    stat::OperationKind,
};
use alloc::{boxed::Box, format, vec};
use serde_json::Value;

pub(super) type Fields = Table<Field>;

pub(super) fn field(kind: FieldKind) -> Field {
    Field {
        label: None,
        parameter: None,
        kind,
        required: true,
        default: None,
        operations: vec![],
    }
}

pub(super) fn default(field: Field, value: impl Into<Value>) -> Field {
    Field {
        required: false,
        default: Some(value.into()),
        ..field
    }
}

pub(super) fn int(min: i64, max: i64) -> Field {
    Field {
        operations: vec![OperationKind::Add, OperationKind::Override],
        ..field(FieldKind::Int {
            min: Some(min),
            max: Some(max),
        })
    }
}

pub(super) fn fields<const N: usize>(data: [(&str, Field); N]) -> Fields {
    data.into_iter().map(|(k, v)| (k.into(), v)).collect()
}

pub(super) fn array_field(items: Field, count: usize) -> Field {
    field(FieldKind::Array {
        items: Box::new(items),
        min: Some(count),
        max: Some(count),
    })
}

// Validation and packing can query applicability without building the field tree.
pub(super) struct Builtin {
    fields: fn() -> Fields,
    pub(super) supports: fn(Option<u16>) -> bool,
}

pub(super) fn lookup(id: &str) -> Option<Builtin> {
    let bind = |fields, supports| Builtin { fields, supports };
    Some(match id {
        special::ID => bind(special::schema, |_| true),
        sharpness::ID => bind(sharpness::schema, is_melee),
        offhand::ID => bind(offhand::schema, |kind| kind == Some(18)),
        shelling::ID => bind(shelling::schema, |kind| kind == Some(16)),
        melody::ID => bind(melody::schema, |kind| kind == Some(19)),
        kinsect::ID => bind(kinsect::schema, |kind| kind == Some(20)),
        phial::SWITCH_AXE => bind(phial::switch_axe_schema, |kind| kind == Some(15)),
        phial::CHARGE_BLADE => bind(phial::charge_blade_schema, |kind| kind == Some(21)),
        bow::CHARGE => bind(bow::charge_schema, |kind| kind == Some(17)),
        bow::COATING => bind(bow::coating_schema, |kind| kind == Some(17)),
        bowgun::AMMO => bind(bowgun::ammo_schema, bowgun::supports),
        bowgun::MODS => bind(bowgun::mods_schema, bowgun::supports),
        bowgun::INTERNAL => bind(bowgun::internal_schema, bowgun::supports),
        bowgun::RAPID => bind(bowgun::rapid_schema, |kind| kind == Some(13)),
        bowgun::SIEGE => bind(bowgun::siege_schema, |kind| kind == Some(11)),
        _ => return None,
    })
}

pub(crate) fn bind_templates(catalog: &mut Catalog) -> Result<()> {
    let features = catalog.equipment.values().flat_map(|d| d.features.keys());
    // A shared recipe can be shipped independently of the weapons that use it.
    let targets = catalog.recipes.values().filter_map(|r| match &r.product {
        Product::Augment {
            equipment: Target::With { feature, kind },
            ..
        } => Some((feature, *kind)),
        _ => None,
    });
    let mut seen = alloc::collections::BTreeSet::new();
    for (name, kind) in features.map(|name| (name, None)).chain(targets) {
        let Some(spec) = lookup(name) else { continue };
        if kind.is_some() && !(spec.supports)(kind) {
            return Err(format!("武器不支持 {name}"));
        }
        if seen.insert(name) {
            let schema = FeatureTemplate {
                version: 1,
                registered_kind: None,
                fields: (spec.fields)(),
            };
            if let Some(current) = catalog.templates.get(name) {
                if *current != schema {
                    return Err(format!("conflicting built-in template {name}"));
                }
            } else {
                catalog.templates.insert(name.clone(), schema);
            }
        }
    }
    Ok(())
}
