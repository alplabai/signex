//! #3076: the document lease hook. A held document refuses every edit, undo
//! and redo with the extension's reason and changes nothing; Save is never
//! asked; with no hook installed nothing changes. The agent socket and
//! command-line paths are in `app/agent/tests/lease.rs`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_i18n_ids::{Translatable, UserText};
use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind};

use crate::app::handlers::menu::export::tests as fx;
use crate::app::mutation_gateway::MutationOutcome;
use crate::app::{Message, Signex};
use crate::extension::{
    EditKind, EditRequest, EditSubject, Extension, ExtensionHost, LeaseRefused,
};

/// The reason the holder gives.
pub(crate) const HELD_REASON: &str = "held by another editor";

/// What the holder holds and what it was asked, shared with the test.
#[derive(Debug, Default)]
pub(crate) struct LeaseBook {
    pub held: Vec<PathBuf>,
    pub asked: Vec<(PathBuf, EditKind)>,
    /// Who each request named, in order (#3688).
    pub subjects: Vec<(PathBuf, EditSubject)>,
}

/// An extension whose lease hook refuses the documents in its book.
struct Holder {
    book: Arc<Mutex<LeaseBook>>,
}

impl Extension for Holder {
    fn name(&self) -> &str {
        "holder"
    }

    fn document_lease(&self, request: &EditRequest<'_>) -> Result<(), LeaseRefused> {
        let mut book = self.book.lock().expect("the book");
        book.asked
            .push((request.document.to_path_buf(), request.kind));
        book.subjects
            .push((request.document.to_path_buf(), request.subject));
        if book.held.iter().any(|held| held == request.document) {
            let reason = Translatable::verbatim(UserText::new(HELD_REASON));
            return Err(LeaseRefused::new(reason));
        }
        Ok(())
    }
}

/// The holder installed, holding nothing yet, and its book.
pub(crate) fn holder_host() -> (ExtensionHost, Arc<Mutex<LeaseBook>>) {
    let book = Arc::new(Mutex::new(LeaseBook::default()));
    let holder = Holder {
        book: Arc::clone(&book),
    };
    let host = ExtensionHost::install(vec![Box::new(holder)]).expect("the holder installs");
    (host, book)
}

/// Hold `path` from now on.
pub(crate) fn hold(book: &Arc<Mutex<LeaseBook>>, path: &Path) {
    book.lock().expect("the book").held.push(path.to_path_buf());
}

/// Let go of every document.
pub(crate) fn release(book: &Arc<Mutex<LeaseBook>>) {
    book.lock().expect("the book").held.clear();
}

/// The kinds the hook was asked about `path`, in order.
fn asked(book: &Arc<Mutex<LeaseBook>>, path: &Path) -> Vec<EditKind> {
    let book = book.lock().expect("the book");
    (book.asked.iter())
        .filter(|(asked, _)| asked == path)
        .map(|(_, kind)| *kind)
        .collect()
}

/// Who the hook was told makes each edit of `path`, in order (#3688).
pub(crate) fn subjects(book: &Arc<Mutex<LeaseBook>>, path: &Path) -> Vec<EditSubject> {
    let book = book.lock().expect("the book");
    (book.subjects.iter())
        .filter(|(asked, _)| asked == path)
        .map(|(_, subject)| *subject)
        .collect()
}

fn top() -> PathBuf {
    PathBuf::from("/w/lease/top.snxsch")
}

/// A workspace with `top.snxsch` open and active, a wire selected.
fn app_on(sheet: SchematicSheet) -> (Signex, iced::window::Id) {
    let mut app = fx::app_workspace("/w/lease", &["top.snxsch"]);
    let wire = SelectedItem::new(sheet.wires[0].uuid, SelectedKind::Wire);
    fx::open_with(&mut app.document_state, &top(), sheet.clone());
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "top".to_string(),
        path: top(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(top());
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    app.interaction_state.canvas.set_render_cache(Some(
        crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
    ));
    app.interaction_state.canvas.selected = vec![wire];
    (app, main)
}

fn held_app() -> (Signex, iced::window::Id, Arc<Mutex<LeaseBook>>) {
    let (host, book) = holder_host();
    let (app, main) = app_on(fx::sheet_with_net("R_TOP", "TOP_NET", &[]));
    (app.with_extensions(host), main, book)
}

fn drag(app: &mut Signex, window_id: iced::window::Id) {
    let event = crate::canvas::CanvasEvent::MoveSelected {
        dx: 10.0,
        dy: 0.0,
        connections: Default::default(),
    };
    let _task = app.dispatch_update(Message::CanvasEventInWindow { window_id, event });
}

fn wire_end(app: &Signex) -> f64 {
    app.document_state.engines[&top()].document().wires[0].end.x
}

fn revision(app: &Signex) -> u64 {
    app.document_state.engines[&top()].revision()
}

fn logged(needle: &str) -> usize {
    crate::diagnostics::recent_entries()
        .iter()
        .filter(|entry| entry.message.contains(needle))
        .count()
}

#[test]
fn a_drag_on_a_held_sheet_is_refused_with_the_reason_and_changes_nothing() {
    let (mut app, main, book) = held_app();
    let _ = crate::diagnostics::init_logging();
    hold(&book, &top());
    let (before, at) = (wire_end(&app), revision(&app));
    drag(&mut app, main);
    drag(&mut app, main);
    assert_eq!(wire_end(&app), before, "the document must not change");
    assert_eq!(revision(&app), at);
    assert!(!app.document_state.is_document_dirty(&top()));
    assert!(asked(&book, &top()).contains(&EditKind::Edit));
    let line = "Not changed: top.snxsch cannot be edited now. held by another editor";
    assert!(logged(line) >= 1, "the reason is in Messages");

    // Let go: the same drag edits the sheet.
    release(&book);
    drag(&mut app, main);
    assert_ne!(wire_end(&app), before);
    assert!(app.document_state.is_document_dirty(&top()));
}

/// #3688: the hook is told the person makes a canvas edit.
#[test]
fn the_hook_is_told_the_person_makes_a_canvas_edit() {
    let (mut app, main, book) = held_app();
    drag(&mut app, main);
    let told = subjects(&book, &top());
    assert!(!told.is_empty(), "the hook was asked");
    assert!(
        told.iter().all(|subject| *subject == EditSubject::Person),
        "{told:?}"
    );
}

#[test]
fn the_gateway_answers_a_held_sheet_with_the_reason() {
    let (mut app, _main, book) = held_app();
    hold(&book, &top());
    let colour = signex_types::theme::Color::new(9, 0, 0, 255);
    let wire = app.document_state.engines[&top()].document().wires[0].uuid;
    let (outcome, reason) = app.commit_net_colors(&[wire], colour);
    assert_eq!(outcome, MutationOutcome::Failed);
    let reason = reason.expect("a reason");
    assert!(reason.contains("top.snxsch"), "{reason}");
    assert!(reason.contains(HELD_REASON), "{reason}");
    assert!(
        app.document_state.engines[&top()]
            .document()
            .net_colors
            .is_empty()
    );
    // The by-path pre-check every other edit asks says the same.
    assert_eq!(app.refuse_if_read_only_at(&top()), Some(reason));
}

#[test]
fn undo_and_redo_of_a_held_sheet_are_refused() {
    let (mut app, main, book) = held_app();
    drag(&mut app, main);
    let moved = wire_end(&app);
    hold(&book, &top());

    assert!(!app.undo_active_sheet(), "undo is refused");
    assert_eq!(wire_end(&app), moved);
    assert!(asked(&book, &top()).contains(&EditKind::Undo));

    release(&book);
    assert!(app.undo_active_sheet());
    let back = wire_end(&app);
    assert_ne!(back, moved);

    hold(&book, &top());
    assert!(!app.redo_active_sheet(), "redo is refused");
    assert_eq!(wire_end(&app), back);
    assert!(asked(&book, &top()).contains(&EditKind::Redo));
}

#[test]
fn a_by_path_edit_and_step_of_a_held_sheet_are_refused() {
    let (mut app, _main, book) = held_app();
    hold(&book, &top());
    let command = signex_engine::Command::SetNetColors {
        colors: Default::default(),
    };
    let refused = app.execute_on_sheet(&top(), command);
    assert!(refused.is_err_and(|reason| reason.contains(HELD_REASON)));
    let stepped = app.step_sheet_on(&top(), true);
    assert!(stepped.is_err_and(|reason| reason.contains(HELD_REASON)));
    assert_eq!(asked(&book, &top()), [EditKind::Edit, EditKind::Undo]);
}

#[test]
fn a_board_edit_undo_and_redo_of_a_held_board_are_refused() {
    use signex_engine::pcb::BoardCommand;
    use signex_types::pcb::Point;
    let dir = tempfile::tempdir().expect("temp dir");
    let (host, book) = holder_host();
    let app = fx::app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    let mut app = app.with_extensions(host);
    let empty: signex_types::pcb::PcbBoard =
        serde_json::from_value(serde_json::json!({"uuid": uuid::Uuid::from_u128(1)}))
            .expect("a board");
    app.open_pcb_tab(path.clone(), "board".into(), empty);
    let outline = |x: f64| BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x, y: 0.0 },
            Point { x, y: 10.0 },
        ],
    };
    let board = |app: &Signex| serde_json::to_string(app.document_state.pcb_board(&path).unwrap());

    app.execute_board_commands(&path, vec![outline(10.0)], None)
        .expect("a free board takes the edit");
    hold(&book, &path);
    let before = board(&app).unwrap();
    let refused = app.execute_board_commands(&path, vec![outline(20.0)], None);
    assert!(
        matches!(&refused, Err(crate::app::BoardEditError::Leased(line)) if line.contains(HELD_REASON)),
        "{refused:?}"
    );
    assert!(!app.step_board_history(&path, true), "undo is refused");
    assert_eq!(board(&app).unwrap(), before, "the board never moved");

    release(&book);
    assert!(app.step_board_history(&path, true));
    hold(&book, &path);
    assert!(!app.step_board_history(&path, false), "redo is refused");
    assert_eq!(
        asked(&book, &path),
        [
            EditKind::Edit,
            EditKind::Edit,
            EditKind::Undo,
            EditKind::Undo,
            EditKind::Redo
        ]
    );
}

#[test]
fn an_extension_without_a_lease_hook_changes_nothing() {
    let (host, _seen) = crate::extension::test_extension::sample_host();
    let (app, main) = app_on(fx::sheet_with_net("R_TOP", "TOP_NET", &[]));
    let mut app = app.with_extensions(host);
    let before = wire_end(&app);
    drag(&mut app, main);
    assert_ne!(wire_end(&app), before, "the default hook grants every edit");
    assert!(app.undo_active_sheet());
    assert_eq!(wire_end(&app), before);
}

#[test]
fn save_of_a_held_sheet_is_never_asked_and_writes_the_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("top.snxsch");
    let (host, book) = holder_host();
    let mut app = fx::app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    let sheet = fx::sheet_with_net("R_TOP", "TOP_NET", &[]);
    let wire = sheet.wires[0].uuid;
    let engine = signex_engine::Engine::new_with_path(sheet, Some(path.clone())).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    let mut app = app.with_extensions(host);
    let colour = signex_types::theme::Color::new(1, 2, 3, 255);
    let command = signex_engine::Command::SetNetColors {
        colors: [(wire, colour)].into_iter().collect(),
    };
    assert_eq!(app.execute_on_sheet(&path, command), Ok(true));
    hold(&book, &path);
    let asked_before = book.lock().expect("the book").asked.len();

    app.try_save_dirty_path(&path)
        .expect("a held document still saves");
    assert!(path.exists(), "the file is written");
    assert_eq!(
        book.lock().expect("the book").asked.len(),
        asked_before,
        "Save never asks the hook"
    );
}

/// Two spellings of one file (a case-folding volume, or one whose rule is
/// not probed yet) are one document: the hook is asked about the spelling
/// the app holds, and the refusal is logged once.
#[test]
fn two_spellings_of_a_held_file_are_one_request_and_one_line() {
    let (mut app, _main, book) = held_app();
    let _ = crate::diagnostics::init_logging();
    hold(&book, &top());
    let other = PathBuf::from("/w/lease/TOP.snxsch");
    assert_eq!(
        app.document_state.document_path_key(&other),
        app.document_state.document_path_key(&top()),
        "fixture: one file under the identity rule"
    );
    let before = logged(HELD_REASON);

    assert!(app.refuse_if_leased(&other, EditKind::Edit).is_some());
    assert!(app.refuse_if_leased(&top(), EditKind::Edit).is_some());

    assert_eq!(asked(&book, &other), [], "asked by the held spelling only");
    assert_eq!(asked(&book, &top()), [EditKind::Edit, EditKind::Edit]);
    assert_eq!(logged(HELD_REASON), before + 1, "one line for both");
}
