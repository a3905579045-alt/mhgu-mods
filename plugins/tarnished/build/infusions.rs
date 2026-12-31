//! Host-side Newtype binding. Only the selected enum value persists on an instance.
use crate::infusion::{INFUSIONS, Infusion, STANDARD, apply_weight};
use equipment_newtype_core::{
    Result,
    content::{Catalog, Product, Recipe, Target},
    feature::{FeatureDefinition, Field, FieldKind},
    stat::{Ailment, Element, FeatureStatKey, Modifier, Operation, OperationKind, Stat},
    weapon::{bow, bowgun, sharpness, special},
};
use mhgu_sdk::weapon::{Element as GuElement, customization::EffectiveWeaponStats};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub enum Profile {
    Heavy,
    Light,
    Bow,
    Bowgun,
}

impl Profile {
    pub fn is_melee(self) -> bool {
        matches!(self, Self::Heavy | Self::Light)
    }
}

fn set(stat: Stat, value: impl Into<i32>) -> Modifier {
    Modifier {
        stat,
        operations: vec![Operation::Override(value.into())],
    }
}

fn field(feature: &str, path: &[&str], value: i32) -> Modifier {
    set(
        Stat::Feature(FeatureStatKey {
            feature: feature.into(),
            path: path.iter().map(|part| String::from(*part)).collect(),
        }),
        value,
    )
}

fn attribute(inf: &Infusion) -> Stat {
    match inf.element {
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
    }
}

fn ammo(inf: &Infusion, stat: Stat, edits: &mut Vec<Modifier>) {
    match stat {
        // GU stores blast as internal ammunition. Shell 37 is Lv2 Blast S (item 169).
        Stat::Ailment(Ailment::Blast) => {
            for (key, value) in [("shell", 37), ("carry", 30), ("capacity", 3)] {
                edits.push(field(bowgun::INTERNAL, &[key, "0"], value));
            }
        }
        Stat::Ailment(_) => {
            for level in [1, 2] {
                let key = format!("{}_{level}", inf.key);
                edits.push(field(bowgun::AMMO, &["ammo", &key, "enabled"], 1));
            }
        }
        _ => edits.push(field(bowgun::AMMO, &["ammo", inf.key, "enabled"], 1)),
    }
}

fn coating(ailment: Ailment) -> Modifier {
    let slot = match ailment {
        Ailment::Poison => "5",
        Ailment::Paralysis => "6",
        Ailment::Sleep => "7",
        Ailment::Blast => "9",
    };
    field(bow::COATING, &["bottles", slot], 2)
}

pub fn bind(
    feature: &mut FeatureDefinition,
    profile: Profile,
    base: EffectiveWeaponStats,
) -> Result<()> {
    for inf in INFUSIONS {
        let mut stats = base;
        apply_weight(matches!(profile, Profile::Heavy), inf, &mut stats);
        let mut edits = vec![set(Stat::Attack, stats.attack)];
        if inf.art_gauge_bonus {
            edits.push(field(special::ID, &["named"], 1));
        }
        if stats.affinity != base.affinity {
            edits.push(set(Stat::Affinity, stats.affinity));
        }
        if profile.is_melee() && stats.sharpness_level != base.sharpness_level {
            edits.push(field(
                sharpness::ID,
                &["level"],
                stats.sharpness_level.into(),
            ));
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
        if inf.element != GuElement::NONE {
            match (profile, attribute(inf)) {
                (Profile::Bowgun, stat) => ammo(inf, stat, &mut edits),
                (Profile::Bow, Stat::Ailment(ailment)) => edits.push(coating(ailment)),
                (_, stat) => edits.push(set(stat, stats.element_values[0])),
            }
        }
        feature.bind(&["infusion"], inf.id.into(), edits)?;
    }
    Ok(())
}

pub fn choices(
    catalog: &mut Catalog,
    key: &str,
    label: &str,
    feature: &str,
    group: &str,
    default: (&'static str, &'static str),
    options: impl Iterator<Item = (usize, &'static str, &'static str)>,
) -> Field {
    let mut values = Vec::new();
    let mut labels = BTreeMap::new();
    for (id, value, name) in std::iter::once((0, default.0, default.1)).chain(options) {
        assert_eq!(values.len(), id, "{key} enum order must match WCM2");
        values.push(value.into());
        labels.insert(value.into(), name.into());
        let (title, modifiers) = if id == 0 {
            (label.to_owned(), vec![])
        } else {
            let select = field(feature, &[key], id as i32);
            (format!("{label} · {name}"), vec![select])
        };
        let recipe = Recipe {
            name: Some(title),
            cost: Default::default(),
            rank: 0,
            product: Product::Augment {
                equipment: Target::With {
                    feature: feature.into(),
                    kind: None,
                },
                group: group.into(),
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
        required: false,
        default: Some(default.0.into()),
        operations: vec![OperationKind::Override],
        parameter: None,
        label: Some(label.into()),
        kind: FieldKind::Enum { values, labels },
    }
}

pub fn infusion_field(catalog: &mut Catalog, feature: &str, group: &str) -> Field {
    choices(
        catalog,
        "infusion",
        "质变",
        feature,
        group,
        (STANDARD.key, STANDARD.name),
        INFUSIONS.iter().map(|i| (i.id.into(), i.key, i.name)),
    )
}
