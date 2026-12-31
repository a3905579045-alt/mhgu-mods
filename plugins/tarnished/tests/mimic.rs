use equipment_newtype_core::{
    Result,
    character::{Id, Instance, Slot, System},
    content::{Catalog, Cost, Panel, Product},
    loadout::Snapshot,
    pack::{Pack, Registry},
    profile::EquipmentSnapshot,
    save,
    session::{Command, Place, Session, World},
    stat::{Ailment, Element, OperationKind, Stat},
    weapon::{WeaponKind, bowgun::Bowgun, sharpness::Sharpness},
};
use std::{
    collections::BTreeSet,
    sync::{Arc, LazyLock},
};

const PACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/newtype.ntc"));
const FEATURE: &str = "tarnished:mimic";

#[derive(Default)]
struct Forge {
    purchases: Vec<Id>,
    fail: bool,
}

impl World for Forge {
    fn on_craft(&mut self, _: &Catalog, item: &mut Instance) {
        self.purchases.push(item.id);
    }
    fn rank(&self) -> u16 {
        999
    }
    fn allows_art(&self, _: u16, _: u16) -> bool {
        true
    }
    fn check(&self, _: &Cost) -> Result<()> {
        Ok(())
    }
    fn activate(&mut self, _: Option<&Snapshot>) -> Result<()> {
        Ok(())
    }
    fn restore(&mut self, _: Option<&Snapshot>) {}
    fn debit(&mut self, _: &Cost) -> Result<()> {
        if self.fail {
            return Err("failed payment".into());
        }
        Ok(())
    }
}

static CATALOG: LazyLock<Arc<Catalog>> = LazyLock::new(|| {
    let mut packs = Registry::default();
    for file in [
        "../equipment-newtype/content/base.yaml",
        "../equipment-newtype/content/skills.yaml",
        "../equipment-newtype/content/weapons.yaml",
        "../magnet-spike/newtype.yaml",
        "../tonfa/newtype.yaml",
    ] {
        packs.register(Pack::compile_file(file).unwrap()).unwrap();
    }
    packs.register(Pack::read(PACK).unwrap()).unwrap();
    Arc::new(packs.bind().unwrap())
});

fn village() -> (Session, Forge) {
    let mut s = Session::open(CATALOG.clone(), 1, None).unwrap();
    let mut w = Forge::default();
    s.set_place(Place::Village);
    run(&mut s, &mut w, Command::Switch(System::Newtype));
    (s, w)
}

fn run(session: &mut Session, forge: &mut Forge, command: Command) {
    let request = session.preview(command, forge).unwrap();
    session.confirm(&request, forge).unwrap();
}

fn recipe(key: &str, target: Option<Id>) -> Command {
    Command::Forge {
        recipe: key.into(),
        target,
    }
}

fn craft(s: &mut Session, w: &mut Forge, key: &str) -> Id {
    let preview = s.preview(recipe(&format!("make_{key}"), None), w).unwrap();
    let (id, _) = preview.item().unwrap();
    s.confirm(&preview, w).unwrap();
    id
}

fn infuse(item: Id, choice: usize) -> Command {
    recipe(&format!("mimic_infusion_{choice:02}"), Some(item))
}

fn name(item: Id, value: Option<&str>) -> Command {
    Command::SetString {
        item,
        group: "tarnished:mimic.name".into(),
        stat: Stat::Name,
        value: value.map(String::from),
    }
}

fn model(item: Id, value: Option<&str>) -> Command {
    Command::SetString {
        item,
        group: "tarnished:mimic.model".into(),
        stat: Stat::Model,
        value: value.map(String::from),
    }
}

fn appearance(item: Id, definition: Option<&str>) -> Command {
    Command::WeaponAppearance {
        item,
        definition: definition.map(String::from),
    }
}

// Node VIII supplies the entire cost, including materials, but never a prerequisite.
const ROUTES: [(&str, &[&str]); 3] = [
    (
        "er_40000_8",
        &[
            "great_sword",
            "hammer",
            "hunting_horn",
            "gunlance",
            "switch_axe",
            "charge_blade",
            "magnet_spike",
        ],
    ),
    (
        "er_40002_8",
        &[
            "long_sword",
            "sword_and_shield",
            "dual_blades",
            "lance",
            "insect_glaive",
            "tonfa",
        ],
    ),
    ("er_40001_8", &["bow", "light_bowgun", "heavy_bowgun"]),
];

#[test]
fn single_node_recipes_and_feature_scope() {
    let c = &*CATALOG;
    let fields = &c.templates[FEATURE].fields;
    assert_eq!(fields.len(), 1);
    assert_eq!(
        fields["infusion"].kind,
        c.templates["tarnished:weapon"].fields["infusion"].kind
    );
    assert_eq!(fields["infusion"].operations, [OperationKind::Override]);
    assert_eq!(
        c.recipes
            .keys()
            .filter(|k| k.starts_with("mimic_infusion_"))
            .count(),
        14
    );

    let mut kinds = BTreeSet::new();
    for (source, keys) in ROUTES {
        let reference = &c.equipment[source];
        let cost = &c.recipes[&format!("derive_{source}")].cost;
        assert_eq!(cost.money, 75_000);
        assert!(!cost.materials.is_empty());
        for key in keys {
            let id = format!("mimic_{key}");
            let def = &c.equipment[&id];
            let model = def.model.unwrap();
            assert!(kinds.insert((model.registered, model.kind)));
            let same_kind = match *key {
                "magnet_spike" | "tonfa" => format!("{key}_trial_1"),
                _ => format!("bherna_{key}"),
            };
            assert!(def.can_wear_appearance(&c.equipment[&same_kind]), "{id}");
            assert_eq!(def.group, id);
            assert_eq!(def.rarity, Some(10));
            assert_eq!(def.stats, reference.stats);
            assert!(def.features.contains_key(FEATURE));
            assert!(!def.features.contains_key("tarnished:weapon"));
            assert!(!def.features.contains_key("tarnished:bleed"));
            let craft = &c.recipes[&format!("make_{id}")];
            assert_eq!(&craft.cost, cost, "{id}");
            assert_eq!(craft.rank, 0);
            assert!(matches!(&craft.product, Product::Craft { equipment } if equipment == &id));
        }
    }
    assert_eq!(kinds.len(), 16);
    for (key, def) in &c.equipment {
        assert_eq!(
            def.features.contains_key(FEATURE),
            key.starts_with("mimic_")
        );
    }
    assert_eq!(
        c.equipment
            .keys()
            .filter(|k| k.starts_with("mimic_"))
            .count(),
        16
    );
    for r in c.recipes.values() {
        if let Product::Derive { from, into } = &r.product {
            assert!(!from.starts_with("mimic_") && !into.starts_with("mimic_"));
        }
    }
}

// Stable choice order, attack, affinity, melee sharpness level and socket sizes.
const INFUSIONS: [(&str, i32, i32, u8, &[u16]); 14] = [
    ("standard", 340, 0, 9, &[4, 1]),
    ("heavy", 390, -10, 7, &[]),
    ("keen", 300, 30, 11, &[4, 1]),
    ("quality", 315, 10, 10, &[4, 1, 1]),
    ("magic", 330, 5, 9, &[]),
    ("fire", 305, 0, 9, &[4, 1]),
    ("water", 305, 0, 9, &[4, 1]),
    ("thunder", 305, 0, 9, &[4, 1]),
    ("ice", 305, 0, 9, &[4, 1]),
    ("dragon", 305, 0, 9, &[4, 1]),
    ("poison", 305, 0, 9, &[4, 1]),
    ("paralysis", 290, 0, 8, &[4]),
    ("sleep", 290, 0, 8, &[4]),
    ("blast", 305, 0, 9, &[4, 1]),
];

fn check_ammo(gun: &Bowgun, choice: usize) {
    let enabled: Vec<_> = gun.ammo[15..=25]
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| slot.filter(|a| a.enabled).map(|a| (i + 15, a.capacity)))
        .collect();
    let expected: &[(usize, u8)] = match choice {
        5 => &[(15, 6)],
        6 => &[(16, 6)],
        7 => &[(17, 6)],
        8 => &[(18, 6)],
        9 => &[(19, 3)],
        10 => &[(20, 4), (21, 2)],
        11 => &[(22, 4), (23, 2)],
        12 => &[(24, 4), (25, 2)],
        _ => &[],
    };
    assert_eq!(enabled, expected);
    let internal = gun
        .internal
        .map(|slot| slot.map(|a| (a.shell, a.carry, a.capacity)));
    let blast = (choice == 13).then_some((37, 30, 3));
    assert_eq!(internal, [blast, Some((35, 20, 4)), None, None, None]);
    let shots = if gun.heavy {
        [2, 4, 5, 0, 0]
    } else {
        [2, 4, 0, 0, 0]
    };
    assert_eq!(gun.special_shots, shots);
}

// Choice IDs 5–13, in the same order as the persisted enum.
const ATTRIBUTES: [(Stat, i32, i32); 9] = [
    (Stat::Element(Element::Fire), 75, 54),
    (Stat::Element(Element::Water), 75, 54),
    (Stat::Element(Element::Thunder), 75, 54),
    (Stat::Element(Element::Ice), 75, 54),
    (Stat::Element(Element::Dragon), 75, 54),
    (Stat::Ailment(Ailment::Poison), 44, 34),
    (Stat::Ailment(Ailment::Paralysis), 34, 27),
    (Stat::Ailment(Ailment::Sleep), 34, 27),
    (Stat::Ailment(Ailment::Blast), 44, 34),
];

fn check_panel(p: &Panel, original: &Panel, choice: usize, heavy: bool) {
    let (key, attack, affinity, level, sockets) = INFUSIONS[choice];
    assert_eq!(p.features[FEATURE].data["infusion"], key);
    assert_eq!(p.stats[&Stat::Attack], attack);
    assert_eq!(p.stats.get(&Stat::Affinity).copied().unwrap_or(0), affinity);
    for slot in 1..=3 {
        assert_eq!(p.socket(slot), sockets.get(usize::from(slot - 1)).copied());
    }
    let weapon = p.weapon.as_ref().unwrap();
    assert_eq!(weapon.special.named, key == "magic");
    assert!(weapon.parameters.is_empty());
    let mut attributes = p
        .stats
        .iter()
        .filter(|(k, _)| matches!(k, Stat::Element(_) | Stat::Ailment(_)));
    let has_attribute = match &weapon.kind {
        WeaponKind::Bowgun(gun) => {
            assert_eq!(weapon.sharpness, None);
            check_ammo(gun, choice);
            false
        }
        WeaponKind::Bow(bow) => {
            assert_eq!(weapon.sharpness, None);
            let mut coatings = [1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1];
            if choice >= 10 {
                coatings[[5, 6, 7, 9][choice - 10]] = 2;
            }
            assert_eq!(bow.coatings, coatings);
            assert_eq!(bow.shots, [2, 3, 5, 5]);
            (5..=9).contains(&choice)
        }
        kind => {
            assert_eq!(kind, &original.weapon.as_ref().unwrap().kind);
            let edge = Sharpness {
                curve: 129,
                level,
                ends: None,
            };
            assert_eq!(weapon.sharpness, Some(edge));
            choice >= 5
        }
    };
    if has_attribute {
        let (stat, high, low) = &ATTRIBUTES[choice - 5];
        assert_eq!(
            attributes.next(),
            Some((stat, if heavy { high } else { low }))
        );
    }
    assert_eq!(attributes.next(), None, "{key} left an extra attribute");
}

#[test]
fn every_infusion_replaces_the_previous_effects_and_resets_to_standard() {
    let (mut s, mut w) = village();
    for (source, keys) in ROUTES {
        for key in keys {
            let id = craft(&mut s, &mut w, &format!("mimic_{key}"));
            run(&mut s, &mut w, Command::Equip(id));
            let original = s.panel(id).unwrap();
            for choice in 0..INFUSIONS.len() {
                if choice != 0 {
                    let preview = s.preview(infuse(id, choice), &w).unwrap();
                    assert_eq!(preview.cost(), &Cost::default());
                    s.confirm(&preview, &mut w).unwrap();
                    assert_eq!(preview.item().unwrap().1, s.panel(id).unwrap().as_ref());
                    let groups = &s.saved().unwrap().instances[&id].modifiers;
                    assert_eq!(groups.len(), 1);
                    assert_eq!(groups["mimic_infusion"].len(), 1);
                }
                let panel = s.panel(id).unwrap();
                check_panel(&panel, &original, choice, source == "er_40000_8");
                let active = s.snapshot().unwrap();
                assert_eq!(active.weapon_stats, panel.stats, "{key} {choice}");
                assert_eq!(
                    &active.weapon,
                    panel.weapon.as_ref().unwrap(),
                    "{key} {choice}"
                );
            }
            run(&mut s, &mut w, infuse(id, 0));
            assert_eq!(s.panel(id).unwrap(), original);
            assert!(s.saved().unwrap().instances[&id].modifiers.is_empty());
        }
    }
    assert_eq!(w.purchases.len(), 16);
}

#[test]
fn only_successful_purchases_call_the_initializer() {
    let (mut s, mut w) = village();
    let forge = || recipe("make_mimic_tonfa", None);
    let first = s.saved().unwrap().next_id;
    let preview = s.preview(forge(), &w).unwrap();
    s.cancel();
    assert!(s.confirm(&preview, &mut w).is_err());
    let preview = s.preview(forge(), &w).unwrap();
    w.fail = true;
    assert!(s.confirm(&preview, &mut w).is_err());
    assert!(w.purchases.is_empty());
    assert_eq!(s.saved().unwrap().next_id, first);
    w.fail = false;
    run(&mut s, &mut w, forge());
    assert_eq!(w.purchases, [first]);
}

fn reload_v2(s: Session) -> Session {
    let data = save::encode(s.saved().unwrap()).unwrap();
    let saved = save::decode(&data, 1).unwrap();
    assert_eq!(saved.version, 2);
    assert_eq!(saved.instances, s.saved().unwrap().instances);
    let mut reopened = Session::open(CATALOG.clone(), 1, Some(saved)).unwrap();
    reopened.set_place(Place::Village);
    reopened
}

#[test]
fn two_copies_keep_independent_names_models_and_infusions_in_v2() {
    let (mut s, mut w) = village();
    let first = craft(&mut s, &mut w, "mimic_tonfa");
    let second = craft(&mut s, &mut w, "mimic_tonfa");

    // Use known definition keys. The ARM replay exercises the random selection.
    run(&mut s, &mut w, model(first, Some("tonfa_trial_1")));
    run(&mut s, &mut w, name(first, Some("月隐")));
    run(&mut s, &mut w, infuse(first, 1));
    assert!(s.saved().unwrap().instances[&second].modifiers.is_empty());
    run(&mut s, &mut w, model(second, Some("mimic_tonfa")));
    run(&mut s, &mut w, name(second, Some("雪夜")));
    run(&mut s, &mut w, infuse(second, 8));
    run(&mut s, &mut w, Command::Equip(first));

    let mut s = reload_v2(s);
    let item = &s.saved().unwrap().instances[&first];
    assert_eq!(item.text(&Stat::Name), Some("月隐"));
    assert_eq!(item.text(&Stat::Model), Some("tonfa_trial_1"));
    assert_eq!(item.weapon_appearance, None);
    let snapshot = s.snapshot().unwrap();
    assert_eq!(snapshot.models[&Slot::Weapon].row, 4353);
    assert_eq!(snapshot.equipment_models[&Slot::Weapon].row, 4354);
    assert_eq!(snapshot.weapon_stats[&Stat::Attack], 390);
    assert_eq!(snapshot.names[&Slot::Weapon], "月隐");
    let peer = EquipmentSnapshot::capture(&mut s).unwrap();
    let peer = EquipmentSnapshot::decode(&peer.encode().unwrap()).unwrap();
    let remote = &peer.equipment[&Slot::Weapon];
    assert_eq!(remote.appearance.as_deref(), Some("tonfa_trial_1"));
    assert_eq!(remote.name.as_deref(), Some("月隐"));
    assert_eq!(remote.features[FEATURE].data["infusion"], "heavy");

    run(&mut s, &mut w, Command::Equip(second));
    let other = s.snapshot().unwrap().clone();
    assert_eq!(other.models[&Slot::Weapon].row, 4354);
    assert_eq!(other.names[&Slot::Weapon], "雪夜");
    assert_eq!(other.weapon_stats[&Stat::Element(Element::Ice)], 54);
    run(&mut s, &mut w, name(first, None));
    assert_eq!(s.panel(first).unwrap().stats[&Stat::Attack], 390);
    run(&mut s, &mut w, infuse(first, 0));
    let item = &s.saved().unwrap().instances[&first];
    assert_eq!(item.text(&Stat::Name), None);
    assert_eq!(item.text(&Stat::Model), Some("tonfa_trial_1"));
    assert_eq!(s.snapshot().unwrap(), &other);

    run(&mut s, &mut w, Command::Equip(first));
    assert!(!s.snapshot().unwrap().names.contains_key(&Slot::Weapon));
    let peer = EquipmentSnapshot::capture(&mut s).unwrap();
    assert_eq!(peer.equipment[&Slot::Weapon].name, None);
    assert_eq!(s.snapshot().unwrap().models[&Slot::Weapon].row, 4353);
    run(&mut s, &mut w, model(first, None));
    assert_eq!(s.snapshot().unwrap().models[&Slot::Weapon].row, 4354);
    assert!(s.saved().unwrap().instances[&first].modifiers.is_empty());
    assert_eq!(w.purchases, [first, second]);
}

#[test]
fn clearing_manual_appearance_restores_the_instance_model() {
    let (mut s, mut w) = village();
    craft(&mut s, &mut w, "tonfa_trial_1");
    let id = craft(&mut s, &mut w, "mimic_tonfa");
    run(&mut s, &mut w, model(id, Some("mimic_tonfa")));
    run(&mut s, &mut w, Command::Equip(id));
    let original = s.snapshot().unwrap().clone();
    assert_eq!(original.appearances[&Slot::Weapon], "mimic_tonfa");
    run(&mut s, &mut w, appearance(id, Some("tonfa_trial_1")));
    let mut s = reload_v2(s);
    let item = &s.saved().unwrap().instances[&id];
    assert_eq!(item.weapon_appearance.as_deref(), Some("tonfa_trial_1"));
    assert_eq!(item.text(&Stat::Model), Some("mimic_tonfa"));
    assert_eq!(s.snapshot().unwrap().models[&Slot::Weapon].row, 4353);
    run(&mut s, &mut w, appearance(id, None));
    assert_eq!(s.saved().unwrap().instances[&id].weapon_appearance, None);
    assert_eq!(s.snapshot().unwrap(), &original);
}

#[test]
fn name_limit_counts_utf16_units() {
    let (mut s, mut w) = village();
    let id = craft(&mut s, &mut w, "mimic_tonfa");
    let full = "1234567890🌙";
    run(&mut s, &mut w, name(id, Some(full)));
    for invalid in ["12345678901🌙", "   ", "月\n隐"] {
        assert!(s.preview(name(id, Some(invalid)), &w).is_err());
    }
    assert_eq!(
        s.saved().unwrap().instances[&id].text(&Stat::Name),
        Some(full)
    );
}

#[test]
fn infusion_groups_and_model_namespaces_do_not_cross() {
    let (mut s, mut w) = village();
    let original = craft(&mut s, &mut w, "er_40002_1");
    let mimic = craft(&mut s, &mut w, "mimic_tonfa");
    run(&mut s, &mut w, recipe("er_ash_01", Some(original)));
    run(&mut s, &mut w, recipe("er_infusion_01", Some(original)));
    run(&mut s, &mut w, infuse(mimic, 5));
    let before = s.saved().unwrap().instances.clone();
    for cmd in [
        recipe("er_infusion_01", Some(mimic)),
        recipe("er_ash_01", Some(mimic)),
        infuse(original, 5),
        infuse(mimic, 5),
        appearance(mimic, Some("mimic_bow")),
        model(mimic, Some("mimic_bow")),
    ] {
        assert!(s.preview(cmd, &w).is_err());
    }
    assert_eq!(s.saved().unwrap().instances, before);
}
