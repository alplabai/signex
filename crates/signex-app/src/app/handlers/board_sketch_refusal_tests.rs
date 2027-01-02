//! Mockup row 110 (#3002) through `Signex::update`: a bake refused for an
//! open outline is an error toast with the gap's place, not a modal card
//! naming an edge id; the place frames the gap on the canvas, the close
//! button dismisses the toast, and the headless close names the place too.

use std::path::{Path, PathBuf};

use iced::Size;

use super::tests::{send, sketch_edit, sketching};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::project_git::{SwitchRequest, SwitchSurface};
use crate::app::state::document_kinds::{
    SettleFor, SettleScope, document_kind_at, document_kinds, in_reverse_order,
    settle_open_documents, settle_open_modes,
};
use crate::app::state::{ProjectId, RefusedGap};
use crate::app::{
    AppQuitConfirmState, BoardSketchMsg, Message, PcbMsg, ProjectCloseChoice, Signex,
};
use crate::layout_probe;
use crate::library::editor::footprint::SketchTool;
use crate::library::messages::FootprintEditorMsg;
use crate::menu_bar::MenuMessage;
use crate::panels::{BoardSketchAttrMsg, PanelMsg, TitleBlockField};
use signex_i18n::RenderTranslatable as _;
use signex_sketch::id::SketchEntityId;
use signex_types::pcb::Point;
use signex_vcs::change::BranchTarget;

const TOAST: &str = "The sketch was not applied to the board: the outline is not closed.";

fn sketch(event: BoardSketchMsg) -> Message {
    Message::Pcb(PcbMsg::Sketch(event))
}

/// Draw a level line in the sketch of the board at `path`, as its tool does.
pub(super) fn draw_line(app: &mut Signex, path: &Path, from_to_mm: [f64; 2], y_mm: f64) {
    let tool = FootprintEditorMsg::SketchSetTool(SketchTool::Line);
    sketch_edit(app, path, tool);
    for x_mm in from_to_mm {
        let click = FootprintEditorMsg::SketchToolClick {
            x_mm,
            y_mm,
            snap_id: None,
        };
        sketch_edit(app, path, click);
    }
    sketch_edit(app, path, FootprintEditorMsg::ToolEscape);
}

/// A 10 mm line from (60, 60) tagged as the board outline: an outline that
/// does not close. Returns the line.
pub(super) fn open_outline(app: &mut Signex) -> SketchEntityId {
    let path = app.active_tab_path().expect("the board tab");
    draw_line(app, &path, [60.0, 70.0], 60.0);
    let line = {
        let session = app.interaction_state.board_sketch.as_ref().expect("on");
        session
            .working_sketch()
            .entities
            .last()
            .expect("the line")
            .id
    };
    send(
        app,
        Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::BoardSketch(
            BoardSketchAttrMsg::OutlineToggled { id: line, on: true },
        ))),
    );
    line
}

/// The main window's texts, isolation marks stripped.
fn main_window_texts(app: &mut Signex) -> Vec<String> {
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    layout_probe::lay_out_texts(app.view(window), Size::new(1400.0, 900.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn toast_gap(app: &Signex) -> Option<RefusedGap> {
    let session = app.interaction_state.board_sketch.as_ref()?;
    session.toast.as_ref()?.gap
}

#[test]
fn an_open_outline_is_refused_with_a_toast_that_places_the_gap() {
    let (mut app, _tmp) = sketching();
    let line = open_outline(&mut app);
    send(&mut app, sketch(BoardSketchMsg::BakeRequested));

    assert!(
        app.interaction_state.board_sketch.is_some(),
        "the mode stays on"
    );
    assert!(
        app.document_view.error_notice.is_none(),
        "no modal card (mockup row 110)"
    );
    let gap = toast_gap(&app).expect("the toast places the gap");
    let width = gap.gap_mm.expect("the line's two ends pair across the gap");
    assert!((width - 10.0).abs() < 1e-6, "gap {width}");

    let texts = main_window_texts(&mut app);
    assert!(texts.iter().any(|t| t == TOAST), "{texts:#?}");
    let place = format!("Gap at ({:.2}, {:.2}) mm", gap.at.x, gap.at.y);
    assert!(texts.contains(&place), "{place:?} in {texts:#?}");
    let id = line.to_string();
    assert!(
        !texts.iter().any(|t| t.contains(&id)),
        "no edge id on screen: {texts:#?}"
    );

    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    let why = session
        .refusal
        .as_ref()
        .expect("the refusal")
        .render_en_us();
    let why = why.replace(['\u{2068}', '\u{2069}'], "");
    let said = format!(
        "The sketch was not applied to the board: the outline is not closed at ({:.2}, {:.2}) mm.",
        gap.at.x, gap.at.y
    );
    assert_eq!(why, said);
}

#[test]
fn the_place_link_frames_the_gap_until_the_canvas_takes_the_fit() {
    let (mut app, _tmp) = sketching();
    open_outline(&mut app);
    send(&mut app, sketch(BoardSketchMsg::BakeRequested));
    let gap = toast_gap(&app).expect("the gap");

    send(&mut app, sketch(BoardSketchMsg::RefusalGapClicked));
    let state = |app: &Signex| {
        let session = app.interaction_state.board_sketch.as_ref().expect("on");
        (
            session.editor.gui.state.fit_pending,
            session.editor.gui.state.sketch_overlay.frame_mm,
        )
    };
    assert_eq!(state(&app), (true, Some(gap.frame())));

    let path = app.active_tab_path().expect("the board tab");
    sketch_edit(
        &mut app,
        &path,
        FootprintEditorMsg::FitConsumed {
            px_per_mm: 20.0,
            offset_px: [0.0, 0.0],
        },
    );
    assert_eq!(state(&app), (false, None), "a later Fit frames the content");
}

#[test]
fn the_close_button_dismisses_the_toast_and_keeps_the_refusal() {
    let (mut app, _tmp) = sketching();
    open_outline(&mut app);
    send(&mut app, sketch(BoardSketchMsg::BakeRequested));
    assert!(main_window_texts(&mut app).iter().any(|t| t == TOAST));

    send(&mut app, sketch(BoardSketchMsg::RefusalToastDismissed));
    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    assert!(session.toast.is_none());
    assert!(session.refusal.is_some(), "kept for a held save's card");
    let texts = main_window_texts(&mut app);
    assert!(!texts.iter().any(|t| t == TOAST), "{texts:#?}");

    // With no toast the link has nothing to frame.
    send(&mut app, sketch(BoardSketchMsg::RefusalGapClicked));
    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    assert_eq!(session.editor.gui.state.sketch_overlay.frame_mm, None);
}

/// Mockup row 110: the canvas rings the gap while its toast shows, and the
/// ring goes with the toast.
#[test]
fn the_gap_reaches_the_canvas_overlay_and_clears_with_the_toast() {
    let (mut app, _tmp) = sketching();
    open_outline(&mut app);
    send(&mut app, sketch(BoardSketchMsg::BakeRequested));
    let gap = toast_gap(&app).expect("the gap");
    let marker = |app: &Signex| {
        let session = app.interaction_state.board_sketch.as_ref().expect("on");
        session.editor.gui.state.sketch_overlay.refusal_gap
    };
    let ring = marker(&app).expect("the ring");
    assert_eq!((ring.at, ring.gap_mm), ((gap.at.x, gap.at.y), gap.gap_mm));

    send(&mut app, sketch(BoardSketchMsg::RefusalToastDismissed));
    assert_eq!(marker(&app), None);
}

/// A refusal of a sketch whose board is not in view (leaving it to sketch
/// another board) shows no toast there: the notice card says it.
#[test]
fn a_refusal_off_view_goes_on_the_notice_card() {
    let (mut app, _tmp) = sketching();
    let session = app.interaction_state.board_sketch.as_mut().expect("on");
    session.board_path = std::path::PathBuf::from("elsewhere.snxpcb");
    app.refuse_board_sketch("the outline is gone".into());

    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    assert!(session.toast.is_none());
    let card = app
        .document_view
        .error_notice
        .as_ref()
        .expect("the card")
        .detail
        .render_en_us();
    assert!(card.contains("the outline is gone"), "{card}");
}

/// The headless path: a close by operand held by the refused bake answers
/// with the place, not the edge id.
#[test]
fn a_held_close_by_operand_names_where_the_outline_is_open() {
    use crate::app::command::{CommandArgs, CommandOutcome};
    use crate::keymap::AppCommandId;

    let (mut app, _tmp) = sketching();
    let line = open_outline(&mut app);
    let path = app.active_tab_path().expect("the board tab");
    let command = AppCommandId::new("close_active_document").expect("id");
    let operand = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[operand.as_str()]).expect("operands");
    let (outcome, _task) = app.run_operands(&command, &args);

    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("a held close reported {outcome:?}");
    };
    let reason = reason.render_en_us().replace(['\u{2068}', '\u{2069}'], "");
    assert!(
        reason.contains("the outline is not closed at ("),
        "{reason}"
    );
    assert!(!reason.contains(&line.to_string()), "no edge id: {reason}");
}

#[test]
fn the_gap_frame_shows_both_ends_and_is_never_under_20_mm() {
    let at = Point::new(5.0, -3.0);
    let wide = RefusedGap {
        at,
        gap_mm: Some(30.0),
    };
    assert_eq!(wide.frame(), (-25.0, -33.0, 35.0, 27.0));
    let lone = RefusedGap { at, gap_mm: None };
    assert_eq!(lone.frame(), (-5.0, -13.0, 15.0, 7.0));
    let label = lone.place_label().render_en_us();
    let label = label.replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(label, "Open end at (5.00, -3.00) mm");
}

// ─── Every request that settles the sketch waits for a refused bake ───

/// A board with unsaved edits whose sketch the bake refuses, open with its
/// project; saves land on the disk.
struct Held {
    app: Signex,
    board: PathBuf,
    project: ProjectId,
    tmp: tempfile::TempDir,
}

fn held_board() -> Held {
    let (mut app, tmp) = sketching();
    let board = app.active_tab_path().expect("the board tab");
    let project = add_project(&mut app, tmp.path());
    let named = app.document_state.projects.last_mut().expect("just added");
    named.data.pcb_file = Some("rover.snxpcb".to_string());
    crate::test_adapter::saves_to_disk(&mut app);
    app.document_state.mark_document_dirty(&board);
    open_outline(&mut app);
    app.document_view.error_notice = None;
    Held {
        app,
        board,
        project,
        tmp,
    }
}

/// Open an empty project in `dir`.
pub(super) fn add_project(app: &mut Signex, dir: &Path) -> ProjectId {
    let mut other = app_workspace(&dir.to_string_lossy(), &[]);
    let mut project = other.document_state.projects.remove(0);
    project.id = app.document_state.mint_project_id();
    let id = project.id;
    app.document_state.projects.push(project);
    id
}

/// The board keeps its sketch, its tab and its unsaved mark, and the notice
/// card says why nothing went on.
fn assert_held(held: &Held, request: &str) {
    let app = &held.app;
    let owed = app.board_sketch_owed();
    assert_eq!(owed.as_ref(), Some(&held.board), "{request}: the sketch");
    assert!(app.has_tab_for(&held.board), "{request}: the tab");
    assert!(
        app.document_state.is_document_dirty(&held.board),
        "{request}: nothing was saved"
    );
    assert!(app.document_view.error_notice.is_some(), "{request}: why");
}

/// A sheet behind the board, with a Drawn By typed and not entered.
fn type_on_a_sheet_behind(held: &mut Held) -> PathBuf {
    let sheet = held.tmp.path().join("typed.snxsch");
    let engine = signex_engine::Engine::new(Default::default()).expect("engine");
    let docs = &mut held.app.document_state;
    let board_tab = docs.active_tab;
    docs.insert_engine(sheet.clone(), engine);
    docs.tabs.push(crate::app::TabInfo {
        title: "typed".into(),
        path: sheet.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    docs.active_tab = docs.tabs.len() - 1;
    docs.active_path = Some(sheet.clone());
    let typing = PanelMsg::TitleBlockTyping(TitleBlockField::DrawnBy, "X".into());
    send(
        &mut held.app,
        Message::Dock(crate::dock::DockMessage::Panel(typing)),
    );
    let docs = &mut held.app.document_state;
    docs.active_tab = board_tab;
    docs.active_path = None;
    sheet
}

fn drawn_by(app: &Signex, sheet: &Path) -> Option<String> {
    let engine = app.document_state.engines.get(sheet)?;
    engine.document().title_block.get("drawn_by").cloned()
}

/// Every open document settles, and a refused sketch does not keep a typed
/// draft from landing.
#[test]
fn settling_all_lands_a_typed_draft_and_holds_on_a_refused_sketch() {
    let mut held = held_board();
    let sheet = type_on_a_sheet_behind(&mut held);
    assert!(!settle_open_documents(&mut held.app, SettleScope::All));
    assert_eq!(drawn_by(&held.app, &sheet).as_deref(), Some("X"));
    assert_held(&held, "settling all");
}

#[test]
fn settling_a_project_leaves_the_documents_outside_it_alone() {
    let mut held = held_board();
    let sheet = type_on_a_sheet_behind(&mut held);
    let elsewhere = tempfile::tempdir().expect("temp dir");
    let other = add_project(&mut held.app, elsewhere.path());
    assert!(settle_open_documents(
        &mut held.app,
        SettleScope::Project(other)
    ));
    assert_eq!(drawn_by(&held.app, &sheet), None);
    assert_held_quietly(&held);
}

#[test]
fn settling_the_open_sketch_leaves_a_typed_draft_pending() {
    let mut held = held_board();
    let sheet = type_on_a_sheet_behind(&mut held);
    assert!(!settle_open_modes(&mut held.app, SettleScope::All));
    assert_eq!(drawn_by(&held.app, &sheet), None);
    assert_held(&held, "settling the sketch");
}

/// Each of the ten kinds asked by itself: only a sheet lands typed drafts,
/// only a board holds a mode, and every other one touches nothing.
#[test]
fn one_kind_settles_drafts_and_one_a_mode() {
    let mut settled = Vec::new();
    for kind in document_kinds() {
        let mut held = held_board();
        let sheet = type_on_a_sheet_behind(&mut held);
        kind.settle_drafts(&mut held.app, SettleScope::All);
        let lands = drawn_by(&held.app, &sheet).is_some();
        assert_held_quietly(&held);
        let goes_on = kind.settle_mode(&mut held.app, SettleScope::All);
        let is_told = held.app.document_view.error_notice.is_some();
        assert_eq!(is_told, !goes_on, "{:?}", kind.file_extensions());
        assert_eq!(held.app.board_sketch_owed().as_ref(), Some(&held.board));
        let claimed = kind.file_extensions().first().copied();
        settled.push((claimed.unwrap_or("a row"), lands, goes_on));
    }
    settled.sort_unstable();
    let want = [
        ("a row", false, true),
        ("snxblk", false, true),
        ("snxfpt", false, true),
        ("snxnbk", false, true),
        ("snxnbk", false, true),
        ("snxout", false, true),
        ("snxpcb", false, false),
        ("snxprj", false, true),
        ("snxsch", true, true),
        ("snxsym", false, true),
    ];
    assert_eq!(settled, want);
}

/// Settle the document at `path` alone, through the kind that holds it.
fn settle_one(held: &mut Held, path: &Path, why: SettleFor) -> Result<(), String> {
    let kind = document_kind_at(&held.app, path).expect("the document is held");
    kind.settle(&mut held.app, path, why)
}

/// A person who closes the tab enters what they typed. A save, and a close
/// nobody at the window asked for, leave it pending.
#[test]
fn one_sheet_settles_its_typed_draft_only_when_the_person_closes_it() {
    for (why, lands) in [
        (SettleFor::Save, None),
        (SettleFor::Close { keep_session: true }, None),
        (
            SettleFor::Close {
                keep_session: false,
            },
            Some("X"),
        ),
    ] {
        let mut held = held_board();
        let sheet = type_on_a_sheet_behind(&mut held);
        assert_eq!(settle_one(&mut held, &sheet, why), Ok(()), "{why:?}");
        assert_eq!(drawn_by(&held.app, &sheet).as_deref(), lands, "{why:?}");
        assert_held_quietly(&held);
    }
}

#[test]
fn one_board_with_a_refused_sketch_neither_saves_nor_closes() {
    for why in [SettleFor::Save, SettleFor::Close { keep_session: true }] {
        let mut held = held_board();
        let board = held.board.clone();
        let refused = settle_one(&mut held, &board, why);
        let reason = held.app.board_sketch_held_reason(&board);
        assert_eq!(refused, Err(reason), "{why:?}");
        assert_held(&held, "settling the board");
    }
}

#[test]
fn every_open_document_settles_the_same_with_the_kinds_in_reverse_order() {
    in_reverse_order(settling_all_lands_a_typed_draft_and_holds_on_a_refused_sketch);
    in_reverse_order(settling_a_project_leaves_the_documents_outside_it_alone);
    in_reverse_order(settling_the_open_sketch_leaves_a_typed_draft_pending);
    in_reverse_order(one_kind_settles_drafts_and_one_a_mode);
    in_reverse_order(one_sheet_settles_its_typed_draft_only_when_the_person_closes_it);
    in_reverse_order(one_board_with_a_refused_sketch_neither_saves_nor_closes);
}

#[test]
fn save_all_waits_for_a_refused_bake() {
    let mut held = held_board();
    send(&mut held.app, Message::Menu(MenuMessage::SaveAll));
    assert_held(&held, "Save All");
}

#[test]
fn a_quit_waits_for_a_refused_bake_before_it_asks() {
    let mut held = held_board();
    let _ = held.app.handle_app_quit_requested();
    assert_held(&held, "quit");
    assert!(held.app.ui_state.app_quit_confirm.is_none());
}

/// The sketch may be drawn behind the prompt: its Save All settles it again,
/// and the prompt stays up.
#[test]
fn the_quit_prompts_save_all_waits_for_a_refused_bake() {
    let mut held = held_board();
    held.app.ui_state.app_quit_confirm = Some(AppQuitConfirmState {
        dirty_paths: vec![held.board.clone()],
        dirty_rows: Vec::new(),
        keymap_draft: false,
    });
    let _ = held
        .app
        .handle_app_quit_confirm(ProjectCloseChoice::SaveAll);
    assert_held(&held, "the prompt's Save All");
    assert!(held.app.ui_state.app_quit_confirm.is_some());
}

#[test]
fn a_project_close_waits_for_a_refused_bake_of_its_own_board_only() {
    let mut held = held_board();
    let _ = held.app.close_project_by_id(held.project, true);
    assert_held(&held, "Close Project");
    assert_eq!(held.app.ui_state.annotations.closing, None);

    held.app.document_view.error_notice = None;
    let elsewhere = tempfile::tempdir().expect("temp dir");
    let other = add_project(&mut held.app, elsewhere.path());
    let _ = held.app.close_project_by_id(other, true);
    assert_eq!(
        held.app.ui_state.annotations.closing,
        Some(other),
        "another project's close goes on"
    );
    assert!(held.app.document_view.error_notice.is_none());
    assert_eq!(held.app.board_sketch_owed(), Some(held.board));
}

#[test]
fn a_branch_switch_waits_for_a_refused_bake_before_it_checks() {
    let mut held = held_board();
    let request = SwitchRequest {
        surface: SwitchSurface::History,
        root: held.tmp.path().to_path_buf(),
        target: BranchTarget::Local("other".into()),
    };
    let _ = held.app.request_branch_switch(request);
    assert_held(&held, "a branch switch");
    // The unsaved board would block it by name.
    assert_eq!(held.app.document_view.history.ui.switch_block, None);
    assert!(held.app.document_state.branch_switch.is_none());
}

/// The person's close waits; a close that discards takes the sketch along.
#[test]
fn a_tab_close_waits_for_a_refused_bake_unless_it_discards() {
    let mut held = held_board();
    let tab = held.app.document_state.active_tab;
    let _ = held.app.close_tab_parking_dirty(tab);
    assert_held(&held, "a tab close");

    let _ = held.app.close_tab_now(tab);
    assert!(!held.app.has_tab_for(&held.board));
    assert!(held.app.interaction_state.board_sketch.is_none());
}

/// A tab switch settles nothing: the sketch waits, unbaked, for its board.
#[test]
fn a_tab_switch_leaves_the_sketch_alone() {
    let mut held = held_board();
    let index = held.app.document_state.projects.len() - 1;
    held.app.open_project_tab(index);
    assert_held_quietly(&held);
    let _ = held.app.step_document_tab(true);
    assert_eq!(held.app.active_tab_path().as_ref(), Some(&held.board));
    assert_held_quietly(&held);
}

fn assert_held_quietly(held: &Held) {
    assert_eq!(held.app.board_sketch_owed().as_ref(), Some(&held.board));
    assert!(held.app.document_view.error_notice.is_none());
}
