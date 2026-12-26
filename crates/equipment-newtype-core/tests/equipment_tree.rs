//! The tree is a view of Newtype recipes, not a second set of progression rules.
#![cfg(feature = "compiler")]

use equipment_newtype_core::{
    character::Slot,
    content::{Catalog, Product},
    pack::{Pack, Registry},
    view::tree::EquipmentTree,
};

const BASE: &str = "../../plugins/equipment-newtype/tests/fixtures/base.yaml";

fn catalog() -> Catalog {
    let mut registry = Registry::default();
    for file in [
        BASE,
        "../../plugins/equipment-newtype/content/base.yaml",
        "../../plugins/equipment-newtype/content/weapons.yaml",
        "../../plugins/equipment-newtype/tests/fixtures/weapons.yaml",
        "../../plugins/equipment-newtype/tests/fixtures/accel-axe.yaml",
        "../../plugins/equipment-newtype/tests/fixtures/tonfa.yaml",
        "../../plugins/equipment-newtype/tests/fixtures/magnet-spike.yaml",
    ] {
        let pack = Pack::compile_file(file).unwrap();
        assert_eq!(pack.manifest.version, 1);
        let encoded = pack.encode().unwrap();
        assert_eq!(&encoded[..4], b"NTC\x01");
        registry.register(Pack::read(&encoded).unwrap()).unwrap();
    }
    registry.bind().unwrap()
}

fn index(tree: &EquipmentTree, key: &str) -> usize {
    tree.nodes.iter().position(|n| n.equipment == key).unwrap()
}

fn edge(c: &mut Catalog, key: &str, from: &str, into: &str) {
    let mut recipe = c.recipes["derive_attack_charm_ii"].clone();
    recipe.product = Product::Derive {
        from: from.into(),
        into: into.into(),
    };
    c.recipes.insert(key.into(), recipe);
}

#[test]
fn every_weapon_and_charm_is_a_single_node_with_all_its_recipes() {
    let c = catalog();
    let tree = EquipmentTree::build(&c, |_| true).unwrap();
    let mut ids = std::collections::BTreeSet::new();
    let mut weapons = (0, 0, 0);
    let mut charms = (0, 0, 0);
    for (i, node) in tree.nodes.iter().enumerate() {
        let def = &c.equipment[&node.equipment];
        let totals = match def.slot {
            Slot::Weapon => &mut weapons,
            Slot::Charm => &mut charms,
            _ => panic!("armor is never a tree node"),
        };
        totals.0 += 1;
        assert!(ids.insert(&node.equipment));
        assert!(def.armor_growth.is_empty());
        assert!(tree.rows[node.row].contains(&i));
        for route in &node.routes {
            match &c.recipes[&route.recipe].product {
                Product::Craft { equipment } => {
                    assert_eq!(equipment, &node.equipment);
                    assert!(route.from.is_none());
                    totals.1 += 1;
                }
                Product::Derive { from, into } => {
                    let parent = &tree.nodes[route.from.unwrap()];
                    assert_eq!(from, &parent.equipment);
                    assert_eq!(into, &node.equipment);
                    assert!(parent.children.contains(&i) && parent.column < node.column);
                    assert_eq!(parent.row == node.row, c.equipment[from].group == def.group);
                    totals.2 += 1;
                }
                _ => panic!("unexpected tree recipe"),
            }
        }
    }
    assert_eq!(weapons, (70, 37, 53));
    assert_eq!(charms, (2, 1, 1));
    assert_eq!(
        ids.len(),
        c.equipment.values().filter(|e| !e.slot.is_armor()).count()
    );
    assert_eq!(c.groups.len(), 32);
    assert_eq!(
        c.equipment.values().filter(|e| e.slot.is_armor()).count(),
        15
    );
}

#[test]
fn row_identity_and_navigation_do_not_depend_on_names_or_recipe_order() {
    let mut c = catalog();
    let build = |c: &Catalog| {
        EquipmentTree::build(c, |e| e.model.is_some_and(|m| m.registered && m.kind == 18)).unwrap()
    };
    for group in c.groups.values_mut() {
        group.name = "同名".into();
    }
    for e in c.equipment.values_mut() {
        e.name = "任意名称".into();
    }
    c.groups.get_mut("accel_axe_4609_path").unwrap().order = 70;
    c.validate().unwrap();
    let tree = build(&c);
    let fork = index(&tree, "accel_axe_4609_ii");
    let next = index(&tree, "accel_axe_4609_iii");
    let short = index(&tree, "accel_axe_4865");
    let branch = index(&tree, "accel_axe_4610");
    assert_eq!(tree.nodes[fork].row, 5);
    assert_eq!(
        tree.nodes[fork].children,
        [next, branch, index(&tree, "accel_axe_4611")]
    );
    assert_eq!(tree.nodes[fork].row, tree.nodes[next].row);
    assert_eq!(tree.vertical(fork, 1, true), short);
    assert_eq!(tree.vertical(short, 1, false), fork);
    assert_eq!(tree.vertical(short, 1, true), branch);
    assert_eq!(tree.nodes[branch].routes[0].from, None);
    assert_eq!(tree.nodes[branch].routes[1].from, Some(fork));
}

#[test]
fn alternate_recipes_and_merging_paths_keep_one_node_and_longest_depth() {
    let mut c = catalog();
    edge(&mut c, "another_price", "attack_charm", "attack_charm_ii");
    let mut starter = c.equipment["attack_charm"].clone();
    starter.group = "other".into();
    c.groups
        .insert("other".into(), c.groups["charm_attack"].clone());
    c.equipment.insert("alternative".into(), starter);
    let mut craft = c.recipes["make_attack_charm"].clone();
    craft.product = Product::Craft {
        equipment: "alternative".into(),
    };
    c.recipes.insert("produce".into(), craft);
    edge(&mut c, "join", "alternative", "attack_charm_ii");
    edge(&mut c, "via", "alternative", "attack_charm");
    c.validate().unwrap();
    let tree = EquipmentTree::build(&c, |d| d.slot == Slot::Charm).unwrap();
    let root = index(&tree, "alternative");
    let first = index(&tree, "attack_charm");
    let last = index(&tree, "attack_charm_ii");
    assert_eq!((tree.rows.len(), tree.columns, tree.nodes.len()), (2, 3, 3));
    assert_eq!(tree.nodes[root].column, 0);
    assert_eq!(tree.nodes[first].column, 1);
    assert_eq!(tree.nodes[first].children, [last]);
    assert_eq!(tree.nodes[last].column, 2);
    let parents: Vec<_> = tree.nodes[last].routes.iter().map(|r| r.from).collect();
    assert_eq!(parents, [Some(first), Some(first), Some(root)]);
}

#[test]
fn invalid_derivations_and_ambiguous_rows_are_rejected_before_publication() {
    let mut c = catalog();
    for (from, into) in [
        ("iron_ls", "iron_hammer"),
        ("iron_ls", "attack_charm"),
        ("rathalos_head", "rathalos_head_beta"),
        ("attack_charm", "missing"),
        ("missing", "iron_ls"),
        ("attack_charm", "attack_charm"),
    ] {
        edge(&mut c, "bad", from, into);
        assert!(
            c.validate().unwrap_err().contains("bad"),
            "{from} -> {into}"
        );
    }
    edge(&mut c, "bad", "steel_ls", "iron_ls");
    assert!(c.validate().unwrap_err().contains("循环"));
    edge(&mut c, "bad", "tonfa_4353", "tonfa_4353_iii");
    assert!(c.validate().unwrap_err().contains("tonfa_4353_path"));
    c.recipes.remove("bad");
    c.recipes.remove("derive_iron_ls_steel_ls").unwrap();
    assert!(c.validate().unwrap_err().contains("ore_ls"));
    c.groups
        .insert("new_row".into(), c.groups["ore_ls"].clone());
    c.equipment.get_mut("steel_ls").unwrap().group = "new_row".into();
    c.validate().unwrap();
    let tree = EquipmentTree::build(&c, |d| d.model.is_some_and(|m| m.kind == 14)).unwrap();
    assert_eq!((tree.rows.len(), tree.columns), (2, 1));
}

#[test]
fn equipment_groups_are_required_typed_and_checked_across_packs() {
    let mut base = Pack::compile_file(BASE).unwrap();
    let mut registry = Registry::default();
    registry.register(base.clone()).unwrap();
    base.manifest.namespace = "other".into();
    base.definitions
        .groups
        .get_mut("charm_attack")
        .unwrap()
        .order += 1;
    assert!(
        registry
            .register(base)
            .unwrap_err()
            .contains("conflicting groups")
    );
    let mut c = registry.bind().unwrap();
    for key in ["missing", "starter_gs", "rathalos_alpha"] {
        c.equipment.get_mut("attack_charm").unwrap().group = key.into();
        assert!(c.validate().unwrap_err().contains("equipment group"));
    }
    c.equipment.get_mut("attack_charm").unwrap().group = "charm_attack".into();
    c.groups.get_mut("charm_attack").unwrap().name.clear();
    assert!(c.validate().unwrap_err().contains("charm_attack"));
}

#[test]
fn only_armor_accepts_growth_and_level_recipes() {
    let mut c = catalog();
    for key in ["attack_charm", "iron_ls"] {
        c.equipment.get_mut(key).unwrap().armor_growth.push(vec![]);
        assert!(c.validate().unwrap_err().contains("only armor"));
        c.equipment.get_mut(key).unwrap().armor_growth.clear();
        c.recipes
            .get_mut("upgrade_rathalos_chest_1")
            .unwrap()
            .product = Product::UpgradeArmor {
            equipment: key.into(),
            level: 1,
        };
        assert!(
            c.validate()
                .unwrap_err()
                .contains("upgrade_rathalos_chest_1")
        );
    }
}
