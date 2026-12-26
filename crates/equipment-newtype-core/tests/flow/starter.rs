use super::*;
use equipment_newtype_core::{
    character::CAPACITY, content::Product, pack::Registry, view::tree::EquipmentTree,
};

#[test]
fn bherna_starter_is_granted_once_and_keeps_the_box_separate() {
    let mut registry = Registry::default();
    for file in [STARTER, CUSTOMIZATIONS] {
        let pack = Pack::compile_file(file).unwrap();
        assert_eq!(pack.manifest.version, 1);
        let bytes = pack.encode().unwrap();
        assert_eq!(&bytes[..4], b"NTC\x01");
        registry.register(Pack::read(&bytes).unwrap()).unwrap();
    }
    let c = Arc::new(registry.bind().unwrap());
    assert_eq!(c.equipment.len(), 19);
    assert!(c.equipment.iter().all(|(id, e)| {
        id.starts_with("bherna_")
            && e.stats
                .keys()
                .all(|stat| !matches!(stat, Stat::SocketLevel(_) | Stat::Skill(_)))
    }));
    assert_eq!(c.recipes.len(), 11);
    for recipe in c.recipes.values() {
        let Product::Augment {
            equipment,
            modifiers,
            ..
        } = &recipe.product
        else {
            panic!("unexpected starter recipe");
        };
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
        (1, 20, 19)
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
    let mut source = read_source(BASE).unwrap();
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
    let mut pack = Pack::compile_file(BASE).unwrap();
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
    let mut source = read_source(BASE).unwrap();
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
    assert_eq!((c.skills.len(), c.decorations.len()), (118, 360));
    assert_eq!(c.equipment.len(), 19 + 4502);
    assert_eq!(c.recipes.len(), 360 + 11 + 4502);
    let tree = EquipmentTree::build(&c, |_| true).unwrap();
    assert_eq!((tree.rows.len(), tree.nodes.len()), (1588, 4502));
    // GU weaponCreateW00 row 65, weaponProcessW00 rows 851 and 852.
    for (level, money, materials) in [
        (
            1,
            87_000,
            [(1707, 5), (1708, 4), (1711, 3), (333, 3)].into(),
        ),
        (2, 116_000, [(1710, 3), (474, 4)].into()),
        (3, 174_000, [(1714, 3), (1713, 1)].into()),
    ] {
        let recipe = &c.recipes[&format!("make_g_0_111_{level}")];
        assert_eq!(recipe.cost, Cost { money, materials });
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
    for row in &tree.rows {
        let id = s.saved().unwrap().next_id;
        for (step, &index) in row.iter().enumerate() {
            let node = &tree.nodes[index];
            let name = &node.equipment;
            let model = c.equipment[name].model.unwrap();
            let prefix = format!("g_{}_{}_", model.kind - 7, model.row);
            let level = name.strip_prefix(&prefix).unwrap().parse::<u16>().unwrap();
            assert!(level > 0, "{name}");
            assert_eq!(node.routes.len(), 1, "{name}");
            let key = &node.routes[0].recipe;
            assert_eq!(key, &format!("make_{name}"));
            let cost = &c.recipes[key].cost;
            assert!((1..=4).contains(&cost.materials.len()), "{key}");
            w.money = cost.money;
            w.items = cost.materials.clone();
            let request = s
                .preview(smith(key, (step > 0).then_some(id)), &w)
                .unwrap_or_else(|e| panic!("{key}: {e}"));
            assert_eq!(request.cost(), cost);
            s.confirm(&request, &mut w).unwrap();
            assert_eq!(w.money, 0, "{key}");
            assert!(w.items.values().all(|&n| n == 0), "{key}");
            assert_eq!(&s.saved().unwrap().instances[&id].equipment, name);
        }
    }
    assert_eq!(w.debits, 4502);
    let saved = s.saved().unwrap();
    assert_eq!(saved.instances.len(), gifts.len() + 1588);
    for (id, item) in gifts {
        assert_eq!(saved.instances[&id], item);
    }
}
