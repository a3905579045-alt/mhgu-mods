#![cfg(feature = "compiler")]

use equipment_newtype_core::{pack::Pack, view::tree::EquipmentTree};

#[test]
fn scrolled_lanes_keep_crossing_branches_without_unrelated_links() {
    let pack = Pack::compile_file("../../plugins/equipment-newtype/tests/fixtures/accel-axe.yaml")
        .unwrap();
    let tree = EquipmentTree::build(&pack.definitions, |_| true).unwrap();
    let mut crossing = false;
    for start in 0..=tree.rows.len() {
        for height in [0, 1, 2, 6] {
            let lanes = start..start + height;
            let mut expected = Vec::new();
            for (i, node) in tree.nodes.iter().enumerate() {
                for &child in &node.children {
                    let (a, b) = (node.row, tree.nodes[child].row);
                    if (a.min(b)..=a.max(b)).any(|row| lanes.contains(&row)) {
                        crossing |= !lanes.contains(&a) && !lanes.contains(&b);
                        expected.push((i, child));
                    }
                }
            }
            let mut actual: Vec<_> = tree.links(lanes.clone()).collect();
            actual.sort_unstable();
            expected.sort_unstable();
            assert_eq!(actual, expected, "{lanes:?}");
        }
    }
    assert!(crossing);
}
