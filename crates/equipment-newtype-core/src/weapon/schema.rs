//! The schemas are shared by the host compiler and the no_std game plugin.
//! A content pack only needs to declare the features it uses.
use crate::{
    Result,
    content::{Catalog, Table},
    feature::{FeatureTemplate, Field, FieldKind},
};
use alloc::{boxed::Box, format, vec};
use serde_json::Value;

fn field(kind: FieldKind) -> Field {
    Field {
        label: None,
        parameter: None,
        kind,
        required: true,
        default: None,
        modifiable: false,
        operations: vec![],
    }
}
fn default(field: Field, value: impl Into<Value>) -> Field {
    Field {
        required: false,
        default: Some(value.into()),
        ..field
    }
}
fn int(min: i64, max: i64) -> Field {
    Field {
        modifiable: true,
        operations: vec!["Add".into(), "Override".into()],
        ..field(FieldKind::Int {
            min: Some(min),
            max: Some(max),
        })
    }
}
fn fields<const N: usize>(data: [(&str, Field); N]) -> Table<Field> {
    data.into_iter().map(|(k, v)| (k.into(), v)).collect()
}
fn array(items: Field, count: usize) -> Field {
    field(FieldKind::Array {
        items: Box::new(items),
        min: Some(count),
        max: Some(count),
    })
}
pub(super) fn template(id: &str) -> Option<FeatureTemplate> {
    let fields = match id {
        "native:special" => fields([
            ("skill", default(int(0, 3), 0)),
            ("named", default(int(0, 1), 0)),
            ("negative_affinity", default(int(0, 100), 0)),
        ]),
        "melee:sharpness" => fields([
            ("curve", default(int(0, 163), 0)),
            ("level", int(0, 12)),
            ("ends", default(array(int(0, 450), 7), vec![0; 7])),
        ]),
        "bowgun:mods" => fields([
            ("barrel", default(int(0, 2), 0)),
            ("scope", default(int(0, 1), 0)),
        ]),
        "bowgun:ammo" => {
            let row = field(FieldKind::Object {
                fields: fields([
                    ("capacity", int(1, 99)),
                    ("enabled", default(int(0, 1), 1)),
                    ("rapid_fire", default(field(FieldKind::Bool), false)),
                    ("burst_count", default(int(1, 10), 1)),
                ]),
            });
            fields([
                ("reload_speed", int(0, 7)),
                ("recoil", int(0, 8)),
                ("deviation", default(int(0, 6), 0)),
                (
                    "ammo",
                    field(FieldKind::Map {
                        key: Some("ammo_id".into()),
                        value: Box::new(row),
                        min: Some(1),
                        max: Some(33),
                    }),
                ),
            ])
        }
        "bowgun:internal" => fields([
            ("shell", array(int(33, 74), 5)),
            ("carry", array(int(0, 255), 5)),
            ("capacity", array(int(0, 99), 5)),
        ]),
        "bowgun:rapid" => fields([("rows", array(int(0, 54), 5))]),
        "bowgun:siege" => fields([("rows", array(int(0, 73), 5))]),
        "bow:charge" => fields([
            ("arc", int(0, 2)),
            ("levels", int(2, 4)),
            ("shots", array(int(0, 20), 4)),
        ]),
        "bow:coating" => fields([("bottles", array(int(0, 2), 12))]),
        "gunlance:shelling" => fields([("type", int(0, 2)), ("level", int(1, 5))]),
        "switch_axe:phial" | "charge_blade:phial" => fields([
            ("type", int(0, if id == "switch_axe:phial" { 5 } else { 1 })),
            ("value", default(int(0, 32767), 0)),
        ]),
        "hunting_horn:melody" => fields([("song", int(0, 49))]),
        "insect_glaive:kinsect" => fields([
            ("base", int(1, 31)),
            ("id", int(1, 31)),
            ("level", int(1, 18)),
            ("power", int(1, 20)),
            ("stamina", int(1, 20)),
            ("speed", int(1, 20)),
            ("elements", array(int(0, 7), 5)),
        ]),
        _ => return None,
    };
    Some(FeatureTemplate {
        id: id.into(),
        version: 1,
        registered_kind: None,
        fields,
    })
}

pub(crate) fn bind_templates(catalog: &mut Catalog) -> Result<()> {
    let mut seen = alloc::collections::BTreeSet::new();
    for name in catalog.equipment.values().flat_map(|d| d.features.keys()) {
        if seen.insert(name)
            && let Some(schema) = template(name)
        {
            let current = catalog
                .templates
                .entry(name.clone())
                .or_insert_with(|| schema.clone());
            if *current != schema {
                return Err(format!("conflicting built-in template {name}"));
            }
        }
    }
    Ok(())
}
