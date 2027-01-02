//! Opening a sheet off the update loop (#859, #1756): the helpers the other
//! tests open sheets with, and what a sheet read in flight may and may not do.

use std::path::{Path, PathBuf};

use signex_types::format::SnxSchematic;
use signex_types::schematic::{InstancePath, SelectedItem, SelectedKind};

use super::sheet_open::{AfterOpen, SheetOpen};
use crate::app::handlers::menu::export::tests::{open_with, sheet_with_net};
use crate::app::path_ops::settle_task;
use crate::app::*;
use crate::test_scope::OwnLines;

/// Run the sheet read `task` and hand its result to the open's completion
/// handler, as the runtime would, but without `update`'s own bookkeeping and
/// without running the tasks that returns (Navigator rebuilds, index builds,
/// recovery checks): the open's own effect, as the synchronous open had it.
/// A test that wants the rest runs the task through `settle_task`.
pub(crate) fn finish_read(app: &mut Signex, task: iced::Task<Message>) {
    use futures::StreamExt as _;
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let mut messages = Vec::new();
    runtime.block_on(async {
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(next) = action {
                messages.push(next);
            }
        }
    });
    for message in messages {
        match message {
            Message::File(FileMsg::DocumentReadFinished { request, result }) => {
                let _ = app.handle_document_read_finished(request, result);
            }
            other => {
                let _ = app.update(other);
            }
        }
    }
}

impl Signex {
    /// Open `path` and finish the read. `true` when the sheet is the focused
    /// one afterwards.
    pub(crate) fn open_or_focus_sheet_path(&mut self, path: PathBuf) -> bool {
        let task = self.open_sheet(path.clone(), SheetOpen::plain());
        finish_read(self, task);
        let held = self.resolve_held_spelling(path);
        self.document_state.active_path.as_deref() == Some(held.as_path())
    }

    /// [`Self::open_sheet_with_placement`], read to the end.
    pub(crate) fn open_placed_settled(&mut self, path: PathBuf, placement: Option<InstancePath>) {
        let task = self.open_sheet_with_placement(path, placement);
        finish_read(self, task);
    }

    /// Finish the off-thread Navigator rebuild the open tabs call for, as
    /// the runtime would before the user presses Up Hierarchy.
    pub(crate) fn settle_hierarchy(&mut self) {
        self.refresh_panel_ctx();
        self.settle_navigator();
    }

    /// [`Self::ascend_to_parent_sheet`] on a settled hierarchy, read to the end.
    pub(crate) fn ascend_settled(&mut self) {
        self.settle_hierarchy();
        let task = self.ascend_to_parent_sheet();
        finish_read(self, task);
    }
}

fn write_sheet(dir: &Path, name: &str, label: &str) -> PathBuf {
    let path = dir.join(name);
    let text = SnxSchematic::new(sheet_with_net("R1", label, &[]))
        .write_string()
        .expect("serialize");
    std::fs::write(&path, text).expect("write sheet");
    path
}

fn has_tab(app: &Signex, path: &Path) -> bool {
    app.document_state.tabs.iter().any(|t| t.path == path)
}

#[test]
fn an_unopened_sheet_is_read_on_a_worker_not_in_update() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_sheet(dir.path(), "child.snxsch", "NET_A");
    let (mut app, _task) = Signex::new();

    let task = app.open_sheet(path.clone(), SheetOpen::plain());

    assert!(!has_tab(&app, &path), "update opened no tab");
    assert!(app.ui_state.pending_sheet_opens.contains_key(&path));
    settle_task(&mut app, task);
    assert!(has_tab(&app, &path));
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(path.as_path())
    );
    assert!(app.ui_state.pending_sheet_opens.is_empty());
}

/// A read now would show the old content as a clean tab, and its next save
/// would overwrite what the running one writes (#4564).
#[test]
fn a_sheet_being_saved_is_not_opened_and_the_sheet_in_view_stays_as_it_was() {
    let dir = tempfile::tempdir().expect("tempdir");
    let shown = write_sheet(dir.path(), "shown.snxsch", "NET_A");
    let saved = write_sheet(dir.path(), "saved.snxsch", "NET_B");
    let (mut app, _task) = Signex::new();
    assert!(app.open_or_focus_sheet_path(shown.clone()));
    let part = app.document_state.engines[&shown].document().symbols[0].uuid;
    let picked = vec![SelectedItem::new(part, SelectedKind::Symbol)];
    app.interaction_state.active_canvas_mut().selected = picked.clone();
    let _writing = (app.document_state.document_saves).begin(saved.clone(), Vec::new());
    let caught = crate::test_scope::OwnLines::begin();
    let jump = || {
        SheetOpen::plain().then(AfterOpen::FocusAt {
            x: 12.0,
            y: 34.0,
            item: None,
        })
    };

    let (task, refused) = app.open_sheet_outcome(saved.clone(), jump());

    assert!(refused);
    assert_eq!(task.units(), 0, "nothing is read");
    assert!(!has_tab(&app, &saved));
    assert!(app.ui_state.pending_sheet_opens.is_empty());
    assert!(!app.document_state.pending_opens.contains(&saved));
    let active = app.document_state.active_path.as_deref();
    assert_eq!(active, Some(shown.as_path()));
    assert_eq!(app.interaction_state.active_canvas().selected, picked);
    let why = "is still running, so it was not opened";
    assert!(caught.said(why));
    let card = app.document_view.error_notice.as_ref().expect("a card");
    assert!(card.detail_text(&app.ui_state.i18n).contains(why));

    app.document_state.document_saves.finish(&saved);
    let (task, refused) = app.open_sheet_outcome(saved.clone(), jump());
    assert!(!refused);
    settle_task(&mut app, task);
    assert!(has_tab(&app, &saved), "it opens once the save ended");
}

/// A search hit in a rich note opens the note's editor once its sheet shows:
/// not at a later open of a sheet whose open was refused.
#[test]
fn a_refused_open_owes_no_note_editor() {
    let dir = tempfile::tempdir().expect("tempdir");
    let saved = write_sheet(dir.path(), "saved.snxsch", "NET_A");
    let (mut app, _task) = Signex::new();
    let _writing = (app.document_state.document_saves).begin(saved.clone(), Vec::new());
    app.open_rich_note_at_search_hit(uuid::Uuid::from_u128(7), 3);
    assert!(app.ui_state.rich_notes.open_at.is_some());

    let (_task, refused) = app.open_sheet_outcome(saved, SheetOpen::plain());

    assert!(refused);
    assert!(app.ui_state.rich_notes.open_at.is_none());
}

/// A refused open overtakes nothing: the sheet still being read comes to the
/// front, its jump is made and the note its search hit owes stays owed.
#[test]
fn a_refused_open_leaves_the_sheet_being_read_its_place_in_front() {
    let dir = tempfile::tempdir().expect("tempdir");
    let read = write_sheet(dir.path(), "read.snxsch", "NET_X");
    let saved = write_sheet(dir.path(), "saved.snxsch", "NET_Y");
    let (mut app, _task) = Signex::new();
    let note = uuid::Uuid::from_u128(7);
    app.open_rich_note_at_search_hit(note, 3);
    let jump = AfterOpen::FocusAt {
        x: 12.0,
        y: 34.0,
        item: Some(SelectedItem::new(note, SelectedKind::TextNote)),
    };
    let reading = app.open_sheet(read.clone(), SheetOpen::plain().then(jump));
    assert!(app.ui_state.pending_sheet_opens.contains_key(&read));
    let _writing = (app.document_state.document_saves).begin(saved.clone(), Vec::new());

    let (_task, refused) = app.open_sheet_outcome(saved.clone(), SheetOpen::plain());
    assert!(refused);
    assert_eq!(app.ui_state.rich_notes.open_at, Some((note, 3)));
    settle_task(&mut app, reading);

    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(read.as_path())
    );
    assert!(app.interaction_state.canvas.pending_fit.get().is_some());
    assert!(!has_tab(&app, &saved));
}

#[test]
fn a_sheet_read_in_flight_does_not_open_after_every_document_closed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_sheet(dir.path(), "child.snxsch", "NET_A");
    let (mut app, _task) = Signex::new();

    let task = app.open_sheet(path.clone(), SheetOpen::plain().then(AfterOpen::Nothing));
    app.cancel_in_flight_reads();
    settle_task(&mut app, task);

    assert!(!has_tab(&app, &path), "the stale read installed nothing");
    assert!(app.ui_state.pending_sheet_opens.is_empty());
}

#[test]
fn a_missing_sheet_opens_nothing_and_leaves_no_pending_open() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("gone.snxsch");
    let (mut app, _task) = Signex::new();
    let caught = OwnLines::begin();

    let task = app.open_sheet(path.clone(), SheetOpen::plain());
    settle_task(&mut app, task);

    assert!(!has_tab(&app, &path));
    assert!(app.ui_state.pending_sheet_opens.is_empty());
    assert!(
        caught.said("Child-sheet file not found"),
        "said in Messages"
    );
}

/// The jump is made when the sheet is showing, on the sheet's own canvas.
#[test]
fn a_jump_asked_with_the_open_lands_after_the_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_sheet(dir.path(), "child.snxsch", "NET_A");
    let (mut app, _task) = Signex::new();
    let then = AfterOpen::FocusAt {
        x: 12.0,
        y: 34.0,
        item: None,
    };

    let task = app.open_sheet(path.clone(), SheetOpen::plain().then(then));
    assert!(app.interaction_state.canvas.pending_fit.get().is_none());
    settle_task(&mut app, task);

    let fit = app
        .interaction_state
        .canvas
        .pending_fit
        .get()
        .expect("staged after the read");
    assert!((fit.x - 4.0).abs() < 1e-3 && (fit.y - 26.0).abs() < 1e-3);
}

/// Back / forward: the sheet is read, and arriving must not make a visit that
/// drops the forward list.
#[test]
fn a_history_step_to_an_unopened_sheet_keeps_the_forward_list() {
    let dir = tempfile::tempdir().expect("tempdir");
    let a = write_sheet(dir.path(), "a.snxsch", "NET_A");
    let b = write_sheet(dir.path(), "b.snxsch", "NET_B");
    let (mut app, _task) = Signex::new();
    open_with(
        &mut app.document_state,
        &b,
        sheet_with_net("R2", "NET_B", &[]),
    );
    app.open_or_focus_sheet_path(b.clone());
    app.document_view.net_nav.history = Default::default();
    let history = &mut app.document_view.net_nav.history;
    history.visit(&a);
    history.visit(&b);
    assert_eq!(history.peek(false), Some(a.as_path()));

    let task = app.step_sheet_history(false);
    assert!(!has_tab(&app, &a), "update did not read it");
    settle_task(&mut app, task);

    assert_eq!(app.document_state.active_path.as_deref(), Some(a.as_path()));
    let history = &app.document_view.net_nav.history;
    assert_eq!(history.current(), Some(a.as_path()));
    assert_eq!(history.peek(true), Some(b.as_path()), "forward kept");
    assert_eq!(history.peek(false), None);
}

#[test]
fn a_history_step_to_a_sheet_that_cannot_be_read_drops_the_entry() {
    let dir = tempfile::tempdir().expect("tempdir");
    let gone = dir.path().join("gone.snxsch");
    let b = write_sheet(dir.path(), "b.snxsch", "NET_B");
    let (mut app, _task) = Signex::new();
    assert!(app.open_or_focus_sheet_path(b.clone()));
    app.document_view.net_nav.history = Default::default();
    let history = &mut app.document_view.net_nav.history;
    history.visit(&gone);
    history.visit(&b);
    let caught = OwnLines::begin();

    let task = app.step_sheet_history(false);
    settle_task(&mut app, task);

    assert_eq!(app.document_view.net_nav.history.peek(false), None);
    assert_eq!(app.document_state.active_path.as_deref(), Some(b.as_path()));
    assert!(caught.said("history skipped"), "said in Messages");
}

#[test]
fn the_later_of_two_jumps_wins_whichever_read_lands_last() {
    let dir = tempfile::tempdir().expect("tempdir");
    let x = write_sheet(dir.path(), "x.snxsch", "NET_X");
    let y = write_sheet(dir.path(), "y.snxsch", "NET_Y");
    let (mut app, _task) = Signex::new();
    let jump = |a: f64| AfterOpen::FocusAt {
        x: a,
        y: a,
        item: None,
    };
    let first = app.open_sheet(x.clone(), SheetOpen::plain().then(jump(1.0)));
    let second = app.open_sheet(y.clone(), SheetOpen::plain().then(jump(2.0)));
    settle_task(&mut app, second);
    settle_task(&mut app, first);
    assert_eq!(app.document_state.active_path.as_deref(), Some(y.as_path()));
    assert!(has_tab(&app, &x), "the older sheet still opened");
    assert!(app.ui_state.pending_sheet_opens.is_empty());
}

/// A jump on a sheet File > Open is still reading waits for that read and
/// runs when it ends; it is not lost.
#[test]
fn a_jump_on_a_sheet_another_route_is_reading_runs_when_that_read_ends() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = write_sheet(dir.path(), "child.snxsch", "NET_A");
    let (mut app, _task) = Signex::new();
    let file_open = app.open_document_path(path.clone()).expect("File > Open");
    let then = AfterOpen::FocusAt {
        x: 12.0,
        y: 34.0,
        item: None,
    };
    let jump = app.open_sheet(path.clone(), SheetOpen::plain().then(then));
    assert!(app.ui_state.pending_sheet_opens.contains_key(&path));

    settle_task(&mut app, file_open);
    settle_task(&mut app, jump);

    assert!(app.ui_state.pending_sheet_opens.is_empty());
    assert!(app.interaction_state.canvas.pending_fit.get().is_some());
}
