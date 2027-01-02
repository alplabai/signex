//! What a person's align, drawing order, turn and mirror do on a sheet with
//! locked objects, objects already in line, their own grid and wires kept or
//! not (#2326): pinned before the commands take their targets by id, and the
//! same after.

use signex_i18n::ids;
use signex_types::schematic::Wire;

use super::*;

/// One thing a person does in the window.
type Act = fn(&mut Signex);

/// The sheet in view with `change` made to it before it was saved.
fn app_changed(bars: Bars, change: impl FnOnce(&mut SchematicSheet)) -> Signex {
    app_barred_after(bars, |app| {
        let mut sheet = app.document_state.engines[&path(FILE)].document().clone();
        change(&mut sheet);
        let engine = Engine::new(sheet).expect("engine");
        app.document_state.engines.insert(path(FILE), engine);
    })
}

fn free() -> Signex {
    app_barred(bars(false, false, false))
}

fn with_text_part_locked() -> Signex {
    app_changed(bars(false, false, false), |sheet| {
        let part = sheet.symbols.iter_mut().find(|s| s.uuid == TEXT_PART);
        part.expect("the part").locked = true;
    })
}

fn part(app: &Signex, id: Uuid) -> &Symbol {
    let symbols = &app.document_state.engines[&path(FILE)].document().symbols;
    symbols.iter().find(|s| s.uuid == id).expect("the part")
}

fn at(app: &Signex, id: Uuid) -> (f64, f64) {
    let Point { x, y } = part(app, id).position;
    (x, y)
}

fn assert_at(app: &Signex, id: Uuid, (x, y): (f64, f64)) {
    let (is_x, is_y) = at(app, id);
    assert!(
        (is_x - x).abs() < 1e-6 && (is_y - y).abs() < 1e-6,
        "({is_x}, {is_y}) is not ({x}, {y})"
    );
}

/// The three named parts as they lie, in drawing order.
fn placed(app: &Signex) -> Vec<(Uuid, f64, f64, f64, bool, bool)> {
    let symbols = &app.document_state.engines[&path(FILE)].document().symbols;
    (symbols.iter())
        .filter(|s| [PART, TEXT_PART, LOCKED].contains(&s.uuid))
        .map(|s| {
            let Point { x, y } = s.position;
            (s.uuid, x, y, s.rotation, s.mirror_x, s.mirror_y)
        })
        .collect()
}

fn run_command(app: &mut Signex, id: &str) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    app.dispatch_command_reporting(&command, CommandArgs::none(), None)
        .0
}

/// The ids that name one behaviour twice leave the same sheet.
#[test]
fn each_twin_id_does_what_its_twin_does() {
    for (id, twin) in [
        ("bring_to_front", "move_to_front"),
        ("rotate_counterclockwise", "rotate_selection"),
        ("rotate_clockwise", "rotate_selection_cw"),
        ("mirror_x", "flip_selected_x"),
        ("mirror_y", "flip_selected_y"),
    ] {
        let after = |id: &str| {
            let mut app = free();
            select_parts(&mut app, &[PART]);
            assert_eq!(run_command(&mut app, id), CommandOutcome::Ran, "{id}");
            placed(&app)
        };
        assert_eq!(after(id), after(twin), "{id} and {twin}");
        assert_ne!(after(id), placed(&free()), "{id} did nothing");
    }
}

/// The keys, the menus, the Active Bar and the mirror boxes of Properties run
/// the command's operand handler, not a path of their own.
#[test]
fn a_persons_turn_and_alignment_run_the_command_itself() {
    let runs: [(&str, Act); 4] = [
        ("align_right", align_right),
        ("rotate_clockwise", turn_clockwise),
        ("mirror_x", mirror_left_right),
        ("mirror_y", mirror_x_in_panel),
    ];
    for (command, run) in runs {
        let mut app = free();
        select_parts(&mut app, &[PART, TEXT_PART]);
        let before = steps(&app);
        run(&mut app);
        assert!(translator::ran(command), "{command}");
        assert_eq!(steps(&app), before + 1, "{command}: one undo step");
    }
}

/// With nothing but locked parts an alignment changes nothing and names them;
/// a turn is refused naming them.
#[test]
fn only_locked_parts_are_named_by_an_alignment_and_refuse_a_turn() {
    let mut app = with_text_part_locked();
    let (before, before_steps) = (document(&app), steps(&app));
    select_parts(&mut app, &[TEXT_PART, LOCKED]);
    let runs: [(Act, &str); 3] = [
        (align_centres, "Skipped 2 locked object(s)"),
        (turn_clockwise, "are locked and cannot be rotated"),
        (mirror_left_right, "are locked and cannot be mirrored"),
    ];
    for (run, line) in runs {
        // The gesture is handled on this thread.
        let caught = OwnLines::begin();
        run(&mut app);
        let said = said_by(&caught);
        assert_eq!(said.len(), 1, "{line}: {said:?}");
        assert!(said[0].contains(line), "{line}: {said:?}");
        assert_eq!(document(&app), before, "{line}");
        assert_eq!(steps(&app), before_steps, "{line}: no undo step");
    }
}

fn align_right(app: &mut Signex) {
    bar(app, A::AlignRight);
}

/// Moves both ends of the row, so a locked one at either end is passed over.
fn align_centres(app: &mut Signex) {
    bar(app, A::AlignHorizontalCenters);
}

fn turn_clockwise(app: &mut Signex) {
    edit(app, EditMsg::RotateSelectedClockwise);
}

fn mirror_left_right(app: &mut Signex) {
    edit(app, EditMsg::MirrorSelectedY);
}

/// A sheet that takes no edit says so also when only locked parts are named.
#[test]
fn an_alignment_of_locked_parts_names_what_bars_the_sheet() {
    let mut app = app_barred(bars(false, true, false));
    select_parts(&mut app, &[LOCKED, PART]);
    // The alignment is handled on this thread.
    let caught = OwnLines::begin();
    bar(&mut app, A::AlignLeft);
    let said = said_by(&caught);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains(HELD_REASON), "{said:?}");
}

/// A locked part stays and still sets the line and the outer place the others
/// go by.
#[test]
fn a_locked_part_sets_the_line_the_others_go_to() {
    let mut app = free();
    select_parts(&mut app, &[TEXT_PART, LOCKED]);
    bar(&mut app, A::AlignRight);
    assert_at(&app, TEXT_PART, (101.6, 53.34));
    assert_at(&app, LOCKED, (101.6, 50.8));

    let mut app = app_changed(bars(false, false, false), |sheet| {
        let part = sheet.symbols.iter_mut().find(|s| s.uuid == TEXT_PART);
        part.expect("the part").position.x = 60.0;
    });
    select_parts(&mut app, &[PART, TEXT_PART, LOCKED]);
    bar(&mut app, A::DistributeHorizontally);
    assert_at(&app, TEXT_PART, (76.2, 53.34));
    assert_at(&app, LOCKED, (101.6, 50.8));
}

/// Some locked: a turn passes over them, names them and turns the rest.
#[test]
fn a_turn_passes_over_a_locked_part_and_names_it() {
    let mut app = free();
    select_parts(&mut app, &[PART, LOCKED]);
    // The turn is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    turn_clockwise(&mut app);
    let said = said_by(&caught);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("Skipped 1 locked object(s)"), "{said:?}");
    assert_ne!(part(&app, PART).rotation, 0.0);
    assert_eq!(part(&app, LOCKED).rotation, 0.0);
    assert_at(&app, LOCKED, (101.6, 50.8));
}

/// Objects already in line, or too few of them: nothing is asked and nothing
/// is said, also on a sheet that takes no edit.
#[test]
fn objects_already_in_line_say_nothing_whatever_bars_the_sheet() {
    for barred in [
        bars(false, false, false),
        bars(true, false, false),
        bars(false, true, false),
        bars(false, false, true),
    ] {
        for (parts, action) in [
            (&[PART, LOCKED][..], A::AlignTop),
            (&[PART][..], A::AlignLeft),
            (&[PART, TEXT_PART][..], A::DistributeVertically),
            (&[][..], A::AlignLeft),
            (&[][..], A::BringToFront),
        ] {
            let mut app = app_barred(barred);
            let before = document(&app);
            select_parts(&mut app, parts);
            let caught = OwnLines::begin();
            bar(&mut app, action.clone());
            assert_eq!(
                said_by(&caught),
                Vec::<String>::new(),
                "{barred:?} {action:?}"
            );
            assert_eq!(document(&app), before, "{barred:?} {action:?}");
        }
    }
}

/// The grid is the person's, not the sheet's own.
#[test]
fn the_grid_of_an_alignment_and_a_group_turn_is_the_persons() {
    let on_ten = || {
        let mut app = free();
        app.ui_state.grid_size_mm = 10.0;
        select_parts(&mut app, &[PART, TEXT_PART]);
        app
    };
    let mut app = on_ten();
    bar(&mut app, A::AlignToGrid);
    assert_at(&app, PART, (50.0, 50.0));
    assert_at(&app, TEXT_PART, (80.0, 50.0));

    // The centre (63.5, 52.07) goes to (65, 55), a half step on both axes.
    let mut app = on_ten();
    turn_clockwise(&mut app);
    assert_at(&app, PART, (69.2, 40.8));

    let mut app = on_ten();
    mirror_left_right(&mut app);
    assert_at(&app, PART, (79.2, 50.8));
}

/// The wire that ends on the bare pin follows the part only while the person
/// keeps wires on a move.
#[test]
fn a_wire_follows_an_aligned_part_only_when_the_person_keeps_wires() {
    for keeps in [true, false] {
        let mut app = app_changed(bars(false, false, false), |sheet| {
            sheet.wires.push(Wire {
                uuid: Uuid::from_u128(0x2326_0020),
                start: Point::new(20.0, 10.0),
                end: Point::new(20.0, 30.0),
                ..Wire::default()
            });
        });
        app.ui_state.move_keeps_wires = keeps;
        let symbols = &app.document_state.engines[&path(FILE)].document().symbols;
        let pin = symbols.iter().find(|s| s.reference == "TP1");
        let pin = pin.expect("the bare pin").uuid;
        select_parts(&mut app, &[PART, pin]);

        bar(&mut app, A::AlignRight);

        assert_at(&app, pin, (50.8, 10.0));
        let wires = &app.document_state.engines[&path(FILE)].document().wires;
        let follows = wires.iter().any(|wire| {
            [wire.start, wire.end]
                .iter()
                .any(|end| (end.x - 50.8).abs() < 1e-6 && (end.y - 10.0).abs() < 1e-6)
        });
        assert_eq!(follows, keeps, "keeps wires: {keeps}");
    }
}

/// A part selected with its own texts turns as the part alone does: about its
/// own origin.
#[test]
fn a_part_selected_with_its_own_texts_turns_in_place() {
    let mut app = free();
    app.interaction_state.active_canvas_mut().selected = [
        SelectedKind::Symbol,
        SelectedKind::SymbolRefField,
        SelectedKind::SymbolValField,
    ]
    .map(|kind| SelectedItem::new(PART, kind))
    .to_vec();
    turn_clockwise(&mut app);
    assert_ne!(part(&app, PART).rotation, 0.0);
    assert_at(&app, PART, (50.8, 50.8));
    assert_eq!(steps(&app), 1);
}

/// A selected object the sheet no longer holds is passed over in silence.
#[test]
fn a_selected_object_the_sheet_lost_is_passed_over() {
    let gone = Uuid::from_u128(0x2326_00ff);
    let mut app = free();
    select_parts(&mut app, &[PART, TEXT_PART, gone]);
    let caught = OwnLines::begin();
    bar(&mut app, A::AlignLeft);
    assert_at(&app, TEXT_PART, (50.8, 53.34));
    turn_clockwise(&mut app);
    assert_ne!(part(&app, PART).rotation, 0.0);
    bar(&mut app, A::BringToFront);
    assert_eq!(said_by(&caught), Vec::<String>::new());
    assert_eq!(steps(&app), 3);

    let mut app = app_barred(bars(false, false, true));
    select_parts(&mut app, &[gone, Uuid::from_u128(0x2326_00fe)]);
    let caught = OwnLines::begin();
    bar(&mut app, A::AlignLeft);
    assert_eq!(said_by(&caught), Vec::<String>::new());
}

/// Send to Back with the selection already at the back has nothing to act on.
#[test]
fn send_to_back_of_a_drawing_already_at_the_back_is_not_run() {
    let mut app = free();
    select(&mut app, &[drawing(1)], SelectedKind::Drawing);
    let nothing = CommandOutcome::Disabled {
        reason: ids::COMMAND_NEEDS_NOTHING_TO_REORDER.into(),
    };
    assert_eq!(run_command(&mut app, "send_to_back"), nothing);
    assert_eq!(steps(&app), 0);
}

/// The drawing order is not held by a lock.
#[test]
fn the_drawing_order_moves_a_locked_part() {
    let mut app = free();
    select_parts(&mut app, &[LOCKED]);
    let caught = OwnLines::begin();
    bar(&mut app, A::SendToBack);
    let first = &app.document_state.engines[&path(FILE)].document().symbols[0];
    assert_eq!(first.uuid, LOCKED);
    assert_eq!(said_by(&caught), Vec::<String>::new());
    assert_eq!(steps(&app), 1);
}
