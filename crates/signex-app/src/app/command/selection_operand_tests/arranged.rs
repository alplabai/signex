//! The drawing order and the alignment of objects named by `ids` on the
//! `document` named, as an agent and the CLI run them (#2326): never the
//! person's selection.

use signex_types::schematic::Junction;

use super::*;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host, release};

const JUNCTION: u128 = 30;

/// Each command with operands that change sheet `a`: the ids named.
const ON_A_SHEET: &[(&str, &[u128])] = &[
    ("align_left", &[1, 2]),
    ("align_right", &[1, 2]),
    ("align_top", &[PART, 1]),
    ("align_bottom", &[PART, 1]),
    ("align_horizontal_centers", &[1, 3]),
    ("align_vertical_centers", &[PART, 1]),
    ("distribute_horizontally", &[1, 2, PART]),
    ("distribute_vertically", &[1, PART, WIRE]),
    ("align_to_grid", &[1]),
    ("bring_to_front", &[1, LOCKED_PART]),
    ("move_to_front", &[LOCKED_PART]),
    ("send_to_back", &[PART]),
];

fn answered(outcome: CommandOutcome) -> serde_json::Value {
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    answer
}

fn parts(app: &Signex, path: &Path) -> Vec<u128> {
    let symbols = &sheet_at(app, path).symbols;
    symbols.iter().map(|s| s.uuid.as_u128()).collect()
}

/// What an agent asks of sheet `a` happens there, as one undo step; what the
/// person looks at, has selected and has set stays.
#[test]
fn each_command_changes_the_sheet_named_and_leaves_the_persons_view() {
    for (command, ids) in ON_A_SHEET {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, a, b) = two_sheets(dir.path());
        let selected = vec![SelectedItem::new(id(WIRE), SelectedKind::Wire)];
        app.interaction_state.active_canvas_mut().selected = selected.clone();
        let tab = app.document_state.active_tab;
        let text = |app: &Signex, path: &Path| serde_json::to_string(sheet_at(app, path)).unwrap();
        let (a_before, b_before) = (text(&app, &a), text(&app, &b));

        let answer = answered(by_operands(&mut app, command, &a, ids));

        let named: Vec<Uuid> = ids.iter().map(|n| id(*n)).collect();
        assert_eq!(answer["document"], serde_json::json!(a), "{command}");
        assert_eq!(answer["ids"], serde_json::json!(named), "{command}");
        assert_eq!(answer["changed"], true, "{command}: {answer}");
        assert_ne!(text(&app, &a), a_before, "{command}");
        assert_eq!(text(&app, &b), b_before, "{command}: the sheet in view");
        assert_eq!(app.document_state.engines[&a].undo_position(), 1);
        assert_eq!(app.interaction_state.active_canvas().selected, selected);
        assert_eq!(app.document_state.active_path.as_ref(), Some(&b));
        assert_eq!(app.document_state.active_tab, tab, "{command}");
        let engine = app.document_state.engines.get_mut(&a).unwrap();
        engine.undo().unwrap();
        assert_eq!(text(&app, &a), a_before, "{command}: one undo puts it back");
    }
}

/// An unknown uuid next to a good one refuses the whole command, before the
/// lease and the read-only sheet are named.
#[test]
fn an_unknown_uuid_refuses_the_whole_command_before_the_sheet_is_asked() {
    for (command, ids) in ON_A_SHEET {
        let dir = tempfile::tempdir().unwrap();
        let (host, book) = holder_host();
        let app = app_workspace(&dir.path().to_string_lossy(), &[]);
        let mut app = app.with_extensions(host);
        let path = dir.path().join("newer.snxsch");
        let mut newer = sheet(0xc00);
        newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
        add_sheet_with(&mut app, &path, newer);
        let before = serde_json::to_string(sheet_at(&app, &path)).unwrap();
        hold(&book, &path);

        let with_unknown: Vec<u128> = ids.iter().copied().chain([999]).collect();
        let unknown = refusal(by_operands(&mut app, command, &path, &with_unknown));
        assert!(unknown.contains("names nothing on the sheet"), "{unknown}");
        let held = refusal(by_operands(&mut app, command, &path, ids));
        assert!(held.contains(HELD_REASON), "{command}: {held}");
        release(&book);
        let read_only = refusal(by_operands(&mut app, command, &path, ids));
        assert!(read_only.contains("read-only"), "{command}: {read_only}");

        let after = serde_json::to_string(sheet_at(&app, &path)).unwrap();
        assert_eq!(after, before, "{command}");
    }
}

/// Each object moves within its own kind, in the order named, and a locked
/// one moves too, as for the person.
#[test]
fn the_drawing_order_moves_each_kind_and_a_locked_part() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, _) = two_sheets(dir.path());
    let answer = answered(by_operands(
        &mut app,
        "bring_to_front",
        &a,
        &[2, 1, LOCKED_PART],
    ));
    assert_eq!(answer["skipped"], serde_json::json!([]));
    assert_eq!(parts(&app, &a), [PART, LOCKED_PART]);
    assert_eq!(order(&app, &a)[0], 3, "the drawing not named is behind");

    let again = answered(by_operands(&mut app, "bring_to_front", &a, &[LOCKED_PART]));
    assert_eq!(again["changed"], false, "already in front: {again}");
    assert_eq!(app.document_state.engines[&a].undo_position(), 1);
}

/// [`by_operands`] with the text operands `more` beside `ids`.
fn by_more_operands(
    app: &mut Signex,
    command: &str,
    document: &Path,
    ids: &[u128],
    more: &[&str],
) -> CommandOutcome {
    let command = AppCommandId::new(command).expect("a catalog id");
    let ids: Vec<String> = ids.iter().map(|n| id(*n).to_string()).collect();
    let mut texts = vec![
        format!("document={}", document.display()),
        format!("ids={}", ids.join(",")),
    ];
    texts.extend(more.iter().map(|text| text.to_string()));
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    app.run_operands(&command, &args).0
}

/// A locked part stays, the rest is lined up with it, and the answer names
/// it; with nothing but locked parts to move nothing changes.
#[test]
fn an_alignment_names_the_locked_part_it_left() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, a, _) = two_sheets(dir.path());
    let answer = answered(by_operands(
        &mut app,
        "align_right",
        &a,
        &[LOCKED_PART, PART],
    ));
    assert_eq!(answer["skipped"], serde_json::json!([LOCKED_REF]));
    assert_eq!(answer["changed"], false, "{answer}");
    let answer = answered(by_operands(
        &mut app,
        "align_right",
        &a,
        &[LOCKED_PART, 1, PART],
    ));
    assert_eq!(answer["skipped"], serde_json::json!([LOCKED_REF]));
    assert_eq!(answer["changed"], true, "{answer}");
    let at = |n: u128| {
        let mut symbols = sheet_at(&app, &a).symbols.iter();
        symbols
            .find(|s| s.uuid == id(n))
            .map(|s| s.position)
            .unwrap()
    };
    assert_eq!(at(LOCKED_PART), Point::new(70.0, 50.0));
    assert_eq!(at(PART), Point::new(71.0, 50.0));
}

/// Neither the grid nor the "keep wires" choice of the person's window
/// reaches an agent's alignment.
#[test]
fn an_alignment_to_the_grid_uses_the_grid_of_the_sheet_named() {
    for (person_mm, more, x) in [
        (10.0, &[][..], 72.0),
        (3.0, &[][..], 72.0),
        (10.0, &["grid_spacing=5"][..], 70.0),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _, _) = two_sheets(dir.path());
        let path = dir.path().join("c.snxsch");
        let mut on_two = sheet(0xc00);
        on_two.grid_mm = 2.0;
        add_sheet_with(&mut app, &path, on_two);
        app.ui_state.grid_size_mm = person_mm;
        let outcome = by_more_operands(&mut app, "align_to_grid", &path, &[PART], more);
        assert_eq!(answered(outcome)["changed"], true);
        let part = sheet_at(&app, &path).symbols[1].position;
        assert_eq!(part, Point::new(x, 50.0), "{person_mm} {more:?}");
    }
}

/// U1 at (10, 10) and U2 at (30, 20), both free.
fn free_board() -> signex_types::pcb::PcbBoard {
    let mut free = board();
    free.footprints[1].locked = false;
    free.footprints[1].reference = "U2".into();
    free.footprints[1].position.y = 20.0;
    free
}

/// Each command with operands that change [`free_board`].
const ON_A_BOARD: &[(&str, &[u128])] = &[
    ("align_left", &[1, 2]),
    ("align_right", &[1, 2]),
    ("align_top", &[1, 2]),
    ("align_bottom", &[1, 2]),
    ("align_horizontal_centers", &[1, 2]),
    ("align_vertical_centers", &[1, 2]),
];

/// As on a sheet: the board named changes in one step, the board in view and
/// what is selected on it stay.
#[test]
fn each_command_changes_the_board_named_and_leaves_the_persons_view() {
    for (command, ids) in ON_A_BOARD {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
        let (a, b) = (dir.path().join("a.snxpcb"), dir.path().join("b.snxpcb"));
        app.open_pcb_tab(a.clone(), "a".into(), free_board());
        app.open_pcb_tab(b.clone(), "b".into(), free_board());
        app.select_pcb_items(&[ItemRef::Footprint(id(1))]);
        let (a_before, b_before) = (live(&app, &a), live(&app, &b));

        let answer = answered(by_operands(&mut app, command, &a, ids));

        assert_eq!(answer["changed"], true, "{command}: {answer}");
        assert_eq!(answer["skipped"], serde_json::json!([]), "{command}");
        assert_ne!(live(&app, &a), a_before, "{command}");
        assert_eq!(undo_len(&app, &a), 1, "{command}: one step");
        assert_eq!(live(&app, &b), b_before, "{command}: the board in view");
        let selection = app.interaction_state.pcb_selection.selection();
        let left: Vec<ItemRef> = selection.items().collect();
        assert_eq!(left, [ItemRef::Footprint(id(1))], "{command}");
        assert_eq!(app.active_tab_path(), Some(b), "{command}");
    }
}

/// A locked footprint, a uuid that is no footprint and an operand that says
/// nothing on a board each refuse the whole command.
#[test]
fn a_board_command_refuses_whole() {
    for (command, _) in ON_A_BOARD {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_with_board(dir.path());
        let before = live(&app, &path);
        let locked = refusal(by_operands(&mut app, command, &path, &[1, 2]));
        assert!(locked.contains(LOCKED_FOOTPRINT), "{command}: {locked}");
        let room = refusal(by_operands(&mut app, command, &path, &[1, ROOM]));
        assert!(room.contains(&id(ROOM).to_string()), "{command}: {room}");
        let wires = by_more_operands(&mut app, command, &path, &[1], &["keep_wires=true"]);
        let wires = refusal(wires);
        assert!(wires.contains("`keep_wires`"), "{command}: {wires}");
        assert_eq!(live(&app, &path), before, "{command}");
        assert_eq!(undo_len(&app, &path), 0, "{command}");
    }
}

/// An object drawn in no order is passed over and the answer names it.
#[test]
fn an_object_without_a_drawing_order_is_named_in_the_answer() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _, _) = two_sheets(dir.path());
    let path = dir.path().join("c.snxsch");
    let mut with_junction = sheet(0xc00);
    with_junction.junctions.push(Junction {
        uuid: id(JUNCTION),
        ..Default::default()
    });
    add_sheet_with(&mut app, &path, with_junction);
    let answer = answered(by_operands(
        &mut app,
        "send_to_back",
        &path,
        &[JUNCTION, PART],
    ));
    assert_eq!(answer["changed"], true, "{answer}");
    assert_eq!(answer["skipped"], serde_json::json!([id(JUNCTION)]));
    assert_eq!(parts(&app, &path), [PART, LOCKED_PART]);
}
