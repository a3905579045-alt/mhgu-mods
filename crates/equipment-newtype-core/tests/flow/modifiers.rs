use super::*;
use equipment_newtype_core::{feature::FeatureDefinition, stat::FeatureStatKey};
use serde_json::json;

const FEATURE: &str = "test:text";

fn text_catalog() -> Arc<Catalog> {
    let mut c = catalog();
    let template = serde_json::from_value(json!({"fields": {
        "note": {"type":"string", "default":"", "operations":["SetString"]},
        "absent": {"type":"string", "operations":["SetString"]},
        "locked": {"type":"string", "default":""},
        "count": {"type":"int", "default":0, "operations":["SetString"]},
        "mode": {"type":"enum", "values":["plain","small"], "default":"plain",
                 "operations":["SetString"]}
    }}))
    .unwrap();
    c.templates.insert(FEATURE.into(), template);
    let mut feature = FeatureDefinition::new(json!({}));
    feature
        .bind(
            &["mode"],
            1,
            vec![Modifier {
                stat: Stat::SocketLevel(1),
                operations: vec![Operation::Remove],
            }],
        )
        .unwrap();
    let sword = c.equipment.get_mut("rathalos_great_sword").unwrap();
    sword.features.insert(FEATURE.into(), feature);
    c.validate().unwrap();
    Arc::new(c)
}

fn field(key: &str) -> Stat {
    Stat::Feature(FeatureStatKey {
        feature: FEATURE.into(),
        path: vec![key.into()],
    })
}

fn edit(item: u64, group: &str, stat: Stat, value: Option<&str>) -> Command {
    SetString {
        item,
        group: group.into(),
        stat,
        value: value.map(Into::into),
    }
}

#[test]
fn only_a_successful_purchase_initializes_the_new_instance() {
    let c = text_catalog();
    let mut s = Session::open(c.clone(), 123456, None).unwrap();
    let mut w = Gu::new();
    s.set_place(Place::Village);
    run(&mut s, &mut w, Switch(System::Newtype));
    let craft = || smith("make_rathalos_great_sword", None);
    let preview = s.preview(craft(), &w).unwrap();
    let id = preview.item().unwrap().0;
    assert!(s.fitting_snapshot(&preview, &w).is_ok());
    s.cancel();
    assert!(s.confirm(&preview, &mut w).is_err());
    w.fail = Some("debit");
    let preview = s.preview(craft(), &w).unwrap();
    assert!(s.confirm(&preview, &mut w).is_err());
    assert_eq!(w.crafts, 0);
    w.fail = None;
    let preview = s.preview(craft(), &w).unwrap();
    s.confirm(&preview, &mut w).unwrap();
    assert!(s.confirm(&preview, &mut w).is_err());
    assert_eq!(preview.edited(id).unwrap().text(&Stat::Name), None);
    let original = preview.item().unwrap().1;
    let paid = s.panel(id).unwrap();
    assert_eq!(paid.name.as_deref(), Some("paid-1"));
    assert_eq!(paid.model.as_deref(), Some("starter_blade"));
    assert_eq!(paid.stats, original.stats);
    assert_eq!(paid.weapon, original.weapon);
    assert_eq!(paid.features, original.features);
    assert_eq!(c.name(&s.saved().unwrap().instances[&id]), "paid-1");
    assert_eq!(c.equipment_name("missing"), "missing");
    run(
        &mut s,
        &mut w,
        smith("derive_starter_blade_rathalos_great_sword", Some(1)),
    );
    assert_eq!(s.saved().unwrap().instances[&1].text(&Stat::Name), None);
    make(&mut s, &mut w, "guard");
    assert_eq!(w.crafts, 1);
}

#[test]
fn text_edits_validate_stored_items_and_refund_jewels_on_confirmation() {
    let c = text_catalog();
    let mut s = Session::open(c.clone(), 123456, None).unwrap();
    let mut w = Gu::new();
    s.set_place(Place::Village);
    run(&mut s, &mut w, Switch(System::Newtype));
    let id = make(&mut s, &mut w, "rathalos_great_sword");
    for value in [None, Some("bad")] {
        assert!(
            s.preview(edit(1, "other", field("note"), value), &w)
                .is_err()
        );
        for key in ["", "missing", "absent", "locked", "count", "note.child"] {
            assert!(
                s.preview(edit(id, "other", field(key), value), &w).is_err(),
                "{key}"
            );
        }
    }
    assert!(
        s.preview(edit(id, "mode", field("mode"), Some("bad")), &w)
            .is_err()
    );
    run(&mut s, &mut w, edit(id, "title", Stat::Name, Some("月隐")));
    run(
        &mut s,
        &mut w,
        edit(id, "memo", field("note"), Some("测试")),
    );
    make(&mut s, &mut w, "guard");
    run(&mut s, &mut w, socket(id, 1, Some("guard")));
    let preview = s
        .preview(edit(id, "mode", field("mode"), Some("small")), &w)
        .unwrap();
    assert_eq!(preview.returned(), &[(id, 1, "guard".into())]);
    assert_eq!(preview.item().unwrap().1.socket(1), None);
    assert_eq!(s.panel(id).unwrap().socket(1), Some(4));
    s.confirm(&preview, &mut w).unwrap();
    assert_eq!(s.saved().unwrap().decorations["guard"], 1);
    run(&mut s, &mut w, Equip(id));
    let file = save::encode(s.saved().unwrap()).unwrap();
    let mut s = Session::open(
        c.clone(),
        123456,
        Some(save::decode(&file, 123456).unwrap()),
    )
    .unwrap();
    s.set_place(Place::Village);
    assert_eq!(s.panel(id).unwrap().name.as_deref(), Some("月隐"));
    assert_eq!(
        s.snapshot().unwrap().weapon_features[FEATURE].data["note"],
        "测试"
    );
    run(&mut s, &mut w, edit(id, "title", Stat::Name, None));
    run(&mut s, &mut w, edit(id, "memo", field("note"), None));
    let item = &s.saved().unwrap().instances[&id];
    assert_eq!(c.name(item), c.equipment_name(&item.equipment));
    assert_eq!(item.text(&Stat::Name), None);
    assert_eq!(item.text(&Stat::Model), Some("starter_blade"));
    assert_eq!(item.text(&field("mode")), Some("small"));
    assert_eq!(
        s.snapshot().unwrap().weapon_features[FEATURE].data["note"],
        ""
    );
    run(&mut s, &mut w, edit(id, "look", Stat::Model, None));
    assert!(s.panel(id).unwrap().model.is_none());
    assert_eq!(w.crafts, 1);
}

#[test]
fn name_and_model_are_single_assignments_and_never_numeric() {
    let c = catalog();
    let mut item = Instance::new(1, "starter_blade", Slot::Weapon);
    for (stat, value) in [
        (Stat::Name, "星".repeat(12)),
        (Stat::Model, "rathalos_great_sword".into()),
    ] {
        let change = Modifier {
            stat,
            operations: vec![Operation::SetString(value)],
        };
        item.modifiers.insert("a".into(), vec![change.clone()]);
        assert!(c.panel(&item).is_ok());
        item.modifiers.insert("b".into(), vec![change.clone()]);
        assert!(c.panel(&item).is_err());
        item.modifiers.remove("b");
        let mut bad = change;
        bad.operations.push(Operation::Add(1));
        item.modifiers.insert("a".into(), vec![bad]);
        assert!(c.panel(&item).is_err());
        item.modifiers.get_mut("a").unwrap()[0].operations.remove(0);
        assert!(c.panel(&item).is_err());
    }
    for bad in ["", "  ", "\n", "名\0字", "12345678901🌙"] {
        let mut item = Instance::new(1, "starter_blade", Slot::Weapon);
        assert!(!item.set_text("title", Stat::Name, Some(bad.into())));
        item.modifiers.insert(
            "title".into(),
            vec![Modifier {
                stat: Stat::Name,
                operations: vec![Operation::SetString(bad.into())],
            }],
        );
        assert!(c.panel(&item).is_err(), "{bad:?}");
    }
}

#[test]
fn instance_model_requires_a_visible_same_kind_definition() {
    let mut c = catalog();
    let base = c.equipment["starter_blade"].clone();
    for key in ["hidden", "other_kind", "registered", "no_model"] {
        let mut look = base.clone();
        let model = look.model.as_mut().unwrap();
        match key {
            "hidden" => model.resource = u16::MAX,
            "other_kind" => model.kind += 1,
            "registered" => model.registered = true,
            _ => look.model = None,
        }
        c.equipment.insert(key.into(), look);
    }
    let mut s = Session::open(Arc::new(c), 123456, None).unwrap();
    let mut w = Gu::new();
    s.set_place(Place::Village);
    run(&mut s, &mut w, Switch(System::Newtype));
    let model = |key| edit(1, "look", Stat::Model, key);
    for key in [
        "",
        "missing",
        "starter_head",
        "hidden",
        "other_kind",
        "registered",
        "no_model",
    ] {
        assert!(s.preview(model(Some(key)), &w).is_err(), "{key}");
    }
    let original = s.snapshot().unwrap().clone();
    run(&mut s, &mut w, model(Some("rathalos_great_sword")));
    let shown = s.snapshot().unwrap();
    assert_eq!(shown.models[&Slot::Weapon].row, 27);
    assert_eq!(shown.equipment_models, original.equipment_models);
    assert_eq!(shown.stats, original.stats);
    let manual = |definition| WeaponAppearance {
        item: 1,
        definition,
    };
    run(&mut s, &mut w, manual(Some("starter_blade".into())));
    assert_eq!(s.snapshot().unwrap().models, original.models);
    run(&mut s, &mut w, manual(None));
    assert_eq!(s.snapshot().unwrap().models[&Slot::Weapon].row, 27);
    run(&mut s, &mut w, model(None));
    assert_eq!(s.snapshot(), Some(&original));
}

#[test]
fn a_matching_group_name_is_not_permission_to_change_its_contents() {
    let (mut s, mut w) = (start(None), Gu::new());
    run(&mut s, &mut w, Switch(System::Newtype));
    let id = make(&mut s, &mut w, "rathalos_great_sword");
    let mut save = s.saved().unwrap().clone();
    let item = save.instances.get_mut(&id).unwrap();
    item.modifiers.insert(
        "other".into(),
        vec![Modifier {
            stat: Stat::Defense,
            operations: vec![Operation::Add(3)],
        }],
    );
    assert!(item.set_text("title", Stat::Name, Some("原名".into())));
    item.modifiers.get_mut("other").unwrap().push(Modifier {
        stat: field("note"),
        operations: vec![Operation::SetString("保留".into())],
    });
    let mut s = Session::open(text_catalog(), 123456, Some(save.clone())).unwrap();
    s.set_place(Place::Village);
    for value in [None, Some("月隐")] {
        for (group, stat) in [
            ("other", field("note")),
            ("other", Stat::Defense),
            ("title", field("mode")),
            ("another", Stat::Name),
            ("", Stat::Model),
            ("  ", Stat::Name),
            (AFFIXES, Stat::Model),
            ("attack", Stat::Attack),
        ] {
            assert!(s.preview(edit(id, group, stat.clone(), value), &w).is_err());
            let mut item = save.instances[&id].clone();
            assert!(!item.set_text(group, stat, value.map(Into::into)));
            assert_eq!(item, save.instances[&id]);
        }
    }
    assert_eq!(s.saved(), Some(&save));
}
