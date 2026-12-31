//! Replay on recorded targets (Caner 2026-11-22, mockup row 161).

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Map;
use signex_engine::Command;

use super::replay::{ContinuesAs, ReplayScope, replay_scope};
use crate::app::{FootprintSwapMsg, Message, PcbMsg, Signex, TabInfo, TabKind, UiMsg};
use crate::dock::DockMessage;
use crate::library::messages::{FootprintEditorMsg, SymbolEditorMsg};
use crate::panels::PanelMsg;
use crate::panels::command_log::{CommandLogMsg, LogOutcome, LogSource};

mod board_replay;
mod copper_check_rows;
mod fixtures;
mod result_lines;
mod sketch_drag;
mod tune_replay;
mod variant_fit_replay;
use fixtures::*;

#[test]
fn a_delete_records_its_targets_in_the_row() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    run(&mut app, "delete_selection");
    let row = newest(&app);
    assert_eq!(row.document.as_ref(), Some(&path));
    let json = row.arguments_json().expect("the detail shows them");
    assert!(
        json.contains(&uuid::Uuid::from_u128(1).to_string()),
        "{json}"
    );
    assert!(!row.has_given_operands());
}

#[test]
fn replay_acts_on_the_targets_and_puts_the_selection_back_as_one_undo_step() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    run(&mut app, "delete_selection");
    let seq = newest(&app).seq;
    undo(&mut app, &path);
    select(&mut app, &[2]);
    assert!(!app.document_state.engines[&path].can_undo());

    replay(&mut app, seq);

    assert!(!has(&app, &path, 1), "the recorded target was deleted");
    assert!(has(&app, &path, 2), "the current selection was not");
    assert_eq!(selected(&app), vec![item(2)], "and it is selected still");
    let row = newest(&app);
    assert!(row.seq > seq);
    assert_eq!(row.source, LogSource::Gui { window: None });
    assert_eq!(row.outcome, LogOutcome::Ok(None));
    undo(&mut app, &path);
    assert!(has(&app, &path, 1), "one undo brings the target back");
    assert!(
        !app.document_state.engines[&path].can_undo(),
        "the replay was one undo step"
    );
}

/// DECISIONS 2026-11-23 (#2731): a read-only query row is not run again; the
/// replay adds a failed row and the original answer stays in the log.
#[test]
fn a_replayed_query_is_refused_and_keeps_the_original_answer() {
    let (mut app, _path) = app_with_parts();
    let answer = LogOutcome::Ok(Some("{\"name\":\"P\"}".to_string()));
    let seq = app
        .record_command(
            "project_settings",
            Map::new(),
            answer.clone(),
            Duration::ZERO,
            LogSource::Gui { window: None },
            None,
        )
        .expect("the row is logged");

    replay(&mut app, seq);

    let row = newest(&app);
    assert!(row.seq > seq, "the refusal is a new row");
    assert_eq!(row.command, "project_settings");
    assert!(row.outcome.is_failed(), "{:?}", row.outcome);
    let original = app.ui_state.command_log.log.row(seq).expect("still logged");
    assert_eq!(original.outcome, answer);
}

#[test]
fn a_target_that_is_gone_refuses_the_whole_replay() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1, 2]);
    run(&mut app, "delete_selection");
    let seq = newest(&app).seq;
    undo(&mut app, &path);
    select(&mut app, &[1]);
    run(&mut app, "delete_selection");
    select(&mut app, &[2]);
    let revision = app.document_state.engines[&path].revision();

    replay(&mut app, seq);

    assert!(has(&app, &path, 2), "the survivor is not acted on");
    assert_eq!(app.document_state.engines[&path].revision(), revision);
    assert_eq!(selected(&app), vec![item(2)]);
    let row = newest(&app);
    let reason = failure(&row);
    assert!(
        reason.contains(&uuid::Uuid::from_u128(1).to_string()),
        "{reason}"
    );
    assert!(reason.contains("replay-a.snxsch"), "{reason}");
}

#[test]
fn a_closed_document_refuses_the_replay() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    run(&mut app, "delete_selection");
    let seq = newest(&app).seq;
    app.document_state.tabs.retain(|tab| tab.path != path);
    app.document_state.active_tab = 0;

    replay(&mut app, seq);

    let row = newest(&app);
    let reason = failure(&row);
    assert!(reason.contains("is not open"), "{reason}");
    assert!(reason.contains("replay-a.snxsch"), "{reason}");
}

#[test]
fn replay_reaches_a_sheet_behind_the_one_in_view_and_comes_back() {
    let (mut app, first) = app_with_parts();
    select(&mut app, &[1]);
    run(&mut app, "delete_selection");
    let seq = newest(&app).seq;
    undo(&mut app, &first);
    let second = PathBuf::from("replay-b.snxsch");
    add_sheet(&mut app, &second, &[("R9", 9)]);
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.sync_active_tab();
    select(&mut app, &[9]);

    replay(&mut app, seq);

    assert!(!has(&app, &first, 1), "it ran on its own sheet");
    assert!(has(&app, &second, 9));
    assert_eq!(app.active_tab_path(), Some(second));
    assert_eq!(selected(&app), vec![item(9)]);
}

#[test]
fn each_command_family_has_its_replay_scope() {
    let continues = |takes| ReplayScope::Continues(takes);
    assert_eq!(replay_scope("move_selection"), continues(ContinuesAs::Move));
    assert_eq!(replay_scope("create_union"), continues(ContinuesAs::Union));
    assert_eq!(
        replay_scope("change_footprint"),
        continues(ContinuesAs::Other)
    );
    assert_eq!(replay_scope("duplicate"), ReplayScope::OnTargets);
    assert_eq!(replay_scope("delete_selection"), ReplayScope::OnTargets);
    for creates in [
        "stitch_vias",
        "add_teardrops",
        "keepout_from_selection",
        "board_shape_from_selection",
        "swap_pins",
    ] {
        assert_eq!(replay_scope(creates), ReplayScope::OnTargets, "{creates}");
    }
    assert_eq!(replay_scope("select_connection"), ReplayScope::SelectsFrom);
    assert_eq!(replay_scope("select_all"), ReplayScope::SetsSelection);
    assert_eq!(replay_scope("place_wire"), ReplayScope::NoTarget);
    assert_eq!(
        replay_scope("remove_last_vertex"),
        ReplayScope::NothingToRepeat
    );
}

#[test]
fn a_move_replays_its_offset_on_its_item_while_another_is_selected() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    move_part(&mut app, 1, 2.54, 5.08);
    let row = newest(&app);
    assert_eq!(row.command, "move_selection");
    let (x, y) = position(&app, &path, 1);
    let other = position(&app, &path, 2);
    select(&mut app, &[2]);

    replay(&mut app, row.seq);

    assert_eq!(position(&app, &path, 1), (x + 2.54, y + 5.08));
    assert_eq!(
        position(&app, &path, 2),
        other,
        "the selection did not move"
    );
    assert_eq!(selected(&app), vec![item(2)]);
    assert_eq!(newest(&app).outcome, LogOutcome::Ok(None));
}

/// The replay of one command is a batch: an object locked since, here by the
/// union it is in, is skipped and named, and the row says nothing changed.
#[test]
fn a_replayed_move_of_an_object_locked_since_changes_nothing() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    move_part(&mut app, 1, 2.54, 0.0);
    let seq = newest(&app).seq;
    let union = signex_types::schematic::SchUnion {
        uuid: uuid::Uuid::from_u128(88),
        name: "Kept2326".to_string(),
        tags: Vec::new(),
        members: vec![uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2)],
        locked: true,
    };
    let engine = app.document_state.engines.get_mut(&path).expect("open");
    assert!(engine.execute(Command::CreateUnion { union }).is_ok());
    let at = position(&app, &path, 1);
    let steps = app.document_state.engines[&path].undo_position();
    let mark = crate::diagnostics::newest_entry_id();

    replay(&mut app, seq);

    assert_eq!(position(&app, &path, 1), at);
    assert_eq!(
        app.document_state.engines[&path].undo_position(),
        steps,
        "no undo step"
    );
    let reason = failure(&newest(&app)).to_string();
    assert!(reason.contains("changed nothing"), "{reason}");
    let skipped = crate::diagnostics::entries_since(mark)
        .entries
        .into_iter()
        .filter(|entry| entry.message.contains("union Kept2326"))
        .count();
    assert_eq!(skipped, 1);
}

#[test]
fn a_finished_move_tool_is_one_row_with_its_input() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    run(&mut app, "move_selection");
    let started = newest(&app).seq;
    move_part(&mut app, 1, 2.54, 0.0);
    assert_eq!(newest(&app).seq, started, "the drop adds no second row");
    let (x, y) = position(&app, &path, 1);
    replay(&mut app, started);
    assert_eq!(position(&app, &path, 1), (x + 2.54, y));
}

#[test]
fn a_cancelled_move_tool_has_nothing_to_replay() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    run(&mut app, "move_selection");
    let started = newest(&app).seq;
    app.cancel_move_pick();
    let before = position(&app, &path, 1);
    replay(&mut app, started);
    assert!(failure(&newest(&app)).contains("never finished"));
    assert_eq!(position(&app, &path, 1), before);
}

#[test]
fn a_duplicate_replays_on_its_target_and_keeps_the_clipboard() {
    let (mut app, path) = app_with_parts();
    // Keep reads no project numbers, so the first copy lands within `run`.
    app.document_state.settings.paste_designators = crate::paste_prefs::PasteDesignators::Keep;
    select(&mut app, &[1]);
    run(&mut app, "duplicate");
    let seq = newest(&app).seq;
    assert_eq!(
        app.document_state.engines[&path].document().symbols.len(),
        3,
        "the first copy landed"
    );
    // The copy lands at a fixed offset: its place must be free to replay.
    undo(&mut app, &path);
    let parts = app.document_state.engines[&path].document().symbols.len();
    let (x, y) = position(&app, &path, 1);
    app.interaction_state.clipboard = None;
    app.interaction_state.clipboard_text = Some("kept".to_string());
    select(&mut app, &[2]);

    replay(&mut app, seq);

    let sheet = app.document_state.engines[&path].document();
    assert_eq!(sheet.symbols.len(), parts + 1, "one new copy");
    let offset = crate::app::handlers::clipboard_workflows::DEFAULT_PASTE_OFFSET_MM;
    assert!(
        sheet.symbols.iter().any(|s| {
            (s.position.x - (x + offset)).abs() < 1e-6 && (s.position.y - (y + offset)).abs() < 1e-6
        }),
        "the copy is at the offset"
    );
    assert_eq!(selected(&app), vec![item(2)]);
    assert!(app.interaction_state.clipboard.is_none());
    assert_eq!(
        app.interaction_state.clipboard_text.as_deref(),
        Some("kept")
    );
}

/// The review's case: a second copy would stack exactly on the first, add a
/// BOM line and join its pins.
#[test]
fn a_duplicate_replay_onto_its_own_copy_is_refused() {
    let (mut app, path) = app_with_parts();
    // Keep reads no project numbers, so the first copy lands within `run`.
    app.document_state.settings.paste_designators = crate::paste_prefs::PasteDesignators::Keep;
    select(&mut app, &[1]);
    let (x, y) = position(&app, &path, 1);
    run(&mut app, "duplicate");
    let seq = newest(&app).seq;
    let places = |app: &Signex| -> Vec<(f64, f64)> {
        let sheet = app.document_state.engines[&path].document();
        (sheet.symbols.iter())
            .map(|s| (s.position.x, s.position.y))
            .collect()
    };
    let before = places(&app);
    let offset = crate::app::handlers::clipboard_workflows::DEFAULT_PASTE_OFFSET_MM;
    assert_eq!(before.len(), 3, "the first copy landed");
    assert!(
        before
            .iter()
            .any(|p| (p.0 - (x + offset)).abs() < 1e-6 && (p.1 - (y + offset)).abs() < 1e-6),
        "at the offset: {before:?}"
    );

    replay(&mut app, seq);

    assert!(failure(&newest(&app)).contains("already holds a copy"));
    assert_eq!(places(&app), before, "nothing was placed");
}

/// The answer of the numbering read a Duplicate started: its copy lands.
fn answer_paste_numbers(app: &mut Signex) {
    let request = crate::app::PasteRequest {
        intent: crate::app::PasteIntent::Duplicate,
        epoch: app.interaction_state.placement_epoch,
        path: app.document_state.active_path.clone(),
        dialog: 0,
        from_agent: false,
    };
    let seed = crate::app::handlers::paste::PasteSeed::default();
    let _ = app.update(Message::Edit(crate::app::EditMsg::PasteCountersSeeded {
        request,
        seed: std::sync::Arc::new(seed),
    }));
}

fn symbol_count(app: &Signex, path: &std::path::Path) -> usize {
    app.document_state.engines[path].document().symbols.len()
}

/// Default numbering: the first copy waits for the project's numbers.
#[test]
fn a_duplicate_replay_is_refused_while_its_paste_waits_for_numbers() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    run(&mut app, "duplicate");
    let seq = newest(&app).seq;
    assert_eq!(symbol_count(&app, &path), 2, "the paste is still waiting");

    replay(&mut app, seq);

    assert!(failure(&newest(&app)).contains("still waiting"));
    assert_eq!(symbol_count(&app, &path), 2, "the replay placed nothing");
    answer_paste_numbers(&mut app);
    assert_eq!(symbol_count(&app, &path), 3, "only the paste's own copy");
}

#[test]
fn a_duplicate_replay_after_its_numbers_answer_is_refused_on_the_copy() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    run(&mut app, "duplicate");
    let seq = newest(&app).seq;
    answer_paste_numbers(&mut app);
    assert_eq!(symbol_count(&app, &path), 3, "the copy landed");

    replay(&mut app, seq);

    assert!(failure(&newest(&app)).contains("already holds a copy"));
    assert_eq!(symbol_count(&app, &path), 3);
}

#[test]
fn two_duplicate_replays_in_a_row_place_one_copy() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    run(&mut app, "duplicate");
    let seq = newest(&app).seq;
    answer_paste_numbers(&mut app);
    undo(&mut app, &path);
    assert_eq!(symbol_count(&app, &path), 2);

    replay(&mut app, seq);
    replay(&mut app, seq);

    assert_eq!(symbol_count(&app, &path), 3, "at most one copy");
    assert!(failure(&newest(&app)).contains("already holds a copy"));
}

#[test]
fn a_properties_edit_is_one_row_per_field_run_and_a_symbol_flag_replay_is_refused() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1]);
    let dnp = |dnp| Command::SetSymbolDnp {
        symbol_id: uuid::Uuid::from_u128(1),
        dnp,
    };
    assert!(app.apply_engine_command(dnp(true), true, true));
    let row = newest(&app);
    assert_eq!(row.command, "edit_object_properties");
    let rows = app.ui_state.command_log.log.rows().count();
    assert!(app.apply_engine_command(dnp(false), true, true));
    assert!(app.apply_engine_command(dnp(true), true, true));
    assert_eq!(
        app.ui_state.command_log.log.rows().count(),
        rows,
        "one field's run is one row"
    );
    assert!(app.apply_engine_command(dnp(false), true, true));
    undo(&mut app, &path);
    let is_dnp = |app: &Signex| {
        app.document_state.engines[&path]
            .document()
            .symbols
            .iter()
            .find(|s| s.uuid == uuid::Uuid::from_u128(1))
            .map(|s| s.dnp)
    };
    assert_eq!(is_dnp(&app), Some(true));
    select(&mut app, &[2]);

    replay(&mut app, row.seq);

    // A symbol flag has no pre-image to check it against.
    assert_eq!(is_dnp(&app), Some(true), "not run");
    assert_not_replayable(&app);
    assert_eq!(selected(&app), vec![item(2)]);
}

#[test]
fn a_union_replay_is_refused() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1, 2]);
    let id = uuid::Uuid::from_u128(77);
    let created = app.apply_engine_command(
        Command::CreateUnion {
            union: signex_types::schematic::SchUnion {
                uuid: id,
                name: "U".to_string(),
                tags: Vec::new(),
                members: vec![uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2)],
                locked: false,
            },
        },
        true,
        true,
    );
    assert!(created);
    let row = newest(&app);
    assert_eq!(row.command, "create_union");
    undo(&mut app, &path);

    replay(&mut app, row.seq);

    let unions = &app.document_state.engines[&path].document().unions;
    assert!(unions.is_empty(), "Create Union is off the safe list");
    assert_not_replayable(&app);
}

#[test]
fn replay_onto_a_sheet_behind_a_running_tool_is_refused() {
    let (mut app, first) = app_with_parts();
    select(&mut app, &[1]);
    move_part(&mut app, 1, 2.54, 0.0);
    let seq = newest(&app).seq;
    let moved = position(&app, &first, 1);
    let second = PathBuf::from("replay-b.snxsch");
    add_sheet(&mut app, &second, &[("R9", 9)]);
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.sync_active_tab();
    app.interaction_state.wire_drawing = true;

    replay(&mut app, seq);

    assert!(failure(&newest(&app)).contains("tool is in progress"));
    assert_eq!(position(&app, &first, 1), moved);
    assert_eq!(app.active_tab_path(), Some(second));
    assert!(app.interaction_state.wire_drawing, "the tool is untouched");
}

#[test]
fn a_symbol_editor_delete_replay_is_refused() {
    let (mut app, path) = app_with_symbol();
    pick_pin(&mut app, &path, 0);
    symbol_edit(&mut app, &path, SymbolEditorMsg::DeleteSelected);
    assert_eq!(pins(&app, &path), ["2"]);
    let seq = newest(&app).seq;
    symbol_edit(&mut app, &path, SymbolEditorMsg::Undo);
    assert_eq!(pins(&app, &path), ["1", "2"]);
    pick_pin(&mut app, &path, 1);

    replay(&mut app, seq);

    assert_eq!(
        pins(&app, &path),
        ["1", "2"],
        "editor rows are off the list"
    );
    assert_not_replayable(&app);
}

#[test]
fn a_symbol_editor_delete_replayed_over_its_own_result_is_refused() {
    let (mut app, path) = app_with_symbol();
    pick_pin(&mut app, &path, 0);
    symbol_edit(&mut app, &path, SymbolEditorMsg::DeleteSelected);
    let seq = newest(&app).seq;

    replay(&mut app, seq);

    assert_eq!(pins(&app, &path), ["2"], "nothing else was deleted");
    assert_not_replayable(&app);
}

#[test]
fn a_board_move_replays_its_offset_while_another_part_is_selected() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board_with_two_parts());
    let moved = std::collections::BTreeSet::from([uuid::Uuid::from_u128(1)]);
    let delta = signex_types::pcb::Point::new(2.0, 0.0);
    let corner = pcb_geom::stretch_rule(Default::default());
    let built = signex_engine::pcb::placement::move_commands(
        app.document_state.pcb_board(&path).expect("the board"),
        &moved,
        delta,
        corner,
        &mut signex_types::object_id::UuidV7Ids,
    );
    app.ui_state
        .command_replay
        .note_board_drop(moved, delta, false, corner);
    assert!(app.run_placement("Move", built));
    let row = newest(&app);
    assert_eq!(row.command, "move_selection");
    assert_eq!(footprint_x(&app, &path, 1), 12.0);
    app.select_pcb_items(&[pcb_geom::ItemRef::Footprint(uuid::Uuid::from_u128(2))]);

    replay(&mut app, row.seq);

    assert_eq!(footprint_x(&app, &path, 1), 14.0, "by the offset again");
    assert_eq!(footprint_x(&app, &path, 2), 30.0);
    let still = app.interaction_state.pcb_selection.selection();
    assert!(still.contains(pcb_geom::ItemRef::Footprint(uuid::Uuid::from_u128(2))));
}

#[test]
fn a_targeted_row_with_no_recorded_targets_is_refused() {
    let (mut app, path) = app_with_parts();
    let seq = app
        .record_command(
            "delete_selection",
            Map::new(),
            LogOutcome::Ok(None),
            Duration::ZERO,
            LogSource::Gui { window: None },
            Some(path.clone()),
        )
        .expect("logged");
    select(&mut app, &[2]);
    replay(&mut app, seq);
    assert!(has(&app, &path, 2), "the current selection is not taken");
    assert!(failure(&newest(&app)).contains("recorded no targets"));
}

#[test]
fn a_footprint_editor_delete_replay_is_refused() {
    let (mut app, path) = app_with_footprint();
    let before = pads(&app, &path);
    pick_pad(&mut app, &path, 0);
    footprint_edit(&mut app, &path, FootprintEditorMsg::DeleteSelected);
    let seq = newest(&app).seq;
    assert_eq!(pads(&app, &path), before[1..]);
    run(&mut app, "undo");
    assert_eq!(pads(&app, &path), before);
    pick_pad(&mut app, &path, 1);

    replay(&mut app, seq);

    assert_eq!(pads(&app, &path), before, "editor rows are off the list");
    assert_not_replayable(&app);
}

#[test]
fn a_pad_drag_is_one_row_and_its_replay_is_refused() {
    let (mut app, path) = app_with_footprint();
    let start = pads(&app, &path);
    pick_pad(&mut app, &path, 0);
    let (x, y) = start[0].1;
    let tick = |x_mm, y_mm| FootprintEditorMsg::MovePad {
        idx: 0,
        x_mm,
        y_mm,
        with_selection: true,
    };
    footprint_edit(&mut app, &path, tick(x + 1.27, y));
    let row = newest(&app);
    assert_eq!(row.command, "move_selection");
    footprint_edit(&mut app, &path, tick(x + 2.54, y));
    assert_eq!(newest(&app).seq, row.seq, "one drag, one row");
    pick_pad(&mut app, &path, 1);

    replay(&mut app, row.seq);

    let now = pads(&app, &path);
    assert!((now[0].1.0 - (x + 2.54)).abs() < 1e-6, "{now:?}");
    assert_not_replayable(&app);
    assert_eq!(now[1], start[1], "the pad selected now stayed");
    let editor = &app.document_state.footprint_editors[&path];
    assert_eq!(
        editor.gui.state.selected_pad,
        Some(1),
        "the selection came back"
    );
}

#[test]
fn a_symbol_properties_replay_is_refused() {
    let (mut app, path) = app_with_symbol();
    app.document_state.tabs.push(TabInfo {
        title: "S".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.sync_active_tab();
    pick_pin(&mut app, &path, 0);
    let length = |app: &Signex| app.document_state.symbol_editors[&path].primitive().pins[0].length;
    let before = length(&app);
    let wanted = before + 2.54;
    let _ = app.update(Message::Dock(DockMessage::Panel(
        PanelMsg::SymEditorSetPinLength {
            pin_idx: 0,
            value: wanted,
        },
    )));
    let row = newest(&app);
    assert_eq!(row.command, "edit_object_properties");
    symbol_edit(&mut app, &path, SymbolEditorMsg::Undo);
    assert_eq!(length(&app), before);
    pick_pin(&mut app, &path, 1);

    replay(&mut app, row.seq);

    assert_eq!(length(&app), before, "editor rows are off the list");
    assert_not_replayable(&app);
}

#[test]
fn a_cancelled_dialog_leaves_no_row_waiting_for_a_later_edit() {
    let (mut app, path) = app_with_parts();
    select(&mut app, &[1, 2]);
    run(&mut app, "create_union");
    let started = newest(&app).seq;
    assert!(app.ui_state.unions.popover.is_some(), "the dialog opened");
    app.ui_state.unions.popover = None;
    let _ = app.update(Message::Ui(UiMsg::Noop));

    let created = app.apply_engine_command(
        Command::CreateUnion {
            union: signex_types::schematic::SchUnion {
                uuid: uuid::Uuid::from_u128(88),
                name: "Later".to_string(),
                tags: Vec::new(),
                members: vec![uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2)],
                locked: false,
            },
        },
        true,
        true,
    );
    assert!(created);
    assert_ne!(newest(&app).seq, started, "the later edit has its own row");
    assert!(
        !app.ui_state.command_replay.has_input(started),
        "the cancelled row took no input"
    );
    let unions = app.document_state.engines[&path].document().unions.len();

    replay(&mut app, started);

    assert_not_replayable(&app);
    assert_eq!(
        app.document_state.engines[&path].document().unions.len(),
        unions
    );
}

#[test]
fn a_duplicate_is_refused_while_a_project_sheet_is_not_open() {
    let (mut app, path) = app_with_parts();
    app.document_state.settings.paste_designators = crate::paste_prefs::PasteDesignators::NextFree;
    select(&mut app, &[1]);
    run(&mut app, "duplicate");
    let seq = newest(&app).seq;
    let child: signex_types::schematic::ChildSheet = serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::from_u128(40), "name": "Child", "filename": "closed-child.snxsch",
        "position": {"x": 50.0, "y": 50.0}, "size": [20.0, 20.0]
    }))
    .expect("a sheet symbol");
    let mut sheet = app.document_state.engines[&path].document().clone();
    sheet.child_sheets.push(child);
    let engine =
        signex_engine::Engine::new_with_path(sheet, Some(path.clone())).expect("an engine");
    app.document_state.engines.insert(path.clone(), engine);
    let parts = app.document_state.engines[&path].document().symbols.len();

    replay(&mut app, seq);

    assert!(failure(&newest(&app)).contains("is not open"));
    assert_eq!(
        app.document_state.engines[&path].document().symbols.len(),
        parts
    );
}

#[test]
fn a_footprint_swap_replay_is_refused() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.path().to_string_lossy(),
        &[],
    );
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board_with_two_parts());
    let target = uuid::Uuid::from_u128(1);
    let mut template = app
        .document_state
        .pcb_board(&path)
        .expect("the board")
        .footprints[1]
        .clone();
    template.footprint_id = "New:Part".to_string();
    let _ = app.update(Message::Pcb(PcbMsg::FootprintSwap(
        FootprintSwapMsg::Resolved {
            board: path.clone(),
            footprints: vec![target],
            result: Ok(Box::new(template)),
        },
    )));
    let row = newest(&app);
    assert_eq!(row.command, "change_footprint");
    let id_of = |app: &Signex| {
        app.document_state
            .pcb_board(&path)
            .expect("the board")
            .footprints[0]
            .footprint_id
            .clone()
    };
    assert_eq!(id_of(&app), "New:Part");
    assert!(app.step_board_history(&path, true), "undone");
    assert_ne!(id_of(&app), "New:Part");

    replay(&mut app, row.seq);

    assert_ne!(id_of(&app), "New:Part", "Change Footprint is off the list");
    assert_not_replayable(&app);
}

/// DECISIONS 2026-11-22, "refuses unless proven safe": a command with no
/// target has nothing to prove unchanged, so it is refused too.
#[test]
fn a_command_with_no_target_is_refused() {
    let (mut app, _boot) = Signex::new();
    let mode = app.ui_state.selection_mode;
    let seq = app
        .record_command(
            "cycle_selection_mode",
            Map::new(),
            LogOutcome::Ok(None),
            Duration::ZERO,
            LogSource::Gui { window: None },
            None,
        )
        .expect("logged");

    let _ = app.handle_command_log_message(CommandLogMsg::ReplayRequested(seq));

    assert_eq!(app.ui_state.selection_mode, mode, "the command did not run");
    assert_not_replayable(&app);
    let log = &app.ui_state.command_log.log;
    assert_eq!(log.rows().count(), 2, "the replay is a new row");
    let again = log.rows().next_back().expect("the new row");
    assert_eq!(again.command, "cycle_selection_mode");
    assert_eq!(again.source, LogSource::Gui { window: None });
}

/// #2172, #2692: a query run from the window is refused, never answered, so
/// its row is a refusal with no result line under it.
#[test]
fn a_query_run_from_the_window_is_refused_with_no_result_line() {
    use crate::app::command::CommandOutcome;
    use crate::app::command::queries::tests::{app_with, path};
    let mut app = app_with(&[("a.snxsch", 100)]);
    let sheet = path("a.snxsch");
    let command = crate::keymap::AppCommandId::new("document_info").expect("a catalog id");
    let operand = format!("document={}", sheet.display());
    let args = crate::app::command::CommandArgs::parse_operands(&command, &[operand.as_str()])
        .expect("operands parse");
    let (outcome, _task) = app.dispatch_command_reporting(&command, args, None);
    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    let row = newest(&app);
    assert_eq!(row.command, "document_info");
    assert_eq!(row.source, LogSource::Gui { window: None });
    assert_eq!(
        failure(&row),
        "`document_info` is for agents and the CLI: it answers with data"
    );
    assert_eq!(row.result_line, None);
}
