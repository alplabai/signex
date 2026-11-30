//! #2818, mockup row 219: Import DXF into a footprint sketch, through the
//! board sketch's flow. The card changes nothing, Cancel and Esc drop it, and
//! Import is one undo step that marks the footprint dirty.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_engine::pcb::dxf::DxfSource;
use signex_library::{Footprint, FootprintFile};

use crate::app::state::{DxfImportMode, DxfSketchTarget, SketchDxfMsg, SketchDxfStep};
use crate::app::{DxfImportMsg, FootprintDocument, Message, PcbMsg, Signex, TabInfo, TabKind};
use crate::library::editor::footprint::SketchTool;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

/// A 10 x 10 mm square on OUTLINE and a circle on HOLES.
const FILE: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n8\nOUTLINE\n10\n0\n20\n0\n11\n10\n21\n0\n\
0\nLINE\n8\nOUTLINE\n10\n10\n20\n0\n11\n10\n21\n10\n\
0\nLINE\n8\nOUTLINE\n10\n10\n20\n10\n11\n0\n21\n10\n\
0\nLINE\n8\nOUTLINE\n10\n0\n20\n10\n11\n0\n21\n0\n\
0\nCIRCLE\n8\nHOLES\n10\n5\n20\n5\n40\n1\n\
0\nENDSEC\n0\nEOF\n";

fn tab_path() -> PathBuf {
    std::env::temp_dir().join("dxf-sketch-2818.snxfpt")
}

fn dxf(event: DxfImportMsg) -> Message {
    Message::Pcb(PcbMsg::DxfImport(event))
}

/// An app whose active tab edits an empty footprint.
fn app_with_footprint_tab() -> Signex {
    let (mut app, _boot) = Signex::new();
    let path = tab_path();
    let file = FootprintFile::from_footprint(Footprint::empty("LID"));
    app.document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path.clone(), file));
    app.document_state.tabs.push(TabInfo {
        title: "LID".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app
}

/// [`app_with_footprint_tab`] with the card open on [`FILE`].
fn with_dialog() -> Signex {
    let mut app = app_with_footprint_tab();
    let source = DxfSource::read(FILE).expect("the file reads");
    drop(app.update(dxf(DxfImportMsg::SketchRead {
        target: DxfSketchTarget::Footprint(tab_path()),
        path: PathBuf::from("lid.dxf"),
        source: Ok(Arc::new(source)),
    })));
    app
}

fn send(app: &mut Signex, msg: FootprintEditorMsg) -> Task<Message> {
    app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: tab_path(),
        msg: PrimitiveEdit::Footprint(msg),
    }))
}

fn choose(app: &mut Signex, event: SketchDxfMsg) {
    drop(app.update(dxf(DxfImportMsg::SketchDialog(event))));
}

fn editor(app: &Signex) -> &FootprintDocument {
    app.document_state
        .footprint_editors
        .get(&tab_path())
        .expect("the tab's editor")
}

fn editor_mut(app: &mut Signex) -> &mut FootprintDocument {
    app.document_state
        .footprint_editors
        .get_mut(&tab_path())
        .expect("the tab's editor")
}

fn entity_count(app: &Signex) -> usize {
    editor(app)
        .primitive()
        .sketch
        .as_ref()
        .map_or(0, |sketch| sketch.entities.len())
}

fn dialog_step(app: &Signex) -> Option<SketchDxfStep> {
    let dialogs = &app.interaction_state.footprint_dxf_dialogs;
    dialogs.get(&tab_path()).map(|dialog| dialog.step)
}

#[test]
fn import_dxf_in_the_footprint_sketch_bar_asks_for_a_file() {
    let mut app = app_with_footprint_tab();
    let task = send(&mut app, FootprintEditorMsg::SketchImportDxfRequested);
    assert!(task.units() > 0, "the file dialog opens");
    assert!(dialog_step(&app).is_none(), "the card waits for the read");
    assert!(!editor(&app).is_dirty());
}

#[test]
fn a_dxf_import_adds_the_geometry_to_the_footprint_sketch_as_one_undo_step() {
    let mut app = with_dialog();
    assert_eq!(dialog_step(&app), Some(SketchDxfStep::Mapping));
    assert_eq!(entity_count(&app), 0, "the open card changes nothing");
    assert!(!editor(&app).is_dirty());

    choose(&mut app, SketchDxfMsg::CheckRequested);
    choose(
        &mut app,
        SketchDxfMsg::Confirmed(DxfImportMode::HealAndMerge),
    );
    assert!(
        matches!(dialog_step(&app), Some(SketchDxfStep::Imported(_))),
        "the result card"
    );
    choose(&mut app, SketchDxfMsg::Dismissed);
    assert!(dialog_step(&app).is_none());

    let sketch = editor(&app).primitive().sketch.clone().expect("a sketch");
    assert!(!sketch.entities.is_empty(), "the geometry landed");
    assert!(
        sketch
            .entities
            .iter()
            .all(|e| !e.board_outline && e.mounting_hole.is_none()),
        "a footprint takes no outline or holes"
    );
    assert!(
        editor(&app).is_dirty(),
        "the import marks the footprint dirty"
    );

    assert!(editor_mut(&mut app).undo(), "one undo step");
    assert_eq!(entity_count(&app), 0);
    assert!(!editor_mut(&mut app).undo(), "and only one");
}

#[test]
fn cancel_drops_the_footprint_card_and_changes_nothing() {
    let mut app = with_dialog();
    choose(&mut app, SketchDxfMsg::ScaleEdited("2".into()));
    choose(&mut app, SketchDxfMsg::Cancelled);
    assert!(dialog_step(&app).is_none());
    assert_eq!(entity_count(&app), 0);
    assert!(!editor(&app).draft.history.can_undo());
    assert!(!editor(&app).is_dirty());
}

/// As on a board: while the card is open, Undo and Redo are off and step
/// nothing, so the step cannot fall under the card.
#[test]
fn the_open_card_blocks_undo_and_redo_of_the_footprint() {
    use crate::app::document::{DocumentKey, UndoTarget};
    let mut app = with_dialog();
    choose(&mut app, SketchDxfMsg::CheckRequested);
    choose(
        &mut app,
        SketchDxfMsg::Confirmed(DxfImportMode::HealAndMerge),
    );
    let landed = entity_count(&app);
    assert!(landed > 0);
    assert!(
        editor(&app).draft.history.can_undo(),
        "the import is a step"
    );

    let target = UndoTarget::Document(DocumentKey::Footprint(tab_path()));
    assert_eq!(app.undo_availability(&target), (false, false));
    assert!(!app.step_undo_target(&target, true));
    assert!(!app.step_undo_target(&target, false));
    assert_eq!(entity_count(&app), landed, "the card still shows it");

    choose(&mut app, SketchDxfMsg::Dismissed);
    assert_eq!(app.undo_availability(&target), (true, false));
    assert!(app.step_undo_target(&target, true));
    assert_eq!(entity_count(&app), 0);
}

#[test]
fn the_open_card_holds_the_footprint_sketch_still() {
    let mut app = with_dialog();
    let before = editor(&app).gui.state.active_tool;
    drop(send(
        &mut app,
        FootprintEditorMsg::ActiveBarSetSketchTool(SketchTool::Line),
    ));
    assert_eq!(editor(&app).gui.state.active_tool, before);
}
