//! Replay monster observations on the host without a GU actor or an equipment save.
use super::*;
use crate::series::{Fx, Player};

const A: MonsterSpawn = MonsterSpawn {
    kind: 57,
    set_id: 1,
    revision: 0,
};
const B: MonsterSpawn = MonsterSpawn { set_id: 2, ..A };

#[test]
fn flashes_only_on_new_layers() {
    let mut state = Targets::default();
    let mut fx = Player::default();
    let mut stages = Stages::default();
    for stage in [0, 1, 1] {
        stages.stagger[0] = stage;
        state.begin_frame();
        state
            .observe(A, Some(1), Some(stages), stage > 0, true)
            .present(&mut fx);
    }
    assert_eq!(fx.plays, [Fx::Gilt, Fx::Glare(1)]);
}

fn breaks(state: &mut Targets, area: Option<u8>, head: u8, tail: u8) -> (u16, u8) {
    state.begin_frame();
    let mut stages = Stages::default();
    stages.stagger[0] = head;
    stages.cut[7] = tail;
    let event = state.observe(A, area, Some(stages), false, false);
    (event.drops, event.gilt)
}

#[test]
fn every_stage_requests_a_drop_even_after_three_stacks() {
    let mut state = Targets::default();
    let here = Some(3);
    assert_eq!(breaks(&mut state, here, 1, 0), (0, 0));
    assert_eq!(breaks(&mut state, here, 2, 0), (1, 1));
    // A teammate can break several stages between snapshots, without detection.
    assert_eq!(breaks(&mut state, here, 4, 1), (3, 2));
    assert_eq!(breaks(&mut state, here, 4, 1), (0, 0));
    assert_eq!(breaks(&mut state, here, 5, 2), (2, 0));
    assert_eq!(state.stacks(), 3);
}

#[test]
fn stagger_and_cut_on_one_part_keep_independent_maxima() {
    let mut state = Targets::default();
    let mut observe = |area, stagger, cut| {
        let mut stages = Stages::default();
        stages.stagger[2] = stagger;
        stages.cut[2] = cut;
        state.begin_frame();
        let changes = state.observe(A, area, Some(stages), false, false);
        (changes.drops, changes.gilt)
    };
    let here = Some(2);
    assert_eq!(observe(here, 1, 0), (0, 0));
    assert_eq!(observe(here, 2, 1), (2, 2));
    assert_eq!(observe(here, 1, 2), (1, 1));
    assert_eq!(observe(here, 2, 1), (0, 0));
    assert_eq!(observe(None, 3, 2), (0, 0));
    assert_eq!(observe(here, 2, 1), (0, 0));
    assert_eq!(observe(here, 3, 2), (0, 0));
    assert_eq!(observe(here, 4, 2), (1, 0));
}

#[test]
fn zoning_unloading_and_stale_part_data_do_not_award_old_breaks() {
    let mut state = Targets::default();
    assert_eq!(breaks(&mut state, Some(3), 0, 0), (0, 0));
    assert_eq!(breaks(&mut state, Some(3), 1, 0), (1, 1));
    assert_eq!(breaks(&mut state, None, 2, 0), (0, 0));
    assert_eq!(breaks(&mut state, Some(3), 3, 0), (0, 0));
    assert_eq!(breaks(&mut state, Some(4), 4, 0), (0, 0));
    state.begin_frame(); // the spawn disappeared from the roster
    assert_eq!(breaks(&mut state, Some(4), 5, 0), (0, 0));
    assert_eq!(breaks(&mut state, Some(4), 2, 0), (0, 0));
    assert_eq!(breaks(&mut state, Some(4), 5, 1), (1, 1));
    assert_eq!(state.stacks(), 2);
}

#[test]
fn roster_reordering_does_not_mix_parts_or_repeat_stages() {
    let mut state = Targets::default();
    let mut stages = Stages::default();
    state.begin_frame();
    state.observe(A, Some(2), Some(stages), false, false);
    stages.cut[3] = 1;
    state.observe(B, Some(2), Some(stages), false, false);
    state.begin_frame();
    assert_eq!(
        state.observe(B, Some(2), Some(stages), false, false).drops,
        0
    );
    assert_eq!(
        state.observe(A, Some(2), Some(stages), false, false).drops,
        1
    );
    let replacement = MonsterSpawn { revision: 1, ..A };
    assert_eq!(
        state
            .observe(replacement, Some(2), Some(stages), false, false)
            .drops,
        0
    );
    assert_eq!(state.stacks(), 1);
}

#[test]
fn rage_needs_a_local_encounter_and_rearms_only_after_calm() {
    let mut state = Targets::default();
    let mut sight = |area, enraged, detected| {
        state.begin_frame();
        state.observe(A, area, None, enraged, detected).glare
    };
    assert_eq!(sight(None, true, true), None);
    assert_eq!(sight(Some(2), true, false), None);
    assert_eq!(sight(Some(2), true, true), Some(1));
    assert_eq!(sight(Some(2), true, false), None);
    assert_eq!(sight(None, true, true), None);
    assert_eq!(sight(Some(4), true, true), None);
    assert_eq!(sight(Some(4), false, true), None);
    assert_eq!(sight(Some(4), true, true), Some(2));
    assert_eq!(sight(None, false, false), None);
    assert_eq!(sight(Some(4), true, true), Some(3));
    assert_eq!(sight(Some(4), false, true), None);
    assert_eq!(sight(Some(4), true, true), None);
    assert_eq!(state.anger(A), 3);
    assert_eq!(state.stacks(), 0);
}

#[test]
fn rage_survives_absence_and_is_scoped_to_each_spawn() {
    let mut state = Targets::default();
    let replacement = MonsterSpawn { revision: 1, ..A };
    let other_kind = MonsterSpawn { kind: 0x439, ..A };
    state.begin_frame();
    assert_eq!(state.observe(A, Some(2), None, true, true).glare, Some(1));
    state.begin_frame();
    assert_eq!(state.observe(B, Some(2), None, true, true).glare, Some(1));
    assert_eq!(state.anger(replacement), 0);
    assert_eq!(state.anger(other_kind), 0);
    state.begin_frame();
    assert_eq!(state.observe(A, Some(2), None, true, true).glare, None);
    state.observe(B, Some(2), None, false, true);
    assert_eq!(state.anger(B), 1);
    state.begin_frame();
    assert_eq!(state.observe(B, Some(2), None, true, true).glare, Some(2));
    assert_eq!(state.anger(A), 1);
    assert_eq!(
        state.observe(replacement, Some(2), None, true, true).glare,
        Some(1)
    );
}

#[test]
fn unassigned_spawns_and_small_monsters_never_count() {
    let mut state = Targets::default();
    for spawn in [
        MonsterSpawn {
            set_id: u16::MAX,
            ..A
        },
        MonsterSpawn { kind: 0x1003, ..A },
    ] {
        let mut stages = Stages::default();
        for stage in 0..=2 {
            state.begin_frame();
            stages.stagger[0] = stage;
            let changes = state.observe(spawn, Some(2), Some(stages), true, true);
            assert_eq!((changes.drops, changes.gilt, changes.glare), (0, 0, None));
        }
        assert_eq!(state.anger(spawn), 0);
    }
    assert_eq!(state.stacks(), 0);
}
