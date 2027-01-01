//! #2637: a Page Options zone count typed without Enter is written with its
//! sheet by a save, Close Project, an export and Exclude, and when the
//! undocked window it was typed in closes or is put back. Text that is not
//! a count is not written and stays in its field.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use iced::Task;

use super::note_draft_persist_tests::{switch_to, two_sheets};
use crate::app::{Message, Signex, WindowMsg};
use crate::dock::DockMessage;
use crate::menu_bar::MenuMessage;
use crate::panels::{DocumentOptionsMsg, PanelMsg, ZoneAxis};
use crate::test_adapter::{DocumentWrites, record_saves};
use crate::test_scope::OwnLines;

/// What is typed into the top/bottom zone count; no fixture sheet has it.
const TYPED: u8 = 3;

#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);

impl DocumentWrites for Recorder {
    fn write(&self, _path: &Path, bytes: &[u8]) -> io::Result<()> {
        let text = String::from_utf8_lossy(bytes).into_owned();
        self.0.lock().unwrap().push(text);
        Ok(())
    }
}

fn settle(app: &mut Signex, task: Task<Message>) {
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return;
    };
    let messages = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut out = Vec::new();
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(message) = action {
                out.push(message);
            }
        }
        out
    });
    for message in messages {
        let _ = app.update(message);
    }
}

fn zone_typed(text: &str) -> Message {
    let typed = DocumentOptionsMsg::ZoneCountTyped(ZoneAxis::Horizontal, text.into());
    Message::Dock(DockMessage::Panel(PanelMsg::DocumentOptions(typed)))
}

/// Type `text` into the active sheet's zone count, without Enter.
fn type_zone(app: &mut Signex, text: &str) {
    let _ = app.update(zone_typed(text));
}

fn zones(app: &Signex, sheet: &Path) -> u8 {
    let engine = &app.document_state.engines[sheet];
    engine.document().frame.horizontal_zones
}

fn written_zones(text: &str) -> u8 {
    let sheet = signex_types::format::SnxSchematic::parse(text)
        .expect("reopens")
        .sheet;
    sheet.frame.horizontal_zones
}

fn a_sheet() -> signex_types::schematic::SchematicSheet {
    signex_types::schematic::SchematicSheet {
        paper_size: "A4".into(),
        ..Default::default()
    }
}

#[test]
fn a_save_while_typing_writes_the_typed_zone_count() {
    let (_dir, mut app, a, _b) = two_sheets();
    let recorder = Arc::new(Recorder::default());
    record_saves(&mut app, recorder.clone());
    assert_ne!(zones(&app, &a), TYPED, "precondition");
    type_zone(&mut app, &TYPED.to_string());
    assert_ne!(zones(&app, &a), TYPED, "still a draft");
    let task = app.update(Message::Menu(MenuMessage::command("save_document")));
    settle(&mut app, task);
    let written = recorder.0.lock().unwrap().last().cloned().expect("a write");
    assert_eq!(written_zones(&written), TYPED);
    assert_eq!(zones(&app, &a), TYPED);
    let ui = &app.document_view.panel_ctx.document_options;
    assert_eq!(
        ui.zone_draft, None,
        "the field shows the stored count again"
    );
}

/// Text that is not a count is not written: the sheet keeps its zones and
/// stays clean, the text stays in the field, marked, and Messages says so.
#[test]
fn a_zone_count_that_is_not_a_number_is_not_written_and_stays() {
    let _ = crate::diagnostics::init_logging();
    let (_dir, mut app, a, _b) = two_sheets();
    let before = zones(&app, &a);
    type_zone(&mut app, "3x");
    app.commit_pending_title_block_drafts();
    assert_eq!(zones(&app, &a), before);
    assert!(!app.document_state.is_document_dirty(&a));
    let ui = &app.document_view.panel_ctx.document_options;
    let shown = Some(a.as_path());
    assert_eq!(ui.zone_text(shown, ZoneAxis::Horizontal, before), "3x");
    assert!(ui.zone_invalid(shown, ZoneAxis::Horizontal));
    let said = crate::diagnostics::recent_entries()
        .iter()
        .any(|e| e.message.contains("is not a whole number") && e.message.contains("3x"));
    assert!(said, "Messages names the text that was not written");
}

/// Project `ProjectA` with its sheet open and active, and the zone count
/// typed on it without Enter.
fn project_with_typed_zones() -> (Signex, PathBuf, crate::app::ProjectId) {
    use crate::app::handlers::menu::export::tests as fx;
    let mut app = fx::app_workspace("/w/p", &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    let sheet = PathBuf::from("/w/p/top.snxsch");
    fx::open_with(&mut app.document_state, &sheet, a_sheet());
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "top".to_string(),
        path: sheet.clone(),
        project_id: Some(id),
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(sheet.clone());
    let recorder = Arc::new(Recorder::default());
    record_saves(&mut app, recorder);
    type_zone(&mut app, &TYPED.to_string());
    assert_ne!(zones(&app, &sheet), TYPED, "still a draft");
    (app, sheet, id)
}

/// Close Project while the count is typed: it reaches the sheet before the
/// gate reads the dirty marks, so the gate asks instead of dropping it.
#[test]
fn close_project_while_typing_a_zone_count_commits_it_and_prompts() {
    use crate::app::{ContextMenuMsg, ProjectMsg, ProjectTreeAction};
    let (mut app, sheet, id) = project_with_typed_zones();
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::CloseProject(vec![id.to_string()]),
    )));
    let result = app.resolve_sheet_refs_blocking();
    let _ = app.update(Message::Project(ProjectMsg::CloseRefsResolved {
        project_id: id,
        result,
    }));
    assert_eq!(zones(&app, &sheet), TYPED, "nothing is lost");
    assert!(app.document_state.is_document_dirty(&sheet));
    assert!(app.ui_state.project_close_confirm.is_some());
}

/// An export reads the sheet with the typed count.
#[test]
fn an_export_while_typing_a_zone_count_reads_the_typed_count() {
    let (mut app, sheet, _id) = project_with_typed_zones();
    let _ = app.handle_bom_preview_open();
    assert_eq!(zones(&app, &sheet), TYPED);
    assert!(app.document_state.is_document_dirty(&sheet));
}

/// A project in a temp directory, its sheet open and active with the zone
/// count typed, and the Remove dialog open on that sheet.
fn remove_dialog_on_typed_zones() -> (Signex, PathBuf, tempfile::TempDir) {
    use crate::app::RemoveDialogState;
    use crate::app::handlers::menu::export::tests as fx;
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = fx::app_workspace(dir.path().to_str().expect("utf8"), &["top.snxsch"]);
    let id = app.document_state.projects[0].id;
    let sheet = dir.path().join("top.snxsch");
    let engine =
        signex_engine::Engine::new_with_path(a_sheet(), Some(sheet.clone())).expect("engine");
    app.document_state.engines.insert(sheet.clone(), engine);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "top".to_string(),
        path: sheet.clone(),
        project_id: Some(id),
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(sheet.clone());
    type_zone(&mut app, &TYPED.to_string());
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: sheet.clone(),
        tree_path: vec![0],
        project_id: Some(id),
        display_name: "top".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    crate::test_adapter::saves_to_disk(&mut app);
    (app, sheet, dir)
}

/// Exclude on a sheet whose only change is a typed zone count asks first,
/// and Save on that prompt writes the count.
#[test]
fn exclude_with_a_typed_zone_count_asks_and_save_writes_it() {
    use crate::app::{ExcludeDirtyChoice, RemoveChoice, RemoveMsg};
    let (mut app, sheet, _dir) = remove_dialog_on_typed_zones();
    let _ = app.handle_remove_confirm(RemoveChoice::ExcludeFromProject);
    let dialog = app.ui_state.remove_dialog.as_ref().expect("dialog stays");
    assert!(dialog.unsaved_prompt, "the typed count is an unsaved edit");
    let save = Message::Remove(RemoveMsg::ExcludeDirty(ExcludeDirtyChoice::Save));
    let task = app.update(save);
    settle(&mut app, task);
    let on_disk = std::fs::read_to_string(&sheet).expect("the sheet was written");
    assert_eq!(written_zones(&on_disk), TYPED);
}

/// Discard on the Exclude prompt drops the typed count with the sheet's
/// edits, so no later Save All logs it as dropped and a reopened sheet's
/// save does not write it (#3301).
#[test]
fn discard_on_the_exclude_prompt_drops_the_typed_zone_count() {
    use crate::app::{ExcludeDirtyChoice, RemoveChoice, RemoveMsg};
    let (mut app, sheet, _dir) = remove_dialog_on_typed_zones();
    let _ = app.handle_remove_confirm(RemoveChoice::ExcludeFromProject);
    let discard = Message::Remove(RemoveMsg::ExcludeDirty(ExcludeDirtyChoice::Discard));
    let task = app.update(discard);
    settle(&mut app, task);
    let main = &app.document_view.panel_ctx.document_options;
    assert_eq!(main.zone_draft, None, "the typed count went with the edits");
    assert!(app.zone_draft_sheets().is_empty());
    assert!(!app.document_state.is_document_dirty(&sheet));
}

/// Show `sheet` in a new undocked window and build its context.
fn undock(app: &mut Signex, sheet: &Path) -> iced::window::Id {
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        crate::app::state::WindowKind::UndockedTab {
            path: sheet.to_path_buf(),
            title: "a".into(),
        },
    );
    app.interaction_state
        .canvases
        .insert(window, crate::canvas::CanvasSlot::new());
    drop(app.run_in_window(window, true, |app| {
        app.update_selection_info();
        Task::none()
    }));
    window
}

/// `a` in an undocked window, `b` active in the main window, and `text`
/// typed into the zone count of the window's Properties.
fn typed_in_undocked_window(text: &str) -> (tempfile::TempDir, Signex, PathBuf, iced::window::Id) {
    let (dir, mut app, a, _b) = two_sheets();
    switch_to(&mut app, 1);
    let window = undock(&mut app, &a);
    let msg = app.scope_dock_message(window, zone_typed(text));
    let _ = app.update(msg);
    let draft = &app.document_view.window_panel_ctx[&window]
        .document_options
        .zone_draft;
    assert!(
        draft
            .as_ref()
            .is_some_and(|d| d.sheet.as_deref() == Some(a.as_path())),
        "the window's field holds the typed count for its sheet"
    );
    assert_eq!(
        app.document_view.panel_ctx.document_options.zone_draft,
        None
    );
    (dir, app, a, window)
}

#[test]
fn closing_an_undocked_window_writes_its_typed_zone_count() {
    let (_dir, mut app, a, window) = typed_in_undocked_window(&TYPED.to_string());
    assert_ne!(zones(&app, &a), TYPED, "still a draft");
    let _ = app.update(Message::Window(WindowMsg::SecondaryWindowClosed(window)));
    assert_eq!(zones(&app, &a), TYPED);
    assert!(app.document_state.is_document_dirty(&a));
    assert!(!app.document_view.window_panel_ctx.contains_key(&window));
}

#[test]
fn reattaching_an_undocked_tab_writes_its_typed_zone_count() {
    let (_dir, mut app, a, window) = typed_in_undocked_window(&TYPED.to_string());
    let _ = app.update(Message::Window(WindowMsg::ReattachTab(window)));
    assert_eq!(zones(&app, &a), TYPED);
    assert!(app.document_state.is_document_dirty(&a));
    assert!(!app.document_view.window_panel_ctx.contains_key(&window));
}

/// A window's text that is not a count is not written when the window
/// closes; it moves to the main window's field instead of being lost.
#[test]
fn closing_a_window_with_bad_zone_text_keeps_the_text_unwritten() {
    let (_dir, mut app, a, window) = typed_in_undocked_window("3x");
    let before = zones(&app, &a);
    let _ = app.update(Message::Window(WindowMsg::SecondaryWindowClosed(window)));
    assert_eq!(zones(&app, &a), before);
    assert!(!app.document_state.is_document_dirty(&a));
    let ui = &app.document_view.panel_ctx.document_options;
    assert_eq!(
        ui.zone_text(Some(a.as_path()), ZoneAxis::Horizontal, before),
        "3x"
    );
}

/// A commit of the sheet's drafts from the main window writes the count
/// typed in an undocked window's Properties for that sheet.
#[test]
fn a_commit_of_the_sheet_writes_the_count_typed_in_its_window() {
    let (_dir, mut app, a, window) = typed_in_undocked_window(&TYPED.to_string());
    app.commit_title_block_drafts_where(|sheet| sheet == a.as_path());
    assert_eq!(zones(&app, &a), TYPED);
    let ui = &app.document_view.window_panel_ctx[&window].document_options;
    assert_eq!(ui.zone_draft, None);
}

/// A count typed in main for a sheet that is then undocked moves to the
/// window: the window shows it, a Save there writes it, and main holds no
/// copy a later save could write unseen.
#[test]
fn a_count_typed_in_main_moves_to_its_undocked_window_and_saves_there() {
    use crate::app::command::CommandArgs;
    use crate::keymap::AppCommandId;
    let (_dir, mut app, a, _b) = two_sheets();
    let recorder = Arc::new(Recorder::default());
    record_saves(&mut app, recorder.clone());
    type_zone(&mut app, &TYPED.to_string());
    switch_to(&mut app, 1);
    let window = undock(&mut app, &a);
    let stored = zones(&app, &a);
    let ui = &app.document_view.window_panel_ctx[&window].document_options;
    let shown = ui.zone_text(Some(a.as_path()), ZoneAxis::Horizontal, stored);
    assert_eq!(shown, TYPED.to_string(), "the window shows the typed count");
    let main = &app.document_view.panel_ctx.document_options;
    assert_eq!(main.zone_draft, None, "main holds no draft");
    let save = AppCommandId::new("save_document").expect("a command");
    let task = app.dispatch_command(&save, CommandArgs::none(), Some(window));
    settle(&mut app, task);
    let written = recorder.0.lock().unwrap().last().cloned().expect("a write");
    assert_eq!(written_zones(&written), TYPED);
    assert_eq!(zones(&app, &a), TYPED);
    let main = &app.document_view.panel_ctx.document_options;
    assert_eq!(main.zone_draft, None);
    let ui = &app.document_view.window_panel_ctx[&window].document_options;
    assert_eq!(ui.zone_draft, None);
}

/// A window its own handler closes (Close Document) still writes its typed
/// count once the main window's slots are back.
#[test]
fn a_window_closed_by_its_handler_writes_its_typed_zone_count() {
    let (_dir, mut app, a, window) = typed_in_undocked_window(&TYPED.to_string());
    drop(app.run_in_window(window, true, |app| {
        app.ui_state.windows.remove(&window);
        Task::none()
    }));
    assert!(!app.document_view.window_panel_ctx.contains_key(&window));
    assert_eq!(zones(&app, &a), TYPED);
    assert!(app.document_state.is_document_dirty(&a));
}

/// A count over the limit typed without Enter is written clamped, and
/// Messages says so.
#[test]
fn a_save_of_a_count_over_the_limit_writes_the_limit_and_says_so() {
    let _ = crate::diagnostics::init_logging();
    let (_dir, mut app, a, _b) = two_sheets();
    let max = signex_types::schematic::MAX_ZONES;
    type_zone(&mut app, "300");
    app.commit_title_block_drafts_where(|sheet| sheet == a.as_path());
    assert_eq!(zones(&app, &a), max);
    let said = crate::diagnostics::recent_entries()
        .iter()
        .any(|e| e.message.contains("out of range") && e.message.contains(&max.to_string()));
    assert!(said, "Messages says the count was clamped");
    let ui = &app.document_view.panel_ctx.document_options;
    assert_eq!(ui.zone_clamped_to(Some(a.as_path())), Some(max));
}

/// Text that is not a count is no unsaved edit: a save never writes it, so
/// an Exclude does not ask to save it. A count is one.
#[test]
fn only_a_writable_zone_count_makes_its_sheet_unsaved() {
    use crate::app::state::scope::CaseFold;
    let (_dir, mut app, a, _b) = two_sheets();
    let fold = CaseFold::host_default();
    type_zone(&mut app, "3x");
    assert!(app.unsaved_documents(&a, fold).is_empty());
    type_zone(&mut app, &TYPED.to_string());
    assert_eq!(app.unsaved_documents(&a, fold), vec![a.clone()]);
}

/// What the Delete card warns of when the Remove dialog is on `sheet`.
fn delete_warnings(app: &Signex, sheet: &Path) -> Vec<String> {
    let dialog = crate::app::RemoveDialogState {
        target_path: sheet.to_path_buf(),
        tree_path: vec![0],
        project_id: None,
        display_name: "a.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    };
    let content = app.remove_content(&dialog, signex_i18n::I18n::en_us_ref());
    content.delete_warnings()
}

/// The Delete card counts zone text as the Exclude prompt does: on a clean
/// sheet, text that is not a count is nothing to lose.
#[test]
fn the_delete_card_counts_only_a_writable_zone_count() {
    let (_dir, mut app, a, _b) = two_sheets();
    type_zone(&mut app, "3x");
    assert!(!app.document_state.is_document_dirty(&a), "a clean sheet");
    assert_eq!(app.zone_draft_sheets(), vec![a.clone()], "still typed");
    assert!(delete_warnings(&app, &a).is_empty());
    type_zone(&mut app, &TYPED.to_string());
    assert_eq!(delete_warnings(&app, &a).len(), 1);
}

/// Text typed in an undocked window's Properties counts for its own sheet.
#[test]
fn the_delete_card_names_a_sheet_with_a_count_typed_in_its_window() {
    let (_dir, app, a, _window) = typed_in_undocked_window(&TYPED.to_string());
    assert!(!app.document_state.is_document_dirty(&a), "only typed");
    let said = delete_warnings(&app, &a);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("a.snxsch has unsaved edits."),
        "{said:?}"
    );
    let other = a.with_file_name("b.snxsch");
    assert!(delete_warnings(&app, &other).is_empty(), "not the other's");
}

/// A discard of the sheet drops the count typed in its undocked window's
/// Properties too, and leaves another sheet's alone (#3301).
#[test]
fn a_discard_drops_the_count_typed_in_the_sheets_window() {
    let (_dir, mut app, a, window) = typed_in_undocked_window(&TYPED.to_string());
    app.drop_zone_drafts_where(&|sheet| sheet != a.as_path());
    assert_eq!(app.zone_draft_sheets(), vec![a.clone()], "another sheet's");
    app.drop_zone_drafts_where(&|sheet| sheet == a.as_path());
    let ui = &app.document_view.window_panel_ctx[&window].document_options;
    assert_eq!(ui.zone_draft, None);
    assert_ne!(zones(&app, &a), TYPED, "nothing was written");
}

/// A renamed sheet keeps the count typed on it: a Save of the renamed sheet
/// writes it, and nothing is left under the old name (#3301).
#[test]
fn a_rename_keeps_the_typed_zone_count() {
    let (dir, mut app, a, _b) = two_sheets();
    let recorder = Arc::new(Recorder::default());
    record_saves(&mut app, recorder.clone());
    type_zone(&mut app, &TYPED.to_string());
    let new = dir.path().join("renamed.snxsch");
    app.rekey_document(&a, &new);
    let main = &app.document_view.panel_ctx.document_options;
    assert_eq!(main.zone_draft_sheet(), Some(new.as_path()));
    let task = app.update(Message::Menu(MenuMessage::command("save_document")));
    settle(&mut app, task);
    let written = recorder.0.lock().unwrap().last().cloned().expect("a write");
    assert_eq!(written_zones(&written), TYPED);
    assert_eq!(zones(&app, &new), TYPED);
    assert!(app.zone_draft_sheets().is_empty());
}

/// A count typed in an undocked window follows its sheet's rename too.
#[test]
fn a_rename_keeps_the_count_typed_in_the_sheets_window() {
    let (dir, mut app, a, window) = typed_in_undocked_window(&TYPED.to_string());
    let new = dir.path().join("renamed.snxsch");
    app.rekey_document(&a, &new);
    let ui = &app.document_view.window_panel_ctx[&window].document_options;
    assert_eq!(ui.zone_draft_sheet(), Some(new.as_path()));
    app.commit_title_block_drafts_where(|sheet| sheet == new.as_path());
    assert_eq!(zones(&app, &new), TYPED);
}

/// Close Tab on a sheet whose zone field holds text that is not a count:
/// the sheet closes clean and the text goes with it, so a later Save All
/// does not log it and a reopened sheet does not show it (#3320).
#[test]
fn closing_the_tab_drops_zone_text_that_was_not_written() {
    let (_dir, mut app, a, _b) = two_sheets();
    type_zone(&mut app, "3x");
    assert_eq!(app.zone_draft_sheets(), vec![a.clone()]);
    let window_id = app.ui_state.main_window_id.expect("main window");
    let msg = crate::tab_bar::TabMessage::CloseClicked(0);
    let _ = app.update(Message::Tab { window_id, msg });
    assert!(!app.document_state.engines.contains_key(&a), "closed clean");
    assert!(app.zone_draft_sheets().is_empty());
    let main = &app.document_view.panel_ctx.document_options;
    assert_eq!(main.zone_draft, None);
}

/// A sheet still held by an engine (a parked dirty one) keeps its typed
/// count; once its engine goes the count goes too (#3320).
#[test]
fn only_a_sheet_no_engine_holds_loses_its_typed_count() {
    let (_dir, mut app, a, _b) = two_sheets();
    type_zone(&mut app, &TYPED.to_string());
    seed_note_and_rail(&mut app, &a);
    app.drop_drafts_of_closed_sheets();
    assert_eq!(app.zone_draft_sheets(), vec![a.clone()], "still open");
    assert_note_and_rail_kept(&app, &a);
    app.document_state.remove_engine(&a);
    app.drop_drafts_of_closed_sheets();
    assert!(app.zone_draft_sheets().is_empty());
    assert_nothing_waits_on(&app, &a);
}

/// A typed note box owed to `sheet` and a rail rename typed on it, waiting
/// on its reads.
fn seed_note_and_rail(app: &mut Signex, sheet: &Path) {
    seed_note_and_rail_named(app, sheet, "+3V3", "+5V");
}

/// [`seed_note_and_rail`] with the rail renamed from `old` to `new`.
fn seed_note_and_rail_named(app: &mut Signex, sheet: &Path, old: &str, new: &str) {
    use super::note_draft_persist_tests::note_item;
    let draft = crate::panels::NoteDraft::new(sheet, note_item(), "typed, not applied");
    app.document_view.panel_ctx.placed.notes_owed.push(draft);
    let port = uuid::Uuid::from_u128(0x3320);
    let rename =
        crate::app::rail_rename::RailRename::new(sheet.into(), port, old.into(), new.into());
    app.document_state.rail_rename.queue.push_back(rename);
}

/// How many Messages lines say the rename `old` → `new` on `sheet` was
/// dropped, read without the bidi isolation marks around the arguments.
fn dropped_lines(caught: &OwnLines, old: &str, new: &str, sheet: &str) -> usize {
    let line = format!("Rail rename {old} → {new} on {sheet} was dropped: the sheet closed");
    (caught.lines().iter())
        .filter(|e| e.message.replace(['\u{2068}', '\u{2069}'], "") == line)
        .count()
}

fn rail_sheets(app: &Signex) -> Vec<PathBuf> {
    let rails = &app.document_state.rail_rename;
    (rails.queue.iter().map(|r| r.sheet.clone()))
        .chain(rails.running.as_ref().map(|r| r.rename.sheet.clone()))
        .collect()
}

fn assert_note_and_rail_kept(app: &Signex, sheet: &Path) {
    assert!(
        app.typed_note_sheets().iter().any(|s| s == sheet),
        "note kept"
    );
    assert!(rail_sheets(app).iter().any(|s| s == sheet), "rail kept");
}

fn assert_nothing_waits_on(app: &Signex, sheet: &Path) {
    assert!(!app.typed_note_sheets().iter().any(|s| s == sheet), "note");
    assert!(!rail_sheets(app).iter().any(|s| s == sheet), "rail rename");
}

/// #3320: Close Tab on a sheet that closes clean drops its typed note box and
/// waiting rail rename with it; a parked dirty sheet keeps both.
#[test]
fn closing_the_tab_drops_the_sheets_note_box_and_rail_rename() {
    let (_dir, mut app, a, _b) = two_sheets();
    seed_note_and_rail(&mut app, &a);
    let _close = app.close_tab_now(0);
    assert!(!app.document_state.engines.contains_key(&a), "closed clean");
    assert_nothing_waits_on(&app, &a);
}

#[test]
fn closing_the_tab_of_a_dirty_sheet_keeps_its_note_box_and_rail_rename() {
    let (_dir, mut app, a, _b) = two_sheets();
    // A dropped rename is said in the close, on this thread.
    let caught = OwnLines::begin();
    seed_note_and_rail_named(&mut app, &a, "+3V3_KEPT", "+5V_KEPT");
    app.document_state.mark_document_dirty(&a);
    let _close = app.close_tab_now(0);
    assert!(app.document_state.engines.contains_key(&a), "parked");
    assert_note_and_rail_kept(&app, &a);
    assert_eq!(
        dropped_lines(&caught, "+3V3_KEPT", "+5V_KEPT", "a.snxsch"),
        0,
        "nothing was dropped, so nothing is said"
    );
}

/// #3320 (Caner, 2026-11-30): a rail rename dropped with its closed sheet
/// leaves exactly one Messages line naming both nets and the sheet.
#[test]
fn a_rail_rename_dropped_with_its_sheet_says_so_once() {
    let (_dir, mut app, a, _b) = two_sheets();
    // A dropped rename is said in the close, on this thread.
    let caught = OwnLines::begin();
    seed_note_and_rail_named(&mut app, &a, "+3V3_GONE", "+5V_GONE");
    let _close = app.close_tab_now(0);
    assert!(!app.document_state.engines.contains_key(&a), "closed clean");
    // A later pass finds nothing left to drop, so says nothing more.
    app.drop_drafts_of_closed_sheets();
    assert_eq!(
        dropped_lines(&caught, "+3V3_GONE", "+5V_GONE", "a.snxsch"),
        1
    );
}

/// #3320: Discard All on the Close Project prompt drops the sheet's typed
/// note box and waiting rail rename.
#[test]
fn discard_all_on_close_project_drops_the_note_box_and_rail_rename() {
    use crate::app::{ContextMenuMsg, ProjectCloseChoice, ProjectMsg, ProjectTreeAction};
    let (mut app, sheet, id) = project_with_typed_zones();
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::CloseProject(vec![id.to_string()]),
    )));
    let result = app.resolve_sheet_refs_blocking();
    let _ = app.update(Message::Project(ProjectMsg::CloseRefsResolved {
        project_id: id,
        result,
    }));
    assert!(app.ui_state.project_close_confirm.is_some());
    seed_note_and_rail(&mut app, &sheet);
    let _task = app.handle_project_close_confirm(ProjectCloseChoice::DiscardAll);
    assert!(!app.document_state.engines.contains_key(&sheet));
    assert_nothing_waits_on(&app, &sheet);
}

/// #3320: a discarded draft (the per-file step of every Discard All) takes
/// the sheet's note box and rail rename, and leaves another sheet's alone.
#[test]
fn discarding_a_sheets_draft_drops_its_note_box_and_rail_rename() {
    let (_dir, mut app, a, b) = two_sheets();
    seed_note_and_rail(&mut app, &a);
    seed_note_and_rail(&mut app, &b);
    let _discard = app.discard_document_draft(&b);
    assert!(!app.document_state.engines.contains_key(&b));
    assert_nothing_waits_on(&app, &b);
    assert_note_and_rail_kept(&app, &a);
}

/// Discard All on the Close Project prompt drops a count typed while the
/// prompt was up, with the sheet's other edits (#3320).
#[test]
fn discard_all_on_close_project_drops_a_count_typed_at_the_prompt() {
    use crate::app::{ContextMenuMsg, ProjectCloseChoice, ProjectMsg, ProjectTreeAction};
    let (mut app, sheet, id) = project_with_typed_zones();
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::CloseProject(vec![id.to_string()]),
    )));
    let result = app.resolve_sheet_refs_blocking();
    let _ = app.update(Message::Project(ProjectMsg::CloseRefsResolved {
        project_id: id,
        result,
    }));
    assert!(app.ui_state.project_close_confirm.is_some());
    type_zone(&mut app, &(TYPED + 1).to_string());
    assert_eq!(
        app.zone_draft_sheets(),
        vec![sheet.clone()],
        "typed at the prompt"
    );
    let _task = app.handle_project_close_confirm(ProjectCloseChoice::DiscardAll);
    assert!(
        !app.document_state.engines.contains_key(&sheet),
        "discarded"
    );
    assert!(app.zone_draft_sheets().is_empty());
}
