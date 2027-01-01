//! What the edits of the selection, the clipboard, the net colours and the
//! unions do on a sheet that may not be edited, how many undo steps they make
//! and what they redraw (#2326): pinned before their commands go to the core's
//! one operation, and the same after.

use signex_engine::Engine;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{
    DrawingPlacement, Point, SchDrawing, SchUnion, SchematicSheet, SelectedItem, SelectedKind,
    Symbol,
};
use uuid::Uuid;

use super::net_color_driver as fixture;
use crate::active_bar::ActiveBarAction;
use crate::active_bar::ActiveBarAction as A;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::command::{CommandArgs, CommandOutcome, translator};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::contracts::DrawingFieldEdit;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::paste::PasteSeed;
use crate::app::pin_junction_repair::tests::sheet_with_bare_tap;
use crate::app::unions::{UnionPopoverMsg, UnionsMsg};
use crate::app::{EditMsg, Message, Signex};
use crate::diagnostics::{entries_since, newest_entry_id};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::PanelMsg;
use crate::paste_array::{PasteArrayMsg, PasteArrayState};
use crate::paste_prefs::PasteDesignators;
use crate::smart_paste::SmartPasteState;
use crate::test_scope::OwnLines;

mod arrange_and_turn;

const FILE: &str = "selection-order.snxsch";
const CHANNEL: &str = "is a compiled view";
const READ_ONLY: &str = "is read-only";
const PART: Uuid = Uuid::from_u128(0x2326_0001);
/// Its texts stand where the user put them.
const TEXT_PART: Uuid = Uuid::from_u128(0x2326_0002);
const LOCKED: Uuid = Uuid::from_u128(0x2326_0003);
const LOCKED_REF: &str = "R2326S3";
const UNION: Uuid = Uuid::from_u128(0x2326_0004);

/// What stands in the way of an edit of the sheet.
#[derive(Clone, Copy, Debug)]
struct Bars {
    channel: bool,
    leased: bool,
    read_only: bool,
}

const fn bars(channel: bool, leased: bool, read_only: bool) -> Bars {
    Bars {
        channel,
        leased,
        read_only,
    }
}

fn drawing(n: u128) -> Uuid {
    Uuid::from_u128(0x2326_0010 + n)
}

/// A bare pin contact, three parts (one locked), three drawings and a union.
fn sheet() -> SchematicSheet {
    let part = |uuid: Uuid, reference: &str, x: f64| Symbol {
        uuid,
        lib_id: "Device:R".into(),
        reference: reference.into(),
        position: Point::new(x, 50.8),
        ..Default::default()
    };
    let mut sheet = sheet_with_bare_tap();
    sheet.uuid = Uuid::from_u128(0x2326);
    sheet.symbols.extend([
        part(PART, "R1", 50.8),
        Symbol {
            fields_user_placed: true,
            position: Point::new(76.2, 53.34),
            ..part(TEXT_PART, "R2", 76.2)
        },
        Symbol {
            locked: true,
            ..part(LOCKED, LOCKED_REF, 101.6)
        },
    ]);
    sheet.drawings = (1..=3)
        .map(|n| SchDrawing::Line {
            uuid: drawing(n),
            start: Point::new(n as f64 * 5.0, 100.0),
            end: Point::new(n as f64 * 5.0, 110.0),
            width: 0.25,
            stroke_color: None,
            locked: false,
        })
        .collect();
    sheet.unions = vec![SchUnion {
        uuid: UNION,
        name: "Pair".into(),
        tags: Vec::new(),
        members: vec![drawing(2), drawing(3)],
        locked: false,
    }];
    sheet
}

fn app_barred(bars: Bars) -> Signex {
    app_barred_after(bars, |_| {})
}

/// The sheet in view, `prepare`d and saved, with `bars` in its way.
fn app_barred_after(bars: Bars, prepare: impl FnOnce(&mut Signex)) -> Signex {
    let (host, book) = holder_host();
    let mut app = app_with(&[]).with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    fixture::add_sheet_with(&mut app, &path(FILE), sheet());
    prepare(&mut app);
    app.document_state.mark_document_clean(&path(FILE));
    if bars.read_only {
        let mut newer = app.document_state.engines[&path(FILE)].document().clone();
        newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
        let engine = Engine::new(newer).expect("engine");
        app.document_state.engines.insert(path(FILE), engine);
    }
    if bars.channel {
        place_as_repeat(&mut app, &path(FILE));
        app.set_shown_channel(path(FILE), Some(1));
    }
    if bars.leased {
        hold(&book, &path(FILE));
    }
    app
}

fn document(app: &Signex) -> serde_json::Value {
    let engine = &app.document_state.engines[&path(FILE)];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

fn steps(app: &Signex) -> usize {
    app.document_state.engines[&path(FILE)].undo_position()
}

/// The lines Messages took after `mark` that name one of the refusals here.
fn said_since(mark: Option<u64>) -> Vec<String> {
    let lines = entries_since(mark).entries;
    refusals(lines.into_iter().map(|entry| entry.message).collect())
}

/// The lines `caught` holds that name one of the refusals here.
fn said_by(caught: &OwnLines) -> Vec<String> {
    refusals(caught.messages())
}

fn refusals(mut lines: Vec<String>) -> Vec<String> {
    let wanted = [
        CHANNEL,
        HELD_REASON,
        READ_ONLY,
        LOCKED_REF,
        "Engine command",
    ];
    lines.retain(|line| wanted.iter().any(|part| line.contains(part)));
    lines
}

fn select(app: &mut Signex, ids: &[Uuid], kind: SelectedKind) {
    app.interaction_state.active_canvas_mut().selected = (ids.iter())
        .map(|id| SelectedItem::new(*id, kind))
        .collect();
}

fn select_parts(app: &mut Signex, ids: &[Uuid]) {
    select(app, ids, SelectedKind::Symbol);
}

fn bar(app: &mut Signex, action: ActiveBarAction) {
    let _ = app.handle_active_bar_action(action);
}

fn wire(app: &Signex) -> Uuid {
    fixture::wire_of(app, &path(FILE))
}

/// A gesture, whether it draws the selection overlay anew, and whether
/// Properties takes the selection anew.
type Gesture = (&'static str, fn(&mut Signex), bool, bool);

const GESTURES: [Gesture; 27] = [
    ("align two parts", align_two, true, false),
    ("align right", |app| align(app, A::AlignRight), true, false),
    ("align top", |app| align(app, A::AlignTop), true, false),
    (
        "align bottom",
        |app| align(app, A::AlignBottom),
        true,
        false,
    ),
    (
        "align across",
        |app| align(app, A::AlignHorizontalCenters),
        true,
        false,
    ),
    (
        "align up and down",
        |app| align(app, A::AlignVerticalCenters),
        true,
        false,
    ),
    (
        "distribute across",
        |app| align(app, A::DistributeHorizontally),
        true,
        false,
    ),
    (
        "distribute up and down",
        |app| align(app, A::DistributeVertically),
        true,
        false,
    ),
    (
        "align to grid",
        |app| align(app, A::AlignToGrid),
        true,
        false,
    ),
    ("turn a part", turn_a_part, true, true),
    ("turn a part with its texts", turn_with_texts, true, true),
    ("turn two parts", turn_two, true, true),
    ("turn two parts back", turn_two_back, true, true),
    ("mirror a part", mirror_a_part, true, true),
    ("mirror two parts top to bottom", mirror_two, true, true),
    ("mirror in Properties, X", mirror_x_in_panel, true, true),
    ("mirror in Properties, Y", mirror_y_in_panel, true, true),
    ("delete", delete_a_part, true, true),
    ("move by X and Y", move_by_dialog, true, true),
    ("bring to front", bring_to_front, false, true),
    ("move to front", move_to_front, false, true),
    ("send to back", send_to_back, false, true),
    ("a drawing's width", set_width, true, true),
    ("a drawing's placement", set_placement, true, true),
    ("colour a net", colour_a_net, false, false),
    ("create a union", create_union, true, true),
    ("break a union", break_union, true, true),
];

fn align_two(app: &mut Signex) {
    select_parts(app, &[PART, TEXT_PART]);
    bar(app, ActiveBarAction::AlignLeft);
}

/// `action` on two parts and the wire, no two of them in line.
fn align(app: &mut Signex, action: ActiveBarAction) {
    select_parts(app, &[PART, TEXT_PART]);
    let wire = SelectedItem::new(wire(app), SelectedKind::Wire);
    app.interaction_state
        .active_canvas_mut()
        .selected
        .push(wire);
    bar(app, action);
}

fn edit(app: &mut Signex, msg: EditMsg) {
    let _ = app.dispatch_edit_message(msg);
}

fn turn_two_back(app: &mut Signex) {
    select_parts(app, &[PART, TEXT_PART]);
    edit(app, EditMsg::RotateSelectedCounterclockwise);
}

fn mirror_two(app: &mut Signex) {
    select_parts(app, &[PART, TEXT_PART]);
    edit(app, EditMsg::MirrorSelectedX);
}

fn panel(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

fn mirror_x_in_panel(app: &mut Signex) {
    panel(app, PanelMsg::ToggleSymbolMirrorX(PART));
}

fn mirror_y_in_panel(app: &mut Signex) {
    panel(app, PanelMsg::ToggleSymbolMirrorY(TEXT_PART));
}

fn move_to_front(app: &mut Signex) {
    select_parts(app, &[PART]);
    bar(app, ActiveBarAction::MoveToFront);
}

fn turn_a_part(app: &mut Signex) {
    select_parts(app, &[PART]);
    edit(app, EditMsg::RotateSelectedClockwise);
}

fn turn_with_texts(app: &mut Signex) {
    select_parts(app, &[TEXT_PART]);
    edit(app, EditMsg::RotateSelectedClockwise);
}

fn turn_two(app: &mut Signex) {
    select_parts(app, &[PART, TEXT_PART]);
    edit(app, EditMsg::RotateSelectedClockwise);
}

fn mirror_a_part(app: &mut Signex) {
    select_parts(app, &[PART]);
    edit(app, EditMsg::MirrorSelectedY);
}

fn delete_a_part(app: &mut Signex) {
    select_parts(app, &[PART]);
    app.handle_selection_delete_requested();
}

fn move_by_dialog(app: &mut Signex) {
    select_parts(app, &[PART]);
    app.ui_state.move_selection.dx = "10".into();
    app.ui_state.move_selection.dy = "0".into();
    let _ = app.handle_move_selection_apply();
}

fn bring_to_front(app: &mut Signex) {
    select(app, &[drawing(1)], SelectedKind::Drawing);
    bar(app, ActiveBarAction::BringToFront);
}

fn send_to_back(app: &mut Signex) {
    select(app, &[drawing(3)], SelectedKind::Drawing);
    bar(app, ActiveBarAction::SendToBack);
}

fn set_width(app: &mut Signex) {
    let _ = app.handle_update_drawing_field(drawing(1), DrawingFieldEdit::Width(0.5));
}

fn set_placement(app: &mut Signex) {
    let above = DrawingFieldEdit::Placement(DrawingPlacement::Above);
    let _ = app.handle_update_drawing_field(drawing(1), above);
}

fn colour_a_net(app: &mut Signex) {
    let wire = wire(app);
    let _ = app.commit_net_colors(&[wire], fixture::color(9));
}

fn create_union(app: &mut Signex) {
    select_parts(app, &[PART, TEXT_PART]);
    for msg in [
        UnionsMsg::CreateRequested,
        UnionsMsg::Popover(UnionPopoverMsg::NameEdited("Input".into())),
        UnionsMsg::Popover(UnionPopoverMsg::Confirmed),
    ] {
        let _ = app.handle_unions_message(msg);
    }
}

fn break_union(app: &mut Signex) {
    app.ui_state.unions.picked = Some((path(FILE), UNION));
    let _ = app.handle_unions_message(UnionsMsg::BreakRequested);
}

/// The channel view, the lease, then the read-only sheet: Messages names the
/// first of them and none behind it, and the sheet stays as it is.
#[test]
fn an_edit_of_the_selection_names_the_channel_then_the_lease_then_read_only() {
    for (name, run, _, _) in GESTURES {
        for (bars, expected) in [
            (bars(true, true, true), CHANNEL),
            (bars(false, true, true), HELD_REASON),
            (bars(false, false, true), READ_ONLY),
        ] {
            let mut app = app_barred(bars);
            let before = document(&app);
            // The gesture is handled on this thread.
            let caught = OwnLines::begin();

            run(&mut app);

            let said = said_by(&caught);
            assert_eq!(said.len(), 1, "{name} {bars:?}: {said:?}");
            assert!(said[0].contains(expected), "{name} {bars:?}: {said:?}");
            assert_eq!(document(&app), before, "{name} {bars:?}");
            assert!(!app.document_state.is_document_dirty(&path(FILE)));
        }
    }
}

#[test]
fn an_edit_of_the_selection_is_one_undo_step() {
    for (name, run, _, _) in GESTURES {
        let mut app = app_barred(bars(false, false, false));
        let (before, at) = (document(&app), steps(&app));

        run(&mut app);

        assert_ne!(document(&app), before, "{name} edits a free sheet");
        assert_eq!(steps(&app), at + 1, "{name}");
        assert!(app.document_state.is_document_dirty(&path(FILE)), "{name}");
        assert!(app.undo_active_sheet(), "{name}");
        assert_eq!(document(&app), before, "{name}");
    }
}

/// The two redraw settings of each gesture: a change of the drawing order
/// keeps the drawn overlay, a net colour leaves the overlay and Properties.
#[test]
fn an_edit_of_the_selection_redraws_what_its_kind_does() {
    for (name, run, overlay, properties) in GESTURES {
        let mut app = app_barred(bars(false, false, false));
        let info = &mut app.document_view.panel_ctx.selection_info;
        info.push(("2326".into(), "kept".into()));
        let clears = app.interaction_state.active_canvas().overlay_cache_clears;

        run(&mut app);

        let after = app.interaction_state.active_canvas().overlay_cache_clears;
        assert_eq!(after > clears, overlay, "{name}: the overlay");
        let info = &app.document_view.panel_ctx.selection_info;
        let kept = info.iter().any(|(key, _)| key == "2326");
        assert_eq!(kept, !properties, "{name}: Properties");
    }
}

/// The drawing order and Delete from operands refuse in the click's order and
/// answer with the reason Messages has.
#[test]
fn an_edit_by_ids_answers_the_channel_then_the_lease_then_read_only() {
    let document_operand = format!("document={}", path(FILE).display());
    for (command, id) in [
        ("bring_drawings_to_front", drawing(1)),
        ("delete_selection", PART),
    ] {
        let id = format!("ids={id}");
        let command = AppCommandId::new(command).expect("a catalog id");
        let args = CommandArgs::parse_operands(&command, &[&document_operand, &id])
            .expect("the operands parse");
        for (bars, expected) in [
            (bars(true, true, true), CHANNEL),
            (bars(false, true, true), HELD_REASON),
            (bars(false, false, true), READ_ONLY),
        ] {
            let mut app = app_barred(bars);
            let before = document(&app);
            // The command is run on this thread.
            let caught = OwnLines::begin();

            let (outcome, _) = app.run_operands(&command, &args);

            let CommandOutcome::Disabled { reason } = outcome else {
                panic!("{command:?} {bars:?} is not refused: {outcome:?}");
            };
            let reason = reason.render_en_us();
            assert!(reason.contains(expected), "{command:?} {bars:?}: {reason}");
            let said = said_by(&caught);
            assert_eq!(said.len(), 1, "{command:?} {bars:?}: {said:?}");
            assert_eq!(document(&app), before, "{command:?} {bars:?}");
        }
    }
}

/// Autoplace Fields and Repair Pin Junctions ask in the command's order: the
/// read-only sheet, the lease, then the channel view.
#[test]
fn autoplace_and_repair_name_read_only_then_the_lease_then_the_channel() {
    type Run = fn(&mut Signex) -> Result<(), String>;
    let edits: [(&str, Run); 2] = [
        ("autoplace", |app| {
            app.autoplace_fields_of(vec![PART]).map(|_| ())
        }),
        ("repair", |app| {
            app.repair_pin_junctions_on_target().map(|_| ())
        }),
    ];
    for (name, run) in edits {
        for (bars, expected) in [
            (bars(true, true, true), READ_ONLY),
            (bars(true, true, false), HELD_REASON),
            (bars(true, false, false), CHANNEL),
        ] {
            let mut app = app_barred(bars);
            let before = document(&app);
            // The edit is asked for on this thread.
            let caught = OwnLines::begin();

            let reason = run(&mut app).expect_err("the sheet may not be edited");

            assert!(reason.contains(expected), "{name} {bars:?}: {reason}");
            let said = said_by(&caught);
            assert_eq!(said.len(), 1, "{name} {bars:?}: {said:?}");
            assert!(said[0].contains(expected), "{name} {bars:?}: {said:?}");
            assert_eq!(document(&app), before, "{name} {bars:?}");
        }
        let mut app = app_barred(bars(false, false, false));
        assert_eq!(run(&mut app), Ok(()), "{name}");
    }
}

/// Autoplace Fields from operands asks in the same order; an unknown part is
/// named after the lease and before the channel view.
#[test]
fn autoplace_from_operands_names_an_unknown_part_between_the_lease_and_the_channel() {
    let document_operand = format!("document={}", path(FILE).display());
    let command = AppCommandId::new("autoplace_fields").expect("a catalog id");
    let (no_part, unknown) = ("no part", Uuid::from_u128(0x2326_00ff));
    for (id, bars, expected, lines) in [
        (PART, bars(true, true, true), READ_ONLY, 1),
        (PART, bars(true, true, false), HELD_REASON, 1),
        (PART, bars(true, false, false), CHANNEL, 1),
        (LOCKED, bars(false, false, false), LOCKED_REF, 1),
        (unknown, bars(true, true, false), HELD_REASON, 1),
        (unknown, bars(true, false, false), no_part, 0),
    ] {
        let id = format!("id={id}");
        let args = CommandArgs::parse_operands(&command, &[&document_operand, &id])
            .expect("the operands parse");
        let mut app = app_barred(bars);
        let before = document(&app);
        // The command is run on this thread.
        let caught = OwnLines::begin();

        let (outcome, _) = app.run_operands(&command, &args);

        let CommandOutcome::Disabled { reason } = outcome else {
            panic!("{id} {bars:?} is not refused: {outcome:?}");
        };
        let reason = reason.render_en_us();
        assert!(reason.contains(expected), "{id} {bars:?}: {reason}");
        let said = said_by(&caught);
        assert_eq!(said.len(), lines, "{id} {bars:?}: {said:?}");
        assert_eq!(document(&app), before, "{id} {bars:?}");
    }
}

/// With nothing to repair a channel view has nothing to refuse.
#[test]
fn a_repair_with_nothing_to_do_is_not_refused_on_a_channel_view() {
    let mut app = app_barred_after(bars(true, false, false), |app| {
        assert_eq!(app.repair_pin_junctions_on_target(), Ok(1));
    });
    let mark = newest_entry_id();
    assert_eq!(app.repair_pin_junctions_on_target(), Ok(0));
    assert_eq!(said_since(mark), Vec::<String>::new());
}

fn copy_the_wire(app: &mut Signex) {
    let wire = wire(app);
    select(app, &[wire], SelectedKind::Wire);
    app.handle_selection_copy_requested();
    assert!(app.interaction_state.clipboard.is_some(), "a copy is made");
}

type Paste = (&'static str, fn(&mut Signex));

/// The three pastes that place at once, here of one object, so of one
/// command.
const PASTES: [Paste; 3] = [
    ("paste by an offset", |app| {
        app.paste_with_offset(0.0, 10.16)
    }),
    ("Paste Array", |app| {
        let dialog = PasteArrayState::new(
            signex_types::coord::Unit::Mm,
            0.0,
            10.16,
            1,
            PasteDesignators::Keep,
            1,
            Some(path(FILE)),
        );
        app.ui_state.paste_array = Some(Box::new(dialog));
        let _ = app.update(Message::Edit(EditMsg::PasteArray(
            PasteArrayMsg::ApplyPressed,
        )));
    }),
    ("Smart Paste", |app| {
        let mut state = SmartPasteState::new(path(FILE), 0.0);
        state.offset_y = "10.16".into();
        let _ = app.smart_paste_at_once(&mut state, &PasteSeed::default(), None);
    }),
];

/// A paste names the channel view, then the lease. A read-only sheet has the
/// paste's own words, before either.
#[test]
fn a_paste_names_the_channel_then_the_lease_and_is_one_undo_step() {
    for (name, run) in PASTES {
        for (bars, expected) in [
            (bars(true, true, false), CHANNEL),
            (bars(false, true, false), HELD_REASON),
        ] {
            let mut app = app_barred_after(bars, copy_the_wire);
            let before = document(&app);
            // The paste is applied on this thread.
            let caught = OwnLines::begin();

            run(&mut app);

            let said = said_by(&caught);
            assert_eq!(said.len(), 1, "{name} {bars:?}: {said:?}");
            assert!(said[0].contains(expected), "{name} {bars:?}: {said:?}");
            assert_eq!(document(&app), before, "{name} {bars:?}");
        }
        let mut app = app_barred_after(bars(false, false, false), copy_the_wire);
        let (before, at) = (document(&app), steps(&app));
        run(&mut app);
        let wires = &app.document_state.engines[&path(FILE)].document().wires;
        assert_eq!(wires.len(), 2, "{name}");
        assert_eq!(steps(&app), at + 1, "{name}");
        assert!(app.undo_active_sheet(), "{name}");
        assert_eq!(document(&app), before, "{name}");
    }
}

/// Clear All Net Colors on the sheet in view: refused as an edit is, and
/// neither the overlay nor Properties is drawn anew.
#[test]
fn clearing_the_colours_of_the_sheet_in_view_is_refused_and_redrawn_as_a_pen_click() {
    for (bars, expected) in [
        (bars(true, true, false), CHANNEL),
        (bars(false, true, false), HELD_REASON),
    ] {
        let mut app = app_barred_after(bars, colour_a_net);
        let before = document(&app);
        // The colours are cleared on this thread.
        let caught = OwnLines::begin();

        assert_eq!(app.clear_net_colors(None).sheets, 0, "{bars:?}");

        let said = said_by(&caught);
        assert_eq!(said.len(), 1, "{bars:?}: {said:?}");
        assert!(said[0].contains(expected), "{bars:?}: {said:?}");
        assert_eq!(document(&app), before, "{bars:?}");
    }
    let mut app = app_barred_after(bars(false, false, false), colour_a_net);
    let clears = app.interaction_state.active_canvas().overlay_cache_clears;
    assert_eq!(app.clear_net_colors(None).sheets, 1);
    let after = app.interaction_state.active_canvas().overlay_cache_clears;
    assert_eq!(after, clears, "the overlay is kept");
}

/// One turn of a locked part is refused in the lock's words. An alignment
/// that would move only a locked part skips it instead: it is a batch, though
/// of one command.
#[test]
fn a_locked_part_refuses_a_turn_and_is_skipped_by_an_alignment() {
    let mut app = app_barred(bars(false, false, false));
    let (before, at) = (document(&app), steps(&app));
    select_parts(&mut app, &[LOCKED]);
    // Both edits are handled in `update`, on this thread.
    let caught = OwnLines::begin();
    edit(&mut app, EditMsg::RotateSelectedClockwise);
    let said = said_by(&caught);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("is locked and cannot be rotated"),
        "{said:?}"
    );

    select_parts(&mut app, &[PART, LOCKED]);
    // The alignment is handled on this thread.
    let caught = OwnLines::begin();
    bar(&mut app, ActiveBarAction::AlignLeft);
    let said = said_by(&caught);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("Skipped 1 locked object(s)"), "{said:?}");
    assert_eq!(document(&app), before);
    assert_eq!(steps(&app), at, "no undo step");
}
