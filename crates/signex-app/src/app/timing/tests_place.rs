//! #3522 W5, mockup #m231: placing a timing diagram (the skeleton on the
//! cursor, one click, one undo step; the operand form), setting it from
//! operands and from Properties, and the stored size that the hit test and
//! the selection box read (plan R6).

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_output::timing::{TimingPalette, TimingPlacement, timing_size_mm};
use signex_types::schematic::{SchTimingDiagram, SchematicSheet};
use uuid::Uuid;

use super::TimingMsg;
use super::draw::TimingJob;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::schematic::timing_diagrams::{SHEET_TIMING_SKELETON, template_named};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;

/// An app with an empty loose sheet `main.snxsch` in `dir`, snapping to
/// the 2.54 mm grid.
pub(super) fn app_in(dir: &Path) -> (Signex, PathBuf) {
    let (mut app, _task) = Signex::new();
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 2.54;
    let path = dir.join("main.snxsch");
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    add_sheet_with(&mut app, &path, sheet);
    (app, path)
}

pub(super) fn run_id(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands");
    app.run_operands_settled(&command, &args).0
}

pub(super) fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refused(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => {
            signex_i18n::RenderTranslatable::render_en_us(&reason)
        }
        other => panic!("not refused: {other:?}"),
    }
}

pub(super) fn diagrams(app: &Signex) -> Vec<SchTimingDiagram> {
    let engine = app.document_state.active_engine().expect("engine");
    engine.document().timing_diagrams().cloned().collect()
}

pub(super) fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

/// The text em diagrams are drawn with on the active sheet.
fn text_mm(app: &Signex) -> f64 {
    let path = app.document_state.active_path.clone().expect("a sheet");
    app.document_state.timing_text_mm(&path)
}

/// Decision 2026-12-05 #2: the skeleton on a sheet is the notebook's, one
/// lane `clk`, pretty-printed over four lines.
#[test]
fn the_sheet_skeleton_is_one_clk_lane_over_four_lines() {
    assert_eq!(SHEET_TIMING_SKELETON.lines().count(), 4);
    let document = signex_wavedrom::parse(SHEET_TIMING_SKELETON).expect("it reads");
    let names: Vec<String> = document.lane_names().into_iter().map(|l| l.name).collect();
    assert_eq!(names, ["clk"]);
    assert_eq!(document.head_text(), None);
}

/// E18: Place ▸ Timing Diagram puts the skeleton on the cursor anchored at
/// its top-left corner; one click places it as one undo step with the size
/// it draws at.
#[test]
fn place_puts_the_skeleton_on_the_cursor_and_one_click_places_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let _ = app.update(Message::from(TimingMsg::PlaceRequested));
    assert!(
        app.interaction_state.placement.is_some(),
        "the skeleton is on the cursor"
    );
    assert!(
        diagrams(&app).is_empty(),
        "nothing is placed before the click"
    );

    let _ = app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::Clicked {
        world_x: 101.6,
        world_y: 50.8,
    }));
    let [diagram]: [SchTimingDiagram; 1] = diagrams(&app).try_into().expect("one diagram");
    assert_eq!(diagram.source, SHEET_TIMING_SKELETON);
    let at = diagram.position;
    let on_click = (at.x - 101.6).abs() < 1e-9 && (at.y - 50.8).abs() < 1e-9;
    assert!(on_click, "{at:?}");
    let size = timing_size_mm(SHEET_TIMING_SKELETON, text_mm(&app)).expect("it reads");
    assert_eq!(diagram.size_mm, size);
    assert!(app.interaction_state.placement.is_none(), "placed once");

    undo(&mut app);
    assert!(diagrams(&app).is_empty(), "one undo step");
}

/// A sheet that takes no edit gets no skeleton on the cursor, and Messages
/// says why: the read-only sheet before the lease, the sheet's own line and
/// then the tool's. A channel view refuses the click, not the tool.
#[test]
fn place_on_a_barred_sheet_puts_nothing_on_the_cursor() {
    use crate::app::compiled_design::channel_view_tests::place_as_repeat;
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    use crate::diagnostics::{entries_since, newest_entry_id};
    let _ = crate::diagnostics::init_logging();
    let read_only_words = "is read-only";
    for (read_only, leased, expected) in [
        (true, true, read_only_words),
        (true, false, read_only_words),
        (false, true, HELD_REASON),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (app, path) = app_in(dir.path());
        let (host, book) = holder_host();
        let mut app = app.with_extensions(host);
        if read_only {
            let mut newer = SchematicSheet::default();
            newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
            let engine = signex_engine::Engine::new(newer).expect("engine");
            app.document_state.engines.insert(path.clone(), engine);
        }
        if leased {
            hold(&book, &path);
        }
        let mark = newest_entry_id();
        let _ = app.update(Message::from(TimingMsg::PlaceRequested));

        assert!(app.interaction_state.placement.is_none(), "{expected}");
        let said: Vec<String> = entries_since(mark)
            .entries
            .into_iter()
            .map(|entry| entry.message)
            .filter(|line| line.starts_with("Not changed: main.snxsch "))
            .collect();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said.iter().all(|line| line.contains(expected)), "{said:?}");
    }

    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_in(dir.path());
    place_as_repeat(&mut app, &path);
    app.set_shown_channel(path, Some(1));
    let _ = app.update(Message::from(TimingMsg::PlaceRequested));
    assert!(app.interaction_state.placement.is_some(), "a channel view");
}

/// The operand form: a template at `at`, one undo step, answered with the
/// diagram; without `template` or `source` it holds the skeleton.
#[test]
fn headless_place_takes_a_template_or_the_skeleton() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let answer = answered(run_id(
        &mut app,
        "place_timing_diagram",
        &["at=50.8,50.8", "template=spi_transaction", "name=spi-read"],
    ));
    let template = template_named("spi_transaction").expect("a template");
    let [diagram]: [SchTimingDiagram; 1] = diagrams(&app).try_into().expect("one diagram");
    assert_eq!(diagram.source, template.source);
    assert_eq!(diagram.name, "spi-read");
    assert_eq!(answer["id"], diagram.uuid.to_string());
    assert_eq!(answer["changed"], true);
    assert!(answer["lanes"].as_u64().unwrap_or(0) > 0, "{answer}");
    assert_eq!(answer.get("error"), None);
    let size = timing_size_mm(template.source, text_mm(&app)).expect("it reads");
    assert_eq!(diagram.size_mm, size);

    answered(run_id(
        &mut app,
        "place_timing_diagram",
        &["at=101.6,50.8", "scale=200"],
    ));
    let skeleton = diagrams(&app).pop().expect("a second diagram");
    assert_eq!(skeleton.source, SHEET_TIMING_SKELETON);
    assert_eq!(skeleton.scale_percent, 200);
    undo(&mut app);
    assert_eq!(diagrams(&app).len(), 1, "one undo step each");
}

/// The text is the caller's: a source that does not read is placed and
/// the answer names the error.
#[test]
fn headless_place_keeps_a_source_that_does_not_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let broken = r#"{ "signal": [ { "name" } ] }"#;
    let source = format!("source={broken}");
    let answer = answered(run_id(
        &mut app,
        "place_timing_diagram",
        &["at=50.8,50.8", source.as_str()],
    ));
    assert_eq!(diagrams(&app)[0].source, broken);
    let error = answer["error"].as_str().expect("an error");
    assert!(error.starts_with("line 1, column "), "{error}");
}

/// A placed source that does not read has no drawing to measure: it takes
/// the skeleton's size, never a zero box nothing can pick.
#[test]
fn a_source_that_does_not_read_is_placed_at_the_skeletons_size() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let source = r#"source={ "signal": [ { "name" } ] }"#;
    answered(run_id(
        &mut app,
        "place_timing_diagram",
        &["at=50.8,50.8", source],
    ));
    let size = diagrams(&app)[0].size_mm;
    let skeleton = timing_size_mm(SHEET_TIMING_SKELETON, text_mm(&app)).expect("it reads");
    assert_eq!(size, skeleton);
    assert!(size[0] > 0.0 && size[1] > 0.0, "{size:?}");
}

#[test]
fn headless_place_refuses_what_it_cannot_place() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let why = refused(run_id(
        &mut app,
        "place_timing_diagram",
        &["at=50.8,50.8", "template=nope"],
    ));
    assert!(why.contains("spi_transaction"), "the ids are listed: {why}");
    let why = refused(run_id(
        &mut app,
        "place_timing_diagram",
        &["at=50.8,50.8", "template=uart_byte", "source={}"],
    ));
    assert!(why.contains("not both"), "{why}");
    let why = refused(run_id(
        &mut app,
        "place_timing_diagram",
        &["at=50.8,50.8", "scale=5"],
    ));
    assert!(why.contains("10 to 1000"), "{why}");
    assert!(diagrams(&app).is_empty());
}

/// `set_timing_diagram`: what Properties sets, as one undo step.
#[test]
fn set_timing_diagram_sets_its_fields_as_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let placed = answered(run_id(&mut app, "place_timing_diagram", &["at=50.8,50.8"]));
    let id = format!("id={}", placed["id"].as_str().expect("an id"));
    let answer = answered(run_id(
        &mut app,
        "set_timing_diagram",
        &[
            &id,
            "template=uart_byte",
            "scale=150",
            "rotation=90",
            "name=uart",
        ],
    ));
    let diagram = diagrams(&app).pop().expect("the diagram");
    let template = template_named("uart_byte").expect("a template");
    assert_eq!(diagram.source, template.source);
    assert_eq!((diagram.scale_percent, diagram.rotation), (150, 1));
    assert_eq!(diagram.name, "uart");
    assert_eq!(answer["rotation"], 90);
    undo(&mut app);
    let diagram = diagrams(&app).pop().expect("the diagram");
    assert_eq!(diagram.source, SHEET_TIMING_SKELETON, "one undo step");
    assert_eq!((diagram.scale_percent, diagram.rotation), (100, 0));

    let why = refused(run_id(&mut app, "set_timing_diagram", &[&id]));
    assert!(why.contains("needs"), "{why}");
    // A turn that is not a quarter turn is refused where the operands are
    // read, before the command runs.
    let command = AppCommandId::new("set_timing_diagram").expect("a catalog id");
    let error =
        CommandArgs::parse_operands(&command, &[&id, "rotation=45"]).expect_err("45 is refused");
    let why = format!("{error}");
    assert!(why.contains("multiple of 90"), "{why}");
}

/// R6: after an edit the stored size is the drawing's own, so the box the
/// hit test and the selection read is the box the canvas draws.
#[test]
fn the_selection_box_matches_the_drawing_after_an_edit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let placed = answered(run_id(&mut app, "place_timing_diagram", &["at=50.8,50.8"]));
    let id = format!("id={}", placed["id"].as_str().expect("an id"));
    answered(run_id(
        &mut app,
        "set_timing_diagram",
        &[&id, "template=ddr4_write", "scale=150", "rotation=90"],
    ));
    let diagram = diagrams(&app).pop().expect("the diagram");
    let palette = TimingPalette::print(&signex_output::SchematicPalette::classic());
    let drawn = TimingJob::new(&diagram.source, palette, text_mm(&app)).run();
    let drawing = drawn.drawn.expect("it draws");
    let plain = &drawing.plain.drawing;
    let size = (plain.width_mm, plain.height_mm);
    assert_eq!(diagram.size_mm, [size.0, size.1]);
    let drawn_box = TimingPlacement::of(&diagram, size).bounds();
    let (lo, hi) = diagram.bounds();
    assert_eq!(drawn_box, ([lo.x, lo.y], [hi.x, hi.y]));
}

/// A locked diagram refuses an edit with the reason and changes nothing.
#[test]
fn a_locked_diagram_refuses_set_timing_diagram() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let placed = answered(run_id(&mut app, "place_timing_diagram", &["at=50.8,50.8"]));
    let uuid = Uuid::parse_str(placed["id"].as_str().expect("an id")).expect("a uuid");
    let lock = signex_engine::Command::SetItemLocked {
        item: signex_types::schematic::SelectedItem::new(
            uuid,
            signex_types::schematic::SelectedKind::Drawing,
        ),
        locked: true,
    };
    assert!(app.apply_engine_commands(vec![lock], true, true));
    let id = format!("id={uuid}");
    let why = refused(run_id(&mut app, "set_timing_diagram", &[&id, "scale=200"]));
    assert!(!why.is_empty());
    assert_eq!(diagrams(&app)[0].scale_percent, 100);
}

/// What bars a `set_timing_diagram` is named in this order: the read-only
/// sheet, the lease, the operand, then the channel view.
#[test]
fn set_timing_diagram_names_the_sheet_then_the_operand_then_the_channel() {
    use crate::app::compiled_design::channel_view_tests::place_as_repeat;
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    for (read_only, leased, scale, expected) in [
        (true, true, "scale=5", "is read-only"),
        (false, true, "scale=5", HELD_REASON),
        (false, false, "scale=5", "10 to 1000"),
        (false, false, "scale=200", "is a compiled view"),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (app, path) = app_in(dir.path());
        let (host, book) = holder_host();
        let mut app = app.with_extensions(host);
        let placed = answered(run_id(&mut app, "place_timing_diagram", &["at=50.8,50.8"]));
        let id = format!("id={}", placed["id"].as_str().expect("an id"));
        if read_only {
            let mut newer = app.document_state.engines[&path].document().clone();
            newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
            let engine = signex_engine::Engine::new(newer).expect("engine");
            app.document_state.engines.insert(path.clone(), engine);
        }
        place_as_repeat(&mut app, &path);
        app.set_shown_channel(path.clone(), Some(1));
        if leased {
            hold(&book, &path);
        }

        let why = refused(run_id(&mut app, "set_timing_diagram", &[&id, scale]));

        assert!(why.contains(expected), "{expected}: {why}");
        assert_eq!(diagrams(&app)[0].scale_percent, 100, "{expected}");
    }
}

/// An edit that changes nothing answers so and leaves no undo step.
#[test]
fn set_timing_diagram_to_what_it_is_answers_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_in(dir.path());
    let placed = answered(run_id(&mut app, "place_timing_diagram", &["at=50.8,50.8"]));
    let id = format!("id={}", placed["id"].as_str().expect("an id"));
    let steps = app.document_state.engines[&path].undo_position();

    let answer = answered(run_id(&mut app, "set_timing_diagram", &[&id, "scale=100"]));

    assert_eq!(answer["changed"], false);
    assert_eq!(answer["scale"], 100);
    assert_eq!(app.document_state.engines[&path].undo_position(), steps);
}
