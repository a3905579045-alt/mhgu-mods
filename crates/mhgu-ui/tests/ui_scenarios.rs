use mhgu_ui::{
    Action, CellChange, CellValue, ColumnSpec, CommandResolution, CompareDirection, ConfirmChoice,
    ConfirmModal, Event, MISSING_DISPLAY, Modal, NoticeModal, PageInfo, ResolveStatus,
    RowSortOrder, RowStatus, SubmitBlockedReason, TabSpec, TableComparison, TableRow,
    TableSnapshot, Trend, UiState, Version,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum TestCommand {
    Upgrade {
        instance_id: &'static str,
        recipe: &'static str,
    },
    SwitchSystem {
        target: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TestPreview {
    target_id: &'static str,
    summary: &'static str,
}

fn bowgun_columns() -> Vec<ColumnSpec> {
    vec![
        ColumnSpec::key("ammo_name"),
        ColumnSpec::field("capacity", "capacity").with_compare(CompareDirection::HigherIsBetter),
        ColumnSpec::field("rapid_fire", "rapid_fire"),
        ColumnSpec::field("burst_count", "burst_count"),
    ]
}

#[test]
fn deterministic_tab_order_memory_and_fallback_when_tab_disappears() {
    let mut ui_a: UiState<TestCommand> = UiState::new();
    let mut ui_b: UiState<TestCommand> = UiState::new();

    // Two opposite plugin load orders + duplicate registration.
    ui_a.sync_tabs([
        TabSpec::list("bowgun:ammo", 200, 6),
        TabSpec::list("core:stats", 100, 12),
        TabSpec::list("bowgun:ammo", 200, 6),
        TabSpec::list("core:skills", 100, 12),
    ]);
    ui_b.sync_tabs([
        TabSpec::list("core:skills", 100, 12),
        TabSpec::list("bowgun:ammo", 200, 6),
        TabSpec::list("core:stats", 100, 12),
    ]);

    let expected_tabs = ["core:skills", "core:stats", "bowgun:ammo"];
    assert_eq!(ui_a.tabs(), &expected_tabs);
    assert_eq!(ui_b.tabs(), &expected_tabs);

    // Configure core:stats as preferred fallback tab.
    ui_a.set_fallback_tab(Some("core:stats"));
    ui_a.sync_tab_items("core:stats", (0..15).map(|i| format!("stat.{i:02}")));
    ui_a.sync_tab_items(
        "bowgun:ammo",
        ["ammo.normal2", "ammo.pierce2", "ammo.slicing"],
    );

    // Navigate inside core:stats and remember scroll + selected row.
    assert!(ui_a.select_tab("core:stats"));
    assert!(ui_a.select_item_id("stat.13"));
    assert_eq!(ui_a.selected_id(), Some("stat.13"));
    let remembered_stats_scroll = ui_a.active_list().unwrap().scroll_row();
    assert_eq!(remembered_stats_scroll, 2);

    // Switch via R to bowgun:ammo and move focus to ammo.pierce2.
    let res = ui_a.handle_action(Action::NextTab);
    assert!(res.consumed);
    assert_eq!(
        res.event,
        Event::TabChanged {
            tab_id: String::from("bowgun:ammo")
        }
    );
    ui_a.handle_action(Action::MoveDown);
    assert_eq!(ui_a.selected_id(), Some("ammo.pierce2"));

    // Switch weapon from Light Bowgun to Great Sword: bowgun:ammo disappears.
    ui_a.sync_tabs([
        TabSpec::list("blade:sharpness", 200, 6),
        TabSpec::list("core:stats", 100, 12),
        TabSpec::list("core:skills", 100, 12),
    ]);

    // Falls back to core:stats with its exact prior selection & scroll preserved.
    assert_eq!(ui_a.active_tab_id(), Some("core:stats"));
    assert_eq!(ui_a.selected_id(), Some("stat.13"));
    assert_eq!(
        ui_a.active_list().unwrap().scroll_row(),
        remembered_stats_scroll
    );

    // Switch back to Light Bowgun later: bowgun:ammo still remembers ammo.pierce2.
    ui_a.sync_tabs([
        TabSpec::list("bowgun:ammo", 200, 6),
        TabSpec::list("core:stats", 100, 12),
    ]);
    ui_a.handle_action(Action::NextTab);
    assert_eq!(ui_a.active_tab_id(), Some("bowgun:ammo"));
    assert_eq!(ui_a.selected_id(), Some("ammo.pierce2"));
}

#[test]
fn stable_id_focus_recovery_reordering_deletion_short_list_and_empty_cancel() {
    let mut ui: UiState<TestCommand> = UiState::new();
    ui.sync_tabs([TabSpec::list("sockets", 100, 12)]);

    // Dual identical-level sockets: focus socket.2, then re-sort so socket.2 moves to index 0.
    ui.sync_tab_items("sockets", ["socket.1", "socket.2", "socket.3"]);
    ui.handle_action(Action::MoveDown);
    assert_eq!(ui.selected_id(), Some("socket.2"));

    ui.sync_tab_items("sockets", ["socket.2", "socket.1", "socket.3"]);
    assert_eq!(ui.selected_id(), Some("socket.2"));
    assert_eq!(ui.active_list().unwrap().selected_index(), Some(0));

    // Move to last item (socket.3), then delete it (sold): selects nearest valid item (socket.1).
    assert!(ui.select_item_id("socket.3"));
    ui.sync_tab_items("sockets", ["socket.2", "socket.1"]);
    assert_eq!(ui.selected_id(), Some("socket.1"));
    assert_eq!(ui.active_list().unwrap().selected_index(), Some(1));

    // Switch from long skill list (20 items) scrolled down to short list (4 items) on 12-row panel.
    ui.sync_tab_items("sockets", (0..20).map(|i| format!("skill.{i:02}")));
    assert!(ui.select_item_id("skill.18"));
    assert_eq!(ui.visible_range(), 7..19);
    assert_eq!(ui.unused_visible_rows(), 0);

    ui.sync_tab_items("sockets", ["skill.a", "skill.b", "skill.c", "skill.d"]);
    assert_eq!(ui.active_list().unwrap().scroll_row(), 0);
    assert_eq!(ui.visible_range(), 0..4);
    assert_eq!(ui.unused_visible_rows(), 8);

    // Empty list: movement and confirm are safely consumed no-ops, cancel still exits.
    ui.sync_tab_items("sockets", Vec::<String>::new());
    assert_eq!(ui.selected_id(), None);
    assert_eq!(ui.visible_range(), 0..0);
    assert_eq!(ui.unused_visible_rows(), 12);
    assert_eq!(ui.handle_action(Action::Confirm).event, Event::None);

    let exit = ui.handle_action(Action::Cancel);
    assert!(exit.consumed);
    assert_eq!(exit.event, Event::ExitRequested);
}

#[test]
fn long_list_and_grid_scrolling_and_pagination() {
    // 1. Long vertical list: 30 items, 12 visible rows (3 pages: 0..12, 12..24, 24..30).
    let mut ui: UiState<TestCommand> = UiState::new();
    ui.sync_tabs([
        TabSpec::list("skills", 100, 12),
        TabSpec::grid("box", 200, 3, 5),
    ]);
    ui.sync_tab_items("skills", (0..30).map(|i| format!("skill.{i:02}")));

    // Move down to row 3 (index 3), still page 0.
    for _ in 0..3 {
        ui.handle_action(Action::MoveDown);
    }
    assert_eq!(ui.selected_id(), Some("skill.03"));
    assert_eq!(ui.visible_range(), 0..12);
    assert_eq!(
        ui.page_info(),
        PageInfo {
            current: 0,
            total: 3
        }
    );

    // ZR (NextPage) -> row 15, scroll_row 12 (relative row 3 preserved!).
    let res = ui.handle_action(Action::NextPage);
    assert_eq!(res.event, Event::FocusChanged);
    assert_eq!(ui.selected_id(), Some("skill.15"));
    assert_eq!(ui.visible_range(), 12..24);
    assert_eq!(
        ui.page_info(),
        PageInfo {
            current: 1,
            total: 3
        }
    );

    // ZR again -> row 27, scroll_row clamped to 18 (shows 18..30).
    ui.handle_action(Action::NextPage);
    assert_eq!(ui.selected_id(), Some("skill.27"));
    assert_eq!(ui.visible_range(), 18..30);
    assert_eq!(
        ui.page_info(),
        PageInfo {
            current: 2,
            total: 3
        }
    );

    // ZL (PrevPage) returns to exact prior row 15, then row 3.
    ui.handle_action(Action::PrevPage);
    assert_eq!(ui.selected_id(), Some("skill.15"));
    ui.handle_action(Action::PrevPage);
    assert_eq!(ui.selected_id(), Some("skill.03"));
    assert_eq!(ui.visible_range(), 0..12);

    // 2. 2D grid: 38 items, 3 visible rows x 5 columns (8 rows total).
    ui.sync_tab_items("box", (0..38).map(|i| format!("equip.{i:02}")));
    ui.handle_action(Action::NextTab);
    assert_eq!(ui.active_tab_id(), Some("box"));

    // Move to row 1, col 2 -> index 7.
    ui.handle_action(Action::MoveDown);
    ui.handle_action(Action::MoveRight);
    ui.handle_action(Action::MoveRight);
    assert_eq!(ui.selected_id(), Some("equip.07"));
    assert_eq!(ui.visible_range(), 0..15);

    // NextPage -> row 4, col 2 -> index 22, visible rows 3..6 (items 15..30).
    ui.handle_action(Action::NextPage);
    assert_eq!(ui.selected_id(), Some("equip.22"));
    assert_eq!(ui.visible_range(), 15..30);

    // NextPage -> last row 7 (items 35, 36, 37), col 2 -> index 37.
    ui.handle_action(Action::NextPage);
    assert_eq!(ui.selected_id(), Some("equip.37"));
    assert_eq!(ui.visible_range(), 25..38);

    // PrevPage -> returns cleanly to row 4, col 2 -> index 22.
    ui.handle_action(Action::PrevPage);
    assert_eq!(ui.selected_id(), Some("equip.22"));
}

#[test]
fn modal_exclusive_input_same_frame_isolation_and_notice_scrolling() {
    let mut ui: UiState<TestCommand> = UiState::new();
    ui.sync_tabs([
        TabSpec::list("tab.a", 100, 6),
        TabSpec::list("tab.b", 200, 6),
    ]);
    ui.sync_tab_items("tab.a", ["item.1", "item.2", "item.3"]);
    ui.handle_action(Action::MoveDown);
    assert_eq!(ui.selected_id(), Some("item.2"));

    // Push confirm modal.
    let v = ui.version();
    ui.push_modal(Modal::Confirm(ConfirmModal::new(
        "confirm.upgrade",
        TestCommand::Upgrade {
            instance_id: "lbg.01",
            recipe: "cap_up",
        },
        v,
    )));

    // Tab switches and paging are exclusively consumed by modal and never move underlying UI.
    for action in [
        Action::NextTab,
        Action::PrevTab,
        Action::NextPage,
        Action::PrevPage,
    ] {
        let out = ui.handle_action(action);
        assert!(out.consumed);
        assert_eq!(out.event, Event::None);
    }
    assert_eq!(ui.active_tab_id(), Some("tab.a"));
    assert_eq!(ui.selected_id(), Some("item.2"));

    // Directional key toggles modal button (Confirm -> Cancel) without moving list.
    let toggle = ui.handle_action(Action::MoveRight);
    assert!(toggle.consumed);
    assert_eq!(toggle.event, Event::FocusChanged);
    assert_eq!(ui.selected_id(), Some("item.2"));
    assert!(matches!(
        ui.top_modal(),
        Some(Modal::Confirm(m)) if m.selected == ConfirmChoice::Cancel
    ));

    // Pressing Confirm while on Cancel button closes modal ONLY (does not activate underlying item!).
    let close_out = ui.handle_action(Action::Confirm);
    assert!(close_out.consumed);
    assert_eq!(
        close_out.event,
        Event::ModalClosed {
            id: String::from("confirm.upgrade")
        }
    );
    assert!(!ui.has_modal());
    assert_eq!(ui.selected_id(), Some("item.2"));

    // Nested notice modal on top of confirm modal: scrolls notice and closes top first.
    ui.push_modal(Modal::Confirm(ConfirmModal::new(
        "confirm.outer",
        TestCommand::SwitchSystem { target: "newtype" },
        v,
    )));
    ui.push_modal(Modal::Notice(
        NoticeModal::new("notice.details").with_scroll(10, 4),
    ));

    ui.handle_action(Action::MoveDown);
    ui.handle_action(Action::NextPage);
    match ui.top_modal() {
        Some(Modal::Notice(n)) => assert_eq!(n.visible_row_range(), 5..9),
        other => panic!("expected notice modal, got {other:?}"),
    }

    // First Cancel pops notice, outer confirm remains.
    let pop1 = ui.handle_action(Action::Cancel);
    assert_eq!(
        pop1.event,
        Event::ModalClosed {
            id: String::from("notice.details")
        }
    );
    assert_eq!(ui.top_modal().map(Modal::id), Some("confirm.outer"));

    // Closing UI clears modals and yields input control back to host (consumed == false).
    ui.close();
    assert!(!ui.has_modal());
    let yielded = ui.handle_action(Action::MoveDown);
    assert!(!yielded.consumed);
    assert_eq!(yielded.event, Event::None);
}

#[test]
fn one_shot_confirm_cancel_restore_and_version_invalidation() {
    let mut ui: UiState<TestCommand, TestPreview> = UiState::new();
    ui.set_version(Version(10));
    ui.sync_tabs([
        TabSpec::list("equipment", 100, 8),
        TabSpec::list("details", 200, 8),
    ]);
    ui.sync_tab_items("equipment", ["lbg.01", "lbg.02"]);
    ui.handle_action(Action::MoveDown);
    assert_eq!(ui.selected_id(), Some("lbg.02"));

    // Async/deferred preview token: move away before late response arrives.
    let token_02 = ui.preview_token();
    ui.handle_action(Action::MoveUp);
    assert_eq!(ui.selected_id(), Some("lbg.01"));
    let token_01 = ui.preview_token();

    // Late preview for lbg.02 MUST be discarded.
    assert!(!ui.apply_preview_for_token(
        token_02,
        TestPreview {
            target_id: "lbg.02",
            summary: "stale",
        },
    ));
    assert_eq!(ui.active_preview(), None);

    // Current preview for lbg.01 succeeds.
    assert!(ui.apply_preview_for_token(
        token_01,
        TestPreview {
            target_id: "lbg.01",
            summary: "normal2 6->8",
        },
    ));
    assert_eq!(ui.active_preview().map(|p| p.target_id), Some("lbg.01"));

    // Version-bound preview persists across tab switches, then Cancel discards preview.
    assert!(ui.apply_preview_for_version(
        Version(10),
        TestPreview {
            target_id: "lbg.01",
            summary: "candidate_upgrade",
        },
    ));
    ui.handle_action(Action::NextTab);
    assert_eq!(ui.active_tab_id(), Some("details"));
    assert!(ui.active_preview().is_some());

    let cancel_preview = ui.handle_action(Action::Cancel);
    assert!(cancel_preview.consumed);
    assert_eq!(cancel_preview.event, Event::PreviewCancelled);
    assert_eq!(ui.active_preview(), None);

    // Open confirm modal and rapid-press Confirm twice: only one submission emitted.
    ui.handle_action(Action::PrevTab);
    assert!(ui.apply_preview_for_version(
        Version(10),
        TestPreview {
            target_id: "lbg.01",
            summary: "candidate_upgrade",
        },
    ));
    ui.push_modal(Modal::Confirm(ConfirmModal::new(
        "confirm.craft",
        TestCommand::Upgrade {
            instance_id: "lbg.01",
            recipe: "cap_up",
        },
        Version(10),
    )));

    let first = ui.handle_action(Action::Confirm);
    let submission = match first.event {
        Event::CommandSubmitted(sub) => sub,
        other => panic!("expected CommandSubmitted, got {other:?}"),
    };
    assert_eq!(submission.version, Version(10));
    assert!(ui.is_pending());

    // Second rapid Confirm is blocked; Cancel/movement also locked while pending.
    let second = ui.handle_action(Action::Confirm);
    assert!(second.consumed);
    assert_eq!(
        second.event,
        Event::SubmitBlocked(SubmitBlockedReason::AlreadyPending)
    );
    assert_eq!(ui.handle_action(Action::Cancel).event, Event::None);
    assert!(ui.has_modal());

    // Simulate failure (e.g. insufficient materials): unlocks, closes modal, preserves focus.
    assert_eq!(
        ui.resolve_command(submission.id, CommandResolution::Failed),
        ResolveStatus::Applied
    );
    assert!(!ui.is_pending());
    assert!(!ui.has_modal());
    assert_eq!(ui.selected_id(), Some("lbg.01"));

    // Open confirm modal at Version(10), then underlying materials/scene change -> Version(11).
    ui.push_modal(Modal::Confirm(ConfirmModal::new(
        "confirm.craft",
        TestCommand::Upgrade {
            instance_id: "lbg.01",
            recipe: "cap_up",
        },
        Version(10),
    )));
    ui.bump_version();
    assert_eq!(ui.version(), Version(11));
    assert_eq!(ui.active_preview(), None);

    // Confirming stale modal is blocked with VersionMismatch.
    let stale_confirm = ui.handle_action(Action::Confirm);
    assert!(stale_confirm.consumed);
    assert_eq!(
        stale_confirm.event,
        Event::SubmitBlocked(SubmitBlockedReason::VersionMismatch {
            expected: Version(10),
            current: Version(11),
        })
    );
    assert!(!ui.is_pending());
    ui.handle_action(Action::Cancel);

    // In-flight command invalidated by scene/system version change ignores late resolution.
    ui.push_modal(Modal::Confirm(ConfirmModal::new(
        "confirm.switch",
        TestCommand::SwitchSystem { target: "newtype" },
        Version(11),
    )));
    let sub2 = match ui.handle_action(Action::Confirm).event {
        Event::CommandSubmitted(sub) => sub,
        other => panic!("expected CommandSubmitted, got {other:?}"),
    };
    // Scene changes before host reply returns.
    ui.bump_version();
    assert!(!ui.is_pending());
    assert_eq!(
        ui.resolve_command(
            sub2.id,
            CommandResolution::Succeeded {
                new_version: Some(Version(12))
            }
        ),
        ResolveStatus::IgnoredStale
    );
    ui.handle_action(Action::Cancel);

    // Successful switch saves Classic focus and restores Newtype focus independently.
    let classic_focus = ui.snapshot_focus();
    ui.push_modal(Modal::Confirm(ConfirmModal::new(
        "confirm.switch",
        TestCommand::SwitchSystem { target: "newtype" },
        ui.version(),
    )));
    let sub3 = match ui.handle_action(Action::Confirm).event {
        Event::CommandSubmitted(sub) => sub,
        other => panic!("expected CommandSubmitted, got {other:?}"),
    };
    assert_eq!(
        ui.resolve_command(
            sub3.id,
            CommandResolution::Succeeded {
                new_version: Some(Version(20))
            }
        ),
        ResolveStatus::Applied
    );
    assert_eq!(ui.version(), Version(20));
    assert!(!ui.has_modal());

    // Switch to Newtype list (same row indices, different stable IDs) and select item 1.
    ui.sync_tab_items("equipment", ["nt.lbg.a", "nt.lbg.b"]);
    ui.handle_action(Action::MoveDown);
    assert_eq!(ui.selected_id(), Some("nt.lbg.b"));
    let newtype_focus = ui.snapshot_focus();

    // Switch back to Classic: restores Classic's focus (lbg.01), then back to Newtype (nt.lbg.b).
    ui.restore_focus(&classic_focus);
    ui.sync_tab_items("equipment", ["lbg.01", "lbg.02"]);
    assert_eq!(ui.selected_id(), Some("lbg.01"));

    ui.restore_focus(&newtype_focus);
    ui.sync_tab_items("equipment", ["nt.lbg.a", "nt.lbg.b"]);
    assert_eq!(ui.selected_id(), Some("nt.lbg.b"));
}

#[test]
fn table_comparison_bowgun_ammo_6_to_8_and_4_to_4_plus_missing_rows_and_fields() {
    let current = TableSnapshot::new()
        .with_row(
            TableRow::new("ammo.pierce2")
                .with_field("capacity", 4)
                .with_field("rapid_fire", false)
                .with_field("burst_count", 1),
        )
        .with_row(
            TableRow::new("ammo.normal2")
                .with_field("capacity", 6)
                .with_field("rapid_fire", true)
                .with_field("burst_count", 3),
        )
        .with_row(
            TableRow::new("ammo.pellet1")
                .with_field("capacity", 5)
                .with_field("rapid_fire", false)
                .with_field("burst_count", 1),
        )
        .with_row(
            TableRow::new("ammo.sticky1")
                .with_field("capacity", 2)
                .with_field("rapid_fire", false)
                .with_field("burst_count", 2),
        );

    // Reversed row order on candidate + added slicing + removed pellet1 + missing burst_count on sticky1.
    let candidate = TableSnapshot::new()
        .with_row(
            TableRow::new("ammo.slicing")
                .with_field("capacity", 3)
                .with_field("rapid_fire", true)
                .with_field("burst_count", 2),
        )
        .with_row(
            TableRow::new("ammo.normal2")
                .with_field("capacity", 8)
                .with_field("rapid_fire", true)
                .with_field("burst_count", 3),
        )
        .with_row(
            TableRow::new("ammo.pierce2")
                .with_field("capacity", 4)
                .with_field("rapid_fire", false)
                .with_field("burst_count", 1),
        )
        .with_row(
            TableRow::new("ammo.sticky1")
                .with_field("capacity", 2)
                .with_field("rapid_fire", false),
        );

    let cols = bowgun_columns();
    let cmp = TableComparison::compare(&current, &candidate, &cols, RowSortOrder::ChangedFirst);

    // Changed / added / removed rows appear first, unchanged (pierce2) appears last.
    let keys: Vec<&str> = cmp.row_keys().collect();
    assert_eq!(
        keys,
        vec![
            "ammo.normal2",
            "ammo.pellet1",
            "ammo.slicing",
            "ammo.sticky1",
            "ammo.pierce2",
        ]
    );

    // Normal Lv.2: 6 -> 8, +2 (Better), rapid_fire unchanged, burst_count unchanged.
    let normal2 = cmp.row("ammo.normal2").unwrap();
    assert_eq!(normal2.status, RowStatus::Matched);
    assert!(normal2.has_changes);
    let cap = normal2.cell("capacity").unwrap();
    assert_eq!(cap.current, Some(CellValue::Int(6)));
    assert_eq!(cap.candidate, Some(CellValue::Int(8)));
    assert_eq!(
        cap.change,
        CellChange::Numeric {
            delta: 2,
            trend: Trend::Better
        }
    );
    assert_eq!(cap.change.format_delta().as_deref(), Some("+2"));
    assert_eq!(
        normal2.cell("rapid_fire").unwrap().change,
        CellChange::Unchanged
    );
    assert_eq!(
        normal2.cell("burst_count").unwrap().change,
        CellChange::Unchanged
    );

    // Pierce Lv.2: 4 -> 4, 0 (Neutral), unchanged row.
    let pierce2 = cmp.row("ammo.pierce2").unwrap();
    assert_eq!(pierce2.status, RowStatus::Matched);
    assert!(!pierce2.has_changes);
    let p_cap = pierce2.cell("capacity").unwrap();
    assert_eq!(p_cap.current, Some(CellValue::Int(4)));
    assert_eq!(p_cap.candidate, Some(CellValue::Int(4)));
    assert_eq!(
        p_cap.change,
        CellChange::Numeric {
            delta: 0,
            trend: Trend::Neutral
        }
    );
    assert_eq!(p_cap.change.format_delta().as_deref(), Some("0"));
    assert!(!p_cap.is_changed());

    // Added row (slicing): current is missing ("—"), NEVER treated as 0 -> +3.
    let slicing = cmp.row("ammo.slicing").unwrap();
    assert_eq!(slicing.status, RowStatus::Added);
    assert!(slicing.has_changes);
    let s_cap = slicing.cell("capacity").unwrap();
    assert_eq!(s_cap.current, None);
    assert_eq!(s_cap.display_current(), MISSING_DISPLAY);
    assert_eq!(s_cap.candidate, Some(CellValue::Int(3)));
    assert_eq!(s_cap.change, CellChange::Added);
    assert_eq!(s_cap.change.delta(), None);
    assert_eq!(s_cap.change.format_delta(), None);

    // Removed row (pellet1): candidate is missing ("—"), NEVER treated as 5 -> 0.
    let pellet1 = cmp.row("ammo.pellet1").unwrap();
    assert_eq!(pellet1.status, RowStatus::Removed);
    assert!(pellet1.has_changes);
    let pel_cap = pellet1.cell("capacity").unwrap();
    assert_eq!(pel_cap.current, Some(CellValue::Int(5)));
    assert_eq!(pel_cap.candidate, None);
    assert_eq!(pel_cap.display_candidate(), MISSING_DISPLAY);
    assert_eq!(pel_cap.change, CellChange::Removed);
    assert_eq!(pel_cap.change.delta(), None);

    // Matched row with missing single field (sticky1 missing burst_count on candidate).
    let sticky1 = cmp.row("ammo.sticky1").unwrap();
    assert_eq!(sticky1.status, RowStatus::Matched);
    assert!(sticky1.has_changes);
    let st_burst = sticky1.cell("burst_count").unwrap();
    assert_eq!(st_burst.current, Some(CellValue::Int(2)));
    assert_eq!(st_burst.candidate, None);
    assert_eq!(st_burst.display_candidate(), MISSING_DISPLAY);
    assert_eq!(st_burst.change, CellChange::Removed);

    // LowerIsBetter column polarity (e.g. recoil or cost).
    let recoil_cols =
        [ColumnSpec::field("recoil", "recoil").with_compare(CompareDirection::LowerIsBetter)];
    let cur_r = TableSnapshot::new().with_row(TableRow::new("weapon").with_field("recoil", 5));
    let cand_r = TableSnapshot::new().with_row(TableRow::new("weapon").with_field("recoil", 3));
    let recoil_cmp = TableComparison::compare(&cur_r, &cand_r, &recoil_cols, RowSortOrder::KeyAsc);
    let r_cell = recoil_cmp.row("weapon").unwrap().cell("recoil").unwrap();
    assert_eq!(
        r_cell.change,
        CellChange::Numeric {
            delta: -2,
            trend: Trend::Better
        }
    );
    assert_eq!(r_cell.change.format_delta().as_deref(), Some("-2"));

    // Fallback auto-discovery without dedicated column schema exposes all public fields.
    let auto_cmp = TableComparison::compare_auto(&current, &candidate, RowSortOrder::KeyAsc);
    let col_ids: Vec<&str> = auto_cmp.columns().iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        col_ids,
        vec!["$key", "burst_count", "capacity", "rapid_fire"]
    );
    assert_eq!(
        auto_cmp
            .row("ammo.normal2")
            .unwrap()
            .cell("capacity")
            .unwrap()
            .change,
        CellChange::Changed
    );
}

#[test]
fn long_comparison_table_scroll_pagination_and_focus_preservation_across_resort() {
    let mut current = TableSnapshot::new();
    let mut candidate = TableSnapshot::new();

    for i in 0..35 {
        let key = format!("row.{i:02}");
        current.push(TableRow::new(&key).with_field("value", i as i64));
        // Only row.22 and row.05 change.
        let cand_val = if i == 22 {
            i as i64 + 10
        } else if i == 5 {
            i as i64 - 2
        } else {
            i as i64
        };
        candidate.push(TableRow::new(&key).with_field("value", cand_val));
    }

    let cols = [
        ColumnSpec::key("key"),
        ColumnSpec::field("value", "value").with_compare(CompareDirection::HigherIsBetter),
    ];

    let by_key = TableComparison::compare(&current, &candidate, &cols, RowSortOrder::KeyAsc);

    let mut ui: UiState<TestCommand> = UiState::new();
    ui.sync_tabs([TabSpec::list("compare", 100, 10)]);
    ui.sync_tab_items("compare", by_key.row_keys());

    // Page down twice (0 -> 10 -> 20) and move down 2 rows to focus row.22.
    ui.handle_action(Action::NextPage);
    ui.handle_action(Action::NextPage);
    ui.handle_action(Action::MoveDown);
    ui.handle_action(Action::MoveDown);

    let view = ui.render_view();
    assert_eq!(view.selected_id, Some("row.22"));
    assert_eq!(view.visible_range, 20..30);
    let rendered = by_key.visible_rows(view.visible_range.clone());
    assert_eq!(rendered.len(), 10);
    assert_eq!(rendered[2].key, "row.22");
    assert_eq!(
        rendered[2]
            .cell("value")
            .unwrap()
            .change
            .format_delta()
            .as_deref(),
        Some("+10")
    );

    // Switch display sort to ChangedFirst: row.22 jumps from index 22 to index 1,
    // and UI focus + scroll follow stable ID row.22 automatically.
    let changed_first =
        TableComparison::compare(&current, &candidate, &cols, RowSortOrder::ChangedFirst);
    ui.sync_tab_items("compare", changed_first.row_keys());

    let view2 = ui.render_view();
    assert_eq!(view2.selected_id, Some("row.22"));
    assert_eq!(view2.visible_range, 0..10);
    let rendered2 = changed_first.visible_rows(view2.visible_range);
    assert_eq!(rendered2[0].key, "row.05");
    assert_eq!(rendered2[1].key, "row.22");
}
