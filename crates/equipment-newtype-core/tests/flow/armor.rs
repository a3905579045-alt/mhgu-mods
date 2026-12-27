use super::*;
use equipment_newtype_core::{
    content::Product, loadout::Contributor, pack::Registry, profile::EquipmentSnapshot,
};
use std::collections::BTreeSet;

// Index once by equipment and source level. Zero denotes a new craft.
type Routes = BTreeMap<String, BTreeMap<u16, String>>;

#[test]
#[ignore = "requires the packaged base, skills, weapons and armor NTCs in dist"]
fn packaged_g_rank_armor() {
    let dir = std::path::Path::new(
        "../../plugins/equipment-newtype/dist/equipment-newtype/romfs/nativeNX/equipment-newtype",
    );
    let mut registry = Registry::default();
    let mut routes = Routes::new();
    for name in ["base.ntc", "skills.ntc", "weapons.ntc", "armor.ntc"] {
        let bytes = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let pack = Pack::read(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pack.manifest.version, 1);
        if name == "armor.ntc" {
            let defs = &pack.definitions;
            assert_eq!(defs.equipment.len(), 2536);
            assert_eq!(defs.recipes.len(), 2536 + 13706);
            for (key, recipe) in &defs.recipes {
                let (piece, step) = match &recipe.product {
                    Product::Craft { equipment } => (equipment, 0),
                    Product::UpgradeArmor { equipment, level } => (equipment, *level),
                    _ => panic!("{key}"),
                };
                let steps = routes.entry(piece.clone()).or_default();
                assert!(steps.insert(step, key.clone()).is_none(), "{key}");
            }
            assert!(routes.keys().eq(defs.equipment.keys()));
        }
        assert!(registry.register(pack).unwrap());
    }
    let mut c = Arc::new(registry.bind().unwrap());
    assert_eq!(c.equipment.len(), 19 + 4502 + 2536);
    let mut s = Session::open(c.clone(), 1, None).unwrap();
    s.set_place(Place::Village);
    run(&mut s, &mut Gu::default(), Switch(System::Newtype));
    let starter = s.saved().unwrap().clone();
    drop(s);

    all_rows(&c, &starter, &routes);
    let original = mixed_outfit(&c, &starter, &routes);
    // Deliberately make display names indistinguishable, including the two models.
    let catalog = Arc::get_mut(&mut c).unwrap();
    for key in routes.keys() {
        let def = catalog.equipment.get_mut(key).unwrap();
        def.name = "防具".into();
        catalog.groups.get_mut(&def.group).unwrap().name = "套装".into();
    }
    for set in catalog.series.values_mut() {
        set.name = "系列".into();
    }
    assert_eq!(mixed_outfit(&c, &starter, &routes), original);
}

fn buy(c: &Catalog, s: &mut Session, w: &mut Gu, key: &str, target: Option<u64>) {
    let debits = w.debits;
    let recipe = &c.recipes[key];
    let cost = &recipe.cost;
    assert!(cost.money > 0 && !cost.materials.is_empty(), "{key}");
    w.money = cost.money;
    w.items = cost.materials.clone();
    let p = s
        .preview(smith(key, target), w)
        .unwrap_or_else(|e| panic!("{key}: {e}"));
    assert_eq!(p.cost(), cost);
    assert!(p.returned().is_empty(), "{key}");
    s.confirm(&p, w).unwrap_or_else(|e| panic!("{key}: {e}"));
    assert_eq!(w.debits, debits + 1, "{key}");
    assert_eq!(w.money, 0, "{key}");
    assert!(w.items.values().all(|&n| n == 0), "{key}");
    if !matches!(recipe.product, Product::Decorate { .. }) {
        let (id, panel) = p.item().unwrap();
        assert_eq!(p.edited(id), s.saved().unwrap().instances.get(&id), "{key}");
        assert_eq!(panel, s.panel(id).unwrap().as_ref(), "{key}");
    }
}

fn resistances(stats: &Stats) -> [i32; 5] {
    use Element::*;
    [Fire, Water, Thunder, Ice, Dragon]
        .map(|e| stats.get(&Stat::Resistance(e)).copied().unwrap_or(0))
}

fn all_rows(c: &Arc<Catalog>, starter: &Save, routes: &Routes) {
    use Slot::{Arms, Chest, Head, Legs, Waist};
    let mut missing: BTreeSet<_> = c.skills.keys().collect();
    for stat in c.decorations.values().flat_map(|j| j.stats.keys()) {
        if let Stat::Skill(id) = stat {
            missing.remove(id);
        }
    }
    assert_eq!(missing.len(), 21);
    let mut groups = BTreeMap::<_, BTreeMap<_, _>>::new();
    let mut holes = [0; 4];
    for name in routes.keys() {
        let def = &c.equipment[name];
        let model = def.model.unwrap();
        let part = usize::from(model.kind - 1);
        assert_eq!(def.slot, [Head, Chest, Arms, Waist, Legs][part]);
        assert_eq!(name, &format!("a{}_{part}", model.row));
        let group = groups.entry(&def.group).or_default();
        assert!(group.insert(def.slot, name).is_none(), "{name}");
        let sockets = def
            .stats
            .iter()
            .filter(|(k, _)| matches!(k, Stat::SocketLevel(_)));
        assert!(
            sockets.clone().filter(|(_, n)| **n == 4).count() <= 1,
            "{name}"
        );
        holes[sockets.count()] += 1;
    }
    assert_eq!(holes, [659, 1201, 603, 73]);
    assert_eq!(groups.len(), 543);
    assert_eq!(groups.values().filter(|g| g.len() == 5).count(), 477);

    let mut w = Gu::default();
    let (mut crafts, mut upgrades, mut levels) = (0, 0, 0);
    // Keep only the starter and a single smithy row in each session.
    for pieces in groups.values() {
        let &first = pieces.values().next().unwrap();
        let row = c.equipment[first].model.unwrap().row;
        let mut s = Session::open(c.clone(), 1, Some(starter.clone())).unwrap();
        s.set_place(Place::Village);
        if row == 916 {
            run(&mut s, &mut w, Equip(weapon_id(starter, "bherna_bow")));
        }
        for (id, &name) in (starter.next_id..).zip(pieces.values()) {
            let def = &c.equipment[name];
            let steps = &routes[name];
            assert_eq!(def.model.unwrap().row, row);
            assert_eq!(steps.len(), def.armor_growth.len() + 1, "{name}");
            buy(c, &mut s, &mut w, &steps[&0], None);
            crafts += 1;
            let mut expected = def.stats.clone();
            let mut curve = Vec::new();
            for step in 0..=def.armor_growth.len() as u16 {
                if step > 0 {
                    buy(c, &mut s, &mut w, &steps[&step], Some(id));
                    upgrades += 1;
                    let growth = &def.armor_growth[usize::from(step - 1)];
                    let defense = settle(&def.stats, growth).unwrap()[&Stat::Defense];
                    assert!(defense > expected[&Stat::Defense], "{name} +{step}");
                    expected.insert(Stat::Defense, defense);
                }
                let item = &s.saved().unwrap().instances[&id];
                assert_eq!(&item.equipment, name);
                assert_eq!(item.armor_level, Some(step + 1), "{name}");
                let panel = s.panel(id).unwrap();
                assert_eq!(panel.stats, expected, "{name} +{step}");
                curve.push(panel.stats[&Stat::Defense]);
                levels += 1;
            }
            match row {
                751 | 752 => assert_eq!(curve, [80, 86, 92, 100, 104, 112, 122]),
                916 | 917 => assert_eq!(curve, [120, 126, 132, 140, 148, 158]),
                627 | 628 => assert_eq!(curve, [102, 110, 118, 130, 152]),
                1118 | 1119 => assert_eq!(curve, [122, 134, 146, 158, 180]),
                1244 => assert_eq!(curve, [48, 52, 56, 61, 66, 72]),
                _ => {}
            }
            run(&mut s, &mut w, Equip(id));
        }
        let snap = s.snapshot().unwrap();
        for (skill, level) in &snap.skills {
            assert_eq!(level.cap, c.skills[skill].cap);
            assert_eq!(level.raw, u32::from(level.active), "{row}: {skill}");
            if level.active > 0 {
                missing.remove(skill);
            }
        }
        if matches!(row, 916 | 917) {
            rathalos(c, &mut s, &mut w, row);
        }
    }
    assert_eq!((crafts, upgrades, levels), (2536, 13706, 16242));
    assert!(missing.is_empty(), "no craftable source: {missing:?}");
}

fn rathalos(c: &Catalog, s: &mut Session, w: &mut Gu, row: u16) {
    let snap = s.snapshot().unwrap();
    assert_eq!(snap.stats[&Stat::Defense], 790);
    assert_eq!(resistances(&snap.stats), [20, 0, -10, 0, -20]);
    assert_eq!(snap.level("attack_boost"), 3);
    assert_eq!(snap.level("earplugs"), 2);
    assert_eq!(snap.level("weakness_exploit"), 2);
    assert_eq!(snap.level("handicraft"), if row == 916 { 2 } else { 0 });
    assert_eq!(snap.level("normal_shots"), if row == 917 { 2 } else { 0 });

    let head = snap.outfit.equipped[&Slot::Head];
    let legs = snap.outfit.equipped[&Slot::Legs];
    let jewel = "weakness_exploit_health_boost";
    buy(c, s, w, &format!("make_{jewel}"), None);
    assert!(s.preview(socket(legs, 2, Some(jewel)), w).is_err());
    run(s, w, socket(legs, 1, Some(jewel)));
    buy(c, s, w, "make_weakness_exploit", None);
    run(s, w, socket(head, 1, Some("weakness_exploit")));
    let snap = s.snapshot().unwrap();
    let level = &snap.skills["weakness_exploit"];
    assert_eq!((level.raw, level.active, level.cap), (4, 3, 3));
    assert_eq!(snap.level("health_boost"), 1);
}

fn weapon_id(starter: &Save, name: &str) -> u64 {
    starter
        .instances
        .values()
        .find(|i| i.equipment == name)
        .unwrap()
        .id
}

fn mixed_outfit(c: &Arc<Catalog>, starter: &Save, routes: &Routes) -> (Save, Snapshot) {
    let mut s = Session::open(c.clone(), 1, Some(starter.clone())).unwrap();
    s.set_place(Place::Village);
    let mut w = Gu::default();
    let wear = |s: &mut Session, w: &mut Gu, name: &str| {
        let id = s.saved().unwrap().next_id;
        buy(c, s, w, &routes[name][&0], None);
        run(s, w, Equip(id));
        id
    };
    // Silverwind: both bonuses stack at five pieces. Removing one keeps the first.
    let skills = [
        "critical_eye",
        "critical_boost",
        "evade_window",
        "constitution",
        "evade_extender",
        "stealth",
    ];
    let levels = |s: &Session| skills.map(|k| s.snapshot().unwrap().level(k));
    for name in ["a627_0", "a628_1", "a627_2"] {
        wear(&mut s, &mut w, name);
    }
    assert_eq!(levels(&s), [3, 2, 4, 1, 0, 0]);
    wear(&mut s, &mut w, "a628_3");
    wear(&mut s, &mut w, "a627_4");
    assert_eq!(levels(&s), [7, 3, 5, 1, 1, 1]);
    run(&mut s, &mut w, Equip(starter.outfit.equipped[&Slot::Legs]));
    assert_eq!(levels(&s), [5, 2, 5, 1, 0, 0]);

    for (name, jewels) in [
        ("a916_0", &["weakness_exploit"][..]),
        ("a917_1", &["handicraft"]),
        ("a866_2", &["critical_boost", "critical_eye"]),
        ("a865_3", &["handicraft"]),
        ("a866_4", &["critical_boost", "critical_eye"]),
    ] {
        let id = wear(&mut s, &mut w, name);
        for (socket_id, jewel) in (1..).zip(jewels) {
            buy(c, &mut s, &mut w, &format!("make_{jewel}"), None);
            run(&mut s, &mut w, socket(id, socket_id, Some(jewel)));
        }
        let sockets = s.saved().unwrap().instances[&id].sockets.clone();
        for key in routes[name].range(1..).map(|(_, key)| key) {
            buy(c, &mut s, &mut w, key, Some(id));
            assert_eq!(s.saved().unwrap().instances[&id].sockets, sockets);
            assert_eq!(
                s.snapshot().unwrap().outfit.equipped[&c.equipment[name].slot],
                id
            );
        }
    }
    let counts = s.snapshot().unwrap().counts.clone();
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Slot::Head,
            definition: Some("a627_0".into()),
        },
    );
    let before = s.snapshot().unwrap().clone();
    let [(Contributor::Set(set, 3), 1)] = before.skills["razor_sharp"].contributions.as_slice()
    else {
        panic!("expected the three-piece Shogun Ceanataur bonus")
    };
    assert_eq!(before.counts, counts);
    assert_eq!(before.counts[set], 3);
    assert_eq!(before.models[&Slot::Head].row, 627);
    assert_eq!(before.equipment_models[&Slot::Head].row, 916);
    assert_eq!(
        [
            "weakness_exploit",
            "critical_boost",
            "critical_eye",
            "attack_boost",
            "earplugs",
            "special_ammo_boost",
            "handicraft"
        ]
        .map(|k| before.level(k)),
        [3, 2, 4, 1, 1, 2, 2]
    );
    let inventory = s.saved().unwrap().instances.clone();
    for weapon in [
        "bherna_great_sword",
        "bherna_light_bowgun",
        "bherna_heavy_bowgun",
        "bherna_bow",
    ] {
        let id = weapon_id(starter, weapon);
        run(&mut s, &mut w, Equip(id));
        let snap = s.snapshot().unwrap();
        let mut outfit = before.outfit.clone();
        outfit.equipped.insert(Slot::Weapon, id);
        assert_eq!(snap.outfit, outfit);
        assert_eq!(snap.skills, before.skills);
        assert_eq!(snap.counts, before.counts);
        assert_eq!(snap.appearances, before.appearances);
        assert_eq!(snap.stats[&Stat::Defense], 772);
        assert_eq!(resistances(&snap.stats), [11, 6, -7, -3, -8]);
        assert_eq!(s.saved().unwrap().instances, inventory);
        let shared = EquipmentSnapshot::capture(&mut s).unwrap();
        let wire = shared.encode().unwrap();
        assert_eq!(shared.series, before.counts);
        let head = &shared.equipment[&Slot::Head];
        assert_eq!(head.appearance.as_deref(), Some("a627_0"));
        assert_eq!(head.armor_level, Some(6));
        assert_eq!(head.sockets[&1], "weakness_exploit");
        assert_eq!(EquipmentSnapshot::decode(&wire).unwrap(), shared);
    }
    let saved = s.pending_save().unwrap().unwrap();
    let loaded = save::decode(&save::encode(&saved).unwrap(), 1).unwrap();
    let resumed = Session::open(c.clone(), 1, Some(loaded)).unwrap();
    assert_eq!(resumed.snapshot(), s.snapshot());
    (saved, s.snapshot().unwrap().clone())
}
