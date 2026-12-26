use equipment_newtype_core::{
    character::{Instance, Slot},
    content::Catalog,
    pack::Pack,
    stat::{Ailment, Element, FeatureStatKey, Modifier, Operation, Stat},
};
use serde_json::{Value, json};

#[test]
fn equipment_and_jewels_share_structured_stats_in_v1() {
    let weapon = json!({
        "attack": 180, "affinity": 0, "element": {"ice": 20},
        "skills": {"guard": 1}, "sockets": {"1": 1, "3": 4}
    });
    let jewel = json!({
        "defense": 3, "ailment": {"poison": 8}, "resistances": {"fire": 3, "ice": -2},
        "skills": {"guard": 2}
    });
    let source = json!({
        "manifest": {"namespace": "test", "version": 1},
        "definitions": {
            "groups": {"g": {"name": "G"}},
            "equipment": {"blade": {"group": "g", "name": "Blade", "slot": "weapon", "stats": weapon}},
            "decorations": {"gem": {"level": 1, "category": "combat", "stats": jewel}},
            "skills": {"guard": {"cap": 3}}
        }
    });
    let pack = Pack::compile(&serde_json::to_vec(&source).unwrap()).unwrap();
    let bytes = pack.encode().unwrap();
    assert_eq!(&bytes[..4], b"NTC\x01");
    let loaded = Pack::read(&bytes).unwrap();
    assert_eq!(loaded, pack);
    let defs = loaded.definitions;
    let blade = &defs.equipment["blade"];
    assert_eq!(blade.stats[&Stat::Element(Element::Ice)], 20);
    assert_eq!(blade.stats[&Stat::SocketLevel(3)], 4);
    let gem = &defs.decorations["gem"];
    assert_eq!(gem.stats[&Stat::Ailment(Ailment::Poison)], 8);
    assert_eq!(gem.stats[&Stat::Resistance(Element::Ice)], -2);
    assert_eq!(gem.stats[&Stat::Skill("guard".into())], 2);
    let data = serde_json::to_value(&defs).unwrap();
    assert_eq!(data["equipment"]["blade"]["stats"], weapon);
    assert_eq!(data["decorations"]["gem"]["stats"], jewel);
    assert!(data["equipment"]["blade"].get("socket_rules").is_none());
    assert_eq!(
        Catalog::from_json(&serde_json::to_vec(&data).unwrap()).unwrap(),
        defs
    );
}

#[test]
fn modifier_targets_roundtrip_in_content_and_saved_instances() {
    let targets = [
        (Stat::Attack, json!("attack")),
        (Stat::Element(Element::Ice), json!({"element": "ice"})),
        (Stat::Ailment(Ailment::Poison), json!({"ailment": "poison"})),
        (
            Stat::Resistance(Element::Fire),
            json!({"resistance": "fire"}),
        ),
        (Stat::Skill("guard".into()), json!({"skill": "guard"})),
        (Stat::SocketLevel(2), json!({"socket": 2})),
        (
            Stat::Feature(FeatureStatKey {
                feature: "dual_blades:offhand".into(),
                path: vec!["poison".into()],
            }),
            json!({"feature": "dual_blades:offhand", "path": ["poison"]}),
        ),
    ];
    for (stat, target) in targets {
        let data = json!({"stat": target, "operations": [{"op": "Add", "value": 1}]});
        let modifier = Modifier {
            stat,
            operations: vec![Operation::Add(1)],
        };
        let bytes = serde_cbor::to_vec(&modifier).unwrap();
        let mut item = Instance::new(1, "blade", Slot::Weapon);
        item.modifiers.push(serde_cbor::from_slice(&bytes).unwrap());
        let saved = serde_json::to_value(&item).unwrap();
        assert_eq!(saved["modifiers"][0], data);
        assert_eq!(serde_json::from_value::<Instance>(saved).unwrap(), item);
    }
}

#[test]
fn invalid_base_attributes_fail_at_compile_time() {
    for stats in [
        json!([30]),
        json!({"attack": null}),
        json!({"damage": 30}),
        json!({"element": {"ice": 20, "fire": 15}}),
        json!({"element": {"ice": 20}, "ailment": {"sleep": 10}}),
        json!({"ailment": {"ice": 20}}),
        json!({"resistances": {"poison": 3}}),
        json!({"sockets": {"0": 1}}),
        json!({"sockets": {"01": 1}}),
        json!({"sockets": {"1": 0}}),
        json!({"sockets": {"1": 5}}),
    ] {
        let source = json!({
            "groups": {"g": {"name": "G"}},
            "equipment": {"w": {"group": "g", "name": "W", "slot": "weapon", "stats": stats}}
        });
        assert!(
            Catalog::from_json(&serde_json::to_vec(&source).unwrap()).is_err(),
            "{stats}"
        );
    }
}

#[test]
fn socket_limits_apply_after_growth_and_tuning_without_renumbering() {
    let mut source = json!({
        "groups": {"g": {"name": "G"}},
        "equipment": {"head": {
            "slot": "head", "group": "g", "name": "Head",
            "stats": {"sockets": {"1": 1, "2": 3}},
            "armor_growth": [[{"stat": {"socket": 2}, "operations": [{"op": "Add", "value": 1}]}]],
            "socket_rules": {"3": {}, "4": {"max": 2, "categories": ["combat"]}}
        }},
        "decorations": {"gem": {"level": 1, "category": "utility", "stats": {}}}
    });
    let read = |v: &Value| Catalog::from_json(&serde_json::to_vec(v).unwrap());
    let catalog = read(&source).unwrap();
    let mut item = Instance::new(1, "head", Slot::Head);
    item.armor_level = Some(2);
    let change = |id, op| Modifier {
        stat: Stat::SocketLevel(id),
        operations: vec![op],
    };
    item.modifiers = vec![
        change(1, Operation::Remove),
        change(3, Operation::Override(4)),
        change(4, Operation::Override(2)),
    ];
    let panel = catalog.panel(&item).unwrap();
    assert_eq!(
        [1, 2, 3, 4].map(|id| panel.socket(id)),
        [None, Some(4), Some(4), Some(2)]
    );
    assert!(catalog.fits(&item, &panel, 3, "gem").unwrap());
    assert!(!catalog.fits(&item, &panel, 4, "gem").unwrap());
    item.modifiers.clear();
    for (id, op) in [
        (2, Operation::Add(1)),
        (3, Operation::Override(5)),
        (4, Operation::Override(3)),
        (5, Operation::Override(1)),
    ] {
        item.tuning.insert("upgrade".into(), vec![change(id, op)]);
        assert!(catalog.panel(&item).is_err(), "{id}: {op:?}");
    }
    source["equipment"]["head"]["stats"]["sockets"]["2"] = json!(4);
    assert!(read(&source).is_err());
}
