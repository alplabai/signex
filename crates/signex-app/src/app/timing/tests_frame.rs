//! #3623: a timing diagram's frame follows its source and the project's
//! text size, whatever size the file stored. After a text size change the
//! open sheets take the new frame at once (the model, the canvas, the hit
//! test and the query), a closed sheet takes it when it opens, and a source
//! that does not read keeps the stored size. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Stored fields".

use std::path::{Path, PathBuf};

use signex_output::timing::timing_size_mm;
use signex_types::format::SnxSchematic;
use signex_types::project::SchematicDefaultField;
use signex_types::schematic::{
    Point, SchDrawing, SchTimingDiagram, SchematicDefaults, SchematicSheet, SelectedItem,
    SelectedKind,
};
use uuid::Uuid;

use super::tests_lanes::run;
use super::tests_place::answered;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};
use crate::task_driver::TaskDriver;

const GOOD: &str = r#"{ "signal": [ { "name": "clk", "wave": "p..." } ] }"#;
const BROKEN: &str = r#"{ "signal": [ { "name" } ] }"#;

/// Where each diagram's top-left corner sits.
const AT: Point = Point { x: 50.8, y: 50.8 };

fn diagram_id() -> Uuid {
    Uuid::from_u128(0x3623_0001)
}

/// The text em of placed text at `pt` points.
fn text_mm(pt: f64) -> f64 {
    SchematicDefaults {
        text_size_pt: pt,
        ..SchematicDefaults::BUILT_IN
    }
    .placed_text_mm()
}

/// The frame `GOOD` draws in at `pt` points.
fn frame(pt: f64) -> [f64; 2] {
    timing_size_mm(GOOD, text_mm(pt)).expect("GOOD reads")
}

fn sheet_with(source: &str, stored: [f64; 2]) -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        drawings: vec![SchDrawing::TimingDiagram(SchTimingDiagram::new(
            diagram_id(),
            AT,
            source.to_string(),
            stored,
        ))],
        ..Default::default()
    }
}

fn write(dir: &Path, name: &str, sheet: SchematicSheet) -> PathBuf {
    let path = dir.join(name);
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(&path, text).expect("write sheet");
    path
}

/// Send `msg` and run every task it starts to the end.
fn send(app: &mut Signex, msg: Message) {
    let task = app.update(msg);
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
}

struct Project {
    app: Signex,
    top: PathBuf,
    other: PathBuf,
    _dir: tempfile::TempDir,
}

/// A project of two sheets on disk, each holding one diagram of `source`
/// stored at `stored`; `top` open and in view, `other` closed.
fn project(source: &str, stored: [f64; 2]) -> Project {
    let dir = tempfile::tempdir().expect("tempdir");
    let top = write(dir.path(), "top.snxsch", sheet_with(source, stored));
    let other = write(dir.path(), "other.snxsch", sheet_with(source, stored));
    let mut app = app_workspace(
        &dir.path().to_string_lossy(),
        &["top.snxsch", "other.snxsch"],
    );
    assert!(app.open_or_focus_sheet_path(top.clone()), "open top");
    send(&mut app, Message::noop());
    Project {
        app,
        top,
        other,
        _dir: dir,
    }
}

/// Project ▸ Schematic defaults ▸ Text size, typed as `pt`.
fn set_text_size(app: &mut Signex, pt: &str) {
    let project_id = app.document_state.projects[0].id;
    send(
        app,
        Message::Project(ProjectMsg::Tab(ProjectTabMsg::SchematicDefaultEdited {
            project_id,
            field: SchematicDefaultField::TextSize,
            text: pt.to_string(),
        })),
    );
}

fn diagram_on(app: &Signex, path: &Path) -> SchTimingDiagram {
    let engine = app.document_state.engines.get(path).expect("open");
    let diagram = engine.document().timing_diagrams().next();
    diagram.cloned().expect("the diagram")
}

/// The open sheet's stored frame follows a text size change at once.
#[test]
fn a_text_size_change_moves_the_frame_of_an_open_sheet() {
    let mut p = project(GOOD, frame(10.0));
    assert_eq!(diagram_on(&p.app, &p.top).size_mm, frame(10.0));
    set_text_size(&mut p.app, "20");
    assert_eq!(p.app.document_state.timing_text_mm(&p.top), text_mm(20.0));
    assert_ne!(frame(20.0), frame(10.0), "the text size moves the frame");
    assert_eq!(diagram_on(&p.app, &p.top).size_mm, frame(20.0));
}

/// The canvas box and the hit test take the new frame: a click inside it,
/// past the old one, picks the diagram.
#[test]
fn the_canvas_and_the_hit_test_take_the_new_frame() {
    let mut p = project(GOOD, frame(10.0));
    set_text_size(&mut p.app, "20");
    let ([old_w, old_h], [w, h]) = (frame(10.0), frame(20.0));
    assert!(old_w + 1.0 < w && old_h + 1.0 < h, "a larger frame");
    let snapshot = p.app.active_render_snapshot().expect("top is shown");
    let shown = snapshot.timing_diagrams().next().expect("the diagram");
    let far = Point::new(AT.x + w, AT.y + h);
    assert_eq!(shown.bounds(), (AT, far));
    let at = Point::new(AT.x + (old_w + w) / 2.0, AT.y + (old_h + h) / 2.0);
    let designators = &p.app.interaction_state.active_canvas().designators;
    let hit = crate::schematic_runtime::hit_test::hit_test(snapshot, designators, at.x, at.y);
    let picked = SelectedItem::new(diagram_id(), SelectedKind::Drawing);
    assert_eq!(hit, Some(picked));
}

/// `query_timing_diagrams` answers the frame the diagram is drawn in.
#[test]
fn the_query_answers_the_new_frame() {
    let mut p = project(GOOD, frame(10.0));
    set_text_size(&mut p.app, "20");
    let document = format!("document={}", p.top.display());
    let answer = answered(run(&mut p.app, "query_timing_diagrams", &[&document]));
    let [w, h] = frame(20.0);
    assert_eq!(answer["diagrams"][0]["size_mm"], serde_json::json!([w, h]));
}

/// A sheet closed during the change takes the new frame when it opens.
#[test]
fn a_closed_sheet_takes_the_new_frame_when_it_opens() {
    let mut p = project(GOOD, frame(10.0));
    set_text_size(&mut p.app, "20");
    assert!(
        p.app.open_or_focus_sheet_path(p.other.clone()),
        "open other"
    );
    send(&mut p.app, Message::noop());
    assert_eq!(diagram_on(&p.app, &p.other).size_mm, frame(20.0));
}

/// A file whose stored size is stale for its text opens at the drawn frame.
#[test]
fn a_stale_stored_size_is_laid_out_again_on_open() {
    let p = project(GOOD, [40.0, 10.0]);
    assert_eq!(diagram_on(&p.app, &p.top).size_mm, frame(10.0));
}

/// The new frame is a cache, not an edit (#3623 review): no undo step, no
/// dirty mark, and the engine revision a save or an agent's edit list
/// checks does not move.
#[test]
fn a_text_size_change_is_not_an_edit_of_the_sheet() {
    let mut p = project(GOOD, frame(10.0));
    let revision = p.app.document_state.engines[&p.top].revision();
    set_text_size(&mut p.app, "20");
    assert_eq!(diagram_on(&p.app, &p.top).size_mm, frame(20.0));
    let engine = &p.app.document_state.engines[&p.top];
    assert!(!engine.can_undo(), "no undo step");
    assert!(!p.app.document_state.is_document_dirty(&p.top), "not dirty");
    assert_eq!(engine.revision(), revision, "the revision did not move");
}

/// A save in flight lands clean when the text size changes meanwhile.
#[test]
fn a_save_in_flight_lands_clean_across_a_text_size_change() {
    use crate::app::handlers::document_files::save_async_tests::begin_save;
    let mut p = project(GOOD, frame(10.0));
    p.app.document_state.mark_document_dirty(&p.top);
    crate::test_adapter::saves_to_disk(&mut p.app);
    let landed = begin_save(&mut p.app);
    assert!(!landed.is_empty(), "the write ran");
    set_text_size(&mut p.app, "20");
    assert_eq!(diagram_on(&p.app, &p.top).size_mm, frame(20.0));
    for message in landed {
        let _ = p.app.update(message);
    }
    assert!(
        !p.app.document_state.is_document_dirty(&p.top),
        "saved clean"
    );
}

/// The canvas's cached hit index takes the new frame: a pointer inside it,
/// past the old one, finds the diagram after a hover there before.
#[test]
fn the_cached_canvas_hit_takes_the_new_frame() {
    use crate::schematic_runtime::WireWidths;
    let mut p = project(GOOD, frame(10.0));
    let ([old_w, old_h], [w, h]) = (frame(10.0), frame(20.0));
    let at = Point::new(AT.x + (old_w + w) / 2.0, AT.y + (old_h + h) / 2.0);
    let hit = |app: &Signex| {
        let slot = app.interaction_state.active_canvas();
        slot.hit_item_at(at.x, at.y, WireWidths::default(), 0)
    };
    assert_eq!(hit(&p.app), None, "outside the old frame");
    set_text_size(&mut p.app, "20");
    let picked = SelectedItem::new(diagram_id(), SelectedKind::Drawing);
    assert_eq!(hit(&p.app), Some(picked));
}

/// A source that does not read has no frame to lay out: it keeps the stored
/// size, the size of its last good drawing, through a text size change.
#[test]
fn a_source_that_does_not_read_keeps_the_stored_size() {
    let mut p = project(BROKEN, [40.0, 10.0]);
    set_text_size(&mut p.app, "20");
    assert_eq!(diagram_on(&p.app, &p.top).size_mm, [40.0, 10.0]);
    assert!(
        p.app.open_or_focus_sheet_path(p.other.clone()),
        "open other"
    );
    send(&mut p.app, Message::noop());
    assert_eq!(diagram_on(&p.app, &p.other).size_mm, [40.0, 10.0]);
}
