//! The tree is a view of Newtype recipes, not a second set of progression rules.
use equipment_newtype_core::{
    character::Slot,
    content::{Catalog, Product},
    pack::{Pack, Registry},
    view::tree::WeaponTree,
};

fn catalog() -> Catalog {
    let mut registry = Registry::default();
    for bytes in [
        include_bytes!("../../../plugins/equipment-newtype/content/base.json").as_slice(),
        include_bytes!("../../../plugins/equipment-newtype/content/weapons.json"),
        include_bytes!("../../../plugins/accel-axe/newtype.json"),
        include_bytes!("../../../plugins/tonfa/newtype.json"),
        include_bytes!("../../../plugins/magnet-spike/newtype.json"),
    ] {
        registry.register(Pack::compile(bytes).unwrap()).unwrap();
    }
    registry.bind().unwrap()
}

#[test]
fn direct_recipes_and_explicit_routes_share_one_destination() {
    let c = catalog();
    let mut totals = (0, 0, 0);
    let mut seen = std::collections::BTreeSet::new();
    for (registered, kinds) in [(false, 7..=21), (true, 16..=18)] {
        for kind in kinds.filter(|&k| k != 12) {
            let tree = WeaponTree::build(&c, |p, _| {
                p.model
                    .is_some_and(|m| (m.registered, m.kind) == (registered, kind))
            })
            .unwrap();
            assert!(!tree.nodes.is_empty());
            for (i, n) in tree.nodes.iter().enumerate() {
                assert!(seen.insert((n.equipment.clone(), n.level)));
                assert!(tree.rows[n.row].contains(&i));
                for route in &n.routes {
                    match &c.recipes[&route.recipe].product {
                        Product::Craft { equipment } => {
                            assert_eq!((equipment, 1), (&n.equipment, n.level));
                            assert!(route.from.is_none());
                            totals.0 += 1;
                        }
                        Product::Upgrade {
                            equipment,
                            level,
                            into,
                        } => {
                            let p = &tree.nodes[route.from.unwrap()];
                            assert!(p.children.contains(&i) && p.column < n.column);
                            assert_eq!((&p.equipment, p.level), (equipment, *level));
                            if let Some(target) = into {
                                assert_ne!(p.row, n.row);
                                assert_eq!((target, 1), (&n.equipment, n.level));
                                totals.1 += 1;
                            } else {
                                assert_eq!((p.row, p.level + 1), (n.row, n.level));
                                totals.2 += 1;
                            }
                        }
                        _ => panic!("non-weapon route"),
                    }
                }
            }
        }
    }
    assert_eq!(totals, (37, 21, 32));
    assert_eq!(
        seen.len(),
        c.equipment
            .values()
            .filter(|p| p.slot == Slot::Weapon)
            .map(|p| 1 + p.growth.len())
            .sum::<usize>()
    );
}

#[test]
fn tree_uses_recipe_edges_and_handles_multiple_roots_and_cycles() {
    let mut c = catalog();
    let make = |c: &Catalog| {
        WeaponTree::build(c, |p, _| {
            p.model.is_some_and(|m| !m.registered && m.kind == 14)
        })
    };
    let mut edge = c.recipes.remove("derive_iron_ls_steel_ls").unwrap();
    let flat = make(&c).unwrap();
    assert_eq!(flat.columns, 1);
    assert!(flat.nodes.iter().all(|n| n.children.is_empty()));
    c.recipes.insert("custom_path".into(), edge.clone());
    assert_eq!(make(&c).unwrap().columns, 2);
    edge.product = Product::Upgrade {
        equipment: "steel_ls".into(),
        level: 1,
        into: Some("iron_ls".into()),
    };
    c.recipes.insert("cycle".into(), edge.clone());
    assert!(make(&c).is_err());
    c.recipes.remove("cycle");
    edge.product = Product::Upgrade {
        equipment: "iron_ls".into(),
        level: 1,
        into: Some("iron_hammer".into()),
    };
    c.recipes.insert("wrong_class".into(), edge);
    assert!(c.validate().unwrap_err().contains("wrong_class"));
}
