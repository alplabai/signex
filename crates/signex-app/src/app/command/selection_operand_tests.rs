//! #2326 slice 6.P2b — the drawing order and Delete from their operands
//! (`document`, `ids`), as the CLI and an agent run them, and the menu's
//! Delete through the translator, which acts as the direct engine path did.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{
    Point, SchDrawing, SchematicSheet, SelectedItem, SelectedKind, Symbol, Wire,
};
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome, translator};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;

mod arranged;

const WIRE: u128 = 10;
const LOCKED_PART: u128 = 20;
const PART: u128 = 21;
/// A designator no other test logs, to count its lock notice.
const LOCKED_REF: &str = "R2326LOCK";

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn line(n: u128) -> SchDrawing {
    SchDrawing::Line {
        uuid: id(n),
        start: Point::new(n as f64, 0.0),
        end: Point::new(n as f64, 5.0),
        width: 0.25,
        stroke_color: None,
        locked: false,
    }
}

/// Sheet `n` (its document id, as a load gives every sheet one): drawings
/// 1..=3, a wire, a locked part and a free one.
fn sheet(n: u128) -> SchematicSheet {
    let part = |n: u128, reference: &str, locked: bool| Symbol {
        uuid: id(n),
        lib_id: "Device:R".into(),
        reference: reference.into(),
        position: Point::new(50.0 + n as f64, 50.0),
        locked,
        ..Default::default()
    };
    SchematicSheet {
        uuid: id(n),
        drawings: (1..=3).map(line).collect(),
        wires: vec![Wire {
            uuid: id(WIRE),
            start: Point::new(0.0, 20.0),
            end: Point::new(10.0, 20.0),
            stroke_width: 0.25,
            ..Default::default()
        }],
        symbols: vec![part(LOCKED_PART, LOCKED_REF, true), part(PART, "R2", false)],
        ..SchematicSheet::default()
    }
}

/// Sheets `a` and `b` open, `b` in view.
fn two_sheets(dir: &Path) -> (Signex, PathBuf, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let (a, b) = (dir.join("a.snxsch"), dir.join("b.snxsch"));
    add_sheet_with(&mut app, &a, sheet(0xa00));
    add_sheet_with(&mut app, &b, sheet(0xb00));
    (app, a, b)
}

fn by_operands(app: &mut Signex, command: &str, document: &Path, ids: &[u128]) -> CommandOutcome {
    let command = AppCommandId::new(command).expect("a catalog id");
    let document = format!("document={}", document.display());
    let ids: Vec<String> = ids.iter().map(|n| id(*n).to_string()).collect();
    let ids = format!("ids={}", ids.join(","));
    let args = CommandArgs::parse_operands(&command, &[document.as_str(), ids.as_str()])
        .expect("operands parse");
    app.run_operands(&command, &args).0
}

fn sheet_at<'a>(app: &'a Signex, path: &Path) -> &'a SchematicSheet {
    app.document_state.engines[path].document()
}

fn order(app: &Signex, path: &Path) -> Vec<u128> {
    let drawings = &sheet_at(app, path).drawings;
    drawings.iter().map(|d| d.uuid().as_u128()).collect()
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn an_agent_orders_the_drawings_of_a_sheet_not_in_view() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, b) = two_sheets(dir.path());
    let outcome = by_operands(&mut app, "bring_drawings_to_front", &a, &[1]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(order(&app, &a), [2, 3, 1]);
    assert_eq!(order(&app, &b), [1, 2, 3], "the sheet in view is untouched");
    assert_eq!(
        app.document_state.engines[&a].undo_position(),
        1,
        "one step"
    );
}

#[test]
fn a_uuid_that_is_no_drawing_of_the_sheet_refuses_the_order() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, _) = two_sheets(dir.path());
    let why = refusal(by_operands(
        &mut app,
        "send_drawings_to_back",
        &a,
        &[3, WIRE],
    ));
    assert!(why.contains("names nothing on the sheet"), "{why}");
    assert_eq!(order(&app, &a), [1, 2, 3]);
}

/// The answer names the document, the drawings and whether the order changed;
/// a drawing already in front adds no undo step. The person's selection and
/// view stay.
#[test]
fn a_drawing_order_answers_whether_it_changed_and_leaves_the_persons_selection() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, b) = two_sheets(dir.path());
    let selected = vec![SelectedItem::new(id(1), SelectedKind::Drawing)];
    app.interaction_state.active_canvas_mut().selected = selected.clone();
    for changed in [true, false] {
        let outcome = by_operands(&mut app, "bring_drawings_to_front", &a, &[1]);
        let CommandOutcome::Answered(answer) = outcome else {
            panic!("not answered: {outcome:?}");
        };
        assert_eq!(
            answer,
            serde_json::json!({"document": a, "ids": [id(1)], "changed": changed})
        );
        assert_eq!(app.document_state.engines[&a].undo_position(), 1);
    }
    assert_eq!(app.interaction_state.active_canvas().selected, selected);
    assert_eq!(app.document_state.active_path.as_ref(), Some(&b));
}

/// As a delete: an unknown drawing is named first, then the lease, then the
/// read-only sheet.
#[test]
fn a_drawing_order_names_the_unknown_drawing_then_the_lease_then_the_read_only_sheet() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host, release};
    let dir = tempfile::tempdir().unwrap();
    let (host, book) = holder_host();
    let app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let mut app = app.with_extensions(host);
    let path = dir.path().join("newer.snxsch");
    let mut newer = sheet(0xc00);
    newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
    add_sheet_with(&mut app, &path, newer);
    hold(&book, &path);
    let mut order_of =
        |n: u128| refusal(by_operands(&mut app, "send_drawings_to_back", &path, &[n]));

    let unknown = order_of(999);
    assert!(unknown.contains("names nothing on the sheet"), "{unknown}");
    let held = order_of(3);
    assert!(held.contains(HELD_REASON), "{held}");
    release(&book);
    let read_only = order_of(3);
    assert!(read_only.contains("read-only"), "{read_only}");
    assert_eq!(order(&app, &path), [1, 2, 3]);
}

#[test]
fn an_agent_deletes_sheet_objects_by_uuid_on_a_sheet_not_in_view() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, b) = two_sheets(dir.path());
    let outcome = by_operands(&mut app, "delete_selection", &a, &[WIRE, PART, 2]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let left = sheet_at(&app, &a);
    assert!(left.wires.is_empty());
    assert_eq!(left.symbols.len(), 1, "only the free part goes");
    assert_eq!(order(&app, &a), [1, 3]);
    assert_eq!(
        sheet_at(&app, &b).wires.len(),
        1,
        "the sheet in view keeps its own"
    );
    assert_eq!(
        app.document_state.engines[&a].undo_position(),
        1,
        "one step"
    );
}

#[test]
fn a_uuid_that_names_nothing_refuses_the_whole_delete() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, _) = two_sheets(dir.path());
    let why = refusal(by_operands(&mut app, "delete_selection", &a, &[WIRE, 999]));
    assert!(why.contains("names nothing on the sheet"), "{why}");
    assert_eq!(sheet_at(&app, &a).wires.len(), 1);
}

/// Inventory question 4: `ids` is the whole target list. A request for sheet
/// `a` leaves what the person selected on `b`, though `a` holds an object of
/// the same id, and what the person looks at.
#[test]
fn a_delete_on_another_sheet_leaves_the_persons_selection_and_view() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, b) = two_sheets(dir.path());
    let selected = vec![SelectedItem::new(id(WIRE), SelectedKind::Wire)];
    app.interaction_state.active_canvas_mut().selected = selected.clone();
    let tab = app.document_state.active_tab;

    let outcome = by_operands(&mut app, "delete_selection", &a, &[WIRE]);

    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(
        answer,
        serde_json::json!({"document": a, "ids": [id(WIRE)], "changed": true})
    );
    assert!(sheet_at(&app, &a).wires.is_empty(), "the wire of `a` went");
    assert_eq!(sheet_at(&app, &b).wires.len(), 1, "the wire of `b` stays");
    assert_eq!(app.interaction_state.active_canvas().selected, selected);
    assert_eq!(app.document_state.active_path.as_ref(), Some(&b));
    assert_eq!(app.document_state.active_tab, tab);
}

/// One delete by a command client, on the sheet in view and on another: the
/// request's own labelled undo step, which the client's `revert` takes back.
/// Run below the request path, which would group and label a plain step too.
#[test]
fn a_clients_delete_is_its_own_step_on_the_sheet_in_view_and_on_another() {
    for (file, target) in [("b.snxsch", PART), ("a.snxsch", WIRE)] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, b) = two_sheets(dir.path());
        // The socket reaches only the sheets of an open project.
        let folder = dir.path().to_string_lossy();
        let listing = app_workspace(&folder, &["a.snxsch", "b.snxsch"]);
        app.document_state.projects = listing.document_state.projects;
        let selected = vec![SelectedItem::new(id(WIRE), SelectedKind::Wire)];
        app.interaction_state.active_canvas_mut().selected = selected.clone();
        let sheet = dir.path().join(file);
        let content = |app: &Signex| serde_json::to_value(sheet_at(app, &sheet)).unwrap();
        let before = content(&app);
        app.agent.serving = true;

        let outcome = by_operands(&mut app, "delete_selection", &sheet, &[target]);

        let CommandOutcome::Answered(answer) = outcome else {
            panic!("{file}: not answered: {outcome:?}");
        };
        assert_eq!(answer["changed"], true, "{file}: {answer}");
        let engine = &app.document_state.engines[&sheet];
        assert!(engine.item_by_uuid(id(target)).is_none(), "{file}: it went");
        assert_eq!(engine.undo_position(), 1, "{file}: one step");
        let group = engine.next_undo_group().expect("a grouped step");
        let label = app.document_state.agent_edits.labels.get(&group);
        let expected = format!("Command client: delete_selection on {file}");
        assert_eq!(label, Some(&expected));
        assert_eq!(app.document_state.agent_edits.target, None, "{file}");
        assert_eq!(app.document_state.edit_path(), Some(b.as_path()), "{file}");
        let left = &app.interaction_state.active_canvas().selected;
        assert_eq!(left, &selected, "{file}: the person's selection");

        let revert = AppCommandId::new("revert").expect("a catalog id");
        let document = format!("document={}", sheet.display());
        let step = format!("group={}", group.get());
        let args = CommandArgs::parse_operands(&revert, &[document.as_str(), step.as_str()])
            .expect("operands parse");
        let outcome = app.run_operands(&revert, &args).0;
        let CommandOutcome::Answered(answer) = outcome else {
            panic!("{file}: not taken back: {outcome:?}");
        };
        assert_eq!(answer["reverted"], true, "{file}: {answer}");
        assert_eq!(content(&app), before, "{file}: as it was");
        assert_eq!(app.document_state.engines[&sheet].undo_position(), 0);
    }
}

/// As the sheet's: a request for a board not in view leaves the selection on
/// the board in view.
#[test]
fn a_delete_on_another_board_leaves_the_persons_selection_and_view() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a) = app_with_board(dir.path());
    let b = dir.path().join("other.snxpcb");
    app.open_pcb_tab(b.clone(), "other".into(), board());
    app.select_pcb_items(&[ItemRef::Footprint(id(1))]);
    let before = live(&app, &b);

    let outcome = by_operands(&mut app, "delete_selection", &a, &[1]);

    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(
        answer,
        serde_json::json!({"document": a, "ids": [id(1)], "changed": true})
    );
    assert_eq!(undo_len(&app, &a), 1, "one step on `a`");
    assert_eq!(live(&app, &b), before, "`b` is untouched");
    let selection = app.interaction_state.pcb_selection.selection();
    let left: Vec<ItemRef> = selection.items().collect();
    assert_eq!(left, [ItemRef::Footprint(id(1))]);
    assert_eq!(app.active_tab_path(), Some(b));
}

/// What Delete names first when several things bar it: an unknown object,
/// then the lease, then a read-only sheet, as a click does.
#[test]
fn a_delete_names_the_unknown_object_then_the_lease_then_the_read_only_sheet() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host, release};
    let dir = tempfile::tempdir().unwrap();
    let (host, book) = holder_host();
    let app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let mut app = app.with_extensions(host);
    let path = dir.path().join("newer.snxsch");
    let mut newer = sheet(0xc00);
    newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
    add_sheet_with(&mut app, &path, newer);
    hold(&book, &path);

    let unknown = refusal(by_operands(&mut app, "delete_selection", &path, &[999]));
    assert!(unknown.contains("names nothing on the sheet"), "{unknown}");
    let held = refusal(by_operands(&mut app, "delete_selection", &path, &[WIRE]));
    assert!(held.contains(HELD_REASON), "{held}");
    release(&book);
    let read_only = refusal(by_operands(&mut app, "delete_selection", &path, &[WIRE]));
    assert!(read_only.contains("read-only"), "{read_only}");
    assert_eq!(sheet_at(&app, &path).wires.len(), 1);
}

/// The menu's Delete on a wire, a locked part's designator and a free
/// part's value deletes what the direct engine path deleted (the wire),
/// names the lock in Messages as it did, clears the selection and adds one
/// undo step: the old path, still Cut's, is the reference.
#[test]
fn the_menu_delete_on_a_sheet_acts_as_the_direct_engine_path() {
    let selection = [
        SelectedItem::new(id(WIRE), SelectedKind::Wire),
        SelectedItem::new(id(LOCKED_PART), SelectedKind::SymbolRefField),
        SelectedItem::new(id(PART), SelectedKind::SymbolValField),
    ];
    let menu = sheet_delete(&selection, true);
    assert_eq!(menu, sheet_delete(&selection, false));
    assert!(menu.1.is_empty() && menu.2 == 1 && menu.3 == 1, "{menu:?}");
}

/// A selected object the sheet no longer holds (an agent deleted it) is
/// left out: the menu's Delete still deletes the wire and clears the
/// selection, as the direct engine path did.
#[test]
fn the_menu_delete_leaves_out_a_selected_object_the_sheet_lost() {
    let selection = [
        SelectedItem::new(id(WIRE), SelectedKind::Wire),
        SelectedItem::new(id(999), SelectedKind::Wire),
    ];
    let menu = sheet_delete(&selection, true);
    assert_eq!(menu, sheet_delete(&selection, false));
    assert!(!menu.0.contains(&id(WIRE).to_string()), "the wire went");
    assert!(menu.1.is_empty() && menu.2 == 1, "{menu:?}");
}

/// Delete `selection` on sheet `b` by the menu (`translated`) or the direct
/// engine path: the sheet after, the selection after, the undo steps and
/// how often Messages named the locked part.
fn sheet_delete(
    selection: &[SelectedItem],
    translated: bool,
) -> (String, Vec<SelectedItem>, usize, usize) {
    // #4135: counts only this thread's lines; the sibling delete tests name
    // the same locked part at the same time.
    let scope = crate::test_scope::TestScope::begin();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _, b) = two_sheets(dir.path());
    app.interaction_state.active_canvas_mut().selected = selection.to_vec();
    let named = scope.count(LOCKED_REF);
    if translated {
        let _ = app.update(Message::Edit(EditMsg::DeleteSelected));
        assert!(translator::ran("delete_selection"));
    } else {
        app.handle_selection_delete_requested();
    }
    let said = scope.count(LOCKED_REF) - named;
    let left = serde_json::to_string(sheet_at(&app, &b)).unwrap();
    let selected = app.interaction_state.active_canvas().selected.clone();
    let steps = app.document_state.engines[&b].undo_position();
    (left, selected, steps, said)
}

/// A board designator no other test logs.
const LOCKED_FOOTPRINT: &str = "U2326LOCKED";

/// U1 free at (10, 10), the locked part at (30, 10), one pad each.
fn board() -> signex_types::pcb::PcbBoard {
    let footprint = |n: u128, x: f64, locked: bool| {
        let reference = if locked { LOCKED_FOOTPRINT } else { "U1" };
        serde_json::json!({
            "uuid": id(n), "reference": reference, "position": {"x": x, "y": 10.0},
            "rotation": 0.0, "layer": "TopCopper", "locked": locked,
            "pads": [{"uuid": id(n * 16), "number": "1", "pad_type": "smd", "shape": "rect",
                      "position": {"x": 1.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
                      "drill": null, "layers": ["TopCopper"]}]
        })
    };
    serde_json::from_value(serde_json::json!({
        "uuid": id(100),
        "footprints": [footprint(1, 10.0, false), footprint(2, 30.0, true)],
        "rooms": [{"uuid": id(ROOM), "name": "R", "colour": "#2CA8B8",
                   "outline": {"Rect": {"x_mm": 0.0, "y_mm": 0.0, "w_mm": 5.0, "h_mm": 5.0}}}]
    }))
    .unwrap()
}

/// A room of the board: Delete removes it and leaves its parts (#2693).
const ROOM: u128 = 300;

fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    (app, path)
}

fn live(app: &Signex, path: &Path) -> String {
    serde_json::to_string(app.document_state.pcb_board(path).expect("board")).unwrap()
}

fn undo_len(app: &Signex, path: &Path) -> usize {
    let engine = app.document_state.board_engine(path).expect("engine");
    engine.undo_len()
}

/// #2693: Delete on a selected room removes the room alone, as one undo
/// step; the parts stay where they are, and undo and redo step it.
#[test]
fn the_menu_delete_of_a_selected_room_removes_only_the_room() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = live(&app, &path);
    let parts = |app: &Signex| {
        let board = app.document_state.pcb_board(&path).expect("board");
        serde_json::to_string(&board.footprints).unwrap()
    };
    let parts_before = parts(&app);
    app.select_pcb_items(&[ItemRef::Room(id(ROOM))]);
    let _ = app.update(Message::Edit(EditMsg::DeleteSelected));
    let rooms = |app: &Signex| {
        app.document_state
            .pcb_board(&path)
            .expect("board")
            .rooms
            .len()
    };
    assert_eq!(rooms(&app), 0, "the room went");
    assert_eq!(parts(&app), parts_before, "the parts stay");
    assert_eq!(undo_len(&app, &path), 1, "one undo step");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(live(&app, &path), before, "undo puts it back");
    let _ = app.update(Message::Edit(EditMsg::Redo));
    assert_eq!(rooms(&app), 0, "redo takes it again");
}

/// #2693: Delete is enabled for a selection of one unlocked room, and
/// greyed for a locked one.
#[test]
fn delete_is_enabled_for_an_unlocked_room_and_greyed_for_a_locked_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = app_with_board(dir.path());
    app.select_pcb_items(&[ItemRef::Room(id(ROOM))]);
    assert!(app.pcb_targets(None).deletable, "an unlocked room");

    let other = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&other.path().to_string_lossy(), &[]);
    let mut locked = board();
    locked.rooms[0].locked = true;
    app.open_pcb_tab(other.path().join("board.snxpcb"), "board".into(), locked);
    app.select_pcb_items(&[ItemRef::Room(id(ROOM))]);
    assert!(!app.pcb_targets(None).deletable, "a locked room");
}

/// #2693: a locked room refuses the delete and the board is unchanged.
#[test]
fn a_locked_room_refuses_the_delete() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    let mut locked = board();
    locked.rooms[0].locked = true;
    app.open_pcb_tab(path.clone(), "board".into(), locked);
    let before = live(&app, &path);
    let why = refusal(by_operands(&mut app, "delete_selection", &path, &[ROOM]));
    assert!(why.contains("locked"), "{why}");
    assert_eq!(live(&app, &path), before);
    assert_eq!(undo_len(&app, &path), 0);
}

#[test]
fn the_menu_delete_on_a_board_matches_its_operand_form_and_clears_the_selection() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    // #2693: the selected room goes with the part, as one step; the
    // selection clears.
    app.select_pcb_items(&[ItemRef::Footprint(id(1)), ItemRef::Room(id(ROOM))]);
    let selected = app.with_pcb_selection(|sel, _| sel.selection().items().count());
    assert_eq!(selected, Some(2));
    let _ = app.update(Message::Edit(EditMsg::DeleteSelected));
    assert!(translator::ran("delete_selection"));
    let selected = app.with_pcb_selection(|sel, _| sel.selection().items().count());
    assert_eq!(selected, Some(0), "the selection clears");
    let board = app.document_state.pcb_board(&path).expect("board");
    assert!(board.rooms.is_empty(), "the room went");
    assert_eq!(undo_len(&app, &path), 1, "one undo step");

    let other = tempfile::tempdir().unwrap();
    let (mut agent, agent_path) = app_with_board(other.path());
    let outcome = by_operands(&mut agent, "delete_selection", &agent_path, &[1, ROOM]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(live(&app, &path), live(&agent, &agent_path));
}

/// The locked part is refused in Messages in the menu's own words, as
/// before the translator.
#[test]
fn the_menu_delete_of_a_locked_part_says_why_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = live(&app, &path);
    app.select_pcb_items(&[ItemRef::Footprint(id(2))]);
    let said = crate::diagnostics::logged_count(LOCKED_FOOTPRINT);
    let _ = app.update(Message::Edit(EditMsg::DeleteSelected));
    assert_eq!(crate::diagnostics::logged_count(LOCKED_FOOTPRINT), said + 1);
    let line = format!("Delete: {LOCKED_FOOTPRINT}");
    assert_eq!(
        crate::diagnostics::logged_count(&line),
        1,
        "the menu's words"
    );
    assert_eq!(live(&app, &path), before);
}

/// #4211: a solid zone with a corner the geometry cannot hold is not picked
/// on the canvas; `delete_selection` removes it by its id, as the fab
/// outputs' refusal says.
#[test]
fn a_zone_the_canvas_cannot_select_is_deleted_by_its_id() {
    const ZONE: u128 = 0x4211;
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    let mut far = board();
    far.zones = vec![
        serde_json::from_value(serde_json::json!({
            "uuid": id(ZONE), "net": 0, "layer": "TopCopper", "fill_type": "solid",
            "outline": [{"x": 1.0, "y": 1.0}, {"x": 9.0, "y": 1.0}, {"x": 2_000_000.0, "y": 9.0}],
        }))
        .expect("a zone"),
    ];
    let kind = pcb_geom::PickKind::of_zone(&far.zones[0]).expect("a kind");
    app.open_pcb_tab(path.clone(), "board".into(), far);
    app.select_pcb_items(&[ItemRef::Zone {
        zone: id(ZONE),
        kind,
    }]);
    let selected = app.with_pcb_selection(|sel, _| sel.selection().items().count());
    assert_eq!(selected, Some(0), "the canvas does not hold it");

    let outcome = by_operands(&mut app, "delete_selection", &path, &[ZONE]);

    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let zones = |app: &Signex| {
        let board = app.document_state.pcb_board(&path).expect("board");
        board.zones.len()
    };
    assert_eq!(zones(&app), 0, "the zone went");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(zones(&app), 1, "undo puts it back");
}

#[test]
fn a_board_uuid_that_is_no_item_refuses_the_delete() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = live(&app, &path);
    // A pad's uuid: a pad goes with its footprint, it is no board item.
    let why = refusal(by_operands(&mut app, "delete_selection", &path, &[1, 16]));
    assert!(why.contains("names nothing on the board"), "{why}");
    assert_eq!(live(&app, &path), before);
}

/// A board edit drops what it removed from the person's selection, so the
/// menu's Delete never names a uuid the board lost (its
/// `board-target-unknown` refusal stays the CLI's and the agent's).
#[test]
fn a_board_edit_drops_what_it_removed_from_the_selection() {
    use signex_engine::pcb::{BoardCommand, BoardItemId};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    app.select_pcb_items(&[ItemRef::Footprint(id(1)), ItemRef::Footprint(id(2))]);
    let removed = BoardCommand::DeleteItems {
        items: vec![BoardItemId::Footprint(id(1))],
    };
    app.execute_board_commands(&path, vec![removed], None)
        .expect("the footprint goes");
    let selection = app.interaction_state.pcb_selection.selection();
    let left: Vec<ItemRef> = selection.items().collect();
    assert_eq!(left, [ItemRef::Footprint(id(2))]);
}
