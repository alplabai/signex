//! #4358: a directive flag's own look picked in its Properties: a colour
//! (Theme clears it) and a Net Parameters flag's direction are one undo step
//! each and dirty the sheet, a read-only sheet refuses them, the colour
//! picker opens and closes in the panel, and a Save writes the look in
//! `snxsch/1.15`. #4423: a Net Blanket's Color, Fill and Line style, saved
//! under the sheet-looks token.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use iced::Task;
use signex_app::app::{EditMsg, FileMsg, Message, Signex, TabInfo, TabKind};
use signex_app::dock::DockMessage;
use signex_app::panels::{DirectivePanel, DirectivePanelMsg, PanelMsg};
use signex_app::test_adapter::{DocumentWrites, record_saves};
use signex_types::format::{SNXSCH_FORMAT_DIRECTIVE_LOOK, SnxSchematic};
use signex_types::schematic::{
    DirectiveDisplay, FlagDirection, NetRules, Point, SchDirective, SchematicSheet, Wire,
};
use signex_types::theme::Color;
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

const PARAMETERS: Uuid = Uuid::from_u128(0x4358_0001);
const PAIR: Uuid = Uuid::from_u128(0x4358_0002);
const TEAL: [u8; 4] = [0x16, 0xA0, 0x85, 0xFF];

/// A wire (0,40)-(100,40) with a Net Parameters directive and a
/// Differential Pair on it, both in the default look.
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
                direction: FlagDirection::Up,
            },
            SchDirective::DiffPair {
                uuid: PAIR,
                position: Point::new(30.0, 40.0),
                class: None,
                display: DirectiveDisplay::Box,
                color: None,
            },
        ],
        ..Default::default()
    }
}

/// A clean tab holding `sheet`, saving into a recorder.
fn app_on(sheet: SchematicSheet) -> (Signex, PathBuf, Arc<Recorder>) {
    let path = std::env::temp_dir().join("directive-look.snxsch");
    let recorder = Arc::new(Recorder::default());
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(sheet).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "directive-look".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path.clone());
    record_saves(&mut app, recorder.clone());
    (app, path, recorder)
}

fn send(app: &mut Signex, event: DirectivePanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::Directive(
        event,
    ))));
}

fn directive(app: &Signex, path: &Path, id: Uuid) -> SchDirective {
    let doc = app
        .document_state
        .engines
        .get(path)
        .expect("engine")
        .document();
    (doc.directives.iter())
        .find(|d| d.uuid() == id)
        .expect("the directive")
        .clone()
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

fn teal() -> Color {
    let [r, g, b, a] = TEAL;
    Color::new(r, g, b, a)
}

#[test]
fn each_colour_and_direction_pick_is_one_undo_step_and_dirties_the_sheet() {
    let (mut app, path, _) = app_on(sheet());
    assert!(!app.document_state.is_document_dirty(&path), "starts clean");

    send(&mut app, DirectivePanelMsg::ColorPicked(PAIR, Some(TEAL)));
    assert_eq!(directive(&app, &path, PAIR).color(), Some(teal()));
    assert!(
        app.document_state.is_document_dirty(&path),
        "the pick dirties"
    );
    let down = DirectivePanelMsg::DirectionPicked(PARAMETERS, FlagDirection::Down);
    send(&mut app, down);
    let parameters = directive(&app, &path, PARAMETERS);
    assert_eq!(parameters.flag_direction(), FlagDirection::Down);
    send(&mut app, DirectivePanelMsg::ColorPicked(PAIR, None));
    assert_eq!(
        directive(&app, &path, PAIR).color(),
        None,
        "Theme clears it"
    );

    undo(&mut app);
    assert_eq!(directive(&app, &path, PAIR).color(), Some(teal()));
    undo(&mut app);
    let parameters = directive(&app, &path, PARAMETERS);
    assert_eq!(parameters.flag_direction(), FlagDirection::Up);
    assert_eq!(
        directive(&app, &path, PAIR).color(),
        Some(teal()),
        "the direction was its own step"
    );
    undo(&mut app);
    assert_eq!(directive(&app, &path, PAIR).color(), None);
}

#[test]
fn a_read_only_sheet_refuses_a_look_pick() {
    let mut newer = sheet();
    newer.unknown.newer_minor_source = Some("snxsch/1.99".into());
    let (mut app, path, _) = app_on(newer);
    send(&mut app, DirectivePanelMsg::ColorPicked(PAIR, Some(TEAL)));
    let right = DirectivePanelMsg::DirectionPicked(PARAMETERS, FlagDirection::Right);
    send(&mut app, right);
    assert_eq!(directive(&app, &path, PAIR).color(), None);
    let parameters = directive(&app, &path, PARAMETERS);
    assert_eq!(parameters.flag_direction(), FlagDirection::Up);
    assert!(!app.document_state.is_document_dirty(&path));
}

#[test]
fn the_colour_picker_opens_switches_and_closes_in_the_panel() {
    let (mut app, _path, _) = app_on(sheet());
    let panel = DirectivePanel::build(&sheet(), PAIR, "directive-look.snxsch", vec![], vec![]);
    app.document_view.panel_ctx.directive_panel = Some(Box::new(panel.expect("a panel")));
    let picker = |app: &Signex| {
        let panel = app.document_view.panel_ctx.directive_panel.as_ref();
        panel.expect("still open").color_picker
    };
    assert_eq!(picker(&app), None);
    send(&mut app, DirectivePanelMsg::ColorPaletteToggled);
    assert_eq!(picker(&app), Some(false), "the presets");
    send(&mut app, DirectivePanelMsg::ColorAdvancedOpened);
    assert_eq!(picker(&app), Some(true), "the HSV / RGB picker");
    send(&mut app, DirectivePanelMsg::ColorPickerCancelled);
    assert_eq!(picker(&app), None);
    send(&mut app, DirectivePanelMsg::ColorPaletteToggled);
    send(&mut app, DirectivePanelMsg::ColorPaletteToggled);
    assert_eq!(picker(&app), None, "a second press closes it");
}

#[test]
fn a_picked_look_survives_a_save_and_reopen_in_snxsch_1_15() {
    let (mut app, _path, recorder) = app_on(sheet());
    send(
        &mut app,
        DirectivePanelMsg::ColorPicked(PARAMETERS, Some(TEAL)),
    );
    let left = DirectivePanelMsg::DirectionPicked(PARAMETERS, FlagDirection::Left);
    send(&mut app, left);
    let task = app.update(Message::File(FileMsg::Save));
    for message in run(task) {
        let _ = app.update(message);
    }
    let written = recorder.0.lock().unwrap().last().cloned();
    let written = written.expect("Save wrote the sheet");
    let header = format!("format = \"{SNXSCH_FORMAT_DIRECTIVE_LOOK}\"");
    assert!(written.starts_with(&header), "{written}");
    let back = SnxSchematic::parse(&written).expect("reopens").sheet;
    let kept = (back.directives.iter())
        .find(|d| d.uuid() == PARAMETERS)
        .expect("kept");
    assert_eq!(kept.color(), Some(teal()));
    assert_eq!(kept.flag_direction(), FlagDirection::Left);
}

const BLANKET: Uuid = Uuid::from_u128(0x4423_0001);

/// [`sheet`] with a Net Blanket over the wire, in the default look.
fn sheet_with_blanket() -> SchematicSheet {
    let mut sheet = sheet();
    sheet.directives.push(SchDirective::Blanket {
        uuid: BLANKET,
        start: Point::new(10.0, 30.0),
        end: Point::new(60.0, 50.0),
        net_class: None,
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: signex_types::schematic::BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: None,
        display: DirectiveDisplay::Box,
        color: None,
        fill: None,
        line_style: None,
    });
    sheet
}

/// #4423: a Net Blanket's Color, Fill and Line style are each one undo
/// step, the fill and colour pickers are never open together, and a Save
/// writes the look under the sheet-looks token.
#[test]
fn a_blanket_look_is_one_step_each_and_survives_a_save() {
    use signex_types::format::SNXSCH_FORMAT_SCH_LOOKS;
    use signex_types::net_class::NetLineStyle;
    let (mut app, path, recorder) = app_on(sheet_with_blanket());
    send(
        &mut app,
        DirectivePanelMsg::ColorPicked(BLANKET, Some(TEAL)),
    );
    send(&mut app, DirectivePanelMsg::FillPicked(BLANKET, Some(TEAL)));
    let dotted = DirectivePanelMsg::LineStylePicked(BLANKET, NetLineStyle::Dotted);
    send(&mut app, dotted);
    let blanket = directive(&app, &path, BLANKET);
    assert_eq!(blanket.color(), Some(teal()));
    assert_eq!(blanket.region_fill(), Some(teal()));
    assert_eq!(blanket.region_line_style(), NetLineStyle::Dotted);
    undo(&mut app);
    let blanket = directive(&app, &path, BLANKET);
    assert_eq!(blanket.region_line_style(), NetLineStyle::Dashed);
    assert_eq!(
        blanket.region_fill(),
        Some(teal()),
        "the style was one step"
    );

    let panel = DirectivePanel::build(
        &sheet_with_blanket(),
        BLANKET,
        "directive-look.snxsch",
        vec![],
        vec![],
    );
    app.document_view.panel_ctx.directive_panel = Some(Box::new(panel.expect("a panel")));
    let pickers = |app: &Signex| {
        let panel = app.document_view.panel_ctx.directive_panel.as_ref();
        let panel = panel.expect("still open");
        (panel.color_picker, panel.fill_picker)
    };
    send(&mut app, DirectivePanelMsg::ColorPaletteToggled);
    send(&mut app, DirectivePanelMsg::FillPaletteToggled);
    assert_eq!(pickers(&app), (None, Some(false)), "one popover at a time");
    send(&mut app, DirectivePanelMsg::ColorPickerCancelled);
    assert_eq!(pickers(&app), (None, None));

    let task = app.update(Message::File(FileMsg::Save));
    for message in run(task) {
        let _ = app.update(message);
    }
    let written = recorder.0.lock().unwrap().last().cloned();
    let written = written.expect("Save wrote the sheet");
    let header = format!("format = \"{SNXSCH_FORMAT_SCH_LOOKS}\"");
    assert!(written.starts_with(&header), "{written}");
    let back = SnxSchematic::parse(&written).expect("reopens").sheet;
    let kept = (back.directives.iter())
        .find(|d| d.uuid() == BLANKET)
        .expect("kept");
    assert_eq!(kept.color(), Some(teal()));
    assert_eq!(kept.region_fill(), Some(teal()));
}

/// #4423 review: picking Dashed, the style an unset blanket draws, stores
/// none, so a sheet set to Solid and back saves under its older token.
#[test]
fn picking_dashed_again_returns_the_blanket_to_the_older_token() {
    use signex_types::format::snxsch_token;
    use signex_types::net_class::NetLineStyle;
    let (mut app, path, recorder) = app_on(sheet_with_blanket());
    let solid = DirectivePanelMsg::LineStylePicked(BLANKET, NetLineStyle::Solid);
    send(&mut app, solid);
    assert_eq!(
        directive(&app, &path, BLANKET).region_line_style(),
        NetLineStyle::Solid
    );
    let dashed = DirectivePanelMsg::LineStylePicked(BLANKET, NetLineStyle::Dashed);
    send(&mut app, dashed);
    let SchDirective::Blanket { line_style, .. } = directive(&app, &path, BLANKET) else {
        panic!("still a blanket");
    };
    assert_eq!(line_style, None, "Dashed is stored as unset");

    let task = app.update(Message::File(FileMsg::Save));
    for message in run(task) {
        let _ = app.update(message);
    }
    let written = recorder.0.lock().unwrap().last().cloned();
    let written = written.expect("Save wrote the sheet");
    let older = snxsch_token(&sheet_with_blanket());
    let header = format!("format = \"{older}\"");
    assert!(written.starts_with(&header), "{written}");
}
