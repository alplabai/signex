//! #3522, mockup #m231: sheet timing diagrams driven through
//! `Signex::update`. A diagram shows its placeholder until its drawing
//! lands from a task, draws from the cache after, and keeps its last good
//! drawing greyed when its source stops reading; the palette follows the
//! theme; the scale grip's drop is one undo step; an export lists what it
//! printed greyed.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::{MessageId, Translatable, ids};
use signex_output::timing::BrokenTiming;
use signex_types::schematic::{Point, SchDrawing, SchTimingDiagram, SchematicSheet};
use signex_types::theme::{ThemeId, canvas_colors, theme_tokens};
use uuid::Uuid;

use super::TimingMsg;
use super::palette::live_palette;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::mutation_gateway::MutationOutcome;
use crate::app::{EditMsg, Message, Signex};
use crate::task_driver::TaskDriver;

const GOOD: &str = r#"{ "signal": [ { "name": "clk", "wave": "p..." } ] }"#;
const BROKEN: &str = r#"{ "signal": [ { "name" } ] }"#;
/// Another good source: two lanes.
const OTHER: &str =
    r#"{ "signal": [ { "name": "clk", "wave": "p..." }, { "name": "cs", "wave": "10.1" } ] }"#;

fn diagram_id() -> Uuid {
    Uuid::from_u128(0x3522)
}

fn app_with(dir: &Path, source: &str) -> Signex {
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &dir.join("main.snxsch"), sheet_of(source));
    app
}

/// A sheet holding the one diagram `diagram_id()` with `source`.
fn sheet_of(source: &str) -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        drawings: vec![SchDrawing::TimingDiagram(SchTimingDiagram::new(
            diagram_id(),
            Point::new(50.0, 40.0),
            source.to_string(),
            [40.0, 10.0],
        ))],
        ..Default::default()
    }
}

/// The file of the sheet the edits act on.
fn active_sheet(app: &Signex) -> PathBuf {
    app.document_state.active_path.clone().expect("a sheet")
}

/// Send `msg` and run every task it starts to the end.
fn send(app: &mut Signex, msg: Message) {
    let task = app.update(msg);
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
}

fn diagram(app: &Signex) -> SchTimingDiagram {
    let engine = app.document_state.active_engine().expect("engine");
    engine
        .document()
        .timing_diagrams()
        .next()
        .cloned()
        .expect("the diagram")
}

/// What the canvas shows for the diagram.
fn shown(app: &Signex) -> &super::ShownTiming {
    app.ui_state
        .timing
        .renders
        .get(&active_sheet(app), diagram_id())
        .expect("shown")
}

fn set_source(app: &mut Signex, source: &str) {
    let next = SchTimingDiagram {
        source: source.to_string(),
        ..diagram(app)
    };
    let command = signex_engine::Command::UpdateSchDrawing {
        drawing: SchDrawing::TimingDiagram(next),
    };
    apply(app, command);
    send(app, Message::noop());
}

/// Run `command` on the sheet; it must not be refused.
fn apply(app: &mut Signex, command: signex_engine::Command) {
    let (outcome, reason) = app.apply_engine_commands_reporting(vec![command], true, true);
    assert_ne!(outcome, MutationOutcome::Failed, "{reason:?}");
}

/// The live palette is the canvas paper and wire and the chrome inks of
/// the theme shown, opaque; a theme switch changes it.
#[test]
fn the_live_palette_follows_the_theme() {
    let palette = |id| live_palette(&canvas_colors(id), &theme_tokens(id));
    let (light, dark) = (
        palette(ThemeId::GraphiteLight),
        palette(ThemeId::GraphiteDark),
    );
    let colors = canvas_colors(ThemeId::GraphiteLight);
    assert_eq!(
        light.paper,
        [colors.paper.r, colors.paper.g, colors.paper.b, 255]
    );
    assert_eq!(
        light.wave,
        [colors.wire.r, colors.wire.g, colors.wire.b, 255]
    );
    for ink in [light.ink, light.ink3, light.ink4, light.grid, light.accent] {
        assert_eq!(ink[3], 255, "laid over the paper");
    }
    assert_ne!(light, dark);
    assert_ne!(light.ink4, dark.ink4);
}

/// The canvas shows the placeholder until the task lands, then the
/// drawing; an unchanged diagram is never drawn again.
#[test]
fn a_diagram_shows_its_placeholder_until_its_drawing_lands() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), GOOD);
    let task = app.update(Message::noop());
    let sheet = active_sheet(&app);
    assert!(
        app.ui_state
            .timing
            .renders
            .get(&sheet, diagram_id())
            .is_none(),
        "the placeholder: nothing drawn yet"
    );
    assert_eq!(app.ui_state.timing.pending.len(), 1, "one task asked");
    let caption = app
        .ui_state
        .timing
        .renders
        .caption(&sheet, diagram_id())
        .expect("a caption");
    assert!(caption.contains("Timing diagram 1"), "{caption}");
    assert!(caption.contains("scale 100 %"), "{caption}");
    TaskDriver::new()
        .settle(&mut app, task)
        .expect("the tasks settle");
    let shown = shown(&app);
    assert!(shown.drawing().is_some() && !shown.failed);
    assert_eq!(app.ui_state.timing.drawings, 1);
    send(&mut app, Message::noop());
    assert_eq!(app.ui_state.timing.drawings, 1, "drawn from the cache");
}

/// A source that stops reading keeps the last good drawing on the sheet,
/// greyed, and keeps its source for an export; a good source again draws
/// plain.
#[test]
fn an_error_keeps_the_last_good_drawing_greyed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), GOOD);
    send(&mut app, Message::noop());
    let good = shown(&app).drawn.clone().expect("drawn");

    set_source(&mut app, BROKEN);
    let greyed = shown(&app);
    assert!(greyed.failed);
    let kept = greyed.drawn.as_ref().expect("the last good drawing");
    assert!(Arc::ptr_eq(kept, &good));
    assert_eq!(greyed.drawing(), Some(&good.greyed), "drawn greyed");
    let last_good = app.ui_state.timing.renders.last_good();
    assert_eq!(last_good.get(&active_sheet(&app), diagram_id()), Some(GOOD));

    set_source(&mut app, GOOD);
    let plain = shown(&app);
    assert!(!plain.failed);
    assert_eq!(plain.drawing(), Some(&good.plain));
}

/// #3522 review: a file copy of a sheet holds the same diagram id. Each
/// sheet keeps its own drawing, a broken source on one leaves the other as
/// it was, the export's last good source is the broken sheet's own, and an
/// unchanged pair settles: no redraw on the next update.
#[test]
fn two_sheets_with_one_diagram_id_each_draw_their_own() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), GOOD);
    let main = active_sheet(&app);
    add_sheet_with(&mut app, &dir.path().join("copy.snxsch"), sheet_of(OTHER));
    let copy = active_sheet(&app);
    assert_ne!(main, copy);
    send(&mut app, Message::noop());
    let renders = &app.ui_state.timing.renders;
    let drawn = |sheet: &Path| {
        (renders.get(sheet, diagram_id()))
            .and_then(|shown| shown.drawn.clone())
            .expect("drawn")
    };
    let (on_main, on_copy) = (drawn(&main), drawn(&copy));
    assert!(!Arc::ptr_eq(&on_main, &on_copy), "two drawings");
    assert_ne!(on_main.plain, on_copy.plain);
    let revision = renders.revision();
    send(&mut app, Message::noop());
    assert_eq!(
        app.ui_state.timing.renders.revision(),
        revision,
        "settled: nothing redrawn"
    );

    set_source(&mut app, BROKEN);
    let renders = &app.ui_state.timing.renders;
    let shown_on = |sheet: &Path| renders.get(sheet, diagram_id()).expect("shown");
    assert!(shown_on(&copy).failed);
    assert!(!shown_on(&main).failed, "the other sheet is untouched");
    let last_good = renders.last_good();
    assert_eq!(last_good.get(&copy, diagram_id()), Some(OTHER));
    assert_eq!(last_good.get(&main, diagram_id()), Some(GOOD));
}

/// The scale grip of the diagram, pressed at the scale `from` and
/// released at `now`.
fn scale_dropped(from: u16, now: u16) -> Message {
    Message::from(TimingMsg::ScaleDropped {
        id: diagram_id(),
        moved: crate::canvas::GripMove { from, now },
    })
}

/// Where the active sheet's edit history stands.
fn steps(app: &Signex) -> usize {
    let engine = app.document_state.active_engine().expect("engine");
    engine.undo_position()
}

/// The newest notice says `why`.
fn assert_notice(app: &Signex, why: MessageId) {
    let notice = app.ui_state.toasts.shown().last().map(|t| t.text.clone());
    assert_eq!(notice, Some(Translatable::from(why)), "the notice says why");
}

/// The scale grip's drop is one `UpdateSchDrawing`: one undo step puts the
/// scale back; a drop at the same scale sends nothing.
#[test]
fn the_scale_grip_drop_is_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), GOOD);
    send(&mut app, Message::noop());
    send(&mut app, scale_dropped(100, 150));
    assert_eq!(diagram(&app).scale_percent, 150);
    send(&mut app, scale_dropped(150, 150));
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(diagram(&app).scale_percent, 100, "one step back");
    send(&mut app, scale_dropped(100, 5000));
    assert_eq!(diagram(&app).scale_percent, 1000, "clamped to the range");
}

/// The grip is pressed at 150 %, the scale is undone to 100 % while it is
/// held, and the grip is released at 200 %: the drop is cancelled with a
/// notice and no undo step, so the undo stays.
#[test]
fn a_scale_drop_after_an_undo_while_held_is_cancelled() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), GOOD);
    send(&mut app, Message::noop());
    send(&mut app, scale_dropped(100, 150));
    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(diagram(&app).scale_percent, 100, "undone meanwhile");
    let step = steps(&app);

    // Not `send`: settling would run the notice's time-out.
    let _ = app.update(scale_dropped(150, 200));

    assert_eq!(diagram(&app).scale_percent, 100, "the undo stays");
    assert_eq!(steps(&app), step, "the drop added no undo step");
    assert_notice(&app, ids::OVERLAY_GRIP_DROP_CHANGED);
}

#[test]
fn a_scale_drop_on_a_diagram_deleted_meanwhile_is_cancelled() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), GOOD);
    send(&mut app, Message::noop());
    let item = signex_types::schematic::SelectedItem::new(
        diagram_id(),
        signex_types::schematic::SelectedKind::Drawing,
    );
    apply(
        &mut app,
        signex_engine::Command::DeleteSelection { items: vec![item] },
    );
    let step = steps(&app);

    let _ = app.update(scale_dropped(100, 150));

    let engine = app.document_state.active_engine().expect("engine");
    assert!(engine.document().timing_diagrams().next().is_none());
    assert_eq!(steps(&app), step, "the drop added no undo step");
    assert_notice(&app, ids::OVERLAY_GRIP_DROP_GONE);
}

/// A grip drop is an edit like any other (#3575 item 9): the stored size
/// is read again from the source. A stale one no longer survives the first
/// update after the sheet opens (#3623).
#[test]
fn the_scale_grip_drop_reads_the_size_again() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), GOOD);
    send(&mut app, Message::noop());
    let text_mm = app.timing_text_mm(&active_sheet(&app));
    let size = signex_output::timing::timing_size_mm(GOOD, text_mm).expect("GOOD draws");
    assert_eq!(
        diagram(&app).size_mm,
        size,
        "laid out again on open (#3623)"
    );
    send(&mut app, scale_dropped(100, 150));
    assert_eq!(diagram(&app).scale_percent, 150);
    assert_eq!(diagram(&app).size_mm, size);
}

/// A locked diagram's drop is refused and changes nothing.
#[test]
fn a_locked_diagram_keeps_its_scale() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), GOOD);
    let command = signex_engine::Command::SetItemLocked {
        item: signex_types::schematic::SelectedItem::new(
            diagram_id(),
            signex_types::schematic::SelectedKind::Drawing,
        ),
        locked: true,
    };
    apply(&mut app, command);
    assert!(diagram(&app).locked);
    send(&mut app, scale_dropped(100, 200));
    assert_eq!(diagram(&app).scale_percent, 100);
}

#[test]
fn the_export_line_names_each_broken_diagram_and_its_sheet() {
    assert_eq!(super::export::broken_timing_warning(&[]), None);
    let line = super::export::broken_timing_warning(&[BrokenTiming {
        sheet: "Power".into(),
        name: "spi-read".into(),
        error: "line 5, column 5: unexpected '\"'".into(),
    }])
    .expect("a line");
    assert!(line.contains("1 timing diagram"), "{line}");
    assert!(
        line.contains("spi-read (Power): line 5, column 5"),
        "{line}"
    );
}

/// #3748 (app-tabs-1-5): a pass where nothing moved hashes no source and
/// renders no caption; a source edit is keyed and drawn again.
#[test]
fn a_pass_where_nothing_moved_hashes_no_source_and_renders_no_caption() {
    let work = || super::pass_memo::TIMING_PASS_WORK.with(std::cell::Cell::get);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with(dir.path(), GOOD);
    send(&mut app, Message::noop());
    assert_eq!(app.ui_state.timing.drawings, 1);

    super::pass_memo::TIMING_PASS_WORK.with(|n| n.set(0));
    let _ = app.sync_timing_diagrams();
    let _ = app.sync_timing_diagrams();
    assert_eq!(work(), 0, "nothing moved: no key, no caption");

    set_source(&mut app, OTHER);
    assert!(work() >= 2, "the moved source is keyed and captioned");
    assert_eq!(app.ui_state.timing.drawings, 2, "and drawn again");
    assert!(shown(&app).drawing().is_some() && !shown(&app).failed);
    let caption = app
        .ui_state
        .timing
        .renders
        .caption(&active_sheet(&app), diagram_id())
        .expect("a caption");
    assert!(caption.contains("scale 100 %"), "{caption}");
}
