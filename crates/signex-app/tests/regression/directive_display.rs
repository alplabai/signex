//! #3397 — a directive's Display style picked in its Properties: each pick
//! is one undo step and dirties the sheet, a read-only sheet refuses it, a
//! Compile Mask has no style, and a Save writes the style in `snxsch/1.10`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use iced::Task;
use signex_app::app::{EditMsg, FileMsg, Message, Signex, TabInfo, TabKind};
use signex_app::dock::DockMessage;
use signex_app::panels::{DirectivePanelMsg, PanelMsg};
use signex_app::test_adapter::{DocumentWrites, record_saves};
use signex_types::format::{SNXSCH_FORMAT_DIRECTIVE_DISPLAY, SnxSchematic};
use signex_types::schematic::{
    DirectiveDisplay, NetRules, Point, SchDirective, SchematicSheet, Wire,
};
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

const PARAMETERS: Uuid = Uuid::from_u128(0x3397_0001);
const PAIR: Uuid = Uuid::from_u128(0x3397_0002);
const MASK: Uuid = Uuid::from_u128(0x3397_0003);

/// A wire (0,40)-(100,40) with a Net Parameters directive and a
/// Differential Pair on it, and a Compile Mask off it, all in Box.
fn sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        wires: vec![Wire {
            uuid: Uuid::now_v7(),
            start: Point::new(0.0, 40.0),
            end: Point::new(100.0, 40.0),
            ..Default::default()
        }],
        directives: vec![
            SchDirective::NetParameters {
                uuid: PARAMETERS,
                position: Point::new(50.0, 40.0),
                net_class: Some("POWER".to_string()),
                diff_pair_class: None,
                rules: NetRules::default(),
                show_on_flag: false,
                display: DirectiveDisplay::Box,
                color: None,
                direction: Default::default(),
            },
            SchDirective::DiffPair {
                uuid: PAIR,
                position: Point::new(30.0, 40.0),
                class: None,
                display: DirectiveDisplay::Box,
                color: None,
            },
            SchDirective::CompileMask {
                uuid: MASK,
                start: Point::new(10.0, 60.0),
                end: Point::new(20.0, 70.0),
            },
        ],
        ..Default::default()
    }
}

/// A clean tab holding `sheet`, saving into a recorder.
fn app_on(sheet: SchematicSheet) -> (Signex, PathBuf, Arc<Recorder>) {
    let path = std::env::temp_dir().join("directive-display.snxsch");
    let recorder = Arc::new(Recorder::default());
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(sheet).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "directive-display".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.clone());
    record_saves(&mut app, recorder.clone());
    (app, path, recorder)
}

fn pick(app: &mut Signex, id: Uuid, display: DirectiveDisplay) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::Directive(
        DirectivePanelMsg::DisplayPicked(id, display),
    ))));
}

fn display_of(app: &Signex, path: &Path, id: Uuid) -> DirectiveDisplay {
    let doc = app
        .document_state
        .engines
        .get(path)
        .expect("engine")
        .document();
    (doc.directives.iter())
        .find(|d| d.uuid() == id)
        .expect("the directive")
        .display()
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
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

#[test]
fn each_display_pick_is_one_undo_step_and_dirties_the_sheet() {
    let (mut app, path, _) = app_on(sheet());
    assert!(!app.document_state.is_document_dirty(&path), "starts clean");

    pick(&mut app, PARAMETERS, DirectiveDisplay::Tag);
    assert_eq!(display_of(&app, &path, PARAMETERS), DirectiveDisplay::Tag);
    assert!(
        app.document_state.is_document_dirty(&path),
        "the pick dirties"
    );
    pick(&mut app, PAIR, DirectiveDisplay::Glyph);
    assert_eq!(display_of(&app, &path, PAIR), DirectiveDisplay::Glyph);

    undo(&mut app);
    assert_eq!(display_of(&app, &path, PAIR), DirectiveDisplay::Box);
    assert_eq!(
        display_of(&app, &path, PARAMETERS),
        DirectiveDisplay::Tag,
        "the pair's pick was its own step"
    );
    undo(&mut app);
    assert_eq!(display_of(&app, &path, PARAMETERS), DirectiveDisplay::Box);
}

#[test]
fn a_compile_mask_has_no_display_to_pick() {
    let (mut app, path, _) = app_on(sheet());
    pick(&mut app, MASK, DirectiveDisplay::Tag);
    assert_eq!(display_of(&app, &path, MASK), DirectiveDisplay::Box);
    assert!(!app.document_state.is_document_dirty(&path), "no edit");
}

#[test]
fn a_read_only_sheet_refuses_a_display_pick() {
    let mut newer = sheet();
    newer.unknown.newer_minor_source = Some("snxsch/1.99".into());
    let (mut app, path, _) = app_on(newer);
    pick(&mut app, PARAMETERS, DirectiveDisplay::Tag);
    assert_eq!(display_of(&app, &path, PARAMETERS), DirectiveDisplay::Box);
    assert!(!app.document_state.is_document_dirty(&path));
}

#[test]
fn a_picked_display_survives_a_save_and_reopen_in_snxsch_1_10() {
    let (mut app, _path, recorder) = app_on(sheet());
    pick(&mut app, PARAMETERS, DirectiveDisplay::Tag);
    pick(&mut app, PAIR, DirectiveDisplay::Glyph);
    let task = app.update(Message::File(FileMsg::Save));
    for message in run(task) {
        let _ = app.update(message);
    }
    let written = recorder.0.lock().unwrap().last().cloned();
    let written = written.expect("Save wrote the sheet");
    let header = format!("format = \"{SNXSCH_FORMAT_DIRECTIVE_DISPLAY}\"");
    assert!(written.starts_with(&header), "{written}");
    let back = SnxSchematic::parse(&written).expect("reopens").sheet;
    let display = |id: Uuid| {
        (back.directives.iter())
            .find(|d| d.uuid() == id)
            .expect("kept")
            .display()
    };
    assert_eq!(display(PARAMETERS), DirectiveDisplay::Tag);
    assert_eq!(display(PAIR), DirectiveDisplay::Glyph);
    assert_eq!(display(MASK), DirectiveDisplay::Box);
}
