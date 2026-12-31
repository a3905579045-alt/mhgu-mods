use super::*;
use equipment_newtype_api::feature::{Dispatch, Model};
use serde_json::{from_value, json};

fn fixture() -> (Catalog, Instance) {
    let catalog = from_value(json!({
        "templates":{"test:a":{"fields":{"note":{"type":"string","operations":["SetString"]}}}},
        "equipment":{"cap":{"name":"头盔","slot":"head","group":"armor","features":{"test:a":{"note":""}}}}
    })).unwrap();
    let item = from_value(json!({"id":42,"equipment":"cap"})).unwrap();
    (catalog, item)
}

struct Record;

impl ui::Action for Record {
    type Msg = Option<String>;
    const VALUE: &'static str = "name";

    fn view(model: &Model<'_>, ui: &mut ui::Ui<Self::Msg>) {
        if ui.confirm {
            ui.send(None);
        } else {
            ui.text_input("名称", model.get("name").unwrap_or_default())
                .max_length(12)
                .on_submit(Some);
        }
    }

    fn update(_: &Model<'_>, msg: Self::Msg) -> ui::Effect {
        ui::Effect::SetString("name", msg)
    }
}

#[test]
fn actions_capture_a_snapshot_and_only_return_requests() {
    let (catalog, mut item) = fixture();
    let mut ext = Extensions::default();
    let action = ui::action::<Record>(9, c"记录");
    let def = catalog.definition(&item).unwrap();
    assert!(ext.register("test:b", &[action]));
    assert!(ext.actions(def, item.id).next().is_none());
    assert!(!ext.register("test:a", &[]));
    assert!(!ext.register("test:a", &[action, action]));
    assert!(!ext.register("test:a", &[ui::action::<Record>(0, c"记录")]));
    assert!(!ext.0.contains_key("test:a"));
    assert!(ext.register("test:a", &[action]));
    let reset = ui::action::<Record>(5, c"重置");
    assert!(!ext.register("test:a", &[reset, action]));
    assert!(ext.register("test:a", &[reset]));
    let mut rows: Vec<_> = ext.actions(def, item.id).collect();
    assert_eq!(
        rows.iter()
            .map(|(label, a)| (*label, a.id))
            .collect::<Vec<_>>(),
        [("重置", 5), ("记录", 9)]
    );
    let (_, target) = rows.pop().unwrap();
    let page = ext.open(&catalog, &item, target.clone()).unwrap();
    item.id += 1;
    assert!(ext.open(&catalog, &item, target).is_err());
    item.id -= 1;
    assert!(item.set_text("test:a.name", Stat::Name, Some("新名称".into())));
    let draw = |a, x, input| unsafe { page.draw(3, a, x, input) };

    assert!(
        matches!(draw(false,true,None),Some(Ok(Response::Keyboard(title,initial,12))) if title.as_c_str()==c"名称" && initial=="头盔")
    );
    assert!(matches!(
        draw(true, false, None),
        Some(Ok(Response::Commit(Command::SetString { value: None, .. })))
    ));
    let Some(Ok(Response::Commit(Command::SetString {
        item: 42,
        group,
        stat: Stat::Name,
        value: Some(name),
    }))) = draw(false, false, Some("旅行"))
    else {
        panic!()
    };
    assert_eq!(group, "test:a.name");
    assert_eq!(name, "旅行");
    assert_eq!(catalog.name(&item), "新名称");
}

#[test]
fn invalid_or_multiple_requests_never_commit() {
    extern "C" fn invalid(_: &Model<'_>, _: &ui::Frame<'_>, out: &mut Dispatch<'_>) {
        out.set_string("name", None);
        out.set_string("name", Some("重复"));
    }
    struct Invalid;
    impl ui::Action for Invalid {
        type Msg = ();
        fn view(_: &Model<'_>, ui: &mut ui::Ui<()>) {
            ui.send(());
        }
        fn update(_: &Model<'_>, _: ()) -> ui::Effect {
            ui::Effect::SetString("base.name", Some("只读".into()))
        }
    }
    let (catalog, item) = fixture();
    let mut ext = Extensions::default();
    let mut duplicate = ui::action::<Invalid>(2, c"重复");
    if let Hook::Action { render, .. } = &mut duplicate {
        *render = invalid;
    }
    assert!(ext.register("test:a", &[ui::action::<Invalid>(1, c"操作"), duplicate]));
    for (_, action) in ext.actions(catalog.definition(&item).unwrap(), item.id) {
        let page = ext.open(&catalog, &item, action).unwrap();
        assert!(matches!(
            unsafe { page.draw(4, false, false, None) },
            Some(Err(_))
        ));
    }
}

#[test]
fn crafting_checks_writes_and_coexists_with_legacy_drawing() {
    extern "C" fn craft(_: &Model<'_>, out: &mut Dispatch<'_>) {
        out.set_string("feature.note", Some("初始"))
    }
    extern "C" fn invalid(_: &Model<'_>, out: &mut Dispatch<'_>) {
        out.set_string("feature.undeclared", Some("unknown"))
    }
    extern "C" fn draw(_: &mut panel::Region<'_>) {}
    let (catalog, mut item) = fixture();
    let mut ext = Extensions::default();
    assert!(ext.register_panel("test:a", panel::PAGE, "状态", draw));
    assert!(ext.register("test:a", &[Hook::Crafted(craft)]));
    assert!(!ext.register(
        "test:a",
        &[ui::action::<Record>(1, c"记录"), Hook::Crafted(invalid)]
    ));
    ext.on_craft(&catalog, &mut item);
    assert!(
        ext.actions(catalog.definition(&item).unwrap(), item.id)
            .next()
            .is_none()
    );
    assert_eq!(
        item.text(&stat("test:a", "feature.note").unwrap()),
        Some("初始")
    );
    assert_eq!(catalog.name(&item), "头盔");
    let p = catalog.panel(&item).unwrap();
    let (drawing, feature) = ext.panels(&p.features, panel::PAGE).next().unwrap();
    assert_eq!(feature.data["note"], "初始");
    assert_eq!(drawing.title, "状态");
    assert!(std::ptr::fn_addr_eq(drawing.draw, draw as Draw));
    let mut broken = Extensions::default();
    assert!(broken.register("test:a", &[Hook::Crafted(invalid)]));
    let old = item.clone();
    broken.on_craft(&catalog, &mut item);
    assert_eq!(old, item);
}

#[test]
fn attribute_keys_are_scoped_to_the_current_feature() {
    assert_eq!(stat("demo:a", "model"), Some(Stat::Model));
    assert_eq!(stat("demo:a", "name"), Some(Stat::Name));
    assert_eq!(
        stat("demo:a", "feature.name"),
        Some(Stat::Feature(FeatureStatKey {
            feature: "demo:a".into(),
            path: vec!["name".into()],
        }))
    );
    for key in [
        "base.name",
        "",
        "attack",
        "Name",
        "feature.",
        "feature..name",
        "other:key.note",
    ] {
        assert!(stat("demo:a", key).is_none());
    }
}

#[test]
fn dispatched_edits_do_not_change_the_read_model() {
    let fields = Table::from([("name".into(), "原名".into())]);
    let models = ["test:one", "test:two"];
    let mut changes = Vec::new();
    feature::dispatch(
        42,
        |query| read(&fields, &models, query),
        |output| {
            let Output::Write(key, value) = output else {
                panic!("unexpected UI output")
            };
            changes.push((key.get().unwrap().to_owned(), value.get().map(String::from)));
        },
        |model, out| {
            assert_eq!(model.id, 42);
            out.set_string("name", Some("新名"));
            out.set_string("model", model.options("model").nth(1));
            assert_eq!(model.get("name"), Some("原名"));
            assert_eq!(model.get("model"), None);
            assert!(model.options("model").eq(models));
        },
    );
    assert_eq!(
        changes,
        [
            ("name".into(), Some("新名".into())),
            ("model".into(), Some("test:two".into()))
        ]
    );
}

#[test]
fn menu_and_customization_are_separate_and_badges_follow_the_instance() {
    let (catalog, mut item) = fixture();
    let def = catalog.definition(&item).unwrap();
    let mut ext = Extensions::default();
    let edit = ui::augment::<Record>(2, c"改名");
    assert!(ext.register("test:a", &[ui::action::<Record>(1, c"查看"), edit]));
    assert!(ext.has_augments(def));
    assert!(
        ext.actions(def, item.id)
            .map(|(label, _)| label)
            .eq(["查看"])
    );
    for name in ["头盔", "旅行"] {
        let panel = catalog.panel(&item).unwrap();
        let (label, value, action) = ext.augments(def, &item, &panel).next().unwrap();
        assert_eq!((label, value, action.item), ("改名", name, 42));
        let page = ext.open(&catalog, &item, action).unwrap();
        assert!(
            matches!(unsafe {page.draw(1,false,false,None)},Some(Ok(Response::Keyboard(_, initial,12))) if initial == name)
        );
        assert!(item.set_text("test:a.name", Stat::Name, Some("旅行".into())));
    }
}

#[test]
fn customization_badge_reads_resolved_feature_values() {
    struct Note;
    impl ui::Action for Note {
        type Msg = ();
        const VALUE: &'static str = "feature.note";
        fn view(_: &Model<'_>, _: &mut ui::Ui<()>) {}
        fn update(_: &Model<'_>, _: ()) -> ui::Effect {
            ui::Effect::Close
        }
    }
    use ui::Action as _;
    let (catalog, mut item) = fixture();
    let mut ext = Extensions::default();
    assert!(ext.register("test:a", &[ui::augment::<Note>(1, c"备注")]));
    assert!(item.set_text(
        "test:a.feature.note",
        stat("test:a", Note::VALUE).unwrap(),
        Some("试作".into())
    ));
    let panel = catalog.panel(&item).unwrap();
    let def = catalog.definition(&item).unwrap();
    assert!(ext.actions(def, item.id).next().is_none());
    let (_, value, _) = ext.augments(def, &item, &panel).next().unwrap();
    assert_eq!(value, "试作");
}
