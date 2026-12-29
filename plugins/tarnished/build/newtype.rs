//! Build the optional Newtype pack from the same base rows, Ashes and infusions as Classic.
use crate::{
    armament::{
        ASH_BYTE, ASHES, BLEED_BYTE, INFUSION_BYTE, RIVERS, RUINS, STARSCOURGE, WeaponCategory,
    },
    infusion,
};
use equipment_newtype_core::{
    character::Slot,
    content::{Catalog, Equipment, EquipmentGroup, Model, Product, Recipe, Target},
    feature::{FeatureDefinition, FeatureTemplate, Field, FieldKind},
    pack::{Pack, read_source},
    stat::{Ailment, Element, FeatureStatKey, Modifier, Operation, OperationKind, Stat},
    weapon::sharpness,
};
use mhgu_sdk::weapon::{
    Element as GuElement,
    customization::{EffectiveWeaponStats, PROJECTION_KEYS},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, env, fs, path::PathBuf};

const WEAPON: &str = "tarnished:weapon";
const BLEED: &str = "tarnished:bleed";
// Suffix, rarity, size of the first socket if present. Extra sockets are size 1.
const NODES: [(&str, u8, i32); 8] = [
    ("Ⅰ", 1, 1),
    ("Ⅱ", 2, 1),
    ("Ⅲ", 3, 1),
    ("Ⅳ", 5, 2),
    ("Ⅴ", 7, 2),
    ("Ⅵ", 8, 2),
    ("Ⅶ", 9, 3),
    ("Ⅷ", 10, 4),
];

#[derive(Deserialize)]
struct Source {
    weapon: u16,
    equipments: Vec<Weapon>,
}

#[derive(Deserialize)]
struct Weapon {
    id: u16,
    name: String,
    traits: Vec<Value>,
    levels: [Row; NODES.len()],
}

#[derive(Deserialize)]
struct Row {
    attack: i16,
    slots: u8,
    sharpness_type: u8,
    sharpness_level: u8,
}

fn selector(feature: &str, field: &str) -> FeatureStatKey {
    FeatureStatKey {
        feature: feature.into(),
        path: vec![field.into()],
    }
}

fn set(stat: Stat, value: impl Into<i32>) -> Modifier {
    Modifier {
        stat,
        operations: vec![Operation::Override(value.into())],
    }
}

// Ashes select combat actions. Only the infusion parameter changes the panel.
fn weapon_feature(category: WeaponCategory, base: EffectiveWeaponStats) -> FeatureDefinition {
    let mut feature = FeatureDefinition::new(json!({}));
    for inf in infusion::INFUSIONS {
        let mut stats = base;
        infusion::apply(category, inf, &mut stats);
        let mut edits = vec![set(Stat::Attack, stats.attack)];
        if stats.affinity != base.affinity {
            edits.push(set(Stat::Affinity, stats.affinity));
        }
        if stats.sharpness_level != base.sharpness_level {
            let level = Stat::Feature(selector(sharpness::ID, "level"));
            edits.push(set(level, stats.sharpness_level));
        }
        for slot in base.slots..stats.slots {
            edits.push(set(Stat::SocketLevel(u16::from(slot) + 1), 1));
        }
        for slot in stats.slots..base.slots {
            edits.push(Modifier {
                stat: Stat::SocketLevel(u16::from(slot) + 1),
                operations: vec![Operation::Remove],
            });
        }
        if stats.elements[0] != GuElement::NONE {
            let stat = match stats.elements[0] {
                GuElement::FIRE => Stat::Element(Element::Fire),
                GuElement::WATER => Stat::Element(Element::Water),
                GuElement::THUNDER => Stat::Element(Element::Thunder),
                GuElement::ICE => Stat::Element(Element::Ice),
                GuElement::DRAGON => Stat::Element(Element::Dragon),
                GuElement::POISON => Stat::Ailment(Ailment::Poison),
                GuElement::BLAST => Stat::Ailment(Ailment::Blast),
                GuElement::SLEEP => Stat::Ailment(Ailment::Sleep),
                GuElement::PARALYSIS => Stat::Ailment(Ailment::Paralysis),
                _ => panic!("unsupported infusion {}", inf.id),
            };
            edits.push(set(stat, stats.element_values[0]));
        }
        feature
            .bind(&["infusion"], i32::from(inf.id), edits)
            .unwrap();
    }
    feature
}

fn parameter(byte: usize) -> String {
    str::from_utf8(&PROJECTION_KEYS[byte]).unwrap().into()
}

fn choices(
    catalog: &mut Catalog,
    key: &str,
    label: &str,
    byte: usize,
    default: &'static str,
    options: impl Iterator<Item = (usize, &'static str)>,
) -> Field {
    let mut values = Vec::new();
    let group = format!("er_{key}");
    for (id, name) in std::iter::once((0, default)).chain(options) {
        assert_eq!(values.len(), id, "{key} enum order must match WCM2");
        values.push(name.to_owned());
        let (title, modifiers) = if id == 0 {
            (label.to_owned(), vec![])
        } else {
            let select = set(Stat::Feature(selector(WEAPON, key)), id as i32);
            (format!("{label} · {name}"), vec![select])
        };
        let recipe = Recipe {
            name: Some(title),
            cost: Default::default(),
            rank: 0,
            product: Product::Augment {
                equipment: Target::With {
                    feature: WEAPON.into(),
                    kind: None,
                },
                group: group.clone(),
                modifiers,
            },
        };
        assert!(
            catalog
                .recipes
                .insert(format!("{group}_{id:02}"), recipe)
                .is_none()
        );
    }
    Field {
        label: Some(label.into()),
        parameter: Some(parameter(byte)),
        required: false,
        default: Some(values[0].clone().into()),
        kind: FieldKind::Enum { values },
        operations: vec![OperationKind::Override],
    }
}

fn templates(catalog: &mut Catalog, kind: u16) {
    let ash = choices(
        catalog,
        "ash",
        "战灰",
        ASH_BYTE,
        "无",
        ASHES.iter().map(|a| (a.id.into(), a.name)),
    );
    let infusion = choices(
        catalog,
        "infusion",
        "质变",
        INFUSION_BYTE,
        infusion::STANDARD.name,
        infusion::INFUSIONS.iter().map(|i| (i.id.into(), i.name)),
    );
    let bleed = Field {
        label: Some("出血".into()),
        parameter: Some(parameter(BLEED_BYTE)),
        required: false,
        default: Some(true.into()),
        kind: FieldKind::Bool,
        operations: vec![],
    };
    for (name, fields) in [
        (
            WEAPON,
            BTreeMap::from([("ash".into(), ash), ("infusion".into(), infusion)]),
        ),
        (BLEED, BTreeMap::from([("active".into(), bleed)])),
    ] {
        let template = FeatureTemplate {
            version: 1,
            registered_kind: Some(kind),
            fields,
        };
        assert!(catalog.templates.insert(name.into(), template).is_none());
    }
}

fn add_weapon(catalog: &mut Catalog, kind: u16, weapon: Weapon) {
    let row = weapon.id;
    let group = format!("er_{row}");
    let name = weapon.name;
    let params = &weapon
        .traits
        .iter()
        .find(|t| t["template"] == "tarnished:moveset")
        .expect("missing moveset")["params"];
    let set = params["set"].as_str().expect("missing moveset name");
    let armament = [&STARSCOURGE, &RUINS, &RIVERS]
        .into_iter()
        .find(|a| a.name == set)
        .expect("unknown moveset");
    let category = armament
        .category(
            params
                .get("category")
                .map(|v| v.as_str().unwrap().as_bytes()),
        )
        .expect("unknown weapon category");
    assert!(ASHES.iter().all(|a| a.compatible.contains(&category)));
    catalog.groups.insert(
        group.clone(),
        EquipmentGroup {
            name: name.clone(),
            order: row.into(),
        },
    );
    for (i, level) in weapon.levels.iter().enumerate() {
        let (suffix, rarity, first_socket) = NODES[i];
        let base = EffectiveWeaponStats {
            attack: level.attack,
            slots: level.slots,
            sharpness_type: level.sharpness_type,
            sharpness_level: level.sharpness_level,
            ..EffectiveWeaponStats::EMPTY
        };
        let mut stats = BTreeMap::from([(Stat::Attack, i32::from(base.attack))]);
        for slot in 0..base.slots {
            stats.insert(
                Stat::SocketLevel(u16::from(slot) + 1),
                if slot == 0 { first_socket } else { 1 },
            );
        }
        let mut features = BTreeMap::from([
            (WEAPON.into(), weapon_feature(category, base)),
            (
                sharpness::ID.into(),
                FeatureDefinition::new(
                    json!({"curve":base.sharpness_type,"level":base.sharpness_level}),
                ),
            ),
        ]);
        if armament.bleed {
            features.insert(BLEED.into(), FeatureDefinition::new(json!({})));
        }
        let piece = Equipment {
            group: group.clone(),
            slot: Slot::Weapon,
            name: format!("{name}{suffix}"),
            sell_price: 0,
            rarity: Some(rarity),
            model: Some(Model {
                registered: true,
                kind,
                row,
                variant: Some(i as u8),
            }),
            stats,
            features,
            armor_growth: Vec::new(),
            socket_rules: Default::default(),
            effects: Vec::new(),
        };
        assert!(
            catalog
                .equipment
                .insert(format!("{group}_{}", i + 1), piece)
                .is_none()
        );
    }
}

pub fn compile() {
    let source: Source = serde_json::from_slice(&fs::read("equipment.json").unwrap()).unwrap();
    let kind = source.weapon;
    let mut pack = Pack::deserialize(read_source("newtype.yaml").unwrap()).unwrap();
    let catalog = &mut pack.definitions;
    templates(catalog, kind);
    for weapon in source.equipments {
        add_weapon(catalog, kind, weapon);
    }
    let data = pack.encode().unwrap();
    Pack::read(&data).expect("invalid Tarnished Newtype pack");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("newtype.ntc"),
        data,
    )
    .unwrap();
}
