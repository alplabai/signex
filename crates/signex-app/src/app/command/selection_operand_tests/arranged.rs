//! The drawing order of objects named by `ids` on the `document` named, as
//! an agent and the CLI run it (#2326): never the person's selection.

use signex_types::schematic::Junction;

use super::*;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host, release};

const JUNCTION: u128 = 30;

/// Each command with operands that change sheet `a`: the ids named.
const ON_A_SHEET: &[(&str, &[u128])] = &[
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
