//! #1269 - View ▸ Net Inspector (Tools before #2416) opens a panel that lists every net of the
//! active project from the stitched net index, filterable, each expandable
//! to its members; a member click goes to it.
//!
//! The project of `net_nav`: `a.snxsch` and `b.snxsch`, each a wire with the
//! global label `VCC`, both open with `a` focused.

use signex_app::app::command_palette::{CommandAction, build_catalog};
use signex_app::app::{CommandPaletteMsg, Message, Signex, UiMsg};
use signex_app::dock::DockMessage;
use signex_app::keymap::ShortcutTrigger;
use signex_app::panels::net_inspector::{NetListStatus, NetMemberRowKind};
use signex_app::panels::{NetInspectorMsg, PanelKind, PanelMsg};
use signex_types::schematic::{SelectedItem, SelectedKind};
use tempfile::TempDir;

use signex_app::task_driver::TaskDriver;

use crate::net_nav::flows::open_project;

const COMMAND: &str = "open_net_inspector";

/// `settle_support::settle`, except the dock layout save is dropped: opening
/// a panel would otherwise write the layout into the test run's shared config
/// folder, and the next `Signex::new()` in this process would start with the
/// panel open. `settle_support` feeds every message back and has no way to
/// skip one, so this thin wrapper runs the same `TaskDriver` one level at a
/// time.
fn settle(app: &mut Signex, message: Message) {
    let task = app.update(message);
    settle_task(app, task);
}

fn settle_task(app: &mut Signex, task: iced::Task<Message>) {
    let mut driver = TaskDriver::new();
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

fn inspector(app: &mut Signex, msg: NetInspectorMsg) {
    settle(
        app,
        Message::Dock(DockMessage::Panel(PanelMsg::NetInspector(msg))),
    );
}

/// The panel is open and lists the project's one net.
fn assert_listed(app: &Signex) {
    assert!(
        app.document_view
            .dock
            .locate(PanelKind::NetInspector)
            .is_some(),
        "panel open"
    );
    let view = &app.document_view.panel_ctx.net_inspector;
    assert_eq!(view.status, NetListStatus::Ready);
    assert_eq!(view.total, 1, "VCC is the project's one net");
    assert_eq!(view.nets[0].name, "VCC");
}

#[test]
fn the_menu_row_opens_the_panel_and_lists_the_projects_nets() {
    let tmp = TempDir::new().unwrap();
    let (mut app, _a, _b) = open_project(tmp.path());
    settle(&mut app, crate::menu_support::menu_row(COMMAND));
    assert_listed(&app);
    let vcc = &app.document_view.panel_ctx.net_inspector.nets[0];
    assert_eq!(vcc.pins, 0, "two labels, no component pin");
    assert!(!vcc.expanded && vcc.members.is_empty());
}

#[test]
fn a_net_expands_to_its_members_on_every_sheet_and_the_filter_narrows_the_list() {
    let tmp = TempDir::new().unwrap();
    let (mut app, _a, _b) = open_project(tmp.path());
    settle(&mut app, crate::menu_support::menu_row(COMMAND));
    inspector(&mut app, NetInspectorMsg::NetToggled("VCC".into()));

    let vcc = &app.document_view.panel_ctx.net_inspector.nets[0];
    assert!(vcc.expanded);
    let mut sheets: Vec<&str> = vcc.members.iter().map(|m| m.sheet.as_str()).collect();
    sheets.sort_unstable();
    assert_eq!(sheets.len(), 2, "one label per sheet: {sheets:?}");
    assert!(
        sheets[0].contains('a') && sheets[1].contains('b'),
        "{sheets:?}"
    );
    assert!(
        vcc.members
            .iter()
            .all(|m| m.kind == NetMemberRowKind::Label && m.text == "VCC")
    );

    inspector(&mut app, NetInspectorMsg::FilterChanged("gnd".into()));
    let view = &app.document_view.panel_ctx.net_inspector;
    assert!(view.nets.is_empty(), "no net matches");
    assert_eq!(view.total, 1, "the total still counts every net");
    inspector(&mut app, NetInspectorMsg::FilterChanged("vc".into()));
    assert_eq!(app.document_view.panel_ctx.net_inspector.nets.len(), 1);
}

#[test]
fn clicking_a_member_on_another_sheet_goes_there_and_highlights_the_net() {
    let tmp = TempDir::new().unwrap();
    let (mut app, _a, b) = open_project(tmp.path());
    settle(&mut app, crate::menu_support::menu_row(COMMAND));
    inspector(&mut app, NetInspectorMsg::NetToggled("VCC".into()));
    let on_b = app.document_view.panel_ctx.net_inspector.nets[0]
        .members
        .iter()
        .find(|m| m.sheet.contains('b'))
        .expect("the label on b")
        .clone();

    inspector(
        &mut app,
        NetInspectorMsg::MemberClicked {
            net: "VCC".into(),
            anchor: on_b.anchor.clone(),
        },
    );

    assert_eq!(app.document_state.active_path.as_deref(), Some(b.as_path()));
    assert_eq!(
        app.interaction_state.active_canvas().selected,
        vec![SelectedItem::new(on_b.anchor.id, SelectedKind::Label)]
    );
    let highlight = app.document_view.net_nav.highlight.as_ref();
    assert_eq!(highlight.map(|h| h.name.as_str()), Some("VCC"));
}

#[test]
fn the_palette_lists_and_runs_it() {
    let tmp = TempDir::new().unwrap();
    let (mut app, _a, _b) = open_project(tmp.path());
    let listed = build_catalog(&app)
        .iter()
        .any(|entry| matches!(&entry.action, CommandAction::Command(id) if id.as_str() == COMMAND));
    assert!(listed, "the palette offers the Net Inspector");
    settle(&mut app, Message::CommandPalette(CommandPaletteMsg::Open));
    settle(
        &mut app,
        Message::CommandPalette(CommandPaletteMsg::QueryChanged(
            "Open Net Inspector panel".into(),
        )),
    );
    settle(
        &mut app,
        Message::CommandPalette(CommandPaletteMsg::ExecuteSelected),
    );
    assert_listed(&app);
}

#[test]
fn a_user_key_binding_runs_it() {
    let tmp = TempDir::new().unwrap();
    let (mut app, _a, _b) = open_project(tmp.path());
    crate::assign_footprints::bind(&mut app, COMMAND, "Ctrl+Alt+Shift+F10");
    let ShortcutTrigger::KeySequence(mut strokes) =
        ShortcutTrigger::parse("Ctrl+Alt+Shift+F10").unwrap()
    else {
        panic!("a key");
    };
    let task = app.update(Message::Ui(UiMsg::KeymapStroke {
        window: None,
        stroke: strokes.remove(0),
    }));
    settle_task(&mut app, task);
    assert_listed(&app);
}

#[test]
fn a_loose_sheet_has_no_project_nets() {
    let (mut app, _boot) = Signex::new();
    settle(&mut app, crate::menu_support::menu_row(COMMAND));
    assert!(
        app.document_view
            .dock
            .locate(PanelKind::NetInspector)
            .is_some()
    );
    assert_eq!(
        app.document_view.panel_ctx.net_inspector.status,
        NetListStatus::NoProject
    );
}

/// Open the panel, expand VCC and return its member on sheet `b`.
fn member_on_b(app: &mut Signex) -> signex_app::panels::net_inspector::NetMemberRow {
    settle(app, crate::menu_support::menu_row(COMMAND));
    inspector(app, NetInspectorMsg::NetToggled("VCC".into()));
    app.document_view.panel_ctx.net_inspector.nets[0]
        .members
        .iter()
        .find(|m| m.sheet.contains('b'))
        .expect("the label on b")
        .clone()
}

/// A click on a member whose sheet is not open opens it (`go_to_member`
/// reads it on a worker) and selects the member there.
#[test]
fn clicking_a_member_on_a_closed_sheet_opens_it() {
    let tmp = TempDir::new().unwrap();
    let (mut app, _a, b) = open_project(tmp.path());
    let window = app.ui_state.main_window_id.expect("window");
    let b_tab = app
        .document_state
        .tabs
        .iter()
        .position(|t| t.path == b)
        .expect("b's tab");
    settle(
        &mut app,
        Message::Tab {
            window_id: window,
            msg: signex_app::tab_bar::TabMessage::CloseClicked(b_tab),
        },
    );
    assert!(!app.document_state.engines.contains_key(&b), "b is closed");

    let on_b = member_on_b(&mut app);
    inspector(
        &mut app,
        NetInspectorMsg::MemberClicked {
            net: "VCC".into(),
            anchor: on_b.anchor.clone(),
        },
    );

    assert_eq!(app.document_state.active_path.as_deref(), Some(b.as_path()));
    assert_eq!(
        app.interaction_state.active_canvas().selected,
        vec![SelectedItem::new(on_b.anchor.id, SelectedKind::Label)]
    );
}

/// A member that is no longer on the net is said in Messages, and nothing
/// moves or lights up.
#[test]
fn a_member_that_left_its_net_is_said_and_nothing_moves() {
    let _ = signex_app::diagnostics::init_logging();
    let tmp = TempDir::new().unwrap();
    let (mut app, a, _b) = open_project(tmp.path());
    let mut gone = member_on_b(&mut app).anchor;
    gone.id = uuid::Uuid::from_u128(0xDEAD);
    inspector(
        &mut app,
        NetInspectorMsg::MemberClicked {
            net: "VCC".into(),
            anchor: gone,
        },
    );

    assert_eq!(app.document_state.active_path.as_deref(), Some(a.as_path()));
    assert!(app.document_view.net_nav.highlight.is_none());
    assert!(
        signex_app::diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains("no longer on net 'VCC'")),
        "the Messages line names the net"
    );
}

/// Graphite mockup #58: By Component lists the project's parts from the same net index; an
/// expanded part lists every pin with its net and pin name, an unwired pin
/// on no net. `U1` is put on sheet `a` with pin 1 `VIN` on the `VCC` wire
/// and pin 2 `EN` left open.
#[test]
fn switching_to_by_component_and_expanding_a_part_lists_its_pins() {
    use signex_app::panels::net_inspector::NetInspectorTab;
    use signex_types::schematic::{
        LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, Symbol,
    };

    let tmp = TempDir::new().unwrap();
    let (mut app, a, _b) = open_project(tmp.path());
    let pin = |number: &str, name: &str, y: f64| LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(0.0, y),
            rotation: 0.0,
            length: 0.0,
            name: name.into(),
            number: number.into(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    };
    let engine = app.document_state.engines.get_mut(&a).expect("a is open");
    let mut sheet = engine.document().clone();
    sheet.lib_symbols.insert(
        "Reg:LDO".into(),
        LibSymbol {
            id: "Reg:LDO".into(),
            reference: "U".into(),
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
            pins: vec![pin("1", "VIN", 0.0), pin("2", "EN", 10.0)],
            show_pin_numbers: true,
            show_pin_names: true,
            pin_name_offset: 0.0,
        },
    );
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "Reg:LDO".into(),
        reference: "U1".into(),
        value: "LDO".into(),
        footprint: "SOT-23".into(),
        position: Point::new(0.0, 0.0),
        ..Default::default()
    });
    engine.set_document(sheet);

    settle(&mut app, crate::menu_support::menu_row(COMMAND));
    inspector(
        &mut app,
        NetInspectorMsg::TabSelected(NetInspectorTab::ByComponent),
    );
    inspector(&mut app, NetInspectorMsg::ComponentToggled("U1".into()));

    let view = &app.document_view.panel_ctx.net_inspector;
    assert_eq!(view.tab, NetInspectorTab::ByComponent);
    assert_eq!(view.component_total, 1);
    let u1 = &view.components[0];
    assert_eq!(
        (
            u1.designator.as_str(),
            u1.value.as_str(),
            u1.footprint.as_str(),
            u1.pins
        ),
        ("U1", "LDO", "SOT-23", 2)
    );
    assert!(u1.expanded);
    let pins: Vec<(&str, Option<&str>, &str)> = u1
        .pin_rows
        .iter()
        .map(|p| (p.pin.as_str(), p.net.as_deref(), p.name.as_str()))
        .collect();
    assert_eq!(pins, [("1", Some("VCC"), "VIN"), ("2", None, "EN")]);
}
