#![cfg(feature = "compiler")]

use Command::*;
use equipment_newtype_core::{
    Result,
    battle::{Action, Battle, Cue, Event, Feedback, Kind, Origin},
    character::{AFFIXES, Instance, Save, Slot, System},
    content::{Catalog, Cost, Product},
    loadout::Snapshot,
    pack::{Pack, read_source},
    save,
    session::{Command, Place, Session, World},
    stat::{Ailment, Element, Modifier, Operation, Ratio, Stat, Stats, settle},
    weapon::{WeaponKind, bowgun::Barrel, offhand::Attribute},
};
use serde_yaml_ng as yaml;
use std::{collections::BTreeMap, sync::Arc};

const FIXTURE_BASE: &str = "../../plugins/equipment-newtype/tests/fixtures/base.yaml";
const WEAPONS: &str = "../../plugins/equipment-newtype/tests/fixtures/weapons.yaml";
const RELEASE_BASE: &str = "../../plugins/equipment-newtype/content/base.yaml";
const SKILLS: &str = "../../plugins/equipment-newtype/content/skills.yaml";
const CUSTOMIZATIONS: &str = "../../plugins/equipment-newtype/content/weapons.yaml";
const CHARMS: usize = 264;
const CHARM_RECIPES: usize = 284;
const RUBY: u16 = 1214;
const ORE: u16 = 318;

fn compile(source: &yaml::Value) -> Result<Pack> {
    Pack::compile(yaml::to_string(source).unwrap().as_bytes())
}

fn catalog() -> Catalog {
    let pack = Pack::compile_file(FIXTURE_BASE).unwrap();
    let compiled = pack.encode().unwrap();
    let loaded = Pack::read(&compiled).unwrap();
    assert_eq!(loaded, pack);
    let mut registry = equipment_newtype_core::pack::Registry::default();
    registry.register(loaded).unwrap();
    registry.bind().unwrap()
}

#[test]
fn shared_customizations_validate_without_sample_weapons() {
    let source = read_source(CUSTOMIZATIONS).unwrap();
    for (field, value) in [
        ("equipment", "missing"),
        ("equipment", "{feature: unknown}"),
        ("equipment", "{feature: 'bowgun:mods', kind: 7}"),
        ("stat", "{feature: 'bowgun:mods', path: [unknown]}"),
        ("operations", "[{op: Multiply, value: 2}]"),
        ("operations", "[{op: Override, value: 3}]"),
    ] {
        let mut bad = source.clone();
        let change = &mut bad["definitions"]["recipes"]["light_barrel_1"]["product"];
        let update = yaml::from_str(value).unwrap();
        if field == "equipment" {
            change[field] = update;
        } else {
            change["modifiers"][0][field] = update;
        }
        assert!(compile(&bad).is_err(), "{field}: {value}");
    }
}

#[test]
fn equipment_icon_rarity_is_optional_and_survives_pack_roundtrip() {
    let mut source = read_source(FIXTURE_BASE).unwrap();
    let original = catalog();
    assert_eq!(original.equipment["starter_head"].rarity, None);
    for value in [1, 11, 0, 12] {
        source["definitions"]["equipment"]["starter_head"]["rarity"] = value.into();
        let result = compile(&source);
        if (1..=11).contains(&value) {
            let packed = result.unwrap().encode().unwrap();
            let loaded = Pack::read(&packed).unwrap();
            let def = &loaded.definitions.equipment["starter_head"];
            assert_eq!(def.rarity, Some(value));
            assert_eq!(def.stats, original.equipment["starter_head"].stats);
        } else {
            assert!(result.unwrap_err().contains("rarity"));
        }
    }
}

fn start(save: Option<Save>) -> Session {
    let mut s = Session::open(Arc::new(catalog()), 123456, save).unwrap();
    s.set_place(Place::Village);
    s
}
#[derive(Default)]
struct Gu {
    money: u32,
    items: BTreeMap<u16, u32>,
    active: Option<Snapshot>,
    fail: Option<&'static str>,
    debits: usize,
    crafts: usize,
    credits: usize,
    restores: usize,
}
impl Gu {
    fn new() -> Self {
        Self {
            money: 50000,
            items: [(RUBY, 10), (ORE, 500)].into(),
            ..Self::default()
        }
    }
}
impl World for Gu {
    fn on_craft(&mut self, catalog: &Catalog, item: &mut Instance) {
        self.crafts += 1;
        let def = catalog.definition(item).unwrap();
        if def.features.contains_key("test:text") {
            assert!(item.set_text("title", Stat::Name, Some(format!("paid-{}", self.debits))));
            assert!(item.set_text("look", Stat::Model, Some("starter_blade".into())));
        }
    }
    fn rank(&self) -> u16 {
        10
    }
    fn allows_art(&self, _: u16, _: u16) -> bool {
        true
    }
    fn check(&self, cost: &Cost) -> Result<()> {
        if cost.money > self.money
            || cost
                .materials
                .iter()
                .any(|(id, &n)| self.items.get(id).copied().unwrap_or(0) < n)
        {
            return Err("resources".into());
        }
        Ok(())
    }
    fn activate(&mut self, next: Option<&Snapshot>) -> Result<()> {
        if self.fail == Some("model") {
            return Err("model".into());
        }
        self.active = None;
        if self.fail == Some("bind") {
            return Err("bind".into());
        }
        self.active = next.cloned();
        Ok(())
    }
    fn restore(&mut self, prev: Option<&Snapshot>) {
        self.restores += 1;
        self.active = prev.cloned();
    }
    fn debit(&mut self, cost: &Cost) -> Result<()> {
        if self.fail == Some("debit") {
            return Err("debit".into());
        }
        self.check(cost)?;
        self.money -= cost.money;
        for (id, n) in &cost.materials {
            *self.items.get_mut(id).unwrap() -= n;
        }
        self.debits += 1;
        Ok(())
    }
    fn sale_capacity(&self) -> Result<u32> {
        Ok(u32::MAX - self.money)
    }
    fn check_credit(&self, money: u32) -> Result<()> {
        self.money.checked_add(money).ok_or("wallet full")?;
        Ok(())
    }
    fn credit(&mut self, money: u32) -> Result<()> {
        self.check_credit(money)?;
        if self.fail == Some("credit") {
            return Err("credit".into());
        }
        self.money += money;
        self.credits += 1;
        Ok(())
    }
}

fn run(s: &mut Session, w: &mut Gu, c: Command) {
    let p = s.preview(c, w).unwrap();
    s.confirm(&p, w).unwrap();
}
fn smith(recipe: &str, target: Option<u64>) -> Command {
    Forge {
        recipe: recipe.into(),
        target,
    }
}
fn make(s: &mut Session, w: &mut Gu, name: &str) -> u64 {
    let next = s.saved().unwrap().next_id;
    run(s, w, smith(&format!("make_{name}"), None));
    next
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

fn socket(item: u64, socket: u16, name: Option<&str>) -> Command {
    Socket {
        item,
        socket,
        jewel: name.map(Into::into),
    }
}
fn sell(jewel: &str, quantity: u32) -> Command {
    SellDecoration {
        jewel: jewel.into(),
        quantity,
    }
}

#[test]
fn derive_one_charm_in_place_without_spending_twice_or_changing_the_other_copy() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let worn = make(&mut s, &mut w, "attack_charm");
    let stored = make(&mut s, &mut w, "attack_charm");
    run(&mut s, &mut w, Equip(worn));
    run(&mut s, &mut w, Remember("护石".into()));
    let before = s.saved().unwrap().clone();
    let wallet = (w.money, w.items[&ORE], w.debits);
    let derive = |id| smith("derive_attack_charm_ii", Some(id));
    let weapon = before.outfit.equipped[&Slot::Weapon];
    assert!(s.preview(derive(weapon), &w).is_err());
    assert!(
        s.preview(smith("derive_attack_charm_ii", None), &w)
            .is_err()
    );
    assert!(
        s.preview(smith("upgrade_rathalos_chest_1", Some(worn)), &w)
            .is_err()
    );
    assert!(s.inspect_node("attack_charm_ii", Some(weapon), &w).is_err());
    let candidate = s.inspect_node("attack_charm_ii", Some(stored), &w).unwrap();
    assert_eq!(candidate.skills["attack_boost"].active, 2);
    let preview = s.preview(derive(stored), &w).unwrap();
    assert_eq!(preview.edited(stored).unwrap().equipment, "attack_charm_ii");
    assert_eq!(s.fitting_snapshot(&preview, &w).unwrap(), candidate);
    s.cancel();
    assert!(s.confirm(&preview, &mut w).is_err());
    let preview = s.preview(derive(stored), &w).unwrap();
    w.items.insert(ORE, 1);
    assert!(s.confirm(&preview, &mut w).is_err());
    w.items.insert(ORE, wallet.1);
    assert_eq!((w.money, w.items[&ORE], w.debits), wallet);
    assert_eq!(s.saved().unwrap(), &before);
    let paid = s.preview(derive(stored), &w).unwrap();
    s.confirm(&paid, &mut w).unwrap();
    assert!(s.confirm(&paid, &mut w).is_err());
    assert!(s.preview(derive(stored), &w).is_err());
    assert_eq!(
        (w.money, w.items[&ORE], w.debits),
        (wallet.0 - 100, wallet.1 - 2, wallet.2 + 1)
    );
    assert_eq!(s.snapshot().unwrap().skills["attack_boost"].active, 1);
    assert_eq!(s.saved().unwrap().instances[&worn], before.instances[&worn]);
    run(&mut s, &mut w, derive(worn));
    assert_eq!(s.snapshot().unwrap().skills["attack_boost"].active, 2);
    let after = s.pending_save().unwrap().unwrap();
    assert_eq!(after.next_id, before.next_id);
    assert_eq!(after.loadouts, before.loadouts);
    for id in [worn, stored] {
        let item = &after.instances[&id];
        assert_eq!(
            (item.id, item.armor_level, item.equipment.as_str()),
            (id, None, "attack_charm_ii")
        );
    }
    let mut restored = start(Some(
        save::decode(&save::encode(&after).unwrap(), 123456).unwrap(),
    ));
    run(&mut restored, &mut w, Equip(stored));
    run(&mut restored, &mut w, Apply(0));
    assert_eq!(
        restored.snapshot().unwrap().outfit.equipped[&Slot::Charm],
        worn
    );
    assert_eq!(
        restored.snapshot().unwrap().skills["attack_boost"].active,
        2
    );
}

#[test]
fn switch_trade_save_resume_and_rollback() {
    let (mut s, mut w) = (start(None), Gu::new());
    assert_eq!(s.active(), System::Classic);
    assert!(s.pending_save().unwrap().is_none());
    w.debit(&Cost {
        money: 0,
        materials: [(RUBY, 3)].into(),
    })
    .unwrap();
    assert_eq!(w.items[&RUBY], 7);
    for reason in ["model", "bind"] {
        w.fail = Some(reason);
        let p = s.preview(Switch(System::Newtype), &w).unwrap();
        assert!(p.is_first_switch());
        assert!(s.confirm(&p, &mut w).is_err());
        assert_eq!(s.active(), System::Classic);
        assert!(s.saved().is_none() && w.active.is_none());
    }
    w.fail = None;
    let p = s.preview(Switch(System::Newtype), &w).unwrap();
    s.set_place(Place::Preparing);
    s.set_place(Place::OfflineHub);
    assert!(s.confirm(&p, &mut w).is_err());
    run(&mut s, &mut w, Switch(System::Newtype));
    assert_eq!(s.saved().unwrap().instances.len(), 6);
    assert!(s.snapshot().unwrap().skills.is_empty());
    let order = smith("make_rathalos_chest", None);
    let p = s.preview(order.clone(), &w).unwrap();
    s.cancel();
    assert!(s.confirm(&p, &mut w).is_err());
    let p = s.preview(order.clone(), &w).unwrap();
    w.items.insert(RUBY, 1);
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!(s.saved().unwrap().next_id, 7);
    w.items.insert(RUBY, 7);
    let p = s.preview(order, &w).unwrap();
    s.confirm(&p, &mut w).unwrap();
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!((w.items[&RUBY], w.debits), (5, 2));
    run(&mut s, &mut w, Equip(7));
    run(
        &mut s,
        &mut w,
        Style {
            style: 1,
            arts: vec![4, 6],
            sp: 1,
        },
    );
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Slot::Chest,
            definition: Some("starter_chest".into()),
        },
    );
    let active = s.snapshot().unwrap().clone();
    assert_eq!(active.skills["weakness_exploit"].active, 2);
    assert_eq!(active.models[&Slot::Chest].row, 1);
    w.fail = Some("debit");
    let p = s.preview(smith("defense_up", Some(7)), &w).unwrap();
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!(w.active.as_ref(), Some(&active));
    assert_eq!(s.snapshot(), Some(&active));
    w.fail = Some("bind");
    let p = s.preview(Switch(System::Classic), &w).unwrap();
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!(s.saved().unwrap().preferred_system, System::Newtype);
    assert_eq!(w.active.as_ref(), Some(&active));
    w.fail = None;
    let pending = s.preview(Switch(System::Classic), &w).unwrap();
    s.set_place(Place::OnlineHub);
    assert!(s.confirm(&pending, &mut w).is_err());
    let pending = s.preview(Switch(System::Classic), &w).unwrap();
    for phase in [Place::Preparing, Place::Quest, Place::Fixed] {
        s.set_place(phase);
        assert!(s.confirm(&pending, &mut w).is_err());
        assert!(s.preview(Switch(System::Classic), &w).is_err());
        assert_eq!(s.active() == System::Classic, phase == Place::Fixed);
        assert_eq!(s.saved().unwrap().preferred_system, System::Newtype);
    }
    s.set_place(Place::Village);
    assert_eq!(s.snapshot(), Some(&active));
    run(&mut s, &mut w, Switch(System::Classic));
    let save = s.pending_save().unwrap().unwrap();
    assert_eq!(save.generation, 1);
    assert_eq!(s.pending_save().unwrap().unwrap(), save);
    let bytes = save::encode(&save).unwrap();
    let loaded = save::decode(&bytes, 123456).unwrap();
    assert_eq!(loaded, save);
    s.saved_successfully(&save).unwrap();
    assert!(s.pending_save().unwrap().is_none());
    let mut s = start(Some(loaded));
    assert_eq!(s.active(), System::Classic);
    run(&mut s, &mut w, Switch(System::Newtype));
    assert_eq!(s.snapshot(), Some(&active));
    assert_eq!(s.saved().unwrap().instances.len(), 7);
    assert_eq!(w.items[&RUBY], 5);
    assert_eq!(s.pending_save().unwrap().unwrap().generation, 2);
}

#[test]
fn nt01_armor_and_weapon_finishes_follow_their_owners_across_presets() {
    use Slot::*;
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let a = make(&mut s, &mut w, "rathalos_great_sword");
    let b = make(&mut s, &mut w, "rathalos_great_sword");
    let head = make(&mut s, &mut w, "rathalos_head");
    let chest = make(&mut s, &mut w, "rathalos_chest");
    make(&mut s, &mut w, "eye");
    run(&mut s, &mut w, Equip(a));
    run(&mut s, &mut w, Equip(chest));
    run(&mut s, &mut w, socket(a, 2, Some("eye")));
    run(&mut s, &mut w, Remember("混装".into()));
    run(&mut s, &mut w, Equip(head));
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Head,
            definition: Some("rathalos_head".into()),
        },
    );
    run(&mut s, &mut w, Remember("混装".into()));
    let before = s.saved().unwrap().clone();
    assert_eq!(before.loadouts.len(), 2);
    assert!(
        !serde_json::to_string(&before.loadouts)
            .unwrap()
            .contains("appearance")
    );
    let original = s.snapshot().unwrap().clone();
    let mut looks = BTreeMap::from([
        (Head, "starter_head".into()),
        (Chest, "starter_chest".into()),
        (Arms, "ceanataur_arms".into()),
        (Waist, "ceanataur_waist".into()),
        (Legs, "ceanataur_legs".into()),
    ]);
    let p = s.preview(ArmorAppearances(looks.clone()), &w).unwrap();
    let preview = p.snapshot().unwrap();
    assert_eq!(preview.appearances, looks);
    assert_eq!(preview.equipment_models, original.equipment_models);
    assert_eq!(preview.models[&Head].row, 1);
    assert_eq!(preview.models[&Arms].row, 127);
    assert_eq!(preview.stats, original.stats);
    assert_eq!(preview.skills, original.skills);
    assert_eq!(preview.counts, original.counts);
    assert_eq!(preview.counts["rathalos"], 2);
    assert!(!preview.counts.contains_key("ceanataur"));
    assert_eq!(s.saved(), Some(&before));
    w.fail = Some("bind");
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!(w.active.as_ref(), Some(&original));
    assert_eq!(s.saved(), Some(&before));
    w.fail = None;
    run(&mut s, &mut w, ArmorAppearances(looks.clone()));
    run(
        &mut s,
        &mut w,
        smith("upgrade_rathalos_chest_1", Some(chest)),
    );
    assert_eq!(s.snapshot().unwrap().models[&Chest].row, 1);
    run(&mut s, &mut w, Equip(b));
    run(&mut s, &mut w, Equip(3));
    // Edit the stored copy without changing the worn copy or reactivating its model.
    let p = s
        .preview(
            WeaponAppearance {
                item: a,
                definition: Some("starter_blade".into()),
            },
            &w,
        )
        .unwrap();
    assert_eq!(
        p.edited(a).unwrap().weapon_appearance.as_deref(),
        Some("starter_blade")
    );
    assert_eq!(p.snapshot(), s.snapshot());
    assert!(s.saved().unwrap().instances[&a].weapon_appearance.is_none());
    s.confirm(&p, &mut w).unwrap();
    assert_eq!(s.snapshot().unwrap().appearance(Weapon), None);
    assert_eq!(s.snapshot().unwrap().models[&Weapon].row, 27);
    looks.remove(&Chest);
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Chest,
            definition: None,
        },
    );
    let save = s.pending_save().unwrap().unwrap();
    assert_eq!(save.armor_appearances, looks);
    assert_eq!(save.loadouts, before.loadouts);
    let mut s = start(Some(
        save::decode(&save::encode(&save).unwrap(), 123456).unwrap(),
    ));
    for index in [0, 1] {
        let candidate = s.preset_snapshot(index).unwrap();
        assert_eq!(candidate.appearance(Weapon), Some("starter_blade"));
        assert_eq!(candidate.equipment_models[&Weapon].row, 27);
        assert_eq!(candidate.models[&Weapon].row, 1);
        assert_eq!(candidate.appearance(Chest), None);
        assert_eq!(candidate.models[&Chest].row, 150);
        assert_eq!(candidate.skills["critical_eye"].active, 1);
        assert_eq!(candidate.skills["draw_element"].active, 1);
        assert_eq!(candidate.counts["rathalos"], 1 + index as u16);
        let active = s.saved().unwrap().clone();
        let p = s.preview(Apply(index), &w).unwrap();
        assert_eq!(p.snapshot(), Some(&candidate));
        s.cancel();
        assert!(s.confirm(&p, &mut w).is_err());
        assert_eq!(s.saved(), Some(&active));
        run(&mut s, &mut w, Apply(index));
        assert_eq!(s.snapshot(), Some(&candidate));
        assert_eq!(s.saved().unwrap().armor_appearances, looks);
        assert_eq!(s.saved().unwrap().instances, save.instances);
    }
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Weapon,
            definition: None,
        },
    );
    run(&mut s, &mut w, ArmorAppearances(BTreeMap::new()));
    run(&mut s, &mut w, Apply(0));
    assert!(s.snapshot().unwrap().appearances.is_empty());
    assert!(s.saved().unwrap().instances[&a].weapon_appearance.is_none());
}

#[test]
fn nt02_appearance_changes_validate_the_entire_draft_even_for_an_empty_slot() {
    use Slot::*;
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let mut before = s.saved().unwrap().clone();
    let chest = before.outfit.equipped.remove(&Chest).unwrap();
    let mut s = start(Some(before.clone()));
    for command in [
        ArmorAppearances(
            [
                (Head, "rathalos_head".into()),
                (Chest, "starter_legs".into()),
            ]
            .into(),
        ),
        ArmorAppearances([(Weapon, "starter_blade".into())].into()),
        ArmorAppearances([(Charm, "attack_charm".into())].into()),
        ArmorAppearances([(Legs, "missing".into())].into()),
        Appearance {
            slot: Charm,
            definition: None,
        },
        WeaponAppearance {
            item: chest,
            definition: None,
        },
        WeaponAppearance {
            item: 1,
            definition: Some("rathalos_head".into()),
        },
        WeaponAppearance {
            item: 999,
            definition: None,
        },
    ] {
        assert!(s.preview(command, &w).is_err());
    }
    assert_eq!(s.saved(), Some(&before));
    assert!(s.pending_save().unwrap().is_none());
    run(
        &mut s,
        &mut w,
        ArmorAppearances([(Chest, "rathalos_chest".into())].into()),
    );
    assert!(!s.snapshot().unwrap().models.contains_key(&Chest));
    run(&mut s, &mut w, Equip(chest));
    assert_eq!(s.snapshot().unwrap().models[&Chest].row, 150);
    assert_eq!(s.snapshot().unwrap().equipment_models[&Chest].row, 1);
    before
        .armor_appearances
        .insert(Weapon, "starter_blade".into());
    assert!(save::encode(&before).is_err());
}

#[test]
fn armor_smithy_inspects_unaffordable_parts_without_replacing_layered_armor() {
    let mut s = start(None);
    let mut w = Gu::new();
    run(&mut s, &mut w, Switch(System::Newtype));
    let head = make(&mut s, &mut w, "rathalos_head");
    run(&mut s, &mut w, Equip(head));
    run(
        &mut s,
        &mut w,
        ArmorAppearances(BTreeMap::from([
            (Slot::Head, "starter_head".into()),
            (Slot::Chest, "rathalos_chest".into()),
        ])),
    );
    let save = s.saved().unwrap().clone();
    let before = s.snapshot().unwrap().clone();
    let recipe = "make_rathalos_chest_beta";
    w.items.remove(&RUBY);
    assert!(s.preview(smith(recipe, None), &w).is_err());
    let fitted = s.inspect_armor(recipe, &w).unwrap();
    assert_eq!(fitted.models[&Slot::Head].row, 1);
    assert_eq!(fitted.models[&Slot::Chest].row, 151);
    assert_eq!(fitted.counts["rathalos"], 2);
    assert_eq!(fitted.skills["critical_element"].active, 1);
    assert_eq!(s.saved(), Some(&save));
    assert_eq!(s.snapshot(), Some(&before));
    assert!(s.inspect_armor("make_rathalos_great_sword", &w).is_err());
    w.items.insert(RUBY, 2);
    let pending = s.preview(smith(recipe, None), &w).unwrap();
    assert_eq!(s.inspect_armor(recipe, &w).unwrap(), fitted);
    s.confirm(&pending, &mut w).unwrap();
    assert_eq!(s.snapshot(), Some(&before));
    assert_eq!(s.saved().unwrap().armor_appearances, save.armor_appearances);
    assert_eq!(
        s.saved().unwrap().instances[&save.next_id].equipment,
        "rathalos_chest_beta"
    );
}

#[test]
fn smithy_fitting_is_transient_even_when_working_on_stored_items() {
    let mut s = Session::open(with_weapons(None), 123456, None).unwrap();
    s.set_place(Place::Village);
    let mut w = Gu::new();
    w.money = 5000;
    run(&mut s, &mut w, Switch(System::Newtype));
    let before = s.snapshot().unwrap().clone();
    let order = s
        .preview(smith("make_rathalos_great_sword", None), &w)
        .unwrap();
    let fitted = s.fitting_snapshot(&order, &w).unwrap();
    assert_eq!(fitted.stats[&Stat::Attack], 180);
    assert_eq!(fitted.outfit.equipped[&Slot::Weapon], 7);
    assert_eq!(fitted.definitions[&Slot::Weapon], "rathalos_great_sword");
    assert_ne!(fitted.definitions, before.definitions);
    assert_eq!(order.snapshot(), Some(&before));
    assert!(!s.saved().unwrap().instances.contains_key(&7));
    s.confirm(&order, &mut w).unwrap();
    assert!(s.fitting_snapshot(&order, &w).is_err());
    assert_eq!(
        s.saved().unwrap().instances[&7].equipment,
        "rathalos_great_sword"
    );
    assert_eq!(s.snapshot(), Some(&before));
    let chest = make(&mut s, &mut w, "rathalos_chest");
    let tune = s.preview(smith("defense_up", Some(chest)), &w).unwrap();
    let fitted = s.fitting_snapshot(&tune, &w).unwrap();
    assert_eq!(fitted.outfit.equipped[&Slot::Chest], chest);
    assert_eq!(fitted.stats[&Stat::Attack], 60);
    let defense = fitted.stats[&Stat::Defense];
    s.confirm(&tune, &mut w).unwrap();
    assert_eq!(s.snapshot(), Some(&before));
    assert_eq!(w.active.as_ref(), Some(&before));
    run(&mut s, &mut w, Equip(chest));
    assert_eq!(s.snapshot().unwrap().stats[&Stat::Defense], defense);
}

#[test]
fn nt03_smithy_crafts_two_pages_of_usable_jewels_and_keeps_sharpness_tuning() {
    let catalog = with_weapons(None);
    let mut s = Session::open(catalog.clone(), 123456, None).unwrap();
    s.set_place(Place::Village);
    let mut w = Gu::new();
    w.money = 5000;
    w.items.insert(ORE, 70);
    run(&mut s, &mut w, Switch(System::Newtype));
    let sword = make(&mut s, &mut w, "rathalos_great_sword");
    let legs = make(&mut s, &mut w, "ceanataur_legs");
    run(&mut s, &mut w, Equip(sword));
    run(&mut s, &mut w, Equip(legs));
    let jewels = [
        ("attack", 1, "attack_boost", 1),
        ("eye", 1, "critical_eye", 1),
        ("guard", 2, "guard", 1),
        ("draw_element", 2, "draw_element", 2),
        ("tenderizer", 2, "weakness_exploit", 1),
        ("handicraft", 3, "handicraft", 1),
        ("attack_2", 4, "attack_boost", 2),
        ("eye_2", 4, "critical_eye", 2),
        ("guard_2", 4, "guard", 2),
        ("handicraft_2", 4, "handicraft", 2),
    ];
    for (jewel, level, _, _) in jewels {
        make(&mut s, &mut w, jewel);
        let def = &catalog.decorations[jewel];
        assert_eq!(def.level, level);
        assert!(def.sell_price > 0 && !def.name.is_empty());
    }
    assert_eq!((w.money, w.items[&ORE]), (2950, 45));
    let stock = &s.saved().unwrap().decorations;
    assert_eq!(stock.len(), 10);
    for (id, slot, level, count) in [
        (sword, 1, 4, 10),
        (legs, 1, 3, 6),
        (sword, 2, 2, 5),
        (sword, 3, 1, 2),
    ] {
        let item = &s.saved().unwrap().instances[&id];
        let panel = catalog.panel(item).unwrap();
        assert_eq!(panel.socket(slot), Some(level));
        assert_eq!(
            stock
                .keys()
                .filter(|key| catalog.fits(item, &panel, slot, key).unwrap())
                .count(),
            count
        );
    }
    assert!(s.preview(socket(legs, 1, Some("attack_2")), &w).is_err());
    assert!(s.preview(socket(sword, 2, Some("handicraft")), &w).is_err());
    for (jewel, _, skill, level) in jewels {
        let p = s.preview(socket(sword, 1, Some(jewel)), &w).unwrap();
        assert_eq!(p.edited(sword).unwrap().sockets[&1], jewel);
        let next = p.snapshot().unwrap();
        assert_eq!(next.skills[skill].active, level);
        match skill {
            "attack_boost" => assert_eq!(next.stats[&Stat::Attack], 180 + 3 * i32::from(level)),
            "critical_eye" => assert_eq!(next.stats[&Stat::Affinity], 5 * i32::from(level)),
            "guard" => assert!(next.native_skills.contains(&(170 - level))),
            "draw_element" => assert_eq!(next.stats[&Stat::Element(Element::Fire)], 30),
            "handicraft" => assert!(next.native_skills.contains(&(85 - level))),
            "weakness_exploit" => assert_eq!(next.hit_affinity[0].bonus, 15),
            _ => unreachable!(),
        }
        s.confirm(&p, &mut w).unwrap();
        assert_eq!(s.saved().unwrap().decorations.len(), 9);
        assert!(!s.saved().unwrap().decorations.contains_key(jewel));
    }
    run(&mut s, &mut w, socket(sword, 1, Some("attack_2")));
    run(&mut s, &mut w, socket(legs, 1, Some("handicraft")));
    for recipe in ["sharp_10", "edge_fixed"] {
        run(&mut s, &mut w, smith(recipe, Some(sword)));
    }
    let snap = s.snapshot().unwrap();
    let edge = snap.weapon.sharpness.unwrap();
    assert_eq!(edge.level, 10);
    assert_eq!(edge.ends, Some([40, 80, 145, 205, 275, 355, 450]));
    assert_eq!(snap.stats[&Stat::Attack], 186);
    assert!(snap.native_skills.contains(&84));
    assert_eq!(s.saved().unwrap().instances[&sword].sockets[&1], "attack_2");
}

#[test]
fn nt04_sale_uses_only_loose_stock_and_presets_never_borrow_from_another_instance() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let a = make(&mut s, &mut w, "rathalos_great_sword");
    let b = make(&mut s, &mut w, "rathalos_great_sword");
    for jewel in [
        "eye",
        "eye",
        "eye",
        "eye",
        "eye",
        "tenderizer",
        "tenderizer",
    ] {
        make(&mut s, &mut w, jewel);
    }
    run(&mut s, &mut w, Equip(a));
    run(&mut s, &mut w, socket(a, 1, Some("tenderizer")));
    run(&mut s, &mut w, socket(a, 2, Some("eye")));
    run(&mut s, &mut w, socket(a, 3, Some("eye")));
    run(&mut s, &mut w, Remember("两种珠子".into()));
    run(&mut s, &mut w, socket(a, 1, None));
    run(&mut s, &mut w, socket(a, 2, None));
    run(&mut s, &mut w, Equip(b));
    run(&mut s, &mut w, socket(b, 1, Some("eye")));
    run(&mut s, &mut w, socket(b, 2, Some("tenderizer")));
    let before = s.saved().unwrap().clone();
    let (money, debits) = (w.money, w.debits);
    assert_eq!(
        before.decorations,
        [("eye".into(), 3), ("tenderizer".into(), 1)].into()
    );
    assert!(s.preview(sell("eye", 4), &w).is_err());
    let p = s.preview(sell("eye", 2), &w).unwrap();
    assert_eq!(p.proceeds(), 40);
    assert_eq!(p.cost(), &Cost::default());
    assert_eq!(s.saved(), Some(&before));
    assert_eq!(w.money, money);
    assert!(s.missing_decorations(0).unwrap().is_empty());
    let planned = s.preset_snapshot(0).unwrap();
    assert_eq!(planned.skills["critical_eye"].active, 2);
    s.confirm(&p, &mut w).unwrap();
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!(s.saved().unwrap().decorations["eye"], 1);
    run(&mut s, &mut w, sell("eye", 1));
    run(&mut s, &mut w, sell("tenderizer", 1));
    assert_eq!((w.money, w.debits, w.credits), (money + 90, debits, 3));
    let sold = s.saved().unwrap().clone();
    assert!(sold.decorations.is_empty());
    assert_eq!(sold.instances, before.instances);
    assert_eq!(sold.loadouts, before.loadouts);
    assert_eq!(
        s.missing_decorations(0).unwrap(),
        [("eye".into(), 1), ("tenderizer".into(), 1)].into()
    );
    assert_eq!(s.preset_snapshot(0).unwrap(), planned);
    assert!(s.preview(sell("eye", 1), &w).is_err());
    assert!(s.preview(Apply(0), &w).is_err());
    assert_eq!(s.saved(), Some(&sold));
    assert_eq!(s.snapshot(), w.active.as_ref());
    let mut s = start(Some(
        save::decode(&save::encode(&sold).unwrap(), 123456).unwrap(),
    ));
    run(&mut s, &mut w, socket(b, 1, None));
    assert_eq!(s.saved().unwrap().decorations["eye"], 1);
    assert_eq!(
        s.missing_decorations(0).unwrap(),
        [("tenderizer".into(), 1)].into()
    );
    run(&mut s, &mut w, socket(b, 2, None));
    run(&mut s, &mut w, Apply(0));
    assert!(s.saved().unwrap().decorations.is_empty());
    assert_eq!(s.snapshot(), Some(&planned));
    assert_eq!(w.money, money + 90);
}

#[test]
fn nt05_sales_recheck_wallet_and_never_commit_on_failure_or_stale_tickets() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let mut save = s.saved().unwrap().clone();
    save.decorations = [
        ("eye".into(), 3),
        ("guard".into(), 1),
        ("missing".into(), 2),
        ("attack".into(), u32::MAX),
    ]
    .into();
    let mut cat = catalog();
    cat.decorations.get_mut("guard").unwrap().sell_price = 0;
    let mut s = Session::open(Arc::new(cat), 123456, Some(save.clone())).unwrap();
    s.set_place(Place::OfflineHub);
    let revision = s.revision();
    for command in [
        sell("eye", 0),
        sell("eye", 4),
        sell("guard", 1),
        sell("missing", 1),
        sell("attack", u32::MAX),
    ] {
        assert!(s.preview(command, &w).is_err());
    }
    let order = sell("eye", 3);
    let p = s.preview(order.clone(), &w).unwrap();
    s.cancel();
    assert!(s.confirm(&p, &mut w).is_err());
    // The total fit at preview time. The shared wallet changed independently before confirmation.
    let p = s.preview(order.clone(), &w).unwrap();
    w.money = u32::MAX - 59;
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!(w.money, u32::MAX - 59);
    assert_eq!(s.preview(order.clone(), &w).unwrap().proceeds(), 59);
    w.money = u32::MAX - 60;
    let p = s.preview(order.clone(), &w).unwrap();
    w.fail = Some("credit");
    assert!(s.confirm(&p, &mut w).is_err());
    w.fail = None;
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!((w.money, w.credits), (u32::MAX - 60, 0));
    assert_eq!(s.revision(), revision);
    assert_eq!(s.saved(), Some(&save));
    assert!(s.pending_save().unwrap().is_none());
    let p = s.preview(order.clone(), &w).unwrap();
    s.set_place(Place::Preparing);
    assert!(s.preview(order.clone(), &w).is_err());
    s.set_place(Place::Village);
    assert!(s.confirm(&p, &mut w).is_err());
    run(&mut s, &mut w, Switch(System::Classic));
    assert!(s.preview(order.clone(), &w).is_err());
    run(&mut s, &mut w, Switch(System::Newtype));
    assert_eq!(s.saved().unwrap().decorations, save.decorations);
    w.fail = Some("bind"); // Selling doesn't need to rebind an unchanged model.
    run(&mut s, &mut w, order);
    assert_eq!((w.money, w.credits), (u32::MAX, 1));
    assert!(
        !s.pending_save()
            .unwrap()
            .unwrap()
            .decorations
            .contains_key("eye")
    );
}

#[test]
fn two_sockets_and_two_copies_do_not_confuse_a_preset() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let a = make(&mut s, &mut w, "rathalos_chest");
    let b = make(&mut s, &mut w, "rathalos_chest");
    run(&mut s, &mut w, Equip(b));
    run(&mut s, &mut w, smith("socket_up", Some(b)));
    let before = (w.debits, w.money, w.items.clone());
    assert!(s.preview(smith("socket_up", Some(b)), &w).is_err());
    assert_eq!(before, (w.debits, w.money, w.items.clone()));
    for key in [1, 2] {
        make(&mut s, &mut w, "tenderizer");
        run(&mut s, &mut w, socket(b, key, Some("tenderizer")));
    }
    let skill = &s.snapshot().unwrap().skills["weakness_exploit"];
    assert_eq!((skill.raw, skill.active), (4, 3));
    run(&mut s, &mut w, Remember("twin".into()));
    let p = s.preview(smith("reset", Some(b)), &w).unwrap();
    assert_eq!(p.returned(), &[(b, 2, "tenderizer".into())]);
    s.cancel();
    assert_eq!(s.saved().unwrap().instances[&b].sockets.len(), 2);
    run(&mut s, &mut w, smith("reset", Some(b)));
    let save = s.saved().unwrap();
    assert_eq!(save.decorations["tenderizer"], 1);
    assert_eq!(
        save.instances[&b]
            .sockets
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [1]
    );
    assert!(save.instances[&a].sockets.is_empty());
    let original = save.clone();
    let p = s.preview(Apply(0), &w).unwrap();
    assert_eq!(p.skipped_decorations(), 1);
    assert!(p.returned().is_empty());
    assert_eq!(p.edited(b), original.instances.get(&b));
    s.confirm(&p, &mut w).unwrap();
    assert_eq!(*s.saved().unwrap(), original);
    run(&mut s, &mut w, smith("socket_up", Some(b)));
    run(&mut s, &mut w, Apply(0));
    assert!(s.saved().unwrap().decorations.is_empty());
    run(&mut s, &mut w, socket(b, 2, None));
    make(&mut s, &mut w, "eye");
    run(&mut s, &mut w, socket(b, 2, Some("eye")));
    run(&mut s, &mut w, smith("reset", Some(b)));
    assert_eq!(s.saved().unwrap().instances[&b].sockets[&2], "eye");
}

#[test]
fn exact_operations_and_rebalance() {
    let attack = Stat::Attack;
    let base = Stats::from([(attack.clone(), 200)]);
    let mut mods = vec![
        Operation::Add(20),
        Operation::Multiply(Ratio::new(11, 10).unwrap()),
        Operation::AddAfterMul(10),
    ]
    .into_iter()
    .map(|op| Modifier {
        stat: attack.clone(),
        operations: vec![op],
    })
    .collect::<Vec<_>>();
    for _ in 0..3 {
        assert_eq!(settle(&base, &mods).unwrap()[&attack], 252);
        mods.rotate_left(1);
        mods.swap(0, 1);
        assert_eq!(settle(&base, &mods).unwrap()[&attack], 252);
        mods.swap(0, 1);
    }
    let modifier: Modifier = yaml::from_str(
        "stat: attack\noperations: [{op: Multiply, value: 1.1}, {op: Add, value: 30}]",
    )
    .unwrap();
    assert_eq!(settle(&base, [&modifier]).unwrap()[&attack], 253);
    let skill = Stat::Skill("guard".into());
    let bad = Modifier {
        stat: skill.clone(),
        operations: vec![Operation::Remove, Operation::Override(1)],
    };
    assert!(settle(&base, [&bad]).is_err());
    let mut cat = catalog();
    let mut a = Instance::new(1001, "rathalos_chest", Slot::Chest);
    a.armor_level = Some(5);
    let mut b = a.clone();
    b.id = 1002;
    b.modifiers.insert(
        AFFIXES.into(),
        vec![
            Modifier {
                stat: Stat::Defense,
                operations: vec![Operation::Add(8)],
            },
            Modifier {
                stat: Stat::Skill("critical_eye".into()),
                operations: vec![Operation::Add(1)],
            },
        ],
    );
    let pair = |cat: &Catalog| [&a, &b].map(|item| cat.panel(item).unwrap().stats[&Stat::Defense]);
    assert_eq!(pair(&cat), [70, 78]);
    cat.equipment
        .get_mut("rathalos_chest")
        .unwrap()
        .stats
        .insert(Stat::Defense, 55);
    assert_eq!(pair(&cat), [65, 73]);
}

#[derive(Default)]
struct Output {
    played: Vec<String>,
    live: usize,
    restored: u16,
}
impl Feedback for Output {
    fn play(&mut self, c: &Cue) -> Option<u32> {
        self.played.push(c.id.clone());
        if c.kind == Kind::Sfx {
            return None;
        }
        self.live += 1;
        Some(self.played.len() as u32)
    }
    fn stop(&mut self, _: u32) {
        self.live -= 1;
    }
    fn perform(&mut self, a: Action) -> bool {
        if let Action::RestoreSharpness(n) = a {
            self.restored += n;
        }
        true
    }
}

#[test]
fn nt06_draw_element_follows_the_skill_and_triggers_once_across_multiple_sources() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    for name in ["rathalos_great_sword", "attack_charm"] {
        let item = make(&mut s, &mut w, name);
        run(&mut s, &mut w, Equip(item));
    }
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Slot::Weapon,
            definition: Some("starter_blade".into()),
        },
    );
    let sword = "rathalos_great_sword";
    let fire = Stat::Element(Element::Fire);
    let skill = Stat::Skill("draw_element".into());
    for (on_sword, on_charm) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut cat = catalog();
        if !on_sword {
            cat.equipment.get_mut(sword).unwrap().stats.remove(&skill);
        }
        if on_charm {
            cat.equipment
                .get_mut("attack_charm")
                .unwrap()
                .stats
                .insert(skill.clone(), 1);
        }
        cat.validate().unwrap();
        let test = Session::open(Arc::new(cat), 123456, s.saved().cloned()).unwrap();
        let snap = test.snapshot().unwrap();
        let active = on_sword || on_charm;
        let sources = usize::from(on_sword) + usize::from(on_charm);
        assert_eq!(
            snap.skills
                .get("draw_element")
                .map_or(0, |v| v.contributions.len()),
            sources
        );
        let flames: Vec<_> = snap
            .effects
            .iter()
            .filter(|b| b.effect.id == "skill:draw_element")
            .collect();
        assert_eq!(flames.len(), usize::from(active));
        if active {
            assert_eq!(flames[0].origin, Origin::Skill("draw_element".into()));
            assert_eq!(snap.skills["draw_element"].active, sources as u16);
        }
        let (mut battle, mut out) = (Battle::default(), Output::default());
        battle.bind(snap, &mut out).unwrap();
        assert_eq!(battle.stats()[&fire], 30);
        for event in [Event::Draw, Event::Draw, Event::MeleeHit, Event::MeleeHit] {
            battle.event(event, &mut out);
            assert_eq!(battle.stats()[&fire], 30);
            assert_eq!(battle.element_damage_bonus(), 10 * sources as u16);
            assert_eq!(snap.stats[&fire], 30);
        }
        battle.advance(299., &mut out);
        battle.bind(snap, &mut out).unwrap();
        battle.event(Event::Draw, &mut out);
        assert_eq!(battle.element_damage_bonus(), 10 * sources as u16);
        battle.advance(1., &mut out);
        assert!(battle.is_drawn() && !battle.ticking());
        assert_eq!(battle.element_damage_bonus(), 0);
        battle.bind(snap, &mut out).unwrap();
        battle.event(Event::Draw, &mut out);
        assert_eq!(battle.element_damage_bonus(), 0);
        battle.event(Event::Sheathe, &mut out);
        assert_eq!(battle.stats()[&fire], 30);
        for cue in [
            "draw_element:start",
            "draw_element:end",
            "draw_element:aura",
            "draw_element:glow",
        ] {
            assert_eq!(
                out.played.iter().filter(|id| *id == cue).count(),
                usize::from(active)
            );
        }
        assert_eq!(out.live, 0);
    }
}

#[test]
fn draw_element_caps_at_three_and_rearms_only_after_sheathe() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let sword = make(&mut s, &mut w, "rathalos_great_sword");
    let legs = make(&mut s, &mut w, "ceanataur_legs");
    run(&mut s, &mut w, Equip(sword));
    run(&mut s, &mut w, Equip(legs));
    for (id, slot) in [(sword, 1), (sword, 2), (legs, 1)] {
        make(&mut s, &mut w, "draw_element");
        run(&mut s, &mut w, socket(id, slot, Some("draw_element")));
    }
    let snap = s.snapshot().unwrap();
    assert_eq!(
        (
            snap.skills["draw_element"].raw,
            snap.skills["draw_element"].active
        ),
        (4, 3)
    );
    let (mut battle, mut out) = (Battle::default(), Output::default());
    battle.bind(snap, &mut out).unwrap();
    battle.event(Event::Draw, &mut out);
    battle.advance(2., &mut out);
    battle.event(Event::Sheathe, &mut out);
    assert!(!battle.ticking());
    assert_eq!(battle.element_damage_bonus(), 0);
    battle.event(Event::Draw, &mut out);
    battle.advance(298.5, &mut out);
    battle.event(Event::Guard, &mut out);
    battle.event(Event::MeleeHit, &mut out);
    for elapsed in [0., f32::NAN, -1., 1.] {
        battle.advance(elapsed, &mut out);
        assert_eq!(battle.element_damage_bonus(), 30);
    }
    battle.advance(2., &mut out);
    assert_eq!(battle.element_damage_bonus(), 0);
    battle.event(Event::Sheathe, &mut out);
    battle.event(Event::Draw, &mut out);
    assert_eq!(battle.element_damage_bonus(), 30);
    battle.clear(&mut out);
    assert!(!battle.is_drawn() && !battle.ticking());
    assert_eq!(out.live, 0);
}

#[test]
fn nt07_descriptions_follow_skill_levels_and_real_set_thresholds() {
    let catalog = catalog();
    for skill in catalog.skills.values() {
        assert!(!skill.name.is_empty());
        for level in 1..=skill.cap {
            assert!(!skill.levels[&level].description.is_empty());
        }
    }
    let rathalos = &catalog.series["rathalos"];
    let ceanataur = &catalog.series["ceanataur"];
    assert_eq!(rathalos.name, "火龙");
    assert_eq!(
        rathalos.bonuses[&2].name,
        catalog.skills["critical_element"].name
    );
    assert_eq!(
        rathalos.bonuses[&2].description,
        catalog.skills["critical_element"].levels[&1].description
    );
    assert_eq!(ceanataur.name, "铠裂");
    assert_eq!(ceanataur.bonuses[&3].name, "锋利度回复");
    assert!(ceanataur.bonuses[&3].description.contains("5 点锋利度"));
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    for name in [
        "rathalos_head",
        "rathalos_chest",
        "ceanataur_arms",
        "ceanataur_waist",
        "ceanataur_legs",
    ] {
        let id = make(&mut s, &mut w, name);
        run(&mut s, &mut w, Equip(id));
    }
    let chest = s.snapshot().unwrap().outfit.equipped[&Slot::Chest];
    make(&mut s, &mut w, "tenderizer");
    let p = s.preview(socket(chest, 1, Some("tenderizer")), &w).unwrap();
    let description = |snap: &Snapshot| {
        &catalog.skills["weakness_exploit"].levels[&snap.skills["weakness_exploit"].active]
            .description
    };
    assert!(description(s.snapshot().unwrap()).contains("30%"));
    assert!(description(p.snapshot().unwrap()).contains("50%"));
    s.cancel();
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Slot::Head,
            definition: Some("rathalos_head".into()),
        },
    );
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Slot::Legs,
            definition: Some("ceanataur_legs".into()),
        },
    );
    let (mut battle, mut out) = (Battle::default(), Output::default());
    let full = s.snapshot().unwrap();
    assert_eq!((full.counts["rathalos"], full.counts["ceanataur"]), (2, 3));
    assert!(full.native_skills.contains(&149));
    battle.bind(full, &mut out).unwrap();
    battle.event(Event::Guard, &mut out);
    run(&mut s, &mut w, Equip(2));
    run(&mut s, &mut w, Equip(6));
    let short = s.snapshot().unwrap();
    assert_eq!(
        (short.counts["rathalos"], short.counts["ceanataur"]),
        (1, 2)
    );
    assert_eq!(
        (short.models[&Slot::Head].row, short.models[&Slot::Legs].row),
        (150, 127)
    );
    assert!(!short.native_skills.contains(&149));
    assert!(
        !short
            .effects
            .iter()
            .any(|b| b.effect.id == "ceanataur:sharpen")
    );
    battle.bind(short, &mut out).unwrap();
    battle.event(Event::MeleeHit, &mut out);
    assert_eq!(out.restored, 0);
}

#[test]
fn armor_skills_and_battle_triggers() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let mut ids = BTreeMap::new();
    for key in [
        "rathalos_head",
        "rathalos_chest",
        "ceanataur_arms",
        "ceanataur_legs",
        "ceanataur_waist",
        "attack_charm",
    ] {
        let id = make(&mut s, &mut w, key);
        ids.insert(key, id);
        run(&mut s, &mut w, Equip(id));
    }
    let arms = ids["ceanataur_arms"];
    run(&mut s, &mut w, smith("guard_up", Some(arms)));
    make(&mut s, &mut w, "tenderizer");
    run(&mut s, &mut w, socket(arms, 1, Some("tenderizer")));
    let old = s.snapshot().unwrap();
    assert_eq!(old.stats[&Stat::Attack], 69);
    assert_eq!(old.skills["weakness_exploit"].active, 3);
    assert_eq!(old.skills["critical_element"].active, 1);
    run(
        &mut s,
        &mut w,
        smith("derive_attack_charm_ii", Some(ids["attack_charm"])),
    );
    run(&mut s, &mut w, Remember("set".into()));
    run(&mut s, &mut w, socket(arms, 1, None));
    let new = s.snapshot().unwrap();
    assert_eq!(
        (new.stats[&Stat::Attack], new.stats[&Stat::Affinity]),
        (72, 5)
    );
    assert_eq!(new.skills["weakness_exploit"].active, 2);
    assert_eq!(new.skills["guard"].active, 2);
    run(&mut s, &mut w, Apply(0));
    run(&mut s, &mut w, Equip(3));
    assert!(
        !s.snapshot()
            .unwrap()
            .skills
            .contains_key("critical_element")
    );
    assert_eq!(s.snapshot().unwrap().skills["weakness_exploit"].active, 1);
    let mut s = start(s.pending_save().unwrap());
    assert_eq!(s.snapshot().unwrap().skills["guard"].active, 2);
    let (mut battle, mut out) = (Battle::default(), Output::default());
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Slot::Weapon,
            definition: Some("rathalos_great_sword".into()),
        },
    );
    battle.bind(s.snapshot().unwrap(), &mut out).unwrap();
    let fire = Stat::Element(Element::Fire);
    battle.event(Event::Draw, &mut out);
    assert!(!battle.stats().contains_key(&fire));
    battle.event(Event::Sheathe, &mut out);
    let sword = make(&mut s, &mut w, "rathalos_great_sword");
    run(&mut s, &mut w, Equip(sword));
    battle.bind(s.snapshot().unwrap(), &mut out).unwrap();
    assert_eq!(battle.stats()[&fire], 30);
    for event in [Event::Draw, Event::Draw, Event::Guard, Event::Guard] {
        battle.event(event, &mut out);
    }
    battle.bind(s.snapshot().unwrap(), &mut out).unwrap();
    battle.reattach(&mut out);
    assert_eq!(battle.stats()[&fire], 30);
    assert_eq!(battle.element_damage_bonus(), 10);
    for _ in 0..2 {
        battle.event(Event::MeleeHit, &mut out);
    }
    assert_eq!(out.restored, 5);
    for _ in 0..2 {
        battle.event(Event::Sheathe, &mut out);
    }
    assert_eq!(battle.stats()[&fire], 30);
    for name in ["draw_element:start", "draw_element:end"] {
        assert_eq!(out.played.iter().filter(|id| *id == name).count(), 1);
    }
    battle.event(Event::Draw, &mut out);
    battle.clear(&mut out);
    assert_eq!(out.live, 0);
}

#[test]
fn explicit_migration_refunds_only_owned_jewels_once() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let id = make(&mut s, &mut w, "rathalos_chest");
    run(&mut s, &mut w, Equip(id));
    run(&mut s, &mut w, smith("socket_up", Some(id)));
    for key in [1, 2] {
        make(&mut s, &mut w, "tenderizer");
        run(&mut s, &mut w, socket(id, key, Some("tenderizer")));
    }
    run(&mut s, &mut w, Remember("old".into()));
    let mut old = s.pending_save().unwrap().unwrap();
    let item = old.instances.get_mut(&id).unwrap();
    item.modifiers.insert(
        AFFIXES.into(),
        [(Stat::Skill("critical_eye".into()), 1), (Stat::Defense, 8)]
            .map(|(stat, n)| Modifier {
                stat,
                operations: vec![Operation::Add(n)],
            })
            .into(),
    );
    let frame = save::encode(&old).unwrap();
    let mut version = catalog();
    version
        .equipment
        .get_mut("rathalos_chest")
        .unwrap()
        .stats
        .remove(&Stat::SocketLevel(2));
    version.recipes.remove("socket_up");
    version.migrations = yaml::from_str(
        "base:
  - from: 0
    to: 1
    equipment:
      rathalos_chest: {sockets: {2: null}, skills: {critical_eye: null}}",
    )
    .unwrap();
    version.validate().unwrap();
    let mut broken = version.clone();
    broken.migrations.get_mut("base").unwrap()[0]
        .equipment
        .get_mut("rathalos_chest")
        .unwrap()
        .sockets
        .insert(2, Some(1));
    assert!(broken.migrate(&old).is_err());
    assert_eq!(save::decode(&frame, 123456).unwrap(), old);
    let mut next = Session::open(Arc::new(version.clone()), 123456, Some(old)).unwrap();
    next.set_place(Place::Village);
    let p = next.panel(id).unwrap();
    assert_eq!(p.stats[&Stat::Defense], 68);
    assert!(!p.stats.contains_key(&Stat::Skill("critical_eye".into())));
    assert_eq!(next.saved().unwrap().decorations["tenderizer"], 1);
    assert!(!next.saved().unwrap().loadouts[0].sockets[&id].contains_key(&2));
    run(&mut next, &mut w, Apply(0));
    assert_eq!(next.saved().unwrap().decorations["tenderizer"], 1);
    let stored = next.pending_save().unwrap().unwrap();
    assert_eq!(stored.migrations["base"], 1);
    let data = save::encode(&stored).unwrap();
    let again = Session::open(
        Arc::new(version),
        123456,
        Some(save::decode(&data, 123456).unwrap()),
    )
    .unwrap();
    assert_eq!(again.saved(), Some(&stored));
    assert!(again.pending_save().unwrap().is_none());
}

#[test]
fn v1_inventory_upgrades_to_grouped_modifiers_once() {
    use ruzstd::encoding::{CompressionLevel, compress_to_vec};
    use serde_json::json;
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let id = make(&mut s, &mut w, "rathalos_chest");
    run(&mut s, &mut w, Equip(id));
    run(&mut s, &mut w, smith("socket_up", Some(id)));
    make(&mut s, &mut w, "tenderizer");
    run(&mut s, &mut w, socket(id, 2, Some("tenderizer")));
    run(&mut s, &mut w, Remember("存档迁移".into()));
    let mut expected = s.pending_save().unwrap().unwrap();
    expected
        .plugin_data
        .insert("other".into(), json!({"version": 1, "tuning": "private"}));
    let mut legacy = serde_json::to_value(&expected).unwrap();
    legacy["version"] = json!(1);
    let index = legacy["instances"]
        .as_array()
        .unwrap()
        .iter()
        .position(|item| item["id"] == id)
        .unwrap();
    let item = &mut legacy["instances"][index];
    item["tuning"] = item["modifiers"].take();
    item["modifiers"] = json!([{"stat":"defense", "operations":[{"op":"Add","value":8}]}]);
    expected.instances.get_mut(&id).unwrap().modifiers.insert(
        AFFIXES.into(),
        vec![Modifier {
            stat: Stat::Defense,
            operations: vec![Operation::Add(8)],
        }],
    );
    let frame = |value: &serde_json::Value| {
        compress_to_vec(
            serde_json::to_vec(value).unwrap().as_slice(),
            CompressionLevel::Fastest,
        )
    };
    // Reproduce the v1 skippable frame independently of the current save writer.
    let body = frame(&legacy);
    let mut summary = legacy.clone();
    summary["loadouts"] = json!([]);
    summary["plugin_data"] = json!({});
    summary["instances"].as_array_mut().unwrap().retain(|item| {
        expected
            .outfit
            .equipped
            .values()
            .any(|&id| item["id"] == id)
    });
    let mut data = b"NTP\x01".to_vec();
    data.extend_from_slice(&(body.len() as u32).to_le_bytes());
    data.extend_from_slice(&body[body.len() - 4..]);
    data.extend(serde_json::to_vec(&summary).unwrap());
    data.extend_from_slice(&twox_hash::XxHash64::oneshot(0, &data).to_le_bytes());
    let mut old = 0x184D2A5Eu32.to_le_bytes().to_vec();
    old.extend_from_slice(&(data.len() as u32).to_le_bytes());
    old.extend(data);
    old.extend(body);
    let preview = save::preview::Preview::read(old.len(), 123456, |offset, bytes| {
        bytes.copy_from_slice(&old[offset..offset + bytes.len()]);
        true
    })
    .unwrap()
    .resolve(Arc::new(catalog()))
    .unwrap();
    let migrated = save::decode(&old, 123456).unwrap();
    assert_eq!(migrated, expected);
    let mut loaded = start(Some(migrated));
    assert_eq!(loaded.snapshot(), Some(&preview));
    assert_eq!(loaded.panel(id).unwrap().stats[&Stat::Defense], 68);
    assert_eq!(loaded.panel(id).unwrap().socket(2), Some(2));
    loaded.refresh_preview(&old);
    let next = loaded.pending_save().unwrap().unwrap();
    assert_eq!(next.version, 2);
    assert_eq!(next.instances, expected.instances);
    assert_eq!(next.decorations, expected.decorations);
    let current = save::encode(&next).unwrap();
    assert_eq!(save::decode(&current, 123456).unwrap(), next);
    let mut loaded = start(Some(next));
    loaded.refresh_preview(&current);
    assert!(loaded.pending_save().unwrap().is_none());
    legacy["version"] = json!(2);
    assert!(save::decode(&frame(&legacy), 123456).is_err());
    legacy["version"] = json!(1);
    let item = &mut legacy["instances"][index];
    item["tuning"][AFFIXES] = item["modifiers"].clone();
    assert!(save::decode(&frame(&legacy), 123456).is_err());
    legacy["instances"][index]["modifiers"] = json!([]);
    assert!(save::decode(&frame(&legacy), 123456).is_err());
}

#[test]
fn checked_frame_recovery_preserves_unknown_and_damaged_data() {
    use ruzstd::encoding::{CompressionLevel, compress_to_vec};
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let mut first = s.pending_save().unwrap().unwrap();
    first.plugin_data.insert(
        "absent".into(),
        serde_json::json!({"version":11,"payload":[1,2,3]}),
    );
    let original = save::encode(&first).unwrap();
    assert_eq!(save::decode(&original, 123456).unwrap(), first);
    assert!(save::decode(&original, 123457).is_err());
    for n in [0, 4, 8, original.len() - 5, original.len() - 1] {
        assert!(save::decode(&original[..n], 123456).is_err());
    }
    let mut corrupt = original.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(save::recover(Some(&corrupt), None, Some(&original), 123456, None).is_err());
    assert!(save::decode(&[original.as_slice(), original.as_slice()].concat(), 123456).is_err());
    let mut unknown = first.clone();
    unknown.version += 1;
    let plain = serde_json::to_vec(&unknown).unwrap();
    let bytes = compress_to_vec(plain.as_slice(), CompressionLevel::Fastest);
    assert!(save::decode(&bytes, 123456).is_err());
    let mut second = first.clone();
    second.generation += 1;
    let pending = save::encode(&second).unwrap();
    assert!(save::recover(Some(&original), Some(&pending), None, 123456, None).is_err());
    assert_eq!(
        save::recover(None, Some(&pending), Some(&original), 123456, Some(2)).unwrap(),
        Some(second)
    );
    assert!(save::recover(None, None, Some(&original), 123456, None).is_err());
    assert!(
        save::recover(None, None, None, 123456, None)
            .unwrap()
            .is_none()
    );
    let mut excess_window = original[preview_end(&original)..].to_vec();
    excess_window[5] = 0x80;
    assert!(save::decode(&excess_window, 123456).is_err());
    let big = vec![b' '; 8 * 1024 * 1024 + 1];
    let packed = compress_to_vec(big.as_slice(), CompressionLevel::Fastest);
    assert!(
        save::decode(&packed, 123456)
            .unwrap_err()
            .contains("too large")
    );
}

fn preview_end(file: &[u8]) -> usize {
    assert_eq!(&file[..4], &0x184D2A5Eu32.to_le_bytes());
    8 + u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize
}

#[test]
fn title_reads_only_equipped_items_and_never_needs_the_compressed_inventory() {
    use save::preview::Preview;
    let (mut session, mut world) = (start(None), Gu::new());
    run(&mut session, &mut world, Switch(System::Newtype));
    let mut saved = session.pending_save().unwrap().unwrap();
    saved.instances.get_mut(&1).unwrap().weapon_appearance = Some("rathalos_great_sword".into());
    saved
        .armor_appearances
        .insert(Slot::Chest, "rathalos_chest_beta".into());
    saved
        .plugin_data
        .insert("private".into(), serde_json::json!({"unrelated": 15}));
    saved.decorations.insert("attack".into(), 11);
    let expected = start(Some(saved.clone())).snapshot().unwrap().clone();
    let small = save::encode(&saved).unwrap();
    for id in 7..=10_000 {
        saved
            .instances
            .insert(id, Instance::new(id, "starter_blade", Slot::Weapon));
    }
    saved.next_id = 10_001;
    let file = save::encode(&saved).unwrap();
    let end = preview_end(&file);
    assert!(end <= preview_end(&small) + 4);
    assert!(!String::from_utf8_lossy(&file[..end]).contains("unrelated"));
    assert_eq!(save::decode(&file, 123456).unwrap(), saved);
    let mut ranges = vec![];
    let preview = Preview::read(file.len(), 123456, |offset, bytes| {
        ranges.push((offset, bytes.len()));
        bytes.copy_from_slice(&file[offset..offset + bytes.len()]);
        true
    })
    .unwrap();
    assert_eq!(ranges, [(0, 8), (8, end - 8), (file.len() - 4, 4)]);
    let display = preview.resolve(Arc::new(catalog())).unwrap();
    assert_eq!(display.models, expected.models);
    assert_eq!(display.models[&Slot::Chest].row, 151);
    assert_eq!(display.models[&Slot::Weapon].row, 27);
    assert_eq!(display.equipment_models, expected.equipment_models);
    assert_eq!(display.outfit, expected.outfit);
}

#[test]
fn title_cache_miss_does_not_replace_the_authoritative_frame() {
    use save::preview::Preview;
    let read = |file: &[u8], id| {
        Preview::read(file.len(), id, |offset, bytes| {
            bytes.copy_from_slice(&file[offset..offset + bytes.len()]);
            true
        })
    };
    let (mut session, mut world) = (start(None), Gu::new());
    run(&mut session, &mut world, Switch(System::Newtype));
    let mut saved = session.pending_save().unwrap().unwrap();
    let file = save::encode(&saved).unwrap();
    let end = preview_end(&file);
    let plain = &file[end..];
    assert!(read(&file, 123456).is_some());
    assert!(read(&file, 123457).is_none());
    assert!(read(plain, 123456).is_none());
    assert!(Preview::read(file.len(), 123456, |_, _| false).is_none());
    for n in [0, 5, 8, end - 1, end, end + 5, file.len() - 1] {
        assert!(read(&file[..n], 123456).is_none());
    }
    let mut invalid_size = file.clone();
    invalid_size[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut invalid_magic = file.clone();
    invalid_magic[2] ^= 1;
    let mut destroyed = file.clone();
    destroyed[..end].fill(0xff);
    let mut broken_body = destroyed.clone();
    *broken_body.last_mut().unwrap() ^= 1;
    assert!(save::decode(&broken_body, 123456).is_err());
    assert!(save::decode(&destroyed, 123457).is_err());
    assert!(save::decode(&[broken_body.as_slice(), plain].concat(), 123456).is_err());
    let too_far = [vec![0xff; 8 + 16 * 1024 + 1], plain.to_vec()].concat();
    assert!(save::decode(&too_far, 123456).is_err());
    let mut bad_header = file.clone();
    bad_header[end - 1] ^= 1;
    for bytes in [
        plain,
        &bad_header,
        &invalid_size,
        &invalid_magic,
        &destroyed,
        &file[5..],
    ] {
        assert!(read(bytes, 123456).is_none());
        let decoded = save::decode(bytes, 123456).unwrap();
        assert_eq!(decoded, saved);
        let mut loaded = start(Some(decoded));
        loaded.refresh_preview(bytes);
        let update = loaded.pending_save().unwrap().unwrap();
        assert_eq!(update.generation, saved.generation + 1);
        let fresh = save::encode(&update).unwrap();
        assert!(read(&fresh, 123456).is_some());
        loaded.saved_successfully(&update).unwrap();
        loaded.refresh_preview(&fresh);
        assert!(loaded.pending_save().unwrap().is_none());
    }
    saved.preferred_system = System::Classic;
    let classic = save::encode(&saved).unwrap();
    assert!(read(&classic, 123456).is_none());
    let mixed = [&file[..end], &classic[preview_end(&classic)..]].concat();
    assert!(read(&mixed, 123456).is_none());
    assert_eq!(save::decode(&mixed, 123456).unwrap(), saved);
    saved.migrations.insert("x".repeat(16 * 1024), 1);
    let large = save::encode(&saved).unwrap();
    assert!(large.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]));
    assert_eq!(save::decode(&large, 123456).unwrap(), saved);
}

#[test]
fn lazy_box_full_cache_eviction_and_cross_character_commands() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let mut saved = s.pending_save().unwrap().unwrap();
    for id in 7..=10_000 {
        saved
            .instances
            .insert(id, Instance::new(id, "starter_blade", Slot::Weapon));
    }
    saved.next_id = 10_001;
    let mut full = start(Some(saved));
    assert_eq!(full.computed_panels(), 6);
    let stale = s.preview(Equip(1), &w).unwrap();
    let live = full.preview(Equip(777), &w).unwrap();
    assert!(full.confirm(&stale, &mut w).is_err());
    full.confirm(&live, &mut w).unwrap();
    let a = full.panel(1).unwrap();
    for id in 10..=219 {
        let _ = full.panel(id).unwrap();
    }
    let n = full.computed_panels();
    let b = full.panel(1).unwrap();
    assert_eq!(a, b);
    assert_eq!(full.computed_panels(), n + 1);
    let previous = full.snapshot().unwrap().clone();
    full.clear_panels();
    run(&mut full, &mut w, Switch(System::Classic));
    run(&mut full, &mut w, Switch(System::Newtype));
    assert_eq!(full.snapshot(), Some(&previous));
    assert!(
        full.preview(smith("make_rathalos_chest", None), &w)
            .is_err()
    );
    assert_eq!((w.debits, w.items[&RUBY]), (0, 10));
    let file = full.pending_save().unwrap().unwrap();
    let bytes = save::encode(&file).unwrap();
    let loaded = save::decode(&bytes, 123456).unwrap();
    assert_eq!(loaded, file);
    println!(
        "10000 instances: {} bytes compressed, {} panels computed including explicit scans",
        bytes.len(),
        full.computed_panels()
    );
}

#[test]
fn yaml_rejects_duplicate_keys_before_binding() {
    for (field, key) in [
        ("sockets: {1: 1, 1: 4}", "1"),
        ("element: {ice: 12, ice: 20}", "ice"),
    ] {
        let source = format!(
            "manifest: {{namespace: test, version: 1}}
definitions:
  groups: {{g: {{name: G}}}}
  equipment:
    blade:
      group: g
      name: Blade
      slot: weapon
      stats:
        {field}"
        );
        let err = Pack::compile(source.as_bytes()).unwrap_err();
        assert!(err.contains("duplicate") && err.contains(key), "{err}");
    }
}

#[test]
fn sibling_yaml_tables_form_one_pack_before_validation() {
    use std::{env, fs, process};

    let dir = env::temp_dir().join(format!("newtype-parts-{}", process::id()));
    fs::create_dir(&dir).unwrap();
    let root = dir.join("tools.yaml");
    let parts = dir.join("tools");
    fs::create_dir(&parts).unwrap();
    fs::write(
        &root,
        "manifest: {namespace: test, version: 1}\ndefinitions: {groups: {ore: {name: Ore}}}",
    )
    .unwrap();
    let recipe = parts.join("a.yaml");
    fs::write(
        &recipe,
        "recipes: {make: {product: {kind: craft, equipment: blade}}}",
    )
    .unwrap();
    let item = "equipment: {blade: {name: Blade, slot: weapon, group: ore}}";
    fs::write(parts.join("b.yaml"), item).unwrap();
    fs::write(parts.join("notes.txt"), "not a table").unwrap();

    let pack = Pack::compile_file(&root).unwrap();
    assert!(pack.definitions.recipes.contains_key("make"));
    fs::rename(&recipe, parts.join("c.yaml")).unwrap();
    assert_eq!(
        Pack::compile_file(&root).unwrap().encode().unwrap(),
        pack.encode().unwrap()
    );

    for (duplicate, id) in [
        (item, "equipment.blade"),
        ("groups: {ore: {name: Iron}}", "groups.ore"),
    ] {
        fs::write(parts.join("duplicate.yaml"), duplicate).unwrap();
        let err = Pack::compile_file(&root).unwrap_err();
        assert!(err.contains("duplicate.yaml") && err.contains(id), "{err}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn content_binary_and_external_schema_binding() {
    use equipment_newtype_core::pack::Registry;
    let complete = Pack::compile_file(WEAPONS).unwrap();
    let encoded = complete.encode().unwrap();
    assert_eq!(Pack::read(&encoded).unwrap(), complete);
    let source = read_source(WEAPONS).unwrap();
    assert_eq!(compile(&source).unwrap().encode().unwrap(), encoded);
    assert!(Pack::read(&encoded[..encoded.len() - 1]).is_err());
    for i in [3, 4, 8, 15, 18, 29, encoded.len() - 1] {
        let mut broken = encoded.clone();
        broken[i] ^= 0x80;
        assert!(Pack::read(&broken).is_err());
    }
    let mut content = complete.clone();
    content.manifest.requires.insert("bowgun:ammo".into(), 1);
    let mut schema = complete.clone();
    schema.manifest.namespace = "template".into();
    schema.definitions = Catalog {
        templates: std::mem::take(&mut content.definitions.templates),
        ..Default::default()
    };
    let item = Instance::new(1, "rathalos_lbg", Slot::Weapon);
    let mut unbound = Registry::default();
    unbound.register(content.clone()).unwrap();
    assert!(unbound.bind().unwrap().panel(&item).is_err());
    let mut a = Registry::default();
    a.register(content.clone()).unwrap();
    assert!(a.register(schema.clone()).unwrap());
    assert!(!a.register(schema.clone()).unwrap());
    let mut b = Registry::default();
    b.register(schema).unwrap();
    b.register(content).unwrap();
    let assembled = a.bind().unwrap();
    assert_eq!(assembled, complete.definitions);
    let mut incompatible = complete.clone();
    incompatible.manifest.namespace = "other".into();
    incompatible
        .definitions
        .templates
        .get_mut("bowgun:ammo")
        .unwrap()
        .version = 2;
    assert!(b.register(incompatible).is_err());
    assert_eq!(b.bind().unwrap(), assembled);
    let mut mixed = Registry::default();
    mixed
        .register(Pack::compile_file(FIXTURE_BASE).unwrap())
        .unwrap();
    let mut legacy = complete.clone();
    let mut newer = Catalog {
        templates: std::mem::take(&mut legacy.definitions.templates),
        ..Catalog::default()
    };
    newer.templates.get_mut("bowgun:ammo").unwrap().version = 2;
    legacy.manifest.requires.insert("bowgun:ammo".into(), 1);
    mixed.register(legacy).unwrap();
    let mut external = complete.clone();
    external.manifest.namespace = "other".into();
    external.definitions = newer;
    mixed.register(external).unwrap();
    let combined = mixed.bind().unwrap();
    assert!(combined.panel(&item).is_err());
    assert!(
        combined
            .panel(&Instance::new(2, "starter_blade", Slot::Weapon))
            .is_ok()
    );
    let mut modded = item.clone();
    let equipment_newtype_core::content::Product::Augment {
        group, modifiers, ..
    } = &assembled.recipes["normal_up"].product
    else {
        panic!()
    };
    modded.modifiers.insert(group.clone(), modifiers.clone());
    let ammo = |cat: &Catalog, item: &Instance| {
        cat.panel(item).unwrap().features["bowgun:ammo"].data["ammo"].clone()
    };
    assert_eq!(ammo(&assembled, &modded)["normal_2"]["capacity"], 8);
    assert_eq!(ammo(&assembled, &item)["normal_2"]["capacity"], 6);
    modded.modifiers.get_mut(group).unwrap()[0].operations =
        vec![Operation::Multiply(Ratio::new(2, 1).unwrap())];
    assert!(assembled.panel(&modded).is_err());
    modded.modifiers.get_mut(group).unwrap()[0].operations = vec![Operation::Add(1)];
    let Stat::Feature(key) = &mut modded.modifiers.get_mut(group).unwrap()[0].stat else {
        panic!()
    };
    key.path[2] = "unknown_field".into();
    assert!(assembled.panel(&modded).is_err());
    let mut bumped = assembled.clone();
    bumped
        .equipment
        .get_mut("rathalos_lbg")
        .unwrap()
        .features
        .get_mut("bowgun:ammo")
        .unwrap()
        .data["ammo"]["normal_2"]["capacity"] = 5.into();
    modded.modifiers.insert(group.clone(), modifiers.clone());
    assert_eq!(ammo(&bumped, &modded)["normal_2"]["capacity"], 7);
}

fn with_weapons(extra: Option<Pack>) -> Arc<Catalog> {
    let mut registry = equipment_newtype_core::pack::Registry::default();
    for pack in [
        Pack::compile_file(FIXTURE_BASE).unwrap(),
        Pack::compile_file(CUSTOMIZATIONS).unwrap(),
        Pack::compile_file(WEAPONS).unwrap(),
    ]
    .into_iter()
    .chain(extra)
    {
        registry
            .register(Pack::read(&pack.encode().unwrap()).unwrap())
            .unwrap();
    }
    Arc::new(registry.bind().unwrap())
}

#[test]
fn armor_presets_save_drafts_without_equipping_them() {
    use equipment_newtype_core::character::ArmorPreset;
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    assert!(s.saved().unwrap().armor_presets.is_empty());
    make(&mut s, &mut w, "rathalos_head_beta");
    make(&mut s, &mut w, "ceanataur_arms");
    run(&mut s, &mut w, Remember("旅途".into()));
    let before = s.snapshot().unwrap().clone();
    let outfit = s.saved().unwrap().loadouts.clone();
    let save_look = |index, parts| SaveArmorPreset {
        index,
        preset: ArmorPreset {
            name: "旅途".into(),
            parts,
        },
    };
    for (slot, key) in [
        (Slot::Weapon, "starter_blade"),
        (Slot::Arms, "rathalos_head_beta"),
        (Slot::Chest, "rathalos_chest"),
    ] {
        let cmd = save_look(None, BTreeMap::from([(slot, key.into())]));
        assert!(s.preview(cmd, &w).is_err());
    }
    let mut looks = BTreeMap::from([(Slot::Head, "rathalos_head_beta".into())]);
    let cancelled = s.preview(save_look(None, looks.clone()), &w).unwrap();
    s.cancel();
    assert!(s.confirm(&cancelled, &mut w).is_err());
    run(&mut s, &mut w, save_look(None, looks.clone()));
    looks.insert(Slot::Arms, "ceanataur_arms".into());
    run(&mut s, &mut w, save_look(Some(0), looks.clone()));
    assert_eq!(s.snapshot(), Some(&before));
    let saved = s.pending_save().unwrap().unwrap();
    assert_eq!(saved.loadouts, outfit);
    assert!(saved.armor_appearances.is_empty());
    assert_eq!(saved.armor_presets.len(), 1);
    let mut s = start(Some(
        save::decode(&save::encode(&saved).unwrap(), 123456).unwrap(),
    ));
    let draft = s.saved().unwrap().armor_presets[0].parts.clone();
    assert_eq!(draft, looks);
    run(&mut s, &mut w, ArmorAppearances(draft));
    run(&mut s, &mut w, DeleteArmorPreset(0));
    assert!(s.preview(DeleteArmorPreset(0), &w).is_err());
    run(&mut s, &mut w, Apply(0));
    let saved = s.saved().unwrap();
    assert!(saved.armor_presets.is_empty());
    assert_eq!(saved.armor_appearances, looks);
    assert_eq!(saved.loadouts, outfit);
    assert_eq!(s.snapshot().unwrap().stats, before.stats);
}

#[test]
fn armor_pieces_share_series_but_keep_their_own_progress_and_looks() {
    let catalog = with_weapons(None);
    let mut s = Session::open(catalog, 123456, None).unwrap();
    let mut w = Gu::new();
    s.set_place(Place::Village);
    run(&mut s, &mut w, Switch(System::Newtype));
    let head = make(&mut s, &mut w, "rathalos_head");
    let alpha = make(&mut s, &mut w, "rathalos_chest");
    let beta = make(&mut s, &mut w, "rathalos_chest_beta");
    let gun = make(&mut s, &mut w, "rathalos_lbg");
    run(&mut s, &mut w, Equip(head));
    run(&mut s, &mut w, Equip(beta));
    run(
        &mut s,
        &mut w,
        smith("upgrade_rathalos_chest_beta_1", Some(beta)),
    );
    run(&mut s, &mut w, smith("socket_up_beta", Some(beta)));
    make(&mut s, &mut w, "tenderizer");
    run(&mut s, &mut w, socket(beta, 2, Some("tenderizer")));
    assert!(s.preview(smith("socket_up_beta", Some(alpha)), &w).is_err());
    assert_eq!(s.panel(alpha).unwrap().socket(2), Some(1));
    assert_eq!(s.panel(beta).unwrap().socket(2), Some(2));
    run(&mut s, &mut w, Remember("剑士混搭".into()));
    run(&mut s, &mut w, Equip(gun));
    run(&mut s, &mut w, Equip(alpha));
    let snap = s.snapshot().unwrap();
    assert_eq!(snap.models[&Slot::Chest].row, 150);
    assert_eq!(snap.skills["weakness_exploit"].active, 2);
    assert_eq!(snap.counts["rathalos"], 2);
    run(
        &mut s,
        &mut w,
        Appearance {
            slot: Slot::Chest,
            definition: Some("rathalos_chest".into()),
        },
    );
    run(&mut s, &mut w, Apply(0));
    let snap = s.snapshot().unwrap();
    assert_eq!(snap.equipment_models[&Slot::Chest].row, 151);
    assert_eq!(snap.models[&Slot::Chest].row, 150);
    assert_eq!(snap.skills["weakness_exploit"].active, 3);
    assert_eq!(snap.counts["rathalos"], 2);
    let items = &s.saved().unwrap().instances;
    assert_eq!(
        (items[&alpha].armor_level, items[&beta].armor_level),
        (Some(1), Some(2))
    );
    assert!(items[&alpha].sockets.is_empty());
    assert_eq!(items[&beta].sockets[&2], "tenderizer");
}

#[test]
fn weapon_features_keep_their_meaning_before_projection() {
    use equipment_newtype_core::weapon::{
        phial::PhialType,
        shelling::{Shelling, ShellingType},
    };
    let catalog = with_weapons(None);
    let kind = |id: &str| {
        catalog
            .panel(&Instance::new(1, id, Slot::Weapon))
            .unwrap()
            .weapon
            .unwrap()
            .kind
    };
    assert_eq!(
        kind("steel_gl"),
        WeaponKind::Shelling(Shelling {
            kind: ShellingType::Wide,
            level: 3
        })
    );
    // Both axes use type zero. The weapon class determines the actual phial.
    for (id, expected) in [
        ("iron_sa", PhialType::Power),
        ("iron_cb", PhialType::Impact),
    ] {
        let WeaponKind::Phial(phial) = kind(id) else {
            panic!("{id}")
        };
        assert_eq!(phial.kind, expected);
    }
    let WeaponKind::Kinsect(insect) = kind("steel_ig") else {
        panic!()
    };
    assert_eq!(
        (insect.level, insect.power, insect.stamina, insect.speed),
        (8, 6, 5, 7)
    );
    assert_eq!(insect.elements, [3, 0, 2, 0, 0]);
    let WeaponKind::Melody(melody) = kind("iron_hh") else {
        panic!()
    };
    assert_eq!(melody.song, 0);
    let WeaponKind::Bow(bow) = kind("steel_bow") else {
        panic!()
    };
    assert_eq!(
        (bow.charges, bow.shots, bow.coatings[4]),
        (4, [6, 7, 8, 9], 2)
    );
}

#[test]
fn bowgun_keeps_locked_slots_and_independent_effects() {
    use equipment_newtype_core::weapon::{
        bowgun::{Ammo, InternalAmmo},
        special::{Skill, Special},
    };
    let mut s = Session::open(with_weapons(None), 123456, None).unwrap();
    let mut g = Gu::new();
    s.set_place(Place::Village);
    run(&mut s, &mut g, Switch(System::Newtype));
    let id = make(&mut s, &mut g, "steel_hbg");
    run(&mut s, &mut g, Equip(id));
    let gun = s.snapshot().unwrap().weapon.bowgun().unwrap();
    assert_eq!(gun.barrel, Barrel::Shield);
    assert!(gun.scope);
    assert_eq!(
        gun.ammo[6],
        Some(Ammo {
            capacity: 3,
            enabled: false
        })
    );
    assert_eq!(gun.ammo[7], None);
    assert_eq!(
        gun.internal[0],
        Some(InternalAmmo {
            shell: 60,
            capacity: 4,
            carry: 20
        })
    );
    assert_eq!(gun.internal[1..], [None; 4]);
    run(&mut s, &mut g, smith("deviant_1", Some(id)));
    for (recipe, skill) in [
        ("special_3", Skill::ChaoticAffinity(20)),
        ("reload", Skill::EvadeReload),
        ("special_remove", Skill::None),
    ] {
        run(&mut s, &mut g, smith(recipe, Some(id)));
        assert_eq!(
            s.snapshot().unwrap().weapon.special,
            Special { named: true, skill }
        );
    }
}

#[test]
fn every_native_class_keeps_its_actual_item_under_both_skins() {
    let catalog = with_weapons(None);
    let mut g = Gu::new();
    let mut s = Session::open(catalog.clone(), 123456, None).unwrap();
    s.set_place(Place::Village);
    run(&mut s, &mut g, Switch(System::Newtype));
    let mut pairs = BTreeMap::<u16, Vec<_>>::new();
    for (id, d) in &catalog.equipment {
        if d.slot == Slot::Weapon {
            pairs.entry(d.model.unwrap().kind).or_default().push(id);
        }
    }
    assert_eq!(pairs.len(), 14);
    for names in pairs.values() {
        assert_eq!(names.len(), 2);
        for (base, skin) in [(names[0], names[1]), (names[1], names[0])] {
            let id = if base == "starter_blade" {
                1
            } else {
                make(&mut s, &mut g, base)
            };
            run(&mut s, &mut g, Equip(id));
            run(
                &mut s,
                &mut g,
                Appearance {
                    slot: Slot::Weapon,
                    definition: None,
                },
            );
            let old = s.snapshot().unwrap().clone();
            run(
                &mut s,
                &mut g,
                Appearance {
                    slot: Slot::Weapon,
                    definition: Some(skin.clone()),
                },
            );
            let new = s.snapshot().unwrap();
            assert_ne!(old.models, new.models);
            assert_eq!(old.equipment_models, new.equipment_models);
            assert_eq!(old.stats, new.stats);
            assert_eq!(old.weapon_stats, new.weapon_stats);
            assert_eq!(old.weapon, new.weapon);
            assert_eq!(old.weapon_features, new.weapon_features);
            assert_eq!(old.skills, new.skills);
            assert_eq!(old.native_skills, new.native_skills);
            assert_eq!(old.counts, new.counts);
        }
    }
}

#[test]
fn derive_rechecks_jewels_after_whole_tuning_groups_are_removed() {
    use Stat::{Defense, SocketLevel};
    let (mut s, mut g) = (start(None), Gu::new());
    run(&mut s, &mut g, Switch(System::Newtype));
    let id = make(&mut s, &mut g, "attack_charm");
    run(&mut s, &mut g, Equip(id));
    let mut c = catalog();
    for key in ["attack_charm", "attack_charm_ii"] {
        let piece = c.equipment.get_mut(key).unwrap();
        piece
            .stats
            .extend([(SocketLevel(1), 1), (SocketLevel(2), 1)]);
    }
    let target = c.equipment.get_mut("attack_charm_ii").unwrap();
    target.socket_rules = yaml::from_str("{1: {max: 1}}").unwrap();
    c.validate().unwrap();

    let mut save = s.saved().unwrap().clone();
    let item = save.instances.get_mut(&id).unwrap();
    let add = |stat, n| Modifier {
        stat,
        operations: vec![Operation::Add(n)],
    };
    item.modifiers.insert(AFFIXES.into(), vec![add(Defense, 3)]);
    item.modifiers.insert(
        "first".into(),
        vec![add(SocketLevel(1), 1), add(Defense, 5)],
    );
    item.modifiers
        .insert("second".into(), vec![add(SocketLevel(2), 1)]);
    item.sockets = [(1, "guard".into()), (2, "guard".into())].into();

    let request = || smith("derive_attack_charm_ii", Some(id));
    let c = Arc::new(c);
    // The same incompatible change cannot be discarded if it was earned.
    let mut earned = save.clone();
    let groups = &mut earned.instances.get_mut(&id).unwrap().modifiers;
    let first = groups.remove("first").unwrap();
    groups.get_mut(AFFIXES).unwrap().extend(first);
    let mut blocked = Session::open(c.clone(), 123456, Some(earned.clone())).unwrap();
    blocked.set_place(Place::Village);
    assert!(
        blocked
            .inspect_node("attack_charm_ii", Some(id), &g)
            .is_err()
    );
    assert!(blocked.preview(request(), &g).is_err());
    assert_eq!(blocked.saved(), Some(&earned));

    let mut s = Session::open(c, 123456, Some(save)).unwrap();
    s.set_place(Place::Village);
    g.items.insert(ORE, 0);
    assert!(s.preview(request(), &g).is_err());
    let fitted = s.inspect_node("attack_charm_ii", Some(id), &g).unwrap();
    assert!(s.saved().unwrap().decorations.is_empty());
    g.items.insert(ORE, 2);
    let preview = s.preview(request(), &g).unwrap();
    assert_eq!(preview.snapshot(), Some(&fitted));
    assert_eq!(preview.removed_groups(), 1);
    assert_eq!(preview.returned(), &[(id, 1, "guard".into())]);
    assert_eq!(preview.item().unwrap().1.stats[&Defense], 3);
    s.confirm(&preview, &mut g).unwrap();
    assert!(s.confirm(&preview, &mut g).is_err());
    let save = s.saved().unwrap();
    assert_eq!(save.instances[&id].sockets, [(2, "guard".into())].into());
    assert_eq!(save.decorations["guard"], 1);
}

#[test]
fn deriving_a_bowgun_drops_only_incompatible_tuning_on_confirmation() {
    let mut s = Session::open(with_weapons(None), 123456, None).unwrap();
    let mut g = Gu::new();
    s.set_place(Place::Village);
    run(&mut s, &mut g, Switch(System::Newtype));
    let id = make(&mut s, &mut g, "iron_lbg");
    run(&mut s, &mut g, Equip(id));
    let forge = |key| smith(key, Some(id));
    for recipe in ["scope_1", "rapid_2", "gun_enable_1"] {
        run(&mut s, &mut g, forge(recipe));
    }

    // Only the new weapon lacks the pellet slot. Keep the other groups,
    // even when this target has no recipe for buying that same tuning.
    let derive = || forge("derive_iron_lbg_rathalos_lbg");
    let before = s.saved().unwrap().clone();
    let wallet = (g.money, g.items[&ORE], g.debits);
    let original = s.snapshot().unwrap().clone();
    let fitted = s.inspect_node("rathalos_lbg", Some(id), &g).unwrap();
    let gun = fitted.weapon.bowgun().unwrap();
    assert_eq!(gun.ammo[6], None);
    assert!(gun.scope);
    assert_eq!(gun.barrel, Barrel::Standard);
    assert_eq!(gun.special_shots[0], 2);
    let preview = s.preview(derive(), &g).unwrap();
    assert_eq!(preview.snapshot(), Some(&fitted));
    assert_eq!(preview.removed_groups(), 1);
    assert!(
        !preview
            .edited(id)
            .unwrap()
            .modifiers
            .contains_key("gun_enable")
    );
    s.cancel();
    assert!(s.confirm(&preview, &mut g).is_err());
    for failure in ["bind", "debit"] {
        let preview = s.preview(derive(), &g).unwrap();
        g.fail = Some(failure);
        assert!(s.confirm(&preview, &mut g).is_err());
        assert_eq!(s.saved(), Some(&before));
        assert_eq!(g.active.as_ref(), Some(&original));
        assert_eq!((g.money, g.items[&ORE], g.debits), wallet);
    }
    g.fail = None;
    run(&mut s, &mut g, derive());
    let item = &s.saved().unwrap().instances[&id];
    assert_eq!(item.equipment, "rathalos_lbg");
    assert_eq!(
        item.modifiers
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["rapid", "scope"]
    );
    assert_eq!(
        (g.money, g.items[&ORE], g.debits),
        (wallet.0 - 300, wallet.1 - 2, wallet.2 + 1)
    );
    for (recipe, row) in [("burst", 3), ("rapid_remove", 2)] {
        run(&mut s, &mut g, forge(recipe));
        let gun = s.snapshot().unwrap().weapon.bowgun().unwrap();
        assert!(gun.scope);
        assert_eq!(gun.barrel, Barrel::Standard);
        assert_eq!(gun.special_shots[0], row);
        assert_eq!(gun.ammo[1].unwrap().capacity, 6);
    }
    assert_eq!(s.saved().unwrap().instances[&id].modifiers.len(), 1);
}

#[test]
fn barrel_scope_and_ammo_are_per_instance_and_independently_reversible() {
    let catalog = with_weapons(None);
    let mut g = Gu::new();
    let mut s = Session::open(catalog.clone(), 123456, None).unwrap();
    s.set_place(Place::Village);
    run(&mut s, &mut g, Switch(System::Newtype));
    let a = make(&mut s, &mut g, "rathalos_lbg");
    let b = make(&mut s, &mut g, "rathalos_lbg");
    run(&mut s, &mut g, Equip(a));
    for recipe in ["normal_up", "scope_1", "light_barrel_2", "burst"] {
        run(&mut s, &mut g, smith(recipe, Some(a)));
    }
    let groups = &s.saved().unwrap().instances[&a].modifiers;
    assert_eq!(groups.len(), 4);
    assert!(groups.contains_key("default"));
    let before = g.debits;
    assert!(s.preview(smith("light_barrel_2", Some(a)), &g).is_err());
    assert!(s.preview(smith("heavy_barrel_1", Some(a)), &g).is_err());
    assert_eq!(g.debits, before);
    let snapshot = s.snapshot().unwrap();
    assert_eq!(snapshot.stats[&Stat::Attack], 294);
    assert_eq!(snapshot.weapon_stats[&Stat::Attack], 280);
    let gun = snapshot.weapon.bowgun().unwrap();
    assert_eq!(gun.barrel, Barrel::Long);
    assert!(gun.scope);
    assert_eq!(
        (gun.ammo[1].unwrap().capacity, gun.special_shots[0]),
        (8, 3)
    );
    assert_eq!(s.panel(b).unwrap().stats[&Stat::Attack], 280);
    let file = save::encode(s.pending_save().unwrap().as_ref().unwrap()).unwrap();
    let mut s = Session::open(catalog, 123456, Some(save::decode(&file, 123456).unwrap())).unwrap();
    s.set_place(Place::Village);
    run(&mut s, &mut g, smith("light_barrel_1", Some(a)));
    assert_eq!(s.snapshot().unwrap().stats[&Stat::Attack], 280);
    let gun = s.snapshot().unwrap().weapon.bowgun().unwrap();
    assert_eq!(gun.barrel, Barrel::Silencer);
    assert!(gun.scope);
    run(&mut s, &mut g, smith("light_barrel_remove", Some(a)));
    let gun = s.snapshot().unwrap().weapon.bowgun().unwrap();
    assert_eq!(gun.barrel, Barrel::Standard);
    assert!(gun.scope);
    assert_eq!(
        (gun.ammo[1].unwrap().capacity, gun.special_shots[0]),
        (8, 3)
    );
    run(&mut s, &mut g, smith("rapid_remove", Some(a)));
    let gun = s.snapshot().unwrap().weapon.bowgun().unwrap();
    assert_eq!(gun.barrel, Barrel::Standard);
    assert!(gun.scope);
    assert_eq!(
        (gun.ammo[1].unwrap().capacity, gun.special_shots[0]),
        (8, 2)
    );
    assert!(s.preview(smith("rapid_remove", Some(a)), &g).is_err());
    run(&mut s, &mut g, Equip(b));
    let gun = s.snapshot().unwrap().weapon.bowgun().unwrap();
    assert_eq!(gun.barrel, Barrel::Standard);
    assert!(!gun.scope);
    assert_eq!(
        (gun.ammo[1].unwrap().capacity, gun.special_shots[0]),
        (6, 2)
    );
}

#[test]
fn an_external_weapon_owns_its_schema_tags_and_appearance_namespace() {
    let mut pack: yaml::Value = yaml::from_str(r#"
manifest: {namespace: test-pack, version: 1}
definitions:
  templates:
    "example:energy":
      registered_kind: 17
      fields:
        units: {type: int, parameter: TEST, label: Energy, default: -7, min: -10, max: 30, operations: [Add]}
  groups:
    "example:tools": {name: Tools}
  equipment:
    "example:tool":
      slot: weapon
      group: "example:tools"
      model: {registered: true, kind: 17, row: 1234}
      name: External
      stats: {attack: 131}
      features:
        "example:energy": {}
        "melee:sharpness": {level: 3}
  recipes:
    "make_example:tool":
      product: {kind: craft, equipment: "example:tool"}
"#).unwrap();
    let catalog = with_weapons(Some(compile(&pack).unwrap()));
    let mut g = Gu::new();
    let mut s = Session::open(catalog, 123456, None).unwrap();
    s.set_place(Place::Village);
    run(&mut s, &mut g, Switch(System::Newtype));
    let id = make(&mut s, &mut g, "example:tool");
    run(&mut s, &mut g, Equip(id));
    let weapon = &s.snapshot().unwrap().weapon;
    assert_eq!(weapon.parameters["TEST"], -7);
    assert_eq!(weapon.kind, WeaponKind::Normal);
    assert_eq!(weapon.sharpness.unwrap().level, 3);
    assert!(
        s.preview(
            Appearance {
                slot: Slot::Weapon,
                definition: Some("iron_bow".into())
            },
            &g
        )
        .is_err()
    );
    pack["definitions"]["templates"]["example:energy"]["registered_kind"] = 18.into();
    assert!(compile(&pack).is_err());
    pack["definitions"]["templates"]["example:energy"]["registered_kind"] = 17.into();
    let fields = &mut pack["definitions"]["templates"]["example:energy"]["fields"];
    fields["version"] = fields["units"].clone();
    assert!(compile(&pack).is_err());
    let fields = &mut pack["definitions"]["templates"]["example:energy"]["fields"];
    fields["other"] = fields.as_mapping_mut().unwrap().remove("version").unwrap();
    assert!(compile(&pack).is_err());
}

#[test]
fn a_feature_choice_follows_the_item_but_uses_the_destination_node() {
    use equipment_newtype_core::{profile::EquipmentSnapshot, stat::FeatureStatKey};

    let source = r#"
manifest: {namespace: test-choices, version: 1}
definitions:
  templates:
    "tools:mode":
      registered_kind: 17
      fields:
        active: {type: bool, parameter: FLAG, default: true}
        mode: {type: enum, parameter: MODE, values: [plain, tuned], default: plain, operations: [Override]}
  groups:
    tools: {name: Tools}
  equipment:
    small:
      slot: weapon
      group: tools
      name: Small
      model: {registered: true, kind: 17, row: 1234}
      stats: {attack: 80}
      features: {"tools:mode": {}, "melee:sharpness": {level: 3}}
    large:
      slot: weapon
      group: tools
      name: Large
      model: {registered: true, kind: 17, row: 1234, variant: 1}
      stats: {attack: 120}
      features: {"tools:mode": {}, "melee:sharpness": {level: 5}}
  recipes:
    make_small: {product: {kind: craft, equipment: small}}
    grow: {product: {kind: derive, from: small, into: large}}
    tune:
      product:
        kind: augment
        equipment: {feature: "tools:mode"}
        modifiers: [{stat: {feature: "tools:mode", path: [mode]}, operations: [{op: Override, value: 1}]}]
    reset_mode:
      product: {kind: augment, equipment: {feature: "tools:mode"}, modifiers: []}
"#;
    let change = |stat, value| Modifier {
        stat,
        operations: vec![Operation::Override(value)],
    };
    let mode = Stat::Feature(FeatureStatKey {
        feature: "tools:mode".into(),
        path: vec!["mode".into()],
    });
    let mut pack = Pack::compile(source.as_bytes()).unwrap();
    for (id, attack, socket) in [("small", 95, 2), ("large", 140, 1)] {
        let features = &mut pack.definitions.equipment.get_mut(id).unwrap().features;
        let feature = features.get_mut("tools:mode").unwrap();
        feature
            .bind(
                &["mode"],
                1,
                vec![
                    change(Stat::Attack, attack),
                    change(Stat::SocketLevel(1), socket),
                ],
            )
            .unwrap();
        assert!(feature.bind(&["mode"], 1, vec![]).is_err());
    }
    let catalog = with_weapons(Some(pack));
    let mut s = Session::open(catalog.clone(), 123456, None).unwrap();
    let mut g = Gu::new();
    s.set_place(Place::Village);
    run(&mut s, &mut g, Switch(System::Newtype));
    let id = make(&mut s, &mut g, "small");
    run(&mut s, &mut g, Equip(id));
    let plain = s.snapshot().unwrap();
    assert_eq!(plain.weapon.parameters["MODE"], 0);
    assert_eq!(plain.weapon.parameters["FLAG"], 1);
    assert_eq!(plain.weapon_stats[&Stat::Attack], 80);
    let forge = |key| smith(key, Some(id));
    run(&mut s, &mut g, forge("tune"));
    assert_eq!(s.snapshot().unwrap().weapon_stats[&Stat::Attack], 95);
    run(&mut s, &mut g, smith("make_guard", None));
    run(&mut s, &mut g, socket(id, 1, Some("guard")));
    let next = s.preview(forge("grow"), &g).unwrap();
    assert_eq!(next.returned(), &[(id, 1, "guard".into())]);
    assert_eq!(next.removed_groups(), 0);
    s.confirm(&next, &mut g).unwrap();
    let grown = s.snapshot().unwrap();
    assert_eq!(grown.equipment_models[&Slot::Weapon].variant, Some(1));
    assert_eq!(grown.weapon.parameters["MODE"], 1);
    assert_eq!(grown.weapon_features["tools:mode"].data["mode"], "tuned");
    assert_eq!(grown.weapon_stats[&Stat::Attack], 140);
    assert_eq!(s.saved().unwrap().decorations["guard"], 1);

    // The peer receives just the active parameters, never the other choices.
    let snapshot = EquipmentSnapshot::capture(&mut s).unwrap();
    let mut peer = EquipmentSnapshot::decode(&snapshot.encode().unwrap()).unwrap();
    let params = &peer.equipment[&Slot::Weapon].features["tools:mode"];
    assert_eq!(
        serde_json::to_value(params).unwrap(),
        serde_json::json!({
            "version": 1, "mode": "tuned", "active": true
        })
    );
    // An incompatible optional feature must not leave a page without parameters.
    let item = peer.equipment.get_mut(&Slot::Weapon).unwrap();
    item.features.get_mut("tools:mode").unwrap().version += 1;
    let (model, weapon) = peer.resolve_weapon(&catalog).unwrap();
    assert_eq!(model.variant, Some(1));
    assert!(weapon.parameters.is_empty());
    let item = &peer.equipment[&Slot::Weapon];
    assert!(!item.features.contains_key("tools:mode"));
    assert_eq!(item.stats[&Stat::Attack], 140);

    run(&mut s, &mut g, forge("reset_mode"));
    assert_eq!(s.snapshot().unwrap().weapon_stats[&Stat::Attack], 120);
    assert_eq!(s.panel(id).unwrap().socket(1), None);

    // A skill cannot switch the selected mode after the item has settled its sockets.
    let mut conflict = (*catalog).clone();
    conflict
        .equipment
        .get_mut("small")
        .unwrap()
        .stats
        .insert(Stat::Skill("guard".into()), 1);
    conflict
        .skills
        .get_mut("guard")
        .unwrap()
        .levels
        .get_mut(&1)
        .unwrap()
        .modifiers = vec![change(mode.clone(), 1)];
    let mut session = Session::open(Arc::new(conflict), 123456, None).unwrap();
    session.set_place(Place::Village);
    run(&mut session, &mut g, Switch(System::Newtype));
    let id = make(&mut session, &mut g, "small");
    assert!(
        matches!(session.preview(Equip(id), &g), Err(e) if e.contains("resolved feature parameter"))
    );

    for (from, to) in [
        (
            "registered: true, kind: 17, row: 1234, variant: 1",
            "kind: 7, row: 1, variant: 1",
        ),
        ("operations: [Override]", "operations: [Add]"),
        ("[plain, tuned]", "[plain, plain]"),
        ("active: {type: bool", "$variants: {type: bool"),
        (r#""tools:mode": {}"#, r#""tools:mode": {$variants: {}}"#),
    ] {
        assert!(
            Pack::compile(source.replace(from, to).as_bytes()).is_err(),
            "{to}"
        );
    }
    for (value, modifier) in [
        (2, change(Stat::Attack, 95)),
        (1, change(mode.clone(), 0)),
        (1, change(Stat::Attack, 40000)),
        (1, change(Stat::SocketLevel(1), 5)),
    ] {
        let mut pack = Pack::compile(source.as_bytes()).unwrap();
        let features = &mut pack
            .definitions
            .equipment
            .get_mut("small")
            .unwrap()
            .features;
        features
            .get_mut("tools:mode")
            .unwrap()
            .bind(&["mode"], value, vec![modifier])
            .unwrap();
        assert!(Pack::read(&pack.encode().unwrap()).is_err());
    }
}

#[test]
fn offhand_tuning_follows_the_attribute_across_dual_blade_nodes() {
    use serde_json::json;

    let ice = Stat::Element(Element::Ice);
    let poison = Stat::Ailment(Ailment::Poison);
    let catalog = with_weapons(None);
    for (target, expected, removed) in [
        (
            Some(json!({"poison": 18})),
            Some(Attribute {
                stat: poison.clone(),
                amount: 26,
            }),
            0,
        ),
        (
            Some(json!({"ice": 7})),
            Some(Attribute {
                stat: ice.clone(),
                amount: 7,
            }),
            1,
        ),
        (None, None, 1),
    ] {
        let mut cat = (*catalog).clone();
        let fields = &mut cat.equipment.get_mut("steel_db").unwrap().features;
        if let Some(value) = target {
            fields.get_mut("dual_blades:offhand").unwrap().data = value;
        } else {
            fields.remove("dual_blades:offhand");
        }
        cat.validate().unwrap();
        let mut s = Session::open(Arc::new(cat), 123456, None).unwrap();
        let mut g = Gu::new();
        s.set_place(Place::Village);
        run(&mut s, &mut g, Switch(System::Newtype));
        let id = make(&mut s, &mut g, "iron_db");
        run(&mut s, &mut g, Equip(id));
        let forge = |name| smith(name, Some(id));
        run(&mut s, &mut g, forge("offhand_poison"));
        let source = s.snapshot().unwrap();
        assert_eq!(source.stats[&ice], 12);
        assert!(!source.stats.contains_key(&poison));
        assert_eq!(
            source.weapon.offhand,
            Some(Attribute {
                stat: poison.clone(),
                amount: 18
            })
        );

        let fit = s.inspect_node("steel_db", Some(id), &g).unwrap();
        assert_eq!(fit.stats[&ice], 20);
        assert_eq!(fit.weapon.offhand, expected);
        let preview = s.preview(forge("derive_iron_db_steel_db"), &g).unwrap();
        assert_eq!(preview.removed_groups(), removed);
        assert_eq!(preview.snapshot(), Some(&fit));
        s.confirm(&preview, &mut g).unwrap();
        assert_eq!(s.snapshot(), Some(&fit));
        if removed == 0 {
            run(&mut s, &mut g, forge("offhand_remove"));
            assert_eq!(
                s.snapshot().unwrap().weapon.offhand,
                Some(Attribute {
                    stat: poison.clone(),
                    amount: 18
                })
            );
        } else {
            assert!(s.preview(forge("offhand_poison"), &g).is_err());
        }
    }
}

#[test]
fn native_feature_combinations_are_checked_before_spending() {
    let value: yaml::Value = read_source(WEAPONS).unwrap();
    let offhand = "dual_blades:offhand";
    for (slot, model, fields) in [
        ("weapon", "{kind: 18, row: 1}", "{}"),
        (
            "weapon",
            "{kind: 18, row: 4609, registered: true}",
            "{poison: 10}",
        ),
        ("charm", "null", "{poison: 10}"),
    ] {
        let source = format!(
            r#"
manifest: {{namespace: test, version: 1}}
definitions:
  groups: {{test: {{name: Test}}}}
  equipment:
    test:
      slot: {slot}
      group: test
      name: Test
      model: {model}
      features:
        "{offhand}": {fields}
"#
        );
        assert!(Pack::compile(source.as_bytes()).is_err());
    }
    for (name, feature, field, bad) in [
        (
            "iron_lbg",
            "bowgun:internal",
            "shell",
            "[60, 60, 74, 74, 74]",
        ),
        ("iron_lbg", "bowgun:mods", "barrel", "3"),
        ("iron_db", offhand, "poison", "0"),
        ("iron_db", offhand, "poison", "32768"),
        ("iron_db", offhand, "fire", "12"),
        ("iron_ls", offhand, "poison", "10"),
        ("iron_hbg", "bowgun:siege", "rows", "[2, 2, 0, 0, 0]"),
        (
            "iron_db",
            "melee:sharpness",
            "ends",
            "[1, 12, 5, 120, 190, 300, 450]",
        ),
        ("iron_gl", "gunlance:shelling", "level", "6"),
        ("iron_bow", "bow:charge", "shots", "[1, 2, 0, 4]"),
        ("iron_bow", "bow:coating", "bottles", "[1, 2]"),
        ("iron_ig", "insect_glaive:kinsect", "level", "0"),
    ] {
        let mut altered = value.clone();
        altered["definitions"]["equipment"][name]["features"][feature][field] =
            yaml::from_str(bad).unwrap();
        assert!(compile(&altered).is_err(), "{name}.{feature}.{field}");
    }
    let mut g = Gu::new();
    let mut s = Session::open(with_weapons(None), 123456, None).unwrap();
    s.set_place(Place::Village);
    run(&mut s, &mut g, Switch(System::Newtype));
    let id = make(&mut s, &mut g, "iron_cb");
    let before = (g.money, g.debits);
    assert!(s.preview(smith("cb_phial_0", Some(id)), &g).is_err());
    assert_eq!(before, (g.money, g.debits));
}

#[test]
fn room_profile_only_contains_committed_equipment() {
    use equipment_newtype_core::profile::EquipmentSnapshot;
    use ruzstd::encoding::{CompressionLevel, compress_to_vec};
    let catalog = with_weapons(None);
    let mut s = Session::open(catalog.clone(), 123456, None).unwrap();
    let mut w = Gu::new();
    s.set_place(Place::OnlineHub);
    assert!(EquipmentSnapshot::capture(&mut s).is_none());
    run(&mut s, &mut w, Switch(System::Newtype));
    let publish = |s: &mut Session| EquipmentSnapshot::capture(s).unwrap().encode().unwrap();
    let starter = publish(&mut s);
    let weapon = make(&mut s, &mut w, "iron_hbg");
    let preview = s.preview(Equip(weapon), &w).unwrap();
    assert_eq!(publish(&mut s), starter);
    s.confirm(&preview, &mut w).unwrap();
    run(&mut s, &mut w, smith("heavy_barrel_1", Some(weapon)));
    run(&mut s, &mut w, smith("scope_1", Some(weapon)));
    let four = publish(&mut s);
    let p = s.preview(smith("internal_6", Some(weapon)), &w).unwrap();
    w.fail = Some("debit");
    assert!(s.confirm(&p, &mut w).is_err());
    assert_eq!(publish(&mut s), four);
    w.fail = None;
    run(&mut s, &mut w, smith("internal_6", Some(weapon)));
    let six = publish(&mut s);
    for (bytes, expected) in [(&four, 4), (&six, 6)] {
        let mut snap = EquipmentSnapshot::decode(bytes).unwrap();
        assert_eq!(
            snap,
            EquipmentSnapshot::decode(&snap.encode().unwrap()).unwrap()
        );
        assert_eq!(snap.equipment[&Slot::Head].armor_level, Some(1));
        assert_eq!(snap.equipment[&Slot::Weapon].armor_level, None);
        let (_, weapon) = snap.resolve_weapon(&catalog).unwrap();
        let gun = weapon.bowgun().unwrap();
        assert!(gun.scope);
        assert_eq!(gun.barrel, Barrel::Shield);
        assert_eq!(gun.internal[0].unwrap().capacity, expected);
        assert!(snap.resolve_weapon(&Catalog::default()).is_none());
    }
    let mut invalid = six.clone();
    *invalid.last_mut().unwrap() ^= 1;
    assert!(EquipmentSnapshot::decode(&invalid).is_none());
    assert!(EquipmentSnapshot::decode(&six[..six.len() - 1]).is_none());
    assert!(EquipmentSnapshot::decode(&[four.as_slice(), six.as_slice()].concat()).is_none());
    let mut window = six.clone();
    window[5] = 0x40; // 256 KiB
    assert!(EquipmentSnapshot::decode(&window).is_none());
    let mut snap = EquipmentSnapshot::decode(&six).unwrap();
    let item = snap.equipment.get_mut(&Slot::Weapon).unwrap();
    item.features.get_mut("bowgun:ammo").unwrap().version += 1;
    assert!(snap.resolve_weapon(&catalog).is_none());
    assert_eq!(snap.stats, s.snapshot().unwrap().stats);
    snap.equipment.get_mut(&Slot::Head).unwrap().armor_level = None;
    assert!(EquipmentSnapshot::decode(&snap.encode().unwrap()).is_none());
    snap.equipment.get_mut(&Slot::Head).unwrap().armor_level = Some(1);
    snap.equipment.get_mut(&Slot::Weapon).unwrap().equipment = "x".repeat(8192);
    assert!(snap.encode().is_none());
    let cbor = serde_cbor::to_vec(&snap).unwrap();
    let packed = compress_to_vec(cbor.as_slice(), CompressionLevel::Fastest);
    assert!(packed.len() < 1400 && EquipmentSnapshot::decode(&packed).is_none());
    run(&mut s, &mut w, Switch(System::Classic));
    assert!(EquipmentSnapshot::capture(&mut s).is_none());
    run(&mut s, &mut w, Switch(System::Newtype));
    assert_eq!(publish(&mut s), six);
}

#[test]
fn presets_manage_lifecycle_clear_sockets_and_inspect_full_armor_set() {
    let mut g = Gu::new();
    let mut s = start(None);
    run(&mut s, &mut g, Switch(System::Newtype));

    let sword = make(&mut s, &mut g, "rathalos_great_sword");
    let head = make(&mut s, &mut g, "rathalos_head");
    let chest = make(&mut s, &mut g, "rathalos_chest");
    run(&mut s, &mut g, Equip(sword));
    run(&mut s, &mut g, Equip(head));
    run(&mut s, &mut g, Equip(chest));
    run(&mut s, &mut g, smith("make_attack", None));
    run(&mut s, &mut g, smith("make_eye", None));
    run(&mut s, &mut g, socket(sword, 1, Some("attack")));
    run(&mut s, &mut g, socket(head, 1, Some("eye")));

    // Register, rename, overwrite, and delete equipment loadouts.
    run(&mut s, &mut g, Remember("初期配装".into()));
    run(&mut s, &mut g, Remember("备用配装".into()));
    assert_eq!(s.saved().unwrap().loadouts.len(), 2);

    run(
        &mut s,
        &mut g,
        RenamePreset {
            index: 0,
            name: "火龙大剑".into(),
        },
    );
    assert_eq!(s.saved().unwrap().loadouts[0].name, "火龙大剑");

    // Clear sockets on one piece, then clear all equipped pieces.
    let single = s.preview(ClearSockets(Some(sword)), &g).unwrap();
    assert_eq!(single.returned().len(), 1);
    s.confirm(&single, &mut g).unwrap();
    assert!(s.saved().unwrap().instances[&sword].sockets.is_empty());
    assert_eq!(s.saved().unwrap().decorations.get("attack"), Some(&1));
    assert!(!s.saved().unwrap().instances[&head].sockets.is_empty());

    let all = s.preview(ClearSockets(None), &g).unwrap();
    assert_eq!(all.returned().len(), 1);
    s.confirm(&all, &mut g).unwrap();
    assert!(s.saved().unwrap().instances[&head].sockets.is_empty());
    assert_eq!(s.saved().unwrap().decorations.get("eye"), Some(&1));
    assert!(s.preview(ClearSockets(None), &g).is_err());

    // Overwrite loadout 0 with current unsocketed state and delete loadout 1.
    run(
        &mut s,
        &mut g,
        OverwritePreset {
            index: 0,
            name: None,
        },
    );
    assert_eq!(s.saved().unwrap().loadouts[0].name, "火龙大剑");
    assert!(s.saved().unwrap().loadouts[0].sockets[&sword].is_empty());

    run(&mut s, &mut g, DeletePreset(1));
    assert_eq!(s.saved().unwrap().loadouts.len(), 1);
    assert!(s.preview(DeletePreset(1), &g).is_err());

    // Full-set armor try-on combines pieces without touching save or tickets.
    let set = s
        .inspect_armor_set(&["make_rathalos_head", "make_rathalos_chest"], &g)
        .unwrap();
    assert_eq!(
        set.definitions.get(&Slot::Head).map(String::as_str),
        Some("rathalos_head")
    );
    assert_eq!(
        set.definitions.get(&Slot::Chest).map(String::as_str),
        Some("rathalos_chest")
    );
    assert_eq!(set.counts.get("rathalos"), Some(&2));

    // Selling equipment: refuses worn items, refunds mounted jewels, updates loadouts and credits wallet.
    assert!(s.preview(SellEquipment(sword), &g).is_err());
    let spare_head = make(&mut s, &mut g, "rathalos_head");
    run(&mut s, &mut g, Equip(spare_head));
    run(&mut s, &mut g, socket(spare_head, 1, Some("eye")));
    run(&mut s, &mut g, Remember("待售头盔".into()));
    run(&mut s, &mut g, Equip(head));
    let before_money = g.money;
    for room in [0, 1] {
        g.money = u32::MAX - room;
        let p = s.preview(SellEquipment(spare_head), &g).unwrap();
        assert_eq!(p.proceeds(), room);
        s.cancel();
    }
    g.money = before_money;
    let sale = s.preview(SellEquipment(spare_head), &g).unwrap();
    assert!(sale.proceeds() >= 50);
    assert_eq!(sale.returned().len(), 1);
    assert_eq!(sale.affected_loadouts(), 1);
    s.confirm(&sale, &mut g).unwrap();
    assert_eq!(g.money, before_money + sale.proceeds());
    assert!(!s.saved().unwrap().instances.contains_key(&spare_head));
    assert_eq!(s.saved().unwrap().decorations.get("eye"), Some(&1));
    s.saved().unwrap().validate(123456).unwrap();
}

#[path = "flow/armor.rs"]
mod armor;
#[path = "flow/charms.rs"]
mod charms;
#[path = "flow/modifiers.rs"]
mod modifiers;
#[path = "flow/skills.rs"]
mod skills;
#[path = "flow/sockets.rs"]
mod sockets;
#[path = "flow/starter.rs"]
mod starter;
