//! #3222 (Caner 2026-11-29): a title-block field or sheet-variable value
//! typed without Enter is unsaved work, so File ▸ Save All is enabled and
//! commits and writes it, as #3194 does for a drawing value being typed.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use signex_types::schematic::SchematicSheet;

use crate::app::command::enablement::is_enabled;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::panels::{PanelMsg, SheetVariableMsg, TitleBlockField};
use crate::persist::{DocumentSaves, DocumentSink};

/// Every `.snxsch` write, in order.
#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);

impl DocumentSink for Recorder {
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if path.extension().is_some_and(|ext| ext == "snxsch") {
            let text = String::from_utf8_lossy(bytes).into_owned();
            self.0.lock().unwrap().push(text);
        }
        Ok(())
    }
}

/// One open sheet with nothing unsaved, its writes recorded.
fn saved_sheet() -> (Signex, PathBuf, Arc<Recorder>) {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let path = PathBuf::from("drafts-3222.snxsch");
    let mut engine = signex_engine::Engine::new(SchematicSheet::default()).expect("engine");
    engine.mark_saved();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "drafts-3222".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.clone());
    let recorder = Arc::new(Recorder::default());
    app.document_state.document_saves = DocumentSaves::new(recorder.clone());
    (app, path, recorder)
}

fn panel(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

fn save_all_enabled(app: &Signex) -> bool {
    let save_all = AppCommandId::new("save_all").expect("a command id");
    is_enabled(&save_all, &app.command_context(None))
}

/// A draft kind and how to type one.
type DraftRow = (&'static str, fn(&mut Signex));

/// The enablement rows: each typed draft alone turns Save All on.
#[test]
fn a_typed_sheet_draft_alone_enables_save_all() {
    let rows: [DraftRow; 2] = [
        ("title-block field", |app| {
            let typed = PanelMsg::TitleBlockTyping(TitleBlockField::Revision, "C".into());
            panel(app, typed);
        }),
        ("sheet-variable value", |app| {
            let typed = SheetVariableMsg::ValueTyped {
                name: "VDD".into(),
                text: "3.3".into(),
            };
            panel(app, PanelMsg::SheetVariables(typed));
        }),
    ];
    for (draft, type_it) in rows {
        let (mut app, path, _recorder) = saved_sheet();
        assert!(!save_all_enabled(&app), "{draft}: nothing unsaved yet");
        type_it(&mut app);
        assert!(!app.document_state.is_document_dirty(&path), "{draft}");
        assert!(save_all_enabled(&app), "{draft}: Save All is enabled");
    }
}

/// Through the gate a menu row, a shortcut and an agent take: the draft is
/// committed as an edit and the sheet written with it.
#[test]
fn save_all_commits_and_writes_a_title_block_draft() {
    let (mut app, path, recorder) = saved_sheet();
    let typed = PanelMsg::TitleBlockTyping(TitleBlockField::Revision, "C".into());
    panel(&mut app, typed);
    let task = app.update(Message::Menu(MenuMessage::command("save_all")));
    assert!(
        app.document_view.drafts.is_empty(),
        "the draft is committed"
    );
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("settled");
    let written = recorder.0.lock().unwrap().last().cloned().expect("a write");
    let reopened = signex_types::format::SnxSchematic::parse(&written).expect("reopens");
    assert_eq!(
        reopened.sheet.title_block.get("rev").map(String::as_str),
        Some("C")
    );
    assert!(!app.document_state.is_document_dirty(&path), "saved");
}

/// The draft is read from the document view, the one panel read of the
/// core's unsaved-work fact; when drafts move to document state this goes
/// red, and the exception note in `need_context.rs` goes with it.
#[test]
fn a_typed_sheet_draft_is_the_known_document_view_read_of_unsaved_work() {
    let (mut app, _path, _recorder) = saved_sheet();
    let typed = PanelMsg::TitleBlockTyping(TitleBlockField::Revision, "C".into());
    panel(&mut app, typed);
    assert!(app.command_context(None).core().has_dirty_documents);
    app.document_view = Box::new(Signex::new().0).document_view;
    assert!(!app.command_context(None).core().has_dirty_documents);
}
