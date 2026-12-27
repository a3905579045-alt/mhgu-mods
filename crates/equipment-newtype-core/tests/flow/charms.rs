use super::*;
use equipment_newtype_core::view::tree::EquipmentTree;
use std::collections::BTreeSet;

#[test]
fn released_charm_skills_and_branch_costs() {
    let base = Pack::compile_file(RELEASE_BASE).unwrap();
    let defs = &base.definitions;
    assert!(defs.skills.is_empty());
    assert_eq!(defs.equipment.len(), 19 + CHARMS);
    assert_eq!(defs.recipes.len(), CHARM_RECIPES);
    for (key, recipe) in &defs.recipes {
        assert_eq!(recipe.rank, 0, "{key}");
        assert!((2..=4).contains(&recipe.cost.materials.len()), "{key}");
    }

    let (c, mut s, mut w) = skills::start_with_base(base);
    let tree = EquipmentTree::build(&c, |def| def.slot == Slot::Charm).unwrap();
    assert_eq!((tree.rows.len(), tree.nodes.len()), (105, CHARMS));
    assert_eq!(tree.links(0..tree.rows.len()).count(), 179);

    let mut covered = BTreeSet::new();
    let mut branches = 0;
    for row in &tree.rows {
        let id = s.saved().unwrap().next_id;
        let root = &tree.nodes[row[0]];
        let root_stats = &c.equipment[&root.equipment].stats;
        for (step, &index) in row.iter().enumerate() {
            let node = &tree.nodes[index];
            let name = &node.equipment;
            let def = &c.equipment[name];
            assert!(def.rarity.is_some(), "{name}");
            assert!(def.socket_rules.is_empty(), "{name}");
            let main = &node.routes[0];
            assert_eq!(main.from, row[..step].last().copied(), "{name}");
            buy(&c, &mut s, &mut w, &main.recipe, main.from.map(|_| id));
            if step == 0 {
                run(&mut s, &mut w, Equip(id));
            }
            let item = &s.saved().unwrap().instances[&id];
            assert_eq!((&item.equipment, item.armor_level), (name, None));
            let skills = &s.snapshot().unwrap().skills;
            let active: Stats = skills
                .iter()
                .map(|(key, level)| (Stat::Skill(key.clone()), i32::from(level.active)))
                .collect();
            assert_eq!(active, def.stats, "{name}");
            covered.extend(def.stats.keys());
            if row.len() > 1 {
                assert!(active.keys().eq(root_stats.keys()), "{name}");
                assert!(active.values().copied().eq([step as i32 + 1]), "{name}");
            } else if node.routes.len() == 1 {
                assert!(active.values().copied().eq([1, 1]), "{name}");
            }
        }

        let [direct, branch] = root.routes.as_slice() else {
            continue;
        };
        branches += 1;
        let name = &root.equipment;
        let parent = &tree.nodes[branch.from.unwrap()];
        let path = &tree.rows[parent.row];
        assert_eq!(branch.from, Some(path[1]), "{name}");
        assert_eq!(row.len(), 1, "{name}");
        let primary = c.equipment[&parent.equipment].stats.keys().next().unwrap();
        let mut stats = root_stats.clone();
        assert_eq!(stats.remove(primary), Some(2), "{name}");
        assert!(stats.values().copied().eq([1]), "{name}");

        // Spend exactly the direct craft budget on I -> II -> branch.
        let cost = &c.recipes[&direct.recipe].cost;
        w.money = cost.money;
        w.items = cost.materials.clone();
        let copy = s.saved().unwrap().next_id;
        let first = &tree.nodes[path[0]].routes[0];
        for route in [first, &parent.routes[0], branch] {
            let target = route.from.map(|_| copy);
            run(&mut s, &mut w, smith(&route.recipe, target));
        }
        assert_eq!(w.money, 0, "{name}");
        assert!(w.items.values().all(|&n| n == 0), "{name}");
        let derived = &s.saved().unwrap().instances[&copy];
        assert_eq!(derived, &Instance::new(copy, name, Slot::Charm));
    }
    assert_eq!(branches, 20);
    assert_eq!(covered.len(), 112);
}
