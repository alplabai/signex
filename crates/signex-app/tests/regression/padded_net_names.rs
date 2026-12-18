//! #3682 — net labels join by their name without surrounding whitespace,
//! and the label text is saved exactly as typed. A global label `" VCC "`
//! and a global label `VCC` are one net: a class saved for `VCC` styles
//! both wires, and a Save writes the padded label as it was read.

use futures::StreamExt;
use iced::Task;
use signex_app::app::{FileMsg, LoadedProject, Message, Signex, TabInfo, TabKind};
use signex_app::dock::DockMessage;
use signex_app::panels::{NetClassMsg, PanelMsg};
use signex_app::persist::{DocumentSaves, DocumentSink};
use signex_types::format::SnxSchematic;
use signex_types::net_class::{NetClass, NetLineStyle};
use signex_types::project::{ProjectData, SheetEntry};
use signex_types::schematic::{
    Label, LabelType, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchematicSheet,
    Symbol, Wire,
};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const PLAIN_WIRE: Uuid = Uuid::from_u128(0x3682_0001);
const PADDED_WIRE: Uuid = Uuid::from_u128(0x3682_0002);
const SPACED_WIRE: Uuid = Uuid::from_u128(0x3682_0003);
/// The labels of [`padded_sheet`]: `0x20 + n` for run `n`.
const PADDED_LABEL: Uuid = Uuid::from_u128(0x21);
const SPACED_LABEL: Uuid = Uuid::from_u128(0x22);

fn one_pin_part() -> LibSymbol {
    LibSymbol {
        id: "R".to_string(),
        reference: String::new(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: Vec::new(),
        pins: vec![LibPin {
            unit: 0,
            body_style: 1,
            pin: Pin {
                direction: PinDirection::Passive,
                shape_style: PinShapeStyle::Plain,
                inside_mark: None,
                position: Point::new(0.0, 0.0),
                rotation: 0.0,
                length: 0.0,
                name: String::new(),
                number: "1".to_string(),
                visible: true,
                name_visible: true,
                number_visible: true,
            },
        }],
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.0,
    }
}

/// Three separate wires, each ending on a one-pin part: global labels
/// `VCC`, `" VCC "` and `"V CC"` on them, in that order.
fn padded_sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid: Uuid::from_u128(0x3682),
        paper_size: "A4".to_string(),
        root_sheet_page: "1".to_string(),
        ..Default::default()
    };
    sheet.lib_symbols.insert("R".to_string(), one_pin_part());
    let runs = [
        (PLAIN_WIRE, "VCC"),
        (PADDED_WIRE, " VCC "),
        (SPACED_WIRE, "V CC"),
    ];
    for (n, (wire, text)) in runs.into_iter().enumerate() {
        let x = 20.0 * n as f64;
        let id = n as u128;
        sheet.symbols.push(Symbol {
            uuid: Uuid::from_u128(0x10 + id),
            lib_id: "R".to_string(),
            reference: format!("R{}", n + 1),
            position: Point::new(x + 10.0, 0.0),
            ..Default::default()
        });
        sheet.wires.push(Wire {
            uuid: wire,
            start: Point::new(x, 0.0),
            end: Point::new(x + 10.0, 0.0),
            ..Default::default()
        });
        sheet.labels.push(Label {
            uuid: Uuid::from_u128(0x20 + id),
            ..Label::new(text, Point::new(x, 0.0), LabelType::Global)
        });
    }
    sheet
}

fn project_data(dir: &std::path::Path, classes: Vec<NetClass>) -> ProjectData {
    ProjectData {
        document_id: None,
        name: "P".to_string(),
        description: None,
        dir: dir.to_string_lossy().into_owned(),
        schematic_root: None,
        pcb_file: None,
        sheets: vec![SheetEntry {
            name: "X".to_string(),
            filename: "X.snxsch".to_string(),
            symbols_count: 0,
            wires_count: 0,
            labels_count: 0,
            unknown: Default::default(),
        }],
        variant_definitions: Vec::new(),
        active_variant: None,
        variant_settings: Default::default(),
        libraries: Vec::new(),
        enable_git: false,
        net_classes: classes,
        rules: None,
        annotation: None,
        schematic_defaults: Default::default(),
        project_defaults: Default::default(),
        agent_journal: Default::default(),
        schematic_design: Default::default(),
        fab_outputs: None,
        router_tool_diameter: None,
        bom_alternates: Vec::new(),
        layout: None,
        extensions: Default::default(),
        lib_symbols: Default::default(),
        requirements: Default::default(),
        parameters: Default::default(),
        unknown: Default::default(),
    }
}

/// The app with the sheet loaded from `text`, as a file open reads it.
fn fixture(text: &str) -> Signex {
    let dir = std::env::temp_dir().join("signex-padded-net-names-3682");
    let sheet_path: PathBuf = dir.join("X.snxsch");
    let (mut app, _task) = Signex::new();
    let id = app.document_state.mint_project_id();
    let mut power = NetClass::named("Power");
    power.style.line = Some(NetLineStyle::Dashed);
    app.document_state.projects.push(LoadedProject {
        id,
        path: dir.join("P.snxprj"),
        data: project_data(&dir, vec![power]),
        pending_libraries: HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    let sheet = SnxSchematic::parse(text).expect("parse sheet").sheet;
    let mut engine = signex_engine::Engine::new(sheet).expect("engine");
    engine.set_path(Some(sheet_path.clone()));
    app.document_state.engines.insert(sheet_path, engine);
    app
}

fn send(app: &mut Signex, msg: NetClassMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::NetClass(msg))));
    app.settle_net_class_styles_blocking();
}

#[test]
fn a_class_saved_for_vcc_styles_the_padded_label_joined_to_it() {
    let text = SnxSchematic::new(padded_sheet())
        .write_string()
        .expect("serialise");
    let mut app = fixture(&text);
    let project = app.document_state.active_project.expect("active project");

    send(
        &mut app,
        NetClassMsg::AssignNet {
            project,
            net: "VCC".into(),
            class: Some("Power".into()),
        },
    );

    let styles = app.ui_state.net_class_styles.styles();
    let line = |wire: Uuid| styles.get(&wire).and_then(|s| s.line);
    assert_eq!(line(PLAIN_WIRE), Some(NetLineStyle::Dashed));
    assert_eq!(
        line(PADDED_WIRE),
        Some(NetLineStyle::Dashed),
        "\" VCC \" joins VCC, so VCC's class reaches its wire"
    );
    assert_eq!(line(SPACED_WIRE), None, "inner spaces still count");
    let classes = &app.document_state.projects[0].data.net_classes;
    assert_eq!(classes[0].nets, ["VCC"], "the class keeps the name saved");
}

#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);

impl DocumentSink for Recorder {
    fn write(&self, _path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.0
            .lock()
            .unwrap()
            .push(String::from_utf8_lossy(bytes).into_owned());
        Ok(())
    }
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

/// The line of `text` that holds the row of `id`.
fn row_of(text: &str, id: Uuid) -> String {
    let id = id.to_string();
    (text.lines())
        .find(|line| line.contains(&id))
        .expect("the row")
        .to_string()
}

/// An edit that re-derives the nets (renaming the `"V CC"` net to `VDD`)
/// runs the net-parameter follow-up over the joined net; a Save through the
/// app then writes the padded label's row byte for byte as it was read, and
/// the list saved under `VCC` stays under `VCC`.
#[test]
fn an_edit_and_a_save_keep_the_padded_label_row_and_the_vcc_list() {
    let mut sheet = padded_sheet();
    sheet.net_parameters.insert(
        "VCC".into(),
        vec![signex_types::schematic::NetParameter {
            name: "Voltage".into(),
            value: "5 V".into(),
        }],
    );
    let first = SnxSchematic::new(sheet).write_string().expect("serialise");
    let padded_row = row_of(&first, PADDED_LABEL);

    let path = PathBuf::from("padded-net-names-3682.snxsch");
    let recorder = Arc::new(Recorder::default());
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let read = SnxSchematic::parse(&first).expect("parse").sheet;
    let engine = signex_engine::Engine::new(read).expect("engine");
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "padded".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.clone());
    app.document_state.document_saves = DocumentSaves::new(recorder.clone());

    let engine = app.document_state.engines.get_mut(&path).expect("engine");
    engine
        .execute(signex_engine::Command::UpdateText {
            target: signex_engine::TextTarget::Label(SPACED_LABEL),
            value: "VDD".into(),
        })
        .expect("rename V CC");
    app.document_state.mark_document_dirty(&path);
    for message in run(app.update(Message::File(FileMsg::Save))) {
        let _ = app.update(message);
    }

    let written = recorder.0.lock().unwrap().last().cloned();
    let written = written.expect("Save wrote the sheet");
    assert_eq!(row_of(&written, PADDED_LABEL), padded_row, "byte for byte");
    let back = SnxSchematic::parse(&written).expect("reopens").sheet;
    let labels: Vec<&str> = back.labels.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(labels, ["VCC", " VCC ", "VDD"]);
    let keys: Vec<&String> = back.net_parameters.keys().collect();
    assert_eq!(
        keys,
        ["VCC"],
        "the list stays under the name it was saved with"
    );
}
