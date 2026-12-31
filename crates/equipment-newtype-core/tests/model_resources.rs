use equipment_newtype_core::pack::Pack;

fn pack(slot: &str, model: &str, resources: &str) -> equipment_newtype_core::Result<Pack> {
    Pack::compile(
        format!(
            r#"
manifest: {{namespace: visuals, version: 1}}
definitions:
  groups: {{demo: {{name: Demo}}}}
  equipment:
    direct:
      group: demo
      slot: {slot}
      name: Direct
      model: {{{model}}}
      resources: {{{resources}}}
"#
        )
        .as_bytes(),
    )
}

#[test]
fn direct_assets_survive_ntc_but_process_handles_do_not() {
    for (slot, model, extra) in [
        ("weapon", "kind: 7, row: 1", ""),
        (
            "weapon",
            "kind: 17, row: 62000, registered: true",
            r", offhand_model: custom\other",
        ),
        (
            "head",
            "kind: 1, row: 1",
            r", chain: custom\cloth, female_model: custom\helm_f, female_chain: custom\cloth_f",
        ),
    ] {
        let mut p = pack(
            slot,
            model,
            &format!(r"archive: arc\custom, model: custom\piece{extra}"),
        )
        .unwrap();
        let before = p.clone();
        p.definitions
            .equipment
            .get_mut("direct")
            .unwrap()
            .model
            .as_mut()
            .unwrap()
            .resource = 234;
        assert_eq!(Pack::read(&p.encode().unwrap()).unwrap(), before);
    }
}

#[test]
fn reject_unsafe_paths_and_wrong_parts() {
    for (slot, model, paths) in [
        (
            "weapon",
            "kind: 7, row: 1, effects: false",
            r"archive: arc\pack, model: x",
        ),
        (
            "head",
            "kind: 2, row: 1",
            r"archive: arc\pack, model: player\x",
        ),
        (
            "charm",
            "kind: 6, row: 1",
            r"archive: arc\pack, model: charm",
        ),
        (
            "head",
            "kind: 1, row: 1",
            r"archive: arc\pack, model: x, offhand_model: y",
        ),
        (
            "weapon",
            "kind: 20, row: 1",
            r"archive: arc\pack, model: x, offhand_model: bug",
        ),
        (
            "weapon",
            "kind: 7, row: 1",
            r"archive: arc\pack, model: x, chain: y",
        ),
        (
            "weapon",
            "kind: 7, row: 1",
            r"archive: arc\..\foreign, model: x",
        ),
        (
            "weapon",
            "kind: 7, row: 1",
            r"archive: arc\demo, model: x.mod",
        ),
        ("weapon", "kind: 7, row: 1", r"archive: arc\demo, model: ''"),
        (
            "weapon",
            "kind: 7, row: 1",
            r"archive: arc\demo, model: x, unknown: 1",
        ),
    ] {
        assert!(pack(slot, model, paths).is_err(), "{paths}");
    }
}
