//! The notes placed on sheets and boards in the Annotations panel (#2679):
//! listed with their kind, kept current from the open documents, and a row
//! click going to the note on its sheet or board.

use super::tests::{DIR, notebook, project, settle};
use super::*;
use crate::app::FileMsg;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::menu_bar::MenuMessage;
use crate::panels::annotations::{
    AnnotationsView, DesignNoteKind, PlacedDocument, PlacedKey, PlacedRead,
};
use pcb_geom::ItemRef;
use signex_types::pcb::{BoardText, PcbBoard};
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, TextNote};
use uuid::Uuid;

const SHEET_NOTE: u128 = 0x2679_0001;
const BOARD_NOTE: u128 = 0x2679_0002;
const SILK_TEXT: u128 = 0x2679_0003;
const LATER_NOTE: u128 = 0x2679_0004;

fn text_note(id: u128, text: &str, at: Point) -> TextNote {
    TextNote {
        uuid: Uuid::from_u128(id),
        text: text.into(),
        position: at,
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: Default::default(),
        justify_v: Default::default(),
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn board_text(id: u128, layer: &str, text: &str, at: Point) -> BoardText {
    BoardText {
        uuid: Uuid::from_u128(id),
        text: text.into(),
        position: at,
        layer: layer.into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    }
}

/// The project's root `a.snxsch`, open, with a note at (30, 25); a second
/// sheet `b.snxsch`, of no project, open and in view.
fn app_with_sheet_note() -> (Signex, PathBuf, ProjectId) {
    let (mut app, _boot) = Signex::new();
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(project(id));
    let a = PathBuf::from(DIR).join("a.snxsch");
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        text_notes: vec![text_note(
            SHEET_NOTE,
            "Check the LDO dropout\nat 3.0 V in",
            Point::new(30.0, 25.0),
        )],
        ..Default::default()
    };
    add_sheet_with(&mut app, &a, sheet);
    app.ui_state.annotations.target = Some((id, PathBuf::from(DIR)));
    (app, a, id)
}

/// Read the placed notes of project `id` in `dir` as the panel's scan does
/// and keep them.
fn read_placed_now(app: &mut Signex, id: ProjectId, dir: &Path) {
    let inputs = app.capture_annotation_inputs(id, dir);
    let (_scan, placed) = read::scan_with_placed(&inputs);
    let generation = app.ui_state.annotations.generation;
    settle(
        app,
        AnnotationsMsg::PlacedRead {
            generation,
            read: Arc::new(placed),
        },
    );
}

fn panel_view(app: &Signex) -> &AnnotationsView {
    &app.document_view.panel_ctx.annotations
}

/// `message` and every message its tasks lead to, without the dock layout
/// save.
fn settle_message(app: &mut Signex, message: Message) {
    let task = app.update(message);
    let mut driver = crate::task_driver::TaskDriver::new();
    let mut queue = std::collections::VecDeque::from([task]);
    let mut steps = 0;
    while let Some(task) = queue.pop_front() {
        for message in driver.outputs(task).expect("the task chain settled") {
            steps += 1;
            assert!(steps < 1_000, "the task chain settles");
            if !matches!(message, Message::DockLayout(_)) {
                queue.push_back(app.update(message));
            }
        }
    }
}

#[test]
fn a_sheet_note_is_listed_with_its_kind_and_a_click_selects_and_centres_it() {
    let (mut app, a, id) = app_with_sheet_note();
    add_sheet_with(
        &mut app,
        &PathBuf::from(DIR).join("b.snxsch"),
        SchematicSheet::default(),
    );
    read_placed_now(&mut app, id, Path::new(DIR));
    let view = panel_view(&app);
    assert_eq!((view.placed_shown, view.placed_total), (1, 1));
    let group = &view.placed[0];
    assert_eq!(
        (group.label.as_str(), group.kind),
        ("a.snxsch", DesignNoteKind::Sheet)
    );
    let row = &group.rows[0];
    let key = PlacedKey {
        document: a.clone(),
        kind: DesignNoteKind::Sheet,
        object: Uuid::from_u128(SHEET_NOTE),
    };
    assert_eq!(row.key, key);
    assert_eq!(
        (row.title.as_str(), row.snippet.as_str()),
        ("Check the LDO dropout", "at 3.0 V in")
    );

    app.interaction_state.canvas.pending_fit.set(None);
    settle(&mut app, AnnotationsMsg::PlacedNoteClicked(key));
    assert_eq!(app.document_state.active_path.as_deref(), Some(a.as_path()));
    assert_eq!(
        app.interaction_state.active_canvas().selected,
        vec![SelectedItem::new(
            Uuid::from_u128(SHEET_NOTE),
            SelectedKind::TextNote
        )]
    );
    let fit = app
        .interaction_state
        .canvas
        .pending_fit
        .get()
        .expect("the view goes to the note");
    assert_eq!(fit.center(), iced::Point::new(30.0, 25.0));
}

/// The board `p.snxpcb` of a project in `dir`, written and not open: one
/// string on the Notes layer at (12, 8) and one on the silkscreen.
fn project_with_closed_board(dir: &Path) -> (Signex, PathBuf, ProjectId) {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    let id = app.document_state.mint_project_id();
    let mut loaded = project(id);
    loaded.path = dir.join("p.snxprj");
    loaded.data.dir = dir.to_string_lossy().into_owned();
    loaded.data.pcb_file = Some("p.snxpcb".into());
    app.document_state.projects.push(loaded);
    let mut board: PcbBoard = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.texts = vec![
        board_text(
            BOARD_NOTE,
            "Notes",
            "Keep the antenna area clear",
            Point::new(12.0, 8.0),
        ),
        board_text(SILK_TEXT, "TopSilkscreen", "REV A", Point::new(2.0, 2.0)),
    ];
    let path = dir.join("p.snxpcb");
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    std::fs::write(&path, text).expect("write the board");
    app.ui_state.annotations.target = Some((id, dir.to_path_buf()));
    (app, path, id)
}

#[test]
fn a_board_note_on_a_closed_board_opens_the_board_selects_and_centres_it() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, board, id) = project_with_closed_board(tmp.path());
    read_placed_now(&mut app, id, tmp.path());
    let view = panel_view(&app);
    assert_eq!(view.placed.len(), 1, "the board; the sheet is not on disk");
    let group = &view.placed[0];
    assert_eq!(
        (group.label.as_str(), group.kind),
        ("p.snxpcb", DesignNoteKind::Board)
    );
    let titles: Vec<&str> = group.rows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Keep the antenna area clear"],
        "the silkscreen string is not a note"
    );
    assert!(!app.document_state.has_pcb_tab(&board), "not open yet");

    let size = iced::Size::new(800.0, 600.0);
    let canvas = &app.interaction_state.pcb_canvas;
    canvas.set_viewport(iced::Rectangle::new(iced::Point::ORIGIN, size));
    let key = group.rows[0].key.clone();
    settle(&mut app, AnnotationsMsg::PlacedNoteClicked(key));
    assert_eq!(app.active_tab_path().as_deref(), Some(board.as_path()));
    assert!(app.has_active_pcb(), "the board opened and is in view");
    assert!(
        app.interaction_state
            .pcb_selection
            .selection()
            .contains(ItemRef::Text(Uuid::from_u128(BOARD_NOTE))),
        "the note is selected"
    );
    let centre = app
        .interaction_state
        .pcb_canvas
        .camera_ref()
        .screen_to_world(iced::Point::new(size.width / 2.0, size.height / 2.0));
    assert!(
        (centre.x - 12.0).abs() < 0.01 && (centre.y - 8.0).abs() < 0.01,
        "the view is centred on the note: {centre:?}"
    );
    assert!(app.ui_state.annotations.pending_board_note.is_none());
}

#[test]
fn a_board_note_on_an_open_board_brings_its_tab_forward() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (mut app, board, id) = project_with_closed_board(tmp.path());
    let text = std::fs::read_to_string(&board).expect("read");
    let parsed = signex_types::format::SnxPcb::parse(&text).expect("parse");
    let _ = app.update(Message::File(FileMsg::PcbOpenFinished {
        disk: None,
        path: board.clone(),
        title: "p".into(),
        result: Ok(Box::new(parsed.board)),
    }));
    add_sheet_with(
        &mut app,
        &tmp.path().join("other.snxsch"),
        SchematicSheet::default(),
    );
    assert!(!app.has_active_pcb(), "a sheet is in view");
    read_placed_now(&mut app, id, tmp.path());
    let key = PlacedKey {
        document: board.clone(),
        kind: DesignNoteKind::Board,
        object: Uuid::from_u128(BOARD_NOTE),
    };
    settle(&mut app, AnnotationsMsg::PlacedNoteClicked(key));
    assert_eq!(app.active_tab_path().as_deref(), Some(board.as_path()));
    assert!(
        app.interaction_state
            .pcb_selection
            .selection()
            .contains(ItemRef::Text(Uuid::from_u128(BOARD_NOTE)))
    );
}

/// With the panel shown, a note placed on an open sheet is listed at once,
/// without a Refresh.
#[test]
fn a_note_added_to_an_open_sheet_is_listed_while_the_panel_is_shown() {
    let (mut app, a, _id) = app_with_sheet_note();
    app.document_state.active_path = Some(a.clone());
    settle_message(&mut app, Message::Menu(MenuMessage::OpenAnnotationsPanel));
    assert!(app.is_panel_open(PanelKind::Annotations));
    assert_eq!(panel_view(&app).placed_total, 1, "the panel's own read");

    let note = text_note(LATER_NOTE, "Added later", Point::new(5.0, 5.0));
    app.document_state
        .engines
        .get_mut(&a)
        .expect("a.snxsch is open")
        .execute(signex_engine::Command::PlaceTextNote { text_note: note })
        .expect("the note is placed");
    let _ = app.sync_annotations_panel();
    let titles: Vec<&str> = panel_view(&app).placed[0]
        .rows
        .iter()
        .map(|r| r.title.as_str())
        .collect();
    assert_eq!(titles, ["Check the LDO dropout", "Added later"]);
}

/// The notebook blocks stay listed beside the placed notes (decision
/// 2026-11-29), and the footer counts both; the text filter reads a note's
/// whole text, and a part filter leaves the notes out.
#[test]
fn the_notebook_blocks_stay_listed_beside_the_placed_notes() {
    let scan = notebook(
        "#annotation(kind: \"issue\", status: \"open\")[#component(\"U3\") runs warm]\n",
        None,
    );
    let sheet = SchematicSheet {
        text_notes: vec![text_note(
            1,
            "Crystal load\n12 pF each",
            Point::new(0.0, 0.0),
        )],
        ..Default::default()
    };
    let mut state = AnnotationsState {
        scan: Some(Arc::new(scan)),
        status: ListStatus::Ready,
        placed: Arc::new(vec![PlacedDocument {
            path: PathBuf::from(DIR).join("a.snxsch"),
            label: "a.snxsch".into(),
            kind: DesignNoteKind::Sheet,
            notes: signex_notebook::sheet_notes(&sheet),
        }]),
        ..AnnotationsState::default()
    };
    let view = build_view(&state, today());
    assert_eq!((view.shown, view.total), (1, 1), "the notebook block");
    assert_eq!((view.placed_shown, view.placed_total), (1, 1));
    assert_eq!(view.groups.len(), 1);

    state.filter.query = "12 PF".into();
    let view = build_view(&state, today());
    assert_eq!((view.shown, view.placed_shown), (0, 1));

    state.filter.query.clear();
    state.filter.part = Some("U3".into());
    let view = build_view(&state, today());
    assert_eq!((view.shown, view.placed_shown), (1, 0));
    assert_eq!(view.placed_total, 1, "the total stays");
}

/// A read for an older scan is dropped, as its notebook scan is.
#[test]
fn a_stale_placed_read_is_dropped() {
    let (mut app, _a, _id) = app_with_sheet_note();
    let stale = app.ui_state.annotations.generation.wrapping_sub(1);
    let read = PlacedRead {
        documents: vec![PlacedDocument {
            path: PathBuf::from("/x/old.snxsch"),
            label: "old.snxsch".into(),
            kind: DesignNoteKind::Sheet,
            notes: Vec::new(),
        }],
        unread: Vec::new(),
    };
    settle(
        &mut app,
        AnnotationsMsg::PlacedRead {
            generation: stale,
            read: Arc::new(read),
        },
    );
    assert!(app.ui_state.annotations.placed.is_empty());
}
