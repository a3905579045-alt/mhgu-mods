//! Single-node Mimic Tear weapons for the fourteen GU types, Magnet Spike and Tonfa.
use super::{
    NODES, Weapon,
    infusions::{
        Profile::{self, Bow, Bowgun, Heavy, Light},
        infusion_field,
    },
};
use crate::armament::{RIVERS, RUINS, STARSCOURGE};
use equipment_newtype_core::{
    content::{Catalog, EquipmentGroup, Model, Product, Recipe, Table},
    feature::{FeatureDefinition, FeatureTemplate},
    weapon::{bow, bowgun, kinsect, melody, phial, shelling},
};
use serde_json::json;

const MIMIC: &str = "tarnished:mimic";

// GU table kinds and registered kinds occupy different namespaces.
const WEAPONS: [(&str, &str, u16, u16, Profile); 16] = [
    ("great_sword", "大剑", 7, 1, Heavy),
    ("long_sword", "太刀", 14, 1, Light),
    ("sword_and_shield", "片手剑", 8, 1, Light),
    ("dual_blades", "双剑", 18, 1, Light),
    ("hammer", "大锤", 9, 1, Heavy),
    ("hunting_horn", "狩猎笛", 19, 1, Heavy),
    ("lance", "长枪", 10, 1, Light),
    ("gunlance", "铳枪", 16, 1, Heavy),
    ("switch_axe", "斩斧", 15, 1, Heavy),
    ("charge_blade", "盾斧", 21, 1, Heavy),
    ("insect_glaive", "操虫棍", 20, 1, Light),
    ("light_bowgun", "轻弩", 13, 1, Bowgun),
    ("heavy_bowgun", "重弩", 11, 1, Bowgun),
    ("bow", "弓", 17, 1, Bow),
    ("magnet_spike", "磁斩锤", 16, 4098, Heavy),
    ("tonfa", "穿龙棍", 17, 4354, Light),
];

fn gun(features: &mut Table<FeatureDefinition>, heavy: bool) {
    let mut ammo = json!({});
    for (key, count) in [
        ("normal_1", 9),
        ("normal_2", 8),
        ("normal_3", 8),
        ("pierce_1", 6),
        ("pierce_2", 5),
        ("pierce_3", 5),
        ("pellet_1", 5),
        ("crag_1", 2),
        ("paint", 2),
        ("tranq", 2),
        ("alchemy", 3),
    ] {
        ammo[key] = json!({"capacity":count});
    }
    // Infusions unlock the selected family. Keep the other magazines dormant.
    for &key in &bowgun::SHELL_KEYS[15..=25] {
        let count = match key {
            "dragon" => 3,
            _ if key.ends_with("_1") => 4,
            _ if key.ends_with("_2") => 2,
            _ => 6,
        };
        ammo[key] = json!({"capacity":count, "enabled":0});
    }
    features.insert(bowgun::MODS.into(), FeatureDefinition::new(json!({})));
    features.insert(
        bowgun::AMMO.into(),
        FeatureDefinition::new(json!({
            "recoil": 5, "reload_speed": 5, "ammo": ammo
        })),
    );
    features.insert(
        bowgun::INTERNAL.into(),
        FeatureDefinition::new(json!({
            "shell":[74,35,74,74,74], "carry":[0,20,0,0,0], "capacity":[0,4,0,0,0]
        })),
    );
    let (key, rows) = if heavy {
        (bowgun::SIEGE, [2, 4, 5, 0, 0])
    } else {
        (bowgun::RAPID, [2, 4, 0, 0, 0])
    };
    features.insert(key.into(), FeatureDefinition::new(json!({"rows":rows})));
}

fn native_features(features: &mut Table<FeatureDefinition>, model: Model) {
    if model.registered {
        return;
    }
    let (key, data) = match model.kind {
        11 | 13 => return gun(features, model.kind == 11),
        15 => (phial::SWITCH_AXE, json!({"type": 0})),
        16 => (shelling::ID, json!({"type": 0, "level": 5})),
        17 => {
            features.insert(
                bow::CHARGE.into(),
                FeatureDefinition::new(json!({"arc": 0, "levels": 3, "shots": [2, 3, 5, 5]})),
            );
            (
                bow::COATING,
                json!({"bottles": [1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1]}),
            )
        }
        19 => (melody::ID, json!({"song": 1})),
        20 => (
            kinsect::ID,
            json!({
                "base": 1, "id": 1, "level": 12, "power": 8, "stamina": 8, "speed": 13,
                "elements": [0, 0, 0, 0, 0]
            }),
        ),
        21 => (phial::CHARGE_BLADE, json!({"type": 0})),
        _ => return,
    };
    features.insert(key.into(), FeatureDefinition::new(data));
}

pub(super) fn register(catalog: &mut Catalog, weapons: &[Weapon]) {
    let infusion = infusion_field(catalog, MIMIC, "mimic_infusion");
    let template = FeatureTemplate {
        version: 1,
        registered_kind: None,
        fields: Table::from([("infusion".into(), infusion)]),
    };
    assert!(catalog.templates.insert(MIMIC.into(), template).is_none());
    for (key, label, kind, row, profile) in WEAPONS {
        let id = format!("mimic_{key}");
        let name = format!("仿身泪滴·{label}");
        let model = Model {
            kind,
            row,
            registered: row >= 256,
            variant: None,
            resource: 0,
        };
        let armament = match profile {
            Heavy => &STARSCOURGE,
            Light => &RIVERS,
            Bow | Bowgun => &RUINS,
        };
        let source = weapons
            .iter()
            .find(|w| w.id == armament.equipment)
            .expect("missing Mimic Tear source weapon");
        let mut piece = source.node(
            NODES.len() - 1,
            &id,
            name.clone(),
            model,
            profile,
            (MIMIC, FeatureDefinition::new(json!({}))),
        );
        native_features(&mut piece.features, model);
        let recipe_key = format!("derive_er_{}_{}", source.id, NODES.len());
        let source_recipe = &catalog.recipes[&recipe_key];
        let recipe = Recipe {
            name: None,
            cost: source_recipe.cost.clone(),
            rank: source_recipe.rank,
            product: Product::Craft {
                equipment: id.clone(),
            },
        };
        let group = EquipmentGroup {
            name,
            order: 10_000,
        };
        assert!(catalog.groups.insert(id.clone(), group).is_none());
        assert!(catalog.equipment.insert(id.clone(), piece).is_none());
        assert!(
            catalog
                .recipes
                .insert(format!("make_{id}"), recipe)
                .is_none()
        );
    }
}
