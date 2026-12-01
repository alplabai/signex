//! #2818, mockup row 219: Import DXF into a footprint sketch, through the
//! board sketch's flow. The card changes nothing, Cancel and Esc drop it, and
//! Import is one undo step that marks the footprint dirty.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_engine::pcb::dxf::DxfSource;
use signex_library::{Footprint, FootprintFile, Pad};

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::app::state::{DxfImportMode, DxfSketchTarget, SketchDxfMsg, SketchDxfStep, WindowKind};
use crate::app::{
    BoardSketchMsg, DxfImportMsg, FootprintDocument, Message, PcbMsg, Signex, TabInfo, TabKind,
};
use crate::dock::DockMessage;
use crate::library::editor::footprint::{EditorMode, SketchTool};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::panels::PanelMsg;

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
    app_with_file(FootprintFile::from_footprint(Footprint::empty("LID")))
}

/// An app whose active tab edits `file` in sketch mode, where its sketch bar
/// offers Import DXF….
fn app_with_file(file: FootprintFile) -> Signex {
    let (mut app, _boot) = Signex::new();
    let path = tab_path();
    let mut editor = FootprintDocument::new(path.clone(), file);
    editor.gui.state.mode = EditorMode::Sketch;
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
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
    open_card(&mut app);
    app
}

/// Open the card on [`FILE`] over the footprint at [`tab_path`].
fn open_card(app: &mut Signex) {
    let source = DxfSource::read(FILE).expect("the file reads");
    drop(app.update(dxf(DxfImportMsg::SketchRead {
        target: DxfSketchTarget::Footprint(tab_path()),
        path: PathBuf::from("lid.dxf"),
        source: Ok(Arc::new(source)),
    })));
}

fn send(app: &mut Signex, msg: FootprintEditorMsg) -> Task<Message> {
    app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path: tab_path(),
        msg: PrimitiveEdit::Footprint(msg),
    }))
}

/// `event` in the card over the footprint at [`tab_path`].
fn choose(app: &mut Signex, event: SketchDxfMsg) {
    choose_on(app, &tab_path(), event);
}

fn choose_on(app: &mut Signex, footprint: &Path, event: SketchDxfMsg) {
    let target = DxfSketchTarget::Footprint(footprint.to_path_buf());
    drop(app.update(dxf(DxfImportMsg::SketchDialog { target, event })));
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

/// Undock the footprint tab into its own window, then open a board in sketch
/// mode in main with its own Import DXF card. Hands back the window and the
/// board.
fn undock_beside_a_board_card(app: &mut Signex) -> (iced::window::Id, PathBuf) {
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        WindowKind::UndockedTab {
            path: tab_path(),
            title: "LID".into(),
        },
    );
    let board: PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": Uuid::nil() })).expect("a board");
    let board_path = PathBuf::from("dxf-card-2818.snxpcb");
    app.open_pcb_tab(board_path.clone(), "board".into(), board);
    drop(app.update(Message::Pcb(PcbMsg::Sketch(BoardSketchMsg::ModeToggled))));
    let source = DxfSource::read(FILE).expect("the file reads");
    drop(app.update(dxf(DxfImportMsg::SketchRead {
        target: DxfSketchTarget::Board(board_path.clone()),
        path: PathBuf::from("board.dxf"),
        source: Ok(Arc::new(source)),
    })));
    (window, board_path)
}

fn board_card_step(app: &Signex) -> Option<SketchDxfStep> {
    let session = app.interaction_state.board_sketch.as_ref()?;
    session.dxf_dialog.as_ref().map(|dialog| dialog.step)
}

fn board_entity_count(app: &Signex) -> usize {
    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    session.working_sketch().entities.len()
}

/// #3316 review: the card's buttons name its footprint, so in an undocked
/// window they act on that footprint, not on the board card main shows.
#[test]
fn an_undocked_footprint_card_acts_on_its_footprint_beside_a_board_card() {
    let mut app = with_dialog();
    let (_window, _board) = undock_beside_a_board_card(&mut app);
    assert!(
        app.footprint_dxf_in_view().is_none(),
        "main shows the board"
    );
    assert_eq!(board_card_step(&app), Some(SketchDxfStep::Mapping));

    choose(&mut app, SketchDxfMsg::CheckRequested);
    assert_eq!(dialog_step(&app), Some(SketchDxfStep::Checking));
    assert_eq!(board_card_step(&app), Some(SketchDxfStep::Mapping));

    choose(
        &mut app,
        SketchDxfMsg::Confirmed(DxfImportMode::HealAndMerge),
    );
    assert!(entity_count(&app) > 0, "the footprint takes the import");
    assert!(matches!(
        dialog_step(&app),
        Some(SketchDxfStep::Imported(_))
    ));
    assert_eq!(board_entity_count(&app), 0, "the board takes nothing");
    assert_eq!(board_card_step(&app), Some(SketchDxfStep::Mapping));

    choose(&mut app, SketchDxfMsg::Dismissed);
    assert!(dialog_step(&app).is_none());
    assert_eq!(
        board_card_step(&app),
        Some(SketchDxfStep::Mapping),
        "the board's card stays open"
    );
}

/// Esc in the undocked footprint's window closes that window's card, and
/// leaves the board card main shows alone.
#[test]
fn esc_in_an_undocked_footprint_window_closes_its_card() {
    let mut app = with_dialog();
    let (window, _board) = undock_beside_a_board_card(&mut app);
    drop(app.handle_escape_pressed(Some(window)));
    assert!(dialog_step(&app).is_none(), "the window's card closes");
    assert_eq!(entity_count(&app), 0);
    assert_eq!(board_card_step(&app), Some(SketchDxfStep::Mapping));
}

fn panel(app: &mut Signex, msg: PanelMsg) {
    drop(app.update(Message::Dock(DockMessage::Panel(msg))));
}

/// #3316 review: the card holds the sketch against the Properties panel
/// too. A pad edit there lands nothing and records no step until it closes.
#[test]
fn a_properties_edit_under_the_open_card_lands_nothing() {
    let mut footprint = Footprint::empty("LID");
    footprint.pads.push(Pad {
        number: "1".into(),
        size: [1.0, 1.0],
        ..Pad::default()
    });
    let mut app = app_with_file(FootprintFile::from_footprint(footprint));
    open_card(&mut app);
    let rename = || PanelMsg::FpEditorSetSelectedPadDesignator {
        idx: 0,
        value: "9".into(),
    };
    panel(&mut app, rename());
    assert_eq!(editor(&app).draft.content.pads[0].number, "1");
    assert!(!editor(&app).draft.history.can_undo(), "no step recorded");
    assert!(!editor(&app).is_dirty());
    assert!(app.active_footprint_editor_mut().is_none());
    assert!(app.footprint_editor_at_mut(&tab_path()).is_none());

    choose(&mut app, SketchDxfMsg::Cancelled);
    panel(&mut app, rename());
    assert_eq!(
        editor(&app).draft.content.pads[0].number,
        "9",
        "edits are back"
    );
}

/// Deleting the active footprint's row in the Footprint Library panel under
/// the open card is refused, so Heal and merge still lands in the footprint
/// the card was opened over.
#[test]
fn deleting_the_held_footprint_row_is_refused() {
    let mut file = FootprintFile::from_footprint(Footprint::empty("LID"));
    file.footprints.push(Footprint::empty("BASE"));
    let mut app = app_with_file(file);
    open_card(&mut app);
    panel(&mut app, PanelMsg::FpLibraryDeleteInternal(0));
    assert_eq!(
        editor(&app).draft.file.footprints.len(),
        2,
        "nothing deleted"
    );
    assert_eq!(editor(&app).draft.active_idx, 0);
    assert!(!editor(&app).draft.history.can_undo());

    choose(&mut app, SketchDxfMsg::CheckRequested);
    choose(
        &mut app,
        SketchDxfMsg::Confirmed(DxfImportMode::HealAndMerge),
    );
    let lid = &editor(&app).draft.file.footprints[0];
    assert_eq!(lid.name, "LID");
    assert!(
        lid.sketch.as_ref().is_some_and(|s| !s.entities.is_empty()),
        "the import lands in the footprint the card was opened over"
    );
    let base = &editor(&app).draft.file.footprints[1];
    assert!(base.sketch.as_ref().is_none_or(|s| s.entities.is_empty()));
}

/// The card is open on [`tab_path`] and the footprint now lives at `to`:
/// the card moved with it, the old path holds nothing, and Import on the
/// card lands in the footprint at `to`.
fn assert_the_card_followed(app: &mut Signex, to: &Path) {
    assert!(
        !app.footprint_dxf_holds(&tab_path()),
        "the old path is free"
    );
    assert!(app.footprint_dxf_holds(to), "the card moved with the file");
    choose_on(app, to, SketchDxfMsg::CheckRequested);
    choose_on(
        app,
        to,
        SketchDxfMsg::Confirmed(DxfImportMode::HealAndMerge),
    );
    let moved = &app.document_state.footprint_editors[to];
    let landed = moved.primitive().sketch.as_ref();
    assert!(landed.is_some_and(|s| !s.entities.is_empty()));
}

/// #3316 review: Save As with the card open moves the card to the new file.
#[test]
fn the_card_follows_save_as() {
    let dir = tempfile::tempdir().expect("a folder");
    let to = dir.path().join("saved-2818.snxfpt");
    let mut app = with_dialog();
    let write = app
        .handle_save_primitive_as(&tab_path(), &to)
        .expect("Save As starts");
    crate::app::path_ops::settle_task(&mut app, write);
    assert_the_card_followed(&mut app, &to);
}

/// #3316 review: a STEP model read that answers while the card is open still
/// attaches the model, which leaves the sketch alone; the card stays open.
#[test]
fn a_step_read_landing_under_the_open_card_attaches_the_model() {
    use crate::library::editor::footprint::step_attach::{StepModelBytes, StepModelMsg};
    let mut app = with_dialog();
    let footprint = editor(&app).primitive().uuid;
    let read = StepModelMsg::FileRead {
        footprint,
        file: std::env::temp_dir().join("lid-2818.step"),
        read: Ok(StepModelBytes(Arc::from(&b"ISO-10303-21;"[..]))),
    };
    drop(send(&mut app, FootprintEditorMsg::StepModel(read)));
    let attached = editor(&app).primitive().step_attachment.clone();
    assert_eq!(
        attached.expect("the model is attached").filename,
        "lid-2818.step"
    );
    assert_eq!(dialog_step(&app), Some(SketchDxfStep::Mapping));
    assert_eq!(entity_count(&app), 0, "the sketch is untouched");
}

/// A rename with the card open moves the card to the new name.
#[test]
fn the_card_follows_a_rename() {
    let dir = tempfile::tempdir().expect("a folder");
    let to = dir.path().join("renamed-2818.snxfpt");
    let mut app = with_dialog();
    app.rekey_document(&tab_path(), &to);
    assert_the_card_followed(&mut app, &to);
}

/// The read of `file` answers for the footprint at [`tab_path`]: whether its
/// card opened, and whether Messages named `file`.
fn late_read(app: &mut Signex, file: &str) -> (bool, bool) {
    let before = crate::diagnostics::logged_count(file);
    let source = DxfSource::read(FILE).expect("the file reads");
    drop(app.update(read_answer(file, source)));
    let said = crate::diagnostics::logged_count(file) > before;
    (dialog_step(app).is_some(), said)
}

fn read_answer(file: &str, source: DxfSource) -> Message {
    dxf(DxfImportMsg::SketchRead {
        target: DxfSketchTarget::Footprint(tab_path()),
        path: PathBuf::from(file),
        source: Ok(Arc::new(source)),
    })
}

/// #3316 review nit: a read that answers after the tab was closed with
/// unsaved edits (its editor parked) opens no card and says so.
#[test]
fn a_late_read_opens_no_card_on_a_parked_footprint() {
    let mut app = app_with_footprint_tab();
    editor_mut(&mut app).mark_dirty();
    app.document_state.tabs.retain(|tab| tab.path != tab_path());
    assert!(
        app.document_state
            .footprint_editors
            .contains_key(&tab_path())
    );
    assert_eq!(late_read(&mut app, "parked-2818.dxf"), (false, true));
}

/// A read that answers after the tab left sketch mode opens no card and
/// says so; back in sketch mode, a read opens it.
#[test]
fn a_late_read_opens_no_card_once_the_tab_left_sketch_mode() {
    let mut app = app_with_footprint_tab();
    editor_mut(&mut app).gui.state.mode = EditorMode::Normal;
    assert_eq!(late_read(&mut app, "left-sketch-2818.dxf"), (false, true));
    editor_mut(&mut app).gui.state.mode = EditorMode::Sketch;
    assert_eq!(late_read(&mut app, "in-sketch-2818.dxf"), (true, false));
}
