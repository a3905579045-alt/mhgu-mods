//! Exercise the released skill pack. Extra sockets exist only on these test hunters.
use super::*;
use equipment_newtype_core::{pack::Registry, profile::EquipmentSnapshot};
use std::{collections::BTreeSet, sync::OnceLock};

pub(super) fn pack() -> &'static Pack {
    static PACK: OnceLock<Pack> = OnceLock::new();
    PACK.get_or_init(|| {
        let pack = Pack::compile_file(SKILLS).unwrap();
        assert_eq!(pack.manifest.version, 1);
        let decoded = Pack::read(&pack.encode().unwrap()).unwrap();
        assert_eq!(decoded, pack);
        decoded
    })
}

fn start_with(weapon: &str, stats: &str) -> (Session, Gu) {
    let mut source = read_source(RELEASE_BASE).unwrap();
    let eq = &mut source["definitions"]["equipment"];
    if !weapon.is_empty() {
        let mut def: yaml::Value = yaml::from_str(weapon).unwrap();
        for field in ["slot", "name", "group"] {
            def[field] = eq["bherna_great_sword"][field].clone();
        }
        eq["bherna_great_sword"] = def;
    }
    eq["bherna_head"]["stats"] = yaml::from_str(stats).unwrap();
    let (_, s, w) = start_with_base(compile(&source).unwrap());
    (s, w)
}

pub(super) fn start_with_base(base: Pack) -> (Arc<Catalog>, Session, Gu) {
    let mut registry = Registry::default();
    registry.register(base).unwrap();
    registry.register(pack().clone()).unwrap();
    let c = Arc::new(registry.bind().unwrap());
    let mut s = Session::open(c.clone(), 1, None).unwrap();
    s.set_place(Place::Village);
    let mut w = Gu::new();
    run(&mut s, &mut w, Switch(System::Newtype));
    (c, s, w)
}

#[test]
fn equipment_can_reference_another_pack_but_typos_fail_at_binding() {
    let mut source = read_source(RELEASE_BASE).unwrap();
    let defs = &mut source["definitions"]["equipment"]["bherna_head"];
    defs["stats"]["skills"]["unregistered"] = 1.into();
    let mut registry = Registry::default();
    registry.register(pack().clone()).unwrap();
    registry.register(compile(&source).unwrap()).unwrap();
    assert!(registry.bind().unwrap_err().contains("unregistered"));
}

#[test]
fn all_production_recipes_charge_once_and_only_grant_the_matching_jewel() {
    let c = &pack().definitions;
    assert_eq!(
        (c.skills.len(), c.decorations.len(), c.recipes.len()),
        (122, 366, 366)
    );
    assert!(c.series.is_empty() && c.equipment.is_empty());
    for (id, skill) in &c.skills {
        assert_eq!(skill.levels.len(), usize::from(skill.cap), "{id}");
        for i in 1..=skill.cap {
            assert!(!skill.levels[&i].description.is_empty(), "{id} {i}");
        }
    }
    let mut covered = BTreeSet::new();
    let mut materials = BTreeSet::new();
    let mut slots = [0; 4];
    let mut tiers = [0; 3];
    let (mut s, mut w) = start_with("", "{defense: 2}");
    for (key, recipe) in &c.recipes {
        let Product::Decorate { jewel } = &recipe.product else {
            panic!("{key}")
        };
        let j = &c.decorations[jewel];
        let cost = &recipe.cost;
        assert_eq!(recipe.rank, 0);
        assert!((1..=4).contains(&j.level));
        assert_eq!(j.sell_price, cost.money / 5);
        slots[usize::from(j.level - 1)] += 1;
        assert!((2..=4).contains(&cost.materials.len()));
        let mut beads = 0;
        for (&item, &n) in &cost.materials {
            assert!((1..=2990).contains(&item) && !(2638..=2899).contains(&item));
            materials.insert(item);
            if (339..=344).contains(&item) {
                assert_eq!(
                    cost.money,
                    [100, 300, 600, 1200, 2400, 4800][usize::from(item - 339)]
                );
                beads += n;
                assert_eq!(j.level == 4, item >= 343);
            }
        }
        assert_eq!(beads, 1);
        for (stat, &n) in &j.stats {
            let Stat::Skill(id) = stat else {
                panic!("{jewel}")
            };
            assert!((1..=i32::from(c.skills[id].cap)).contains(&n));
            covered.insert(id);
        }
        tiers[match (j.level, j.stats.len()) {
            (1..=3, 1) => 0,
            (4, 1) => 1,
            (4, 2) => 2,
            _ => panic!("{jewel}"),
        }] += 1;
        w.items = cost.materials.clone();
        w.money = cost.money;
        let preview = s.preview(smith(key, None), &w).unwrap();
        assert_eq!(preview.cost(), cost);
        assert!(!s.saved().unwrap().decorations.contains_key(jewel));
        s.confirm(&preview, &mut w).unwrap();
        assert_eq!(s.saved().unwrap().decorations[jewel], 1);
        assert_eq!(w.money, 0);
        assert!(w.items.values().all(|n| *n == 0));
    }
    assert_eq!(tiers, [102, 62, 202]);
    assert_eq!(slots, [57, 31, 14, 264]);
    assert_eq!(materials.len(), 270);
    assert_eq!((covered.len(), w.debits), (102, 366));
    assert_eq!(s.saved().unwrap().decorations.len(), 366);
    assert!(s.snapshot().unwrap().skills.is_empty());
}

#[test]
fn defiance_jewels_cost_gu_materials_and_only_grant_conditional_levels() {
    let (mut s, mut w) = start_with("", "{defense: 2, sockets: {1: 4, 2: 1, 3: 1, 4: 3}}");
    let head = s.snapshot().unwrap().outfit.equipped[&Slot::Head];
    let base = s.snapshot().unwrap().stats[&Stat::Defense];
    let small = "defiance";
    let large = "defiance_3";
    w.money = 8400;
    w.items = [
        (342, 3),
        (1197, 6),
        (1236, 3),
        (344, 1),
        (1199, 1),
        (1201, 1),
    ]
    .into();
    assert!(s.preview(smith("make_defiance_3", None), &w).is_err());
    w.items.insert(1231, 1);
    make(&mut s, &mut w, large);
    assert_eq!(w.money, 3600);
    assert!(s.preview(socket(head, 4, Some(large)), &w).is_err());
    run(&mut s, &mut w, socket(head, 1, Some(large)));
    assert_eq!(s.snapshot().unwrap().level(small), 3);
    for slot in 2..=4 {
        make(&mut s, &mut w, small);
        run(&mut s, &mut w, socket(head, slot, Some(small)));
        let snap = s.snapshot().unwrap();
        assert_eq!(snap.level(small), (slot + 2).min(5));
        assert_eq!(snap.stats[&Stat::Defense], base);
        assert!((10..=14).all(|id| !snap.native_skills.contains(&id)));
    }
    assert_eq!(s.snapshot().unwrap().skills[small].raw, 6);
    assert_eq!(published(&mut s).skills[small], 5);
    assert_eq!(w.money, 0);
    assert!(w.items.values().all(|n| *n == 0));
    let bytes = save::encode(s.saved().unwrap()).unwrap();
    assert_eq!(&save::decode(&bytes, 1).unwrap(), s.saved().unwrap());
    run(&mut s, &mut w, socket(head, 1, None));
    assert_eq!(s.snapshot().unwrap().level(small), 3);
    assert_eq!(s.saved().unwrap().decorations[large], 1);
    run(&mut s, &mut w, ClearSockets(None));
    assert_eq!(s.snapshot().unwrap().level(small), 0);
    assert_eq!(s.saved().unwrap().decorations[small], 3);
}

#[test]
fn ranged_jewels_replace_native_tiers_and_respect_each_cap() {
    // GU decoCreate rows 94, 97 and 100, with Newtype prices by base jewel.
    for (key, tiers, price, materials) in [
        (
            "reload_speed",
            &[98, 97, 96][..],
            300,
            BTreeMap::from([(340, 1), (325, 3)]),
        ),
        (
            "recoil_down",
            &[104, 103, 102],
            300,
            [(340, 1), (855, 2), (845, 1)].into(),
        ),
        ("steadiness", &[109, 108], 100, [(339, 1), (411, 2)].into()),
    ] {
        let jewel = &pack().definitions.decorations[key];
        assert_eq!(jewel.category, "武器与弹药");
        assert_eq!(jewel.level, 1);
        let (mut s, mut w) = start_with("", "{sockets: {1: 1, 2: 1, 3: 1, 4: 2}}");
        let head = s.snapshot().unwrap().outfit.equipped[&Slot::Head];
        let cap = tiers.len() as u16;
        for slot in 1..=cap + 1 {
            w.items = materials.clone();
            w.money = price;
            make(&mut s, &mut w, key);
            assert_eq!(w.money, 0);
            assert!(w.items.values().all(|n| *n == 0));
            run(&mut s, &mut w, socket(head, slot, Some(key)));
            let snap = s.snapshot().unwrap();
            let level = slot.min(cap);
            assert_eq!(snap.level(key), level);
            assert_eq!(
                snap.native_skills,
                BTreeSet::from([tiers[usize::from(level - 1)]])
            );
        }
        assert_eq!(published(&mut s).skills[key], cap);
        run(&mut s, &mut w, socket(head, 1, None));
        run(&mut s, &mut w, socket(head, 2, None));
        assert_eq!(
            s.snapshot().unwrap().native_skills,
            BTreeSet::from([tiers[tiers.len() - 2]])
        );
        run(&mut s, &mut w, ClearSockets(None));
        assert!(s.snapshot().unwrap().native_skills.is_empty());
        assert_eq!(s.saved().unwrap().decorations[key], u32::from(cap + 1));
    }
}

#[test]
fn bludgeoner_jewel_grants_the_native_skill_in_a_level_two_socket() {
    let key = "bludgeoner";
    let jewel = &pack().definitions.decorations[key];
    assert_eq!(jewel.category, "输出与控制");
    let (mut s, mut w) = start_with("", "{sockets: {1: 1, 2: 2}}");
    w.items = [(342, 1), (1301, 2), (425, 2)].into();
    w.money = 1200;
    make(&mut s, &mut w, key);
    let head = s.snapshot().unwrap().outfit.equipped[&Slot::Head];
    assert!(s.preview(socket(head, 1, Some(key)), &w).is_err());
    run(&mut s, &mut w, socket(head, 2, Some(key)));
    let snap = s.snapshot().unwrap();
    assert_eq!(snap.level(key), 1);
    assert!(snap.native_skills.contains(&90));
    run(&mut s, &mut w, socket(head, 2, None));
    assert!(!s.snapshot().unwrap().native_skills.contains(&90));
    assert_eq!(s.saved().unwrap().decorations[key], 1);
}

#[test]
fn compound_skills_cap_independently_and_refund_a_single_jewel() {
    let (mut s, mut w) = start_with(
        "",
        "{defense: 2, skills: {weakness_exploit: 3}, sockets: {1: 3, 2: 4}}",
    );
    let key = "weakness_exploit_health_boost";
    w.items = [(344, 1), (1204, 2), (561, 2)].into();
    make(&mut s, &mut w, key);
    let head = s.snapshot().unwrap().outfit.equipped[&Slot::Head];
    assert!(s.preview(socket(head, 1, Some(key)), &w).is_err());
    run(&mut s, &mut w, socket(head, 2, Some(key)));
    let snap = s.snapshot().unwrap();
    assert_eq!(snap.level("weakness_exploit"), 3);
    assert_eq!(snap.skills["weakness_exploit"].raw, 4);
    assert_eq!(snap.level("health_boost"), 1);
    assert_eq!(
        (snap.hit_affinity[0].min_zone, snap.hit_affinity[0].bonus),
        (45, 50)
    );
    run(&mut s, &mut w, socket(head, 2, None));
    assert_eq!(s.snapshot().unwrap().level("health_boost"), 0);
    assert_eq!(s.saved().unwrap().decorations[key], 1);
}

#[test]
fn attribute_skills_never_create_attributes_or_duplicate_multipliers() {
    let stats = "{skills: {attack_boost: 9, critical_eye: 7, defense_boost: 7, ice_resistance: 3, non_elemental_boost: 1, ice_attack: 6, poison_attack: 4, fire_attack: 6, handicraft: 3}}";
    let (s, _) = start_with("", stats);
    let bare = s.snapshot().unwrap();
    assert_eq!(bare.stats[&Stat::Attack], 60 + 21 + 3);
    assert_eq!(bare.stats[&Stat::Affinity], 45);
    assert_eq!(bare.stats[&Stat::Defense], 8 * 110 / 100 + 35 + 10);
    assert_eq!(bare.stats[&Stat::Resistance(Element::Ice)], 25);
    assert_eq!(bare.stats[&Stat::Resistance(Element::Dragon)], 5);
    assert!(
        !bare
            .stats
            .keys()
            .any(|s| matches!(s, Stat::Element(_) | Stat::Ailment(_)))
    );
    let (s, _) = start_with(
        r#"
model: {kind: 7, row: 1}
stats: {attack: 100, element: {ice: 0}}
features:
  "melee:sharpness": {level: 3}
"#,
        stats,
    );
    let zero = s.snapshot().unwrap();
    assert_eq!(zero.stats[&Stat::Attack], 100 + 21 + 5);
    assert_eq!(
        zero.stats
            .get(&Stat::Element(Element::Ice))
            .copied()
            .unwrap_or(0),
        0
    );
    let (mut s, _) = start_with(
        r#"
model: {kind: 18, row: 1}
stats: {attack: 200, element: {ice: 23}}
features:
  "melee:sharpness": {level: 11}
  "dual_blades:offhand": {poison: 17}
"#,
        stats,
    );
    let snap = s.snapshot().unwrap();
    assert_eq!(snap.stats[&Stat::Attack], 221);
    assert_eq!(snap.stats[&Stat::Element(Element::Ice)], 37);
    assert_eq!(snap.weapon.offhand.as_ref().unwrap().amount, 23);
    assert_eq!(snap.sharpness_bonus(), 30);
    assert_eq!(snap.weapon.sharpness.unwrap().limit(30), 450);
    let peer = published(&mut s);
    assert_eq!(peer.sharpness_limit, Some(450));
    assert_eq!(
        peer.equipment[&Slot::Weapon].features["dual_blades:offhand"].data["poison"],
        23
    );
    // The peer's single-piece page shows the same two values as our panel.
    let ice = Stat::Element(Element::Ice);
    let item = &peer.equipment[&Slot::Weapon];
    assert_eq!(peer.stats[&ice], 37);
    assert_eq!(item.stats[&ice], 23);
    let weapon = &s.snapshot().unwrap().weapon;
    assert_eq!(peer.piece_offhand(weapon).unwrap().amount, 17);
    assert_eq!(weapon.offhand.as_ref().unwrap().amount, 23);
    assert_eq!(
        s.snapshot().unwrap().weapon_stats[&Stat::Element(Element::Ice)],
        23
    );
}

#[test]
fn native_sharpness_groups_supply_only_the_highest_tier() {
    let (s, _) = start_with("", "{skills: {handicraft: 3}}");
    let mut snap = s.snapshot().unwrap().clone();
    for id in [84, 309, 281, 299] {
        snap.native_skills = [id].into();
        assert_eq!(snap.native_sharpness(), 25);
        assert_eq!(snap.sharpness_bonus() - snap.native_sharpness(), 5);
    }
    for id in [83, 277, 295] {
        snap.native_skills = [id, 281].into();
        assert_eq!(snap.native_sharpness(), 50);
        assert_eq!(snap.sharpness_bonus(), 50);
    }
}

#[test]
fn both_hands_observe_gu_attribute_limits_without_changing_piece_values() {
    let boosts = "{skills: {ice_attack: 6, poison_attack: 4}}";
    for (ice, poison, head, main, off) in [
        (98, 100, boosts, 127, 128),
        (100, 97, boosts, 128, 127),
        (130, 130, "{}", 128, 128),
        (128, 128, "{}", 128, 128),
    ] {
        let (mut s, _) = start_with(
            &format!(
                r#"
model: {{kind: 18, row: 1}}
stats: {{attack: 100, element: {{ice: {ice}}}}}
features:
  "melee:sharpness": {{level: 0}}
  "dual_blades:offhand": {{poison: {poison}}}
"#
            ),
            head,
        );
        let peer = published(&mut s);
        let snap = s.snapshot().unwrap();
        let stat = Stat::Element(Element::Ice);
        assert_eq!(snap.stats[&stat], main);
        assert_eq!(snap.weapon.offhand.as_ref().unwrap().amount, off);
        assert_eq!(peer.stats[&stat], main);
        let piece = &peer.equipment[&Slot::Weapon];
        assert_eq!(piece.features["dual_blades:offhand"].data["poison"], off);
        assert_eq!(piece.stats[&stat], ice);
        assert_eq!(peer.piece_offhand(&snap.weapon).unwrap().amount, poison);
        assert_eq!(peer.base_offhand, (poison != off).then_some(poison));
    }
}

#[test]
fn internal_shell_slots_match_gu_item_ids() {
    use equipment_newtype_core::weapon::bowgun::internal_item_id;

    // 279410 resolves shell IDs from 16280A4, including the out-of-order
    // stone and support rounds. 32 is ordinary ammo and 74 is an empty slot.
    let items = (165..=169)
        .chain(174..=195)
        .chain([164])
        .chain(196..=199)
        .chain(170..=173)
        .chain(200..=204);
    assert!((33..=73).map(internal_item_id).eq(items.map(Some)));
    assert_eq!(internal_item_id(32), None);
    assert_eq!(internal_item_id(74), None);
}

fn published(s: &mut Session) -> EquipmentSnapshot {
    let bytes = EquipmentSnapshot::capture(s).unwrap().encode().unwrap();
    EquipmentSnapshot::decode(&bytes).unwrap()
}

#[test]
fn bows_only_unlock_defined_charges_and_preserve_enhanced_coatings() {
    for fourth in [0, 11] {
        let (mut s, _) = start_with(
            &format!(
                r#"
model: {{kind: 17, row: 1}}
stats: {{attack: 100}}
features:
  "bow:charge": {{arc: 0, levels: 3, shots: [1, 2, 3, {fourth}]}}
  "bow:coating": {{bottles: [1, 0, 1, 0, 1, 2, 0, 0, 0, 0, 1, 1]}}
"#
            ),
            "{skills: {bow_charge_plus: 1, poison_coating: 1, paralysis_coating: 1, sleep_coating: 1, blast_coating: 1}}",
        );
        let WeaponKind::Bow(bow) = s.snapshot().unwrap().weapon.kind else {
            panic!()
        };
        assert_eq!(bow.charges, if fourth == 0 { 3 } else { 4 });
        assert_eq!(bow.coatings, [1, 0, 1, 0, 1, 2, 1, 1, 0, 1, 1, 1]);
        let peer = published(&mut s);
        assert_eq!(
            peer.equipment[&Slot::Weapon].features["bow:charge"].data["levels"],
            bow.charges
        );
    }
}

#[test]
fn ammo_expansion_uses_enabled_magazines_and_internal_elements_block_raw_bonus() {
    for (level, shell, enabled, attack) in [
        (1, 35, 0, 105),
        (2, 48, 0, 100),
        (3, 35, 1, 100),
        (1, 42, 0, 105),
        (1, 43, 0, 100),
        (1, 47, 0, 100),
        (1, 55, 0, 100),
        (1, 56, 0, 105),
        (1, 60, 0, 105),
    ] {
        let (mut s, _) = start_with(
            &format!(
                r#"
model: {{kind: 13, row: 1}}
stats: {{attack: 100}}
features:
  "bowgun:ammo":
    reload_speed: 4
    recoil: 4
    ammo:
      normal_1: {{capacity: 4}}
      shell_1: {{capacity: 5}}
      normal_3: {{capacity: 1}}
      fire: {{capacity: 2, enabled: {enabled}}}
      pierce_1: {{capacity: 99}}
  "bowgun:internal":
    shell: [{shell}, 74, 74, 74, 74]
    carry: [20, 0, 0, 0, 0]
    capacity: [4, 0, 0, 0, 0]
"#
            ),
            &format!("{{skills: {{non_elemental_boost: 1, ammo_up: {level}}}}}"),
        );
        let snap = s.snapshot().unwrap();
        assert_eq!(snap.stats[&Stat::Attack], attack);
        let gun = snap.weapon.bowgun().unwrap();
        let capacity = |i: usize| gun.ammo[i].unwrap().capacity;
        assert_eq!(
            [capacity(0), capacity(1), capacity(2)],
            [5, 5 + u8::from(level >= 2), 1 + u8::from(level >= 3)]
        );
        assert_eq!(capacity(3), 99);
        assert_eq!(capacity(15), 2 + enabled);
        assert_eq!(gun.internal[0].unwrap().capacity, 4);
        let peer = published(&mut s);
        assert_eq!(
            peer.equipment[&Slot::Weapon].features["bowgun:ammo"].data["ammo"]["normal_1"]["capacity"],
            5
        );
    }
}
