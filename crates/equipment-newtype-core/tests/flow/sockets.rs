use super::*;

#[test]
fn unequip_keeps_the_instance_jewels_looks_and_presets() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let helm = make(&mut s, &mut w, "rathalos_head");
    let chest = make(&mut s, &mut w, "rathalos_chest");
    let charm = make(&mut s, &mut w, "attack_charm");
    for id in [helm, chest, charm] {
        run(&mut s, &mut w, Equip(id));
    }
    make(&mut s, &mut w, "attack");
    run(&mut s, &mut w, socket(helm, 1, Some("attack")));
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Slot::Head,
            definition: Some("starter_head".into()),
        },
    );
    run(&mut s, &mut w, Remember("整套".into()));
    let original = s.saved().unwrap().clone();
    let equipped = s.snapshot().unwrap().clone();
    let debits = w.debits;
    assert!(s.preview(Unequip(1), &w).is_err()); // weapon
    assert!(s.preview(Unequip(2), &w).is_err()); // spare helmet
    assert!(s.preview(Unequip(999), &w).is_err());
    let p = s.preview(Unequip(helm), &w).unwrap();
    let shown = p.snapshot().unwrap();
    assert!(!shown.models.contains_key(&Slot::Head));
    assert_eq!(shown.level("attack_boost"), 1);
    assert!(p.returned().is_empty());
    assert_eq!(s.snapshot(), Some(&equipped));
    s.cancel();
    assert!(s.confirm(&p, &mut w).is_err());
    let p = s.preview(Unequip(helm), &w).unwrap();
    w.fail = Some("bind");
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!(w.active.as_ref(), Some(&equipped));
    assert_eq!(s.saved(), Some(&original));
    w.fail = None;
    let p = s.preview(Unequip(charm), &w).unwrap();
    s.set_place(Place::Quest);
    assert!(s.confirm(&p, &mut w).is_err());
    assert!(s.preview(Unequip(charm), &w).is_err());
    s.set_place(Place::OnlineHub);
    for (&slot, &id) in &original.outfit.equipped {
        if slot != Slot::Weapon {
            run(&mut s, &mut w, Unequip(id));
            assert!(s.preview(Unequip(id), &w).is_err());
        }
    }
    assert_eq!(w.debits, debits);
    let bare = s.pending_save().unwrap().unwrap();
    assert_eq!(bare.outfit.equipped, [(Slot::Weapon, 1)].into());
    assert_eq!(bare.instances, original.instances);
    assert_eq!(bare.armor_appearances, original.armor_appearances);
    assert_eq!(bare.decorations, original.decorations);
    assert_eq!(bare.loadouts, original.loadouts);
    let mut s = start(Some(
        save::decode(&save::encode(&bare).unwrap(), 123456).unwrap(),
    ));
    assert_eq!(s.snapshot().unwrap().level("attack_boost"), 0);
    run(&mut s, &mut w, Apply(0));
    assert_eq!(s.snapshot(), Some(&equipped));
}

fn old_outfit() -> (Save, u64, u64) {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let worn = make(&mut s, &mut w, "rathalos_great_sword");
    let stored = make(&mut s, &mut w, "rathalos_great_sword");
    run(&mut s, &mut w, Equip(worn));
    for (item, hole, jewel) in [
        (worn, 1, "attack_2"),
        (worn, 2, "eye"),
        (worn, 3, "attack"),
        (stored, 1, "attack_2"),
        (stored, 2, "tenderizer"),
    ] {
        make(&mut s, &mut w, jewel);
        run(&mut s, &mut w, socket(item, hole, Some(jewel)));
    }
    for name in ["甲", "乙"] {
        run(&mut s, &mut w, Remember(name.into()));
    }
    (s.pending_save().unwrap().unwrap(), worn, stored)
}

#[test]
fn updates_refund_owned_mounts_once_before_restore_or_switch() {
    let (mut old, worn, stored) = old_outfit();
    old.decorations.insert("attack_2".into(), 3);
    let mut c = catalog();
    let def = c.equipment.get_mut("rathalos_great_sword").unwrap();
    def.stats.insert(Stat::SocketLevel(1), 3);
    def.stats.insert(Stat::SocketLevel(2), 1);
    def.stats.remove(&Stat::SocketLevel(3));
    c.validate().unwrap();
    let c = Arc::new(c);
    for preferred in [System::Newtype, System::Classic] {
        old.preferred_system = preferred;
        let mut s = Session::open(c.clone(), 123456, Some(old.clone())).unwrap();
        assert_eq!(s.active(), preferred);
        assert!(s.unavailable().is_none());
        let repaired = s.pending_save().unwrap().unwrap();
        assert_eq!(repaired.generation, old.generation + 1);
        assert_eq!(repaired.preferred_system, preferred);
        assert_eq!(repaired.outfit, old.outfit);
        assert_eq!(repaired.loadouts, old.loadouts);
        assert_eq!(
            repaired.instances[&worn].sockets,
            [(2, "eye".into())].into()
        );
        assert!(repaired.instances[&stored].sockets.is_empty());
        assert_eq!(
            repaired.decorations,
            [
                ("attack_2".into(), 5),
                ("tenderizer".into(), 1),
                ("attack".into(), 1)
            ]
            .into()
        );
        s.saved_successfully(&repaired).unwrap();
        let file = save::encode(&repaired).unwrap();
        let mut s = Session::open(
            c.clone(),
            123456,
            Some(save::decode(&file, 123456).unwrap()),
        )
        .unwrap();
        assert!(s.pending_save().unwrap().is_none());
        s.set_place(Place::Village);
        let mut w = Gu::new();
        if preferred == System::Classic {
            run(&mut s, &mut w, Switch(System::Newtype));
        }
        assert_eq!(s.snapshot().unwrap().level("attack_boost"), 0);
        assert_eq!(s.snapshot().unwrap().level("critical_eye"), 1);
        for index in [0, 1, 0] {
            assert!(s.missing_decorations(index).unwrap().is_empty());
            assert_eq!(s.preset_snapshot(index).unwrap(), *s.snapshot().unwrap());
            let p = s.preview(Apply(index), &w).unwrap();
            assert_eq!(p.skipped_decorations(), 2);
            s.confirm(&p, &mut w).unwrap();
            assert_eq!(s.saved().unwrap().decorations, repaired.decorations);
            assert_eq!(s.saved().unwrap().loadouts, old.loadouts);
        }
    }
}

#[test]
fn changed_categories_and_preset_only_requests_do_not_create_stock() {
    let (mut old, worn, _) = old_outfit();
    let mut c = catalog();
    let def = c.equipment.get_mut("rathalos_great_sword").unwrap();
    def.socket_rules
        .entry(3)
        .or_default()
        .categories
        .insert("support".into());
    c.validate().unwrap();
    // Only the preset wants this four-slot jewel in a two-slot socket.
    old.loadouts[0]
        .sockets
        .get_mut(&worn)
        .unwrap()
        .insert(2, "eye_2".into());
    let mut s = Session::open(Arc::new(c), 123456, Some(old.clone())).unwrap();
    s.set_place(Place::OnlineHub);
    let mut w = Gu::new();
    assert_eq!(
        s.saved().unwrap().decorations,
        [("attack".into(), 1)].into()
    );
    assert!(s.missing_decorations(0).unwrap().is_empty());
    let p = s.preview(Apply(0), &w).unwrap();
    assert_eq!(p.skipped_decorations(), 2);
    assert_eq!(p.snapshot().unwrap().level("critical_eye"), 0);
    s.cancel();
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!(s.snapshot().unwrap().level("critical_eye"), 1);
    run(&mut s, &mut w, Apply(0));
    assert_eq!(
        s.saved().unwrap().decorations,
        [("attack".into(), 1), ("eye".into(), 1)].into()
    );
    assert_eq!(s.saved().unwrap().loadouts, old.loadouts);
    run(&mut s, &mut w, Apply(1));
    assert_eq!(
        s.saved().unwrap().decorations,
        [("attack".into(), 1)].into()
    );
}

#[test]
fn unavailable_content_and_failed_refunds_preserve_the_source() {
    let (mut old, worn, stored) = old_outfit();
    let mut c = catalog();
    c.equipment
        .get_mut("rathalos_great_sword")
        .unwrap()
        .stats
        .remove(&Stat::SocketLevel(1));
    old.instances
        .get_mut(&worn)
        .unwrap()
        .sockets
        .insert(3, "missing_jewel".into());
    // The missing jewel comes after the invalid one. A failed lookup must
    // leave the whole item's mounts intact, even when the item is in storage.
    old.instances.get_mut(&stored).unwrap().equipment = "missing_weapon".into();
    let s = Session::open(Arc::new(c.clone()), 123456, Some(old.clone())).unwrap();
    assert_eq!(s.active(), System::Classic);
    assert_eq!(s.saved(), Some(&old));
    assert!(s.pending_save().unwrap().is_none());
    old.instances.get_mut(&worn).unwrap().sockets.remove(&3);
    old.decorations.insert("attack_2".into(), u32::MAX);
    let file = save::encode(&old).unwrap();
    assert!(
        Session::open(
            Arc::new(c),
            123456,
            Some(save::decode(&file, 123456).unwrap())
        )
        .is_err()
    );
    assert_eq!(save::decode(&file, 123456).unwrap(), old);
}

#[test]
fn retired_preset_slot_does_not_collide_with_a_renumbered_slot() {
    let (old, worn, _) = old_outfit();
    let mut c = catalog();
    let def = c.equipment.get_mut("rathalos_great_sword").unwrap();
    def.stats.remove(&Stat::SocketLevel(3));
    c.migrations = yaml::from_str(
        "base:
  - from: 0
    to: 1
    equipment:
      rathalos_great_sword: {sockets: {2: null, 3: 2}}",
    )
    .unwrap();
    c.validate().unwrap();
    let migrated = c.migrate(&old).unwrap().unwrap();
    let mounts = &migrated.instances[&worn].sockets;
    assert_eq!(mounts[&2], "attack");
    assert!(!mounts.contains_key(&3));
    for preset in &migrated.loadouts {
        assert_eq!(&preset.sockets[&worn], mounts);
    }
    assert_eq!(
        migrated.decorations,
        [("eye".into(), 1), ("tenderizer".into(), 1)].into()
    );
    assert!(c.migrate(&migrated).unwrap().is_none());
}
