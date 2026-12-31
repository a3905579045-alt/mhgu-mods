use super::*;
use equipment_newtype_core::{
    character::CAPACITY,
    pack::Registry,
    view::tree::{EquipmentTree, Route},
};

#[test]
fn bherna_starter_is_granted_once_and_keeps_the_box_separate() {
    let mut registry = Registry::default();
    for file in [RELEASE_BASE, CUSTOMIZATIONS] {
        let pack = Pack::compile_file(file).unwrap();
        assert_eq!(pack.manifest.version, 1);
        let bytes = pack.encode().unwrap();
        assert_eq!(&bytes[..4], b"NTC\x01");
        registry.register(Pack::read(&bytes).unwrap()).unwrap();
    }
    registry.register(skills::pack().clone()).unwrap();
    let c = Arc::new(registry.bind().unwrap());
    let mut augments = 0;
    for recipe in c.recipes.values() {
        let Product::Augment {
            equipment,
            modifiers,
            ..
        } = &recipe.product
        else {
            continue;
        };
        augments += 1;
        let matches = c
            .equipment
            .iter()
            .filter(|(id, def)| equipment.matches(id, def, modifiers))
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>();
        assert!(!matches.is_empty());
        assert!(matches.into_iter().all(|id| matches!(
            id,
            "bherna_light_bowgun" | "bherna_heavy_bowgun" | "bherna_insect_glaive"
        )));
    }
    assert_eq!(augments, 11);
    let mut s = Session::open(c.clone(), 1, None).unwrap();
    s.set_place(Place::Village);
    let mut w = Gu::default();
    let cancelled = s.preview(Switch(System::Newtype), &w).unwrap();
    assert!(cancelled.is_first_switch());
    assert_eq!(cancelled.snapshot().unwrap().outfit.equipped.len(), 6);
    s.cancel();
    assert!(s.confirm(&cancelled, &mut w).is_err());
    assert!(s.saved().is_none() && s.pending_save().unwrap().is_none());
    assert_eq!(s.active(), System::Classic);
    let first = s.preview(Switch(System::Newtype), &w).unwrap();
    assert!(first.is_first_switch());
    s.confirm(&first, &mut w).unwrap();
    assert!(s.confirm(&first, &mut w).is_err());
    let saved = s.saved().unwrap();
    assert_eq!(
        (saved.version, saved.next_id, saved.instances.len()),
        (2, 20, 19)
    );
    assert!(saved.decorations.is_empty());
    assert_eq!(s.computed_panels(), 6);
    let starter = c.starter.as_ref().unwrap();
    assert_eq!(
        starter.equipped,
        [
            "bherna_great_sword",
            "bherna_head",
            "bherna_chest",
            "bherna_arms",
            "bherna_waist",
            "bherna_legs",
        ]
    );
    assert_eq!(starter.stored.len(), 13);
    let mut kinds = std::collections::BTreeSet::new();
    for (id, name) in (1..).zip(starter.equipped.iter().chain(&starter.stored)) {
        let def = &c.equipment[name];
        assert!(
            name.starts_with("bherna_") && def.slot != Slot::Charm,
            "{name}"
        );
        assert!(
            def.stats
                .keys()
                .all(|stat| !matches!(stat, Stat::SocketLevel(_) | Stat::Skill(_))),
            "{name}"
        );
        assert_eq!(saved.instances[&id], Instance::new(id, name, def.slot));
        assert_eq!(saved.outfit.equipped.get(&def.slot) == Some(&id), id <= 6);
        if def.slot == Slot::Weapon {
            assert!(kinds.insert(def.model.unwrap().kind));
        }
    }
    assert_eq!(kinds.len(), 14);
    run(&mut s, &mut w, Equip(7));
    run(&mut s, &mut w, Switch(System::Classic));
    let saved = s.pending_save().unwrap().unwrap();
    let loaded = save::decode(&save::encode(&saved).unwrap(), 1).unwrap();
    let mut s = Session::open(c, 1, Some(loaded)).unwrap();
    s.set_place(Place::Village);
    let again = s.preview(Switch(System::Newtype), &w).unwrap();
    assert!(!again.is_first_switch());
    s.confirm(&again, &mut w).unwrap();
    let resumed = s.saved().unwrap();
    assert_eq!(resumed.instances, saved.instances);
    assert_eq!(resumed.next_id, 20);
    assert_eq!(resumed.outfit.equipped[&Slot::Weapon], 7);
    assert_eq!(w.debits, 0);
}

#[test]
fn starter_rejects_invalid_lists_and_conflicting_packs() {
    let mut source = read_source(FIXTURE_BASE).unwrap();
    for (starter, error) in [
        ("{equipped: [missing]}", "unknown starter equipment"),
        (
            "{equipped: [starter_blade], box: [missing]}",
            "unknown starter equipment",
        ),
        (
            "{equipped: [starter_head], box: [starter_blade]}",
            "must equip a weapon",
        ),
        (
            "{equipped: [starter_blade, starter_blade], box: []}",
            "duplicate starter equipment",
        ),
        (
            "{equipped: [starter_blade], box: [starter_blade]}",
            "duplicate starter equipment",
        ),
        (
            "{equipped: [starter_blade], box: [starter_head, starter_head]}",
            "duplicate starter equipment",
        ),
        (
            "{equipped: [starter_blade, rathalos_great_sword], box: []}",
            "duplicate starter slot",
        ),
        (
            "{equipped: [starter_blade, starter_head, rathalos_head], box: []}",
            "duplicate starter slot",
        ),
    ] {
        source["definitions"]["starter"] = yaml::from_str(starter).unwrap();
        let err = compile(&source).unwrap_err();
        assert!(err.contains(error), "{starter}: {err}");
    }
    let mut registry = Registry::default();
    let mut pack = Pack::compile_file(FIXTURE_BASE).unwrap();
    assert!(registry.register(pack.clone()).unwrap());
    assert!(!registry.register(pack.clone()).unwrap());
    pack.manifest.namespace = "other".into();
    assert!(
        registry
            .register(pack)
            .unwrap_err()
            .contains("conflicting starter")
    );
    let mut c = registry.bind().unwrap();
    c.starter.as_mut().unwrap().stored = vec!["starter_blade".into(); CAPACITY];
    assert!(c.validate().unwrap_err().contains("capacity"));
}

#[test]
fn starter_numbers_items_in_list_order_and_resolves_box_armor_levels() {
    let mut source = read_source(FIXTURE_BASE).unwrap();
    source["definitions"]["starter"] = yaml::from_str(
        "{equipped: [starter_head, starter_blade], box: [rathalos_head, starter_chest, rathalos_great_sword]}",
    ).unwrap();
    let pack = compile(&source).unwrap();
    let c = Pack::read(&pack.encode().unwrap()).unwrap().definitions;
    let mut s = Session::open(Arc::new(c), 1, None).unwrap();
    s.set_place(Place::Village);
    run(&mut s, &mut Gu::default(), Switch(System::Newtype));
    let saved = s.saved().unwrap();
    assert_eq!(
        saved.outfit.equipped,
        [(Slot::Head, 1), (Slot::Weapon, 2)].into()
    );
    assert_eq!(
        saved.instances[&3],
        Instance::new(3, "rathalos_head", Slot::Head)
    );
    assert_eq!(
        saved.instances[&4],
        Instance::new(4, "starter_chest", Slot::Chest)
    );
    assert_eq!(
        saved.instances[&5],
        Instance::new(5, "rathalos_great_sword", Slot::Weapon)
    );
}

#[test]
#[ignore = "requires the packaged base, skills and generated weapons NTCs in dist"]
fn packaged_g_rank_routes_preserve_the_bherna_gifts() {
    const CRAFTS: usize = 1588;
    const WEAPONS: usize = CRAFTS + 2914;
    const BRANCHES: usize = 790;

    let dir = std::path::Path::new(
        "../../plugins/equipment-newtype/dist/equipment-newtype/romfs/nativeNX/equipment-newtype",
    );
    let mut registry = Registry::default();
    for name in ["base.ntc", "skills.ntc", "weapons.ntc"] {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let pack = Pack::read(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pack.manifest.version, 1);
        registry.register(pack).unwrap();
    }
    let c = Arc::new(registry.bind().unwrap());
    assert_eq!((c.skills.len(), c.decorations.len()), (119, 363));
    assert_eq!(c.equipment.len(), 19 + CHARMS + WEAPONS);
    assert_eq!(
        c.recipes.len(),
        363 + 11 + CHARM_RECIPES + WEAPONS + BRANCHES
    );
    let tree = EquipmentTree::build(&c, |def| def.slot == Slot::Weapon).unwrap();
    assert_eq!((tree.rows.len(), tree.nodes.len()), (CRAFTS, WEAPONS));
    for (key, money, materials) in [
        // GU weaponCreateW00 row 65, weaponProcessW00 rows 851 and 852.
        (
            "make_g_0_111_1",
            87_000,
            [(1707, 5), (1708, 4), (1711, 3), (333, 3)].into(),
        ),
        ("make_g_0_111_2", 116_000, [(1710, 3), (474, 4)].into()),
        ("make_g_0_111_3", 174_000, [(1714, 3), (1713, 1)].into()),
        // W07 model 120 has distinct craft (create 49) and branch (process 850) costs.
        (
            "make_g_7_120_1",
            37_500,
            [(331, 6), (329, 15), (401, 10), (486, 5)].into(),
        ),
        (
            "branch_g_7_120_1",
            25_000,
            [(331, 3), (329, 10), (401, 5)].into(),
        ),
    ] {
        assert_eq!(c.recipes[key].cost, Cost { money, materials }, "{key}");
    }
    let mut s = Session::open(c.clone(), 1, None).unwrap();
    s.set_place(Place::Village);
    let mut w = Gu::default();
    run(&mut s, &mut w, Switch(System::Newtype));
    let gifts = s.saved().unwrap().instances.clone();
    assert_eq!(gifts.len(), 19);
    assert!(
        gifts
            .values()
            .all(|item| item.equipment.starts_with("bherna_"))
    );
    assert_eq!(
        s.snapshot().unwrap().definitions[&Slot::Weapon],
        "bherna_great_sword"
    );
    let mut forge = |index: usize, route: &Route, target: Option<u64>| {
        let node = &tree.nodes[index];
        let key = &route.recipe;
        if let Some(from) = route.from {
            let parent = &tree.nodes[from];
            assert!(
                parent.column < node.column && parent.children.contains(&index),
                "{key}"
            );
        }
        let next = s.saved().unwrap().next_id;
        let id = target.unwrap_or(next);
        let cost = &c.recipes[key].cost;
        assert!(
            cost.money > 0 && (1..=4).contains(&cost.materials.len()),
            "{key}"
        );
        w.money = cost.money;
        w.items = cost.materials.clone();
        let debits = w.debits;
        let request = s
            .preview(smith(key, target), &w)
            .unwrap_or_else(|e| panic!("{key}: {e}"));
        assert_eq!(request.cost(), cost, "{key}");
        let (candidate, panel) = request.item().unwrap();
        assert_eq!(candidate, id, "{key}");
        s.confirm(&request, &mut w)
            .unwrap_or_else(|e| panic!("{key}: {e}"));
        assert_eq!((w.debits, w.money), (debits + 1, 0), "{key}");
        assert!(w.items.values().all(|&n| n == 0), "{key}");
        let saved = s.saved().unwrap();
        assert_eq!(saved.next_id, next + u64::from(target.is_none()), "{key}");
        let item = &saved.instances[&id];
        assert_eq!((item.id, &item.equipment), (id, &node.equipment), "{key}");
        assert_eq!(request.edited(id), Some(item), "{key}");
        assert_eq!(panel, s.panel(id).unwrap().as_ref(), "{key}");
        id
    };
    for row in &tree.rows {
        let mut target = None;
        for (step, &index) in row.iter().enumerate() {
            let node = &tree.nodes[index];
            let name = &node.equipment;
            let model = c.equipment[name].model.unwrap();
            let prefix = format!("g_{}_{}_", model.kind - 7, model.row);
            let level = name.strip_prefix(&prefix).unwrap().parse::<u16>().unwrap();
            assert!(level > 0, "{name}");
            let (main, alternatives) = node.routes.split_first().unwrap();
            assert_eq!(main.recipe, format!("make_{name}"));
            assert_eq!(main.from, row[..step].last().copied(), "{name}");
            target = Some(forge(index, main, target));

            for branch in alternatives {
                assert_eq!(branch.recipe, format!("branch_{name}"));
                let from = branch.from.unwrap();
                let parent = &tree.nodes[from];
                assert_ne!(parent.row, node.row, "{name}");
                assert_eq!((from, index), (tree.rows[parent.row][0], row[0]), "{name}");
                // Each fork consumes a fresh parent, leaving the main line playable.
                let id = forge(from, &parent.routes[0], None);
                forge(index, branch, Some(id));
            }
        }
    }
    assert_eq!(w.debits, WEAPONS + 2 * BRANCHES);
    let saved = s.saved().unwrap();
    assert_eq!(saved.instances.len(), gifts.len() + CRAFTS + BRANCHES);
    for (id, item) in gifts {
        assert_eq!(saved.instances[&id], item);
    }
}
