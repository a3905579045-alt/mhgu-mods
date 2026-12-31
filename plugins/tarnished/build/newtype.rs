//! Build the optional Newtype pack from the same base rows, Ashes and infusions as Classic.
mod infusions;
mod mimic;

use crate::{
    armament::{
        ARMAMENTS, ASH_BYTE, ASHES, BLEED_BYTE, CATEGORY_BYTE, INFUSION_BYTE, MOVESET_BYTE,
        WeaponCategory,
    },
    infusion,
};
use equipment_newtype_core::{
    character::Slot,
    content::{Catalog, Equipment, EquipmentGroup, Model, ModelResources},
    feature::{FeatureDefinition, FeatureTemplate, Field, FieldKind},
    pack::{Pack, read_source},
    stat::Stat,
    weapon::{sharpness, special},
};
use infusions::{Profile, choices, infusion_field};
use mhgu_sdk::weapon::customization::{EffectiveWeaponStats, PROJECTION_KEYS};
use serde::Deserialize;
use serde_json::json;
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
    archive: String,
    equipments: Vec<Weapon>,
}

#[derive(Deserialize)]
struct Weapon {
    id: u16,
    name: String,
    model: String,
    offhand_model: Option<String>,
    levels: [Row; NODES.len()],
}

#[derive(Deserialize)]
struct Row {
    attack: i16,
    slots: u8,
    sharpness_type: u8,
    sharpness_level: u8,
}

impl Weapon {
    // Both weapon families use the same row for the base panel and every infusion.
    fn node(
        &self,
        index: usize,
        group: &str,
        name: String,
        model: Model,
        profile: Profile,
        (key, mut feature): (&str, FeatureDefinition),
    ) -> Equipment {
        let level = &self.levels[index];
        let (_, rarity, first_socket) = NODES[index];
        let base = EffectiveWeaponStats {
            attack: level.attack,
            slots: level.slots,
            sharpness_type: level.sharpness_type,
            sharpness_level: level.sharpness_level,
            ..EffectiveWeaponStats::EMPTY
        };
        let mut stats = BTreeMap::from([(Stat::Attack, i32::from(base.attack))]);
        for slot in 1..=u16::from(base.slots) {
            stats.insert(
                Stat::SocketLevel(slot),
                if slot == 1 { first_socket } else { 1 },
            );
        }
        infusions::bind(&mut feature, profile, base).expect("duplicate infusion");
        let mut features = BTreeMap::from([
            (key.into(), feature),
            (special::ID.into(), FeatureDefinition::new(json!({}))),
        ]);
        if profile.is_melee() {
            features.insert(
                sharpness::ID.into(),
                FeatureDefinition::new(json!({
                    "curve": base.sharpness_type, "level": base.sharpness_level
                })),
            );
        }
        Equipment {
            group: group.into(),
            slot: Slot::Weapon,
            name,
            sell_price: 0,
            rarity: Some(rarity),
            model: Some(model),
            resources: None,
            stats,
            features,
            armor_growth: vec![],
            socket_rules: Default::default(),
            effects: vec![],
        }
    }
}

fn parameter(byte: usize) -> String {
    str::from_utf8(&PROJECTION_KEYS[byte]).unwrap().into()
}

fn enum_field(
    label: &str,
    byte: usize,
    options: impl IntoIterator<Item = (&'static str, &'static str)>,
) -> Field {
    let mut values = Vec::new();
    let mut labels = BTreeMap::new();
    for (key, text) in options {
        values.push(key.into());
        labels.insert(key.into(), text.into());
    }
    Field {
        label: Some(label.into()),
        parameter: Some(parameter(byte)),
        required: true,
        default: None,
        kind: FieldKind::Enum { values, labels },
        operations: vec![],
    }
}

fn templates(catalog: &mut Catalog, kind: u16) {
    let moveset = enum_field(
        "专属战技",
        MOVESET_BYTE,
        std::iter::once(("none", "无")).chain(ARMAMENTS.map(|item| (item.name, item.skill))),
    );
    let category = enum_field(
        "武器类型",
        CATEGORY_BYTE,
        WeaponCategory::ALL.iter().enumerate().map(|(id, item)| {
            assert_eq!(id, *item as usize);
            (item.key(), item.label())
        }),
    );
    let mut ash = choices(
        catalog,
        "ash",
        "战灰",
        WEAPON,
        "er_ash",
        ("none", "无"),
        ASHES.iter().map(|a| (a.id.into(), a.key, a.name)),
    );
    ash.parameter = Some(parameter(ASH_BYTE));
    let mut infusion = infusion_field(catalog, WEAPON, "er_infusion");
    infusion.parameter = Some(parameter(INFUSION_BYTE));
    let bleed = Field {
        label: Some("出血".into()),
        parameter: Some(parameter(BLEED_BYTE)),
        required: false,
        default: Some(true.into()),
        kind: FieldKind::Bool,
        operations: vec![],
    };
    for (name, version, fields) in [
        (
            WEAPON,
            2,
            BTreeMap::from([
                ("moveset".into(), moveset),
                ("category".into(), category),
                ("ash".into(), ash),
                ("infusion".into(), infusion),
            ]),
        ),
        (BLEED, 1, BTreeMap::from([("active".into(), bleed)])),
    ] {
        let template = FeatureTemplate {
            version,
            registered_kind: Some(kind),
            fields,
        };
        assert!(catalog.templates.insert(name.into(), template).is_none());
    }
}

fn add_weapon(catalog: &mut Catalog, kind: u16, archive: &str, weapon: &Weapon) {
    let row = weapon.id;
    let group = format!("er_{row}");
    let armament = ARMAMENTS
        .into_iter()
        .find(|a| a.equipment == row)
        .expect("unknown Newtype armament");
    assert!(
        ASHES
            .iter()
            .all(|a| a.compatible.contains(&armament.category))
    );
    let resources = ModelResources {
        archive: archive.into(),
        model: weapon.model.clone(),
        offhand_model: weapon.offhand_model.clone(),
        chain: None,
        female_model: None,
        female_chain: None,
    };
    catalog.groups.insert(
        group.clone(),
        EquipmentGroup {
            name: weapon.name.clone(),
            order: row.into(),
        },
    );
    let profile = if infusion::is_heavy_category(armament.category) {
        Profile::Heavy
    } else {
        Profile::Light
    };
    let mut feature = FeatureDefinition::new(json!({
        "moveset": armament.name,
        "category": armament.category.key(),
    }));
    feature.version = 2;
    for (i, (suffix, _, _)) in NODES.iter().enumerate() {
        let mut piece = weapon.node(
            i,
            &group,
            format!("{}{suffix}", weapon.name),
            Model {
                registered: true,
                kind,
                row,
                variant: Some(i as u8),
                resource: 0,
            },
            profile,
            (WEAPON, feature.clone()),
        );
        piece.resources = Some(Box::new(resources.clone()));
        if armament.bleed {
            piece
                .features
                .insert(BLEED.into(), FeatureDefinition::new(json!({})));
        }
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
    for weapon in &source.equipments {
        add_weapon(catalog, kind, &source.archive, weapon);
    }
    mimic::register(catalog, &source.equipments);
    let data = pack.encode().unwrap();
    Pack::read(&data).expect("invalid Tarnished Newtype pack");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("newtype.ntc"),
        data,
    )
    .unwrap();
}
