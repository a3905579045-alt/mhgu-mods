//! Static effects of the shipped armor pack. Combat callbacks are tested in the plugin.
use super::*;
use equipment_newtype_core::loadout::Contributor;

pub(super) fn tiers(c: &Catalog, s: &mut Session, routes: &Routes) {
    assert_eq!(c.series.len(), 48);
    let gu = Gu::default();
    for (id, set) in &c.series {
        let row: u16 = id.strip_prefix('s').unwrap().parse().unwrap();
        let thresholds: &[u16] = match row {
            916 | 932 | 982 => &[2],
            869 | 924 | 926 | 928 | 930 | 934 | 938 | 968 | 990 | 996 | 1000 | 1002 | 1044
            | 1048 | 1050 | 1052 | 1054 | 1058 | 1060 | 1062 | 1070 | 1074 => &[3],
            1004 | 1006 | 1080 | 1253 => &[4],
            617 | 619 | 621 | 623 | 625 | 627 | 629 | 631 | 633 | 635 | 637 | 639 | 1066 | 1108
            | 1110 | 1112 | 1114 | 1116 | 1118 => &[3, 5],
            _ => panic!("unexpected series {id}"),
        };
        assert!(set.bonuses.keys().eq(thresholds), "{id}");
        let mut pieces = Vec::new();
        for part in 0..5 {
            // Mix X, XR and GX, and alternate α and β on two-tier sets.
            let model = match row {
                916 => [916, 961, 1150, 917, 960][part],
                1004 => [1004, 1105, 1164, 1005, 1104][part],
                _ if thresholds.len() == 2 => row + (part % 2) as u16,
                _ => row,
            };
            pieces.push(routes[&format!("a{model}_{part}")][&0].as_str());
            let snap = s.inspect_armor_set(&pieces, &gu).unwrap();
            let n = pieces.len() as u16;
            assert_eq!(snap.counts, [(id.clone(), n)].into(), "{id} × {n}");
            let tier = thresholds.partition_point(|&min| min <= n);
            assert_eq!(snap.set_level(id), tier as u16, "{id} × {n}");
            let active = thresholds[..tier].last().copied();
            assert_eq!(set.active(n).map(|(min, _)| min), active, "{id} × {n}");
            rewards(&snap, id, active);
            match row {
                // Redhelm includes Defense Boost on the actual panel before rounding.
                617 => assert_eq!(snap.stats[&Stat::Attack], [60, 60, 67, 70, 80][part]),
                1066 if n >= 3 => assert_eq!(resistances(&snap.stats), [10; 5]),
                1070 => assert_eq!(
                    snap.attribute_bonus(&Stat::Element(Element::Fire)),
                    (0, if n < 3 { 0 } else { 3 })
                ),
                _ => {}
            }
        }
    }
    for (tier, at_810, limit) in [(1, 16, 18), (2, 27, 30)] {
        assert_eq!(Snapshot::redhelm_attack(tier, 810), at_810);
        assert_eq!(Snapshot::redhelm_attack(tier, 1200), limit);
    }
    // Gore X and XR activate independently of the three Chaotic Gore pieces.
    let pieces =
        ["a932_0", "a965_1", "a1044_2", "a1046_3", "a1044_4"].map(|key| routes[key][&0].as_str());
    let mixed = s.inspect_armor_set(&pieces, &gu).unwrap();
    assert_eq!(
        mixed.counts,
        [("s932".into(), 2), ("s1044".into(), 3)].into()
    );
    assert_eq!((mixed.set_level("s932"), mixed.set_level("s1044")), (1, 1));
}

pub(super) fn rewards(s: &Snapshot, id: &str, active: Option<u16>) {
    // Check provenance before capping. A second copy of a one-level skill is invisible otherwise.
    let mut granted = Vec::new();
    for (key, skill) in &s.skills {
        for (source, points) in &skill.contributions {
            if let Contributor::Set(set, min) = source {
                assert_eq!((set.as_str(), Some(*min)), (id, active));
                granted.push((key.as_str(), *points));
            }
        }
    }
    // True crit uses GU's crit channel without granting the ordinary skill.
    let (ordinary, native): (&[(&str, u16)], &[u16]) = match id {
        "s916" => (&[("critical_element", 1)], &[149]),
        "s1050" => (&[("hasten_recovery", 1)], &[]),
        "s1062" => (&[("guts", 1), ("heroics", 2)], &[192]),
        "s623" => (&[("critical_status", 1)], &[148]),
        "s1108" => (&[("razor_sharp", 1)], &[85, 139]),
        "s1004" => (&[], &[149]),
        "s1006" => (&[], &[148]),
        "s930" => (&[], &[21]),
        "s928" => (&[], &[20]),
        "s1066" => (&[], &[23]),
        "s869" | "s1253" => {
            // True Razor Sharp replaces GU's roll at consumption.
            assert_eq!(s.level("razor_sharp"), 0);
            assert!(s.native_skills.is_disjoint(&[85, 139].into()));
            (&[], &[])
        }
        _ => (&[], &[]),
    };
    let expected = if active.is_some() { ordinary } else { &[] };
    assert_eq!(granted, expected, "{id} × {}", s.counts[id]);
    for key in native {
        assert_eq!(s.native_skills.contains(key), active.is_some(), "{id}");
    }
}

fn wear<'a>(c: &Catalog, save: &'a mut Save, key: &str) -> &'a mut Instance {
    let slot = c.equipment[key].slot;
    let id = save.next_id;
    save.next_id += 1;
    save.outfit.equipped.insert(slot, id);
    save.instances
        .entry(id)
        .or_insert_with(|| Instance::new(id, key, slot))
}

pub(super) fn throne(c: &mut Arc<Catalog>, starter: &Save) {
    // Count only real pieces, even if other items are listed as members.
    let catalog = Arc::get_mut(c).unwrap();
    let charm = "charm_attack_boost_3";
    let set = catalog.series.get_mut("s1066").unwrap();
    set.members
        .extend(["bherna_great_sword", charm, "attack_boost"].map(String::from));
    let mut save = starter.clone();
    wear(c, &mut save, charm);
    let compound = "weakness_exploit_health_boost";
    for key in ["a1066_0", "a1067_1"] {
        wear(c, &mut save, key).sockets.insert(1, compound.into());
    }
    save.armor_appearances.insert(Slot::Legs, "a1066_4".into());
    let two = Session::open(c.clone(), 1, Some(save.clone())).unwrap();
    let snap = two.snapshot().unwrap();
    assert_eq!(snap.counts["s1066"], 2);
    assert!(!snap.native_skills.contains(&23));
    // The three Bherna pieces still add one water resistance apiece.
    assert_eq!(resistances(&snap.stats), [4, 1, -4, 0, 4]);
    wear(c, &mut save, "a1066_2")
        .sockets
        .insert(3, "attack_boost".into());
    // One fire jewel takes 6 to 12. A floor before skills would give 16 instead.
    let mut trial = save.clone();
    let head = trial.outfit.equipped[&Slot::Head];
    trial
        .instances
        .get_mut(&head)
        .unwrap()
        .sockets
        .insert(2, "fire_resistance".into());
    let mut three = Session::open(c.clone(), 1, Some(trial)).unwrap();
    let snap = three.snapshot().unwrap();
    assert_eq!(snap.counts["s1066"], 3);
    assert!(snap.native_skills.contains(&23));
    assert_eq!(snap.level("defense_lock"), 0);
    assert_eq!(snap.level("attack_boost"), 4);
    assert_eq!(snap.level("weakness_exploit"), 2);
    assert_eq!(resistances(&snap.stats), [12, 10, 10, 10, 10]);
    let shared = EquipmentSnapshot::capture(&mut three).unwrap();
    assert_eq!(resistances(&shared.stats), [12, 10, 10, 10, 10]);
    assert_eq!(
        resistances(&shared.equipment[&Slot::Head].stats),
        [2, -1, -2, 0, 2]
    );
    wear(c, &mut save, "a1067_3");
    let four = Session::open(c.clone(), 1, Some(save.clone())).unwrap();
    let snap = four.snapshot().unwrap();
    assert_eq!(snap.counts["s1066"], 4);
    assert!(snap.native_skills.contains(&23));
    assert_eq!(resistances(&snap.stats), [10; 5]);
    assert_eq!(snap.level("attack_boost"), 4);
    assert_eq!(snap.level("weakness_exploit"), 2);
    wear(c, &mut save, "a1067_4");
    let mut five = Session::open(c.clone(), 1, Some(save.clone())).unwrap();
    let snap = five.snapshot().unwrap();
    assert_eq!(snap.counts["s1066"], 5);
    assert!(snap.native_skills.contains(&23));
    assert_eq!(resistances(&snap.stats), [10; 5]);
    assert_eq!(snap.level("critical_eye"), 0);
    assert_eq!(snap.level("weakness_exploit"), 3);
    assert_eq!(snap.level("health_boost"), 3);
    assert_eq!(snap.level("attack_boost"), 5);
    assert_eq!(
        snap.skills["attack_boost"].contributions,
        [
            (Contributor::Decoration(Slot::Arms, 3), 1),
            (Contributor::Item(Slot::Charm), 3),
            (Contributor::Set("s1066".into(), 5), 1),
        ]
    );
    assert_eq!(snap.stats[&Stat::Attack], 75);
    let shared = EquipmentSnapshot::capture(&mut five).unwrap();
    assert_eq!(shared.skills["attack_boost"], 5);
    assert_eq!(shared.skills["weakness_exploit"], 3);
    let gu = Gu::default();
    let other = five.inspect_node("charm_handicraft_3", None, &gu).unwrap();
    let level = &other.skills["handicraft"];
    assert_eq!((level.raw, level.active, level.cap), (4, 4, 5));
    assert_eq!(other.level("attack_boost"), 2);
    let compound = five
        .inspect_node("charm_non_elemental_boost", None, &gu)
        .unwrap();
    assert_eq!(compound.level("attack_boost"), 4);
    assert_eq!(compound.skills["non_elemental_boost"].raw, 1);

    save.outfit.equipped.remove(&Slot::Charm);
    let bare = Session::open(c.clone(), 1, Some(save)).unwrap();
    assert_eq!(bare.snapshot().unwrap().level("attack_boost"), 2);
}

pub(super) fn alatreon(c: &Arc<Catalog>, starter: &Save) {
    let mut save = starter.clone();
    for key in ["a1070_0", "a1070_2", "a1073_3", "a1070_4"] {
        wear(c, &mut save, key);
    }
    wear(c, &mut save, "a1073_1")
        .sockets
        .insert(1, "non_elemental_boost".into());
    let gu = Gu::default();
    let dragon = Stat::Element(Element::Dragon);
    for (fire, ice, bonus) in [(0, 0, 3), (18, 19, 6), (35, 35, 10), (45, 45, 10)] {
        let head = save.outfit.equipped[&Slot::Head];
        save.instances.get_mut(&head).unwrap().modifiers.insert(
            "resistance".into(),
            [(Element::Fire, fire), (Element::Ice, ice)]
                .map(|(e, n)| Modifier {
                    stat: Stat::Resistance(e),
                    operations: vec![Operation::Add(n)],
                })
                .into(),
        );
        let mut s = Session::open(c.clone(), 1, Some(save.clone())).unwrap();
        let raw = s.snapshot().unwrap();
        assert_eq!(resistances(&raw.stats), [fire, 0, 0, ice, -20]);
        assert_eq!(raw.stats[&Stat::Attack], 63);
        assert!(
            !raw.stats
                .keys()
                .any(|k| matches!(k, Stat::Element(_) | Stat::Ailment(_)))
        );
        let dual = s.inspect_node("g_11_110_1", None, &gu).unwrap();
        assert_eq!(dual.stats[&Stat::Attack], 250);
        assert_eq!(dual.weapon_stats[&dragon], 32);
        assert_eq!(dual.stats[&dragon], 32 + bonus);
        assert_eq!(dual.weapon.offhand.unwrap().amount, 38 + bonus as i16);
        let mixed = s.inspect_node("g_11_109_1", None, &gu).unwrap();
        assert_eq!(mixed.stats[&dragon], 28 + bonus);
        assert_eq!(mixed.weapon.offhand.unwrap().amount, 33);
        let sleep = s.inspect_node("g_11_118_1", None, &gu).unwrap();
        assert_eq!(sleep.stats[&Stat::Ailment(Ailment::Sleep)], 18);
        assert_eq!(sleep.weapon.offhand.unwrap().amount, 28 + bonus as i16);
    }
}
