//! #4304, Caner (2026-12-24, delegated): a sheet frame value this build
//! cannot use as written (a flag that is not a bool, a zone count out of
//! range) is written back unchanged by a Save, until that setting is
//! changed; a change writes the new value in its place.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use iced::Task;
use signex_app::app::{FileMsg, Message, Signex, TabInfo, TabKind};
use signex_app::test_adapter::{DocumentWrites, record_saves};
use signex_types::format::SnxSchematic;
use signex_types::schematic::{SchematicSheet, SheetFrameSettings};
use uuid::Uuid;

#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);

impl DocumentWrites for Recorder {
    fn write(&self, _path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.0
            .lock()
            .unwrap()
            .push(String::from_utf8_lossy(bytes).into_owned());
        Ok(())
    }
}

const TABLE: &str = "[extras.sheet.frame]\nshow_border = \"no\"\nhorizontal_zones = 300\n";

/// A sheet file whose frame table is `TABLE`.
fn file_text() -> String {
    let sheet = SchematicSheet {
        uuid: Uuid::from_u128(4304),
        paper_size: "A4".to_string(),
        frame: SheetFrameSettings {
            show_border: false,
            ..SheetFrameSettings::default()
        },
        ..Default::default()
    };
    let text = SnxSchematic::new(sheet).write_string().expect("written");
    let start = text.find("[extras.sheet.frame]").expect("a frame table");
    format!("{}{TABLE}", &text[..start])
}

/// A dirty tab holding the sheet read from `file_text`, saving into a
/// recorder.
fn app_on_file() -> (Signex, PathBuf, Arc<Recorder>) {
    let sheet = SnxSchematic::parse(&file_text()).expect("reads").sheet;
    let path = std::env::temp_dir().join("sheet-frame-unread-4304.snxsch");
    let recorder = Arc::new(Recorder::default());
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(sheet).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "sheet-frame-unread".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.clone());
    app.document_state.mark_document_dirty(&path);
    record_saves(&mut app, recorder.clone());
    (app, path, recorder)
}

fn run(task: Task<Message>) -> Vec<Message> {
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let mut out = Vec::new();
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(message) = action {
                out.push(message);
            }
        }
        out
    })
}

/// The frame table of the sheet the last Save wrote.
fn saved_table(app: &mut Signex, recorder: &Recorder) -> String {
    let task = app.update(Message::File(FileMsg::Save));
    for message in run(task) {
        let _ = app.update(message);
    }
    let written = recorder.0.lock().unwrap().last().cloned();
    let written = written.expect("Save wrote the sheet");
    let start = written.find("[extras.sheet.frame]").expect("a frame table");
    written[start..].to_string()
}

#[test]
fn a_save_writes_an_unreadable_frame_value_back_unchanged() {
    let (mut app, _path, recorder) = app_on_file();
    assert_eq!(saved_table(&mut app, &recorder), TABLE);
}

#[test]
fn a_changed_zone_count_replaces_its_kept_value_on_save() {
    let (mut app, path, recorder) = app_on_file();
    let engine = app.document_state.engines.get_mut(&path).expect("engine");
    let settings = SheetFrameSettings {
        horizontal_zones: 12,
        ..engine.document().frame
    };
    engine
        .execute(signex_engine::Command::SetSheetFrame { settings })
        .expect("the frame is set");
    assert_eq!(
        saved_table(&mut app, &recorder),
        "[extras.sheet.frame]\nshow_border = \"no\"\nhorizontal_zones = 12\n"
    );
}

/// #4304, Caner after the review of #4313: change, change back, save: the
/// kept value went with the first change, as #4210's does, so the save
/// writes the setting, and the file reopened keeps no unread zone count.
#[test]
fn a_zone_count_changed_and_changed_back_drops_its_kept_value_for_good() {
    let (mut app, path, recorder) = app_on_file();
    for zones in [12, 52] {
        let engine = app.document_state.engines.get_mut(&path).expect("engine");
        let settings = SheetFrameSettings {
            horizontal_zones: zones,
            ..engine.document().frame
        };
        engine
            .execute(signex_engine::Command::SetSheetFrame { settings })
            .expect("the frame is set");
    }
    app.document_state.mark_document_dirty(&path);
    let table = saved_table(&mut app, &recorder);
    assert_eq!(
        table,
        "[extras.sheet.frame]\nshow_border = \"no\"\nhorizontal_zones = 52\n"
    );

    let written = recorder.0.lock().unwrap().last().cloned().expect("saved");
    let reopened = SnxSchematic::parse(&written).expect("reads").sheet;
    let unread: Vec<_> = (reopened.unread_frame_values().iter())
        .map(|value| value.key)
        .collect();
    assert_eq!(unread, ["show_border"]);
    assert_eq!(reopened.frame.horizontal_zones, 52);
}

/// Change, save, undo, save: the second save writes the kept value again,
/// as the undo restores the sheet's snapshot, kept value included.
#[test]
fn an_undone_zone_change_writes_the_kept_value_again() {
    let (mut app, path, recorder) = app_on_file();
    let engine = app.document_state.engines.get_mut(&path).expect("engine");
    let settings = SheetFrameSettings {
        horizontal_zones: 12,
        ..engine.document().frame
    };
    engine
        .execute(signex_engine::Command::SetSheetFrame { settings })
        .expect("the frame is set");
    assert!(saved_table(&mut app, &recorder).contains("horizontal_zones = 12\n"));

    let engine = app.document_state.engines.get_mut(&path).expect("engine");
    engine.undo().expect("undo").expect("a step was undone");
    assert_eq!(engine.document().frame.horizontal_zones, 52);
    app.document_state.mark_document_dirty(&path);
    assert_eq!(saved_table(&mut app, &recorder), TABLE);
}
