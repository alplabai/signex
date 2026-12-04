//! #2420 — the Blanket, Compile Mask and Differential Pair tools place real
//! directives: selectable at their edge (a click inside a region still
//! reaches what it covers), deletable, and each placement one undo step.

use signex_app::active_bar::{ActiveBarAction, ActiveBarMsg};
use signex_app::app::{EditMsg, Message, Signex, TabInfo, TabKind, Tool};
use signex_app::canvas::CanvasEvent;
use signex_types::schematic::{SchematicSheet, SelectedKind};
use std::path::PathBuf;

fn app_with_empty_sheet() -> Signex {
    let path = PathBuf::from("directives.snxsch");
    let sheet = SchematicSheet {
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _initial_task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = false;
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.tabs.push(TabInfo {
        title: "directives".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app
}

fn doc(app: &Signex) -> &SchematicSheet {
    app.document_state
        .engines
        .values()
        .next()
        .expect("engine")
        .document()
}

fn click(app: &mut Signex, x: f64, y: f64) {
    let _ = app.update(Message::CanvasEvent(CanvasEvent::Clicked {
        world_x: x,
        world_y: y,
    }));
}

fn arm(app: &mut Signex, action: ActiveBarAction) {
    let _ = app.update(Message::ActiveBar(ActiveBarMsg::Action(action)));
}

fn select_tool(app: &mut Signex) {
    let _ = app.update(Message::Tool(signex_app::toolbar::ToolMessage::SelectTool(
        Tool::Select,
    )));
}

fn selected_directive(app: &Signex) -> bool {
    app.interaction_state
        .active_canvas()
        .selected
        .iter()
        .any(|i| i.kind == SelectedKind::Directive)
}

#[test]
fn a_blanket_is_picked_at_its_edge_not_inside_and_deletes() {
    let mut app = app_with_empty_sheet();
    arm(&mut app, ActiveBarAction::PlaceBlanket);
    assert_eq!(app.interaction_state.current_tool, Tool::Blanket);
    click(&mut app, 10.0, 10.0);
    click(&mut app, 50.0, 40.0);
    assert_eq!(doc(&app).directives.len(), 1);

    select_tool(&mut app);
    click(&mut app, 30.0, 25.0);
    assert!(
        !selected_directive(&app),
        "a click inside the region reaches what it covers"
    );
    click(&mut app, 30.0, 10.0);
    assert!(selected_directive(&app), "a click on the edge picks it");

    let _ = app.update(Message::Edit(EditMsg::DeleteSelected));
    assert!(doc(&app).directives.is_empty());
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(doc(&app).directives.len(), 1);
}

#[test]
fn a_compile_mask_and_a_diff_pair_are_placed_and_undone_one_step_each() {
    let mut app = app_with_empty_sheet();
    arm(&mut app, ActiveBarAction::PlaceCompileMask);
    click(&mut app, 10.0, 10.0);
    click(&mut app, 20.0, 20.0);
    arm(&mut app, ActiveBarAction::PlaceDiffPair);
    assert_eq!(app.interaction_state.current_tool, Tool::DiffPair);
    click(&mut app, 30.0, 30.0);
    assert_eq!(doc(&app).directives.len(), 2);

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(doc(&app).directives.len(), 1);
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(doc(&app).directives.is_empty());
}

#[test]
fn a_diff_pair_mark_is_selectable() {
    let mut app = app_with_empty_sheet();
    arm(&mut app, ActiveBarAction::PlaceDiffPair);
    click(&mut app, 30.0, 30.0);
    select_tool(&mut app);
    click(&mut app, 30.0, 30.0);
    assert!(selected_directive(&app));
}

/// #1489: a sheet with one wire from (0, 0) to (20, 0).
fn app_with_wire() -> Signex {
    let mut app = app_with_empty_sheet();
    let path = PathBuf::from("directives.snxsch");
    let mut sheet = doc(&app).clone();
    sheet.wires.push(signex_types::schematic::Wire {
        uuid: uuid::Uuid::from_u128(5),
        start: signex_types::schematic::Point::new(0.0, 0.0),
        end: signex_types::schematic::Point::new(20.0, 0.0),
        ..Default::default()
    });
    app.document_state
        .engines
        .insert(path, signex_engine::Engine::new(sheet).expect("engine"));
    app
}

fn net_parameters_rules(app: &Signex) -> Option<signex_types::schematic::NetRules> {
    doc(app).directives.iter().find_map(|d| match d {
        signex_types::schematic::SchDirective::NetParameters { rules, .. } => Some(rules.clone()),
        _ => None,
    })
}

#[test]
fn net_parameters_go_on_a_wire_and_are_refused_off_one() {
    let mut app = app_with_wire();
    arm(&mut app, ActiveBarAction::PlaceParameterSet);
    assert_eq!(app.interaction_state.current_tool, Tool::NetParameters);
    click(&mut app, 60.0, 60.0);
    assert!(doc(&app).directives.is_empty(), "nothing off a wire");
    assert!(doc(&app).labels.is_empty(), "never a net label (#1248)");
    click(&mut app, 10.0, 0.0);
    assert_eq!(doc(&app).directives.len(), 1);
    assert!(net_parameters_rules(&app).is_some());
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(doc(&app).directives.is_empty(), "one undo step");
}

#[test]
fn a_typed_rule_is_one_undo_step_and_a_checkbox_another() {
    use signex_app::dock::DockMessage;
    use signex_app::panels::{DirectivePanelMsg, NetParametersEdit, NetRule, PanelMsg};
    let mut app = app_with_wire();
    arm(&mut app, ActiveBarAction::PlaceParameterSet);
    click(&mut app, 10.0, 0.0);
    let id = doc(&app).directives[0].uuid();
    let send = |app: &mut Signex, edit: NetParametersEdit| {
        let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::Directive(
            DirectivePanelMsg::NetParametersEdited(id, edit),
        ))));
    };
    for typed in ["0", "0.", "0.8"] {
        send(
            &mut app,
            NetParametersEdit::Rule(NetRule::Width, typed.to_string()),
        );
    }
    send(&mut app, NetParametersEdit::ShowOnFlag(true));
    assert_eq!(net_parameters_rules(&app).unwrap().width_mm, Some(0.8));

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(
        net_parameters_rules(&app).unwrap().width_mm,
        Some(0.8),
        "the checkbox was its own step"
    );
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(
        net_parameters_rules(&app).unwrap().width_mm,
        None,
        "the typing run was one step"
    );
    assert_eq!(
        doc(&app).directives.len(),
        1,
        "the placement is still there"
    );
}

/// #3482: a sheet with the wire of `app_with_wire` named VCC and a power
/// port VCC on its start; the port is selected. Returns the port's id.
fn app_with_selected_vcc_port() -> (Signex, uuid::Uuid) {
    use signex_types::schematic::{Label, LabelType, Point, SelectedItem, Symbol};
    let mut app = app_with_wire();
    let path = PathBuf::from("directives.snxsch");
    let mut sheet = doc(&app).clone();
    sheet
        .labels
        .push(Label::new("VCC", Point::new(0.0, 0.0), LabelType::Net));
    let port = Symbol {
        uuid: uuid::Uuid::from_u128(77),
        lib_id: "power:VCC".into(),
        reference: "#PWR01".into(),
        value: "VCC".into(),
        position: Point::new(0.0, 0.0),
        unit: 1,
        is_power: true,
        ..Default::default()
    };
    let id = port.uuid;
    sheet.symbols.push(port);
    app.document_state
        .engines
        .insert(path, signex_engine::Engine::new(sheet).expect("engine"));
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(id, SelectedKind::Symbol)];
    (app, id)
}

fn port_event(app: &mut Signex, event: signex_app::panels::PortNetParamsMsg) {
    use signex_app::dock::DockMessage;
    use signex_app::panels::PanelMsg;
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PortNetParams(
        event,
    ))));
}

#[test]
fn a_power_ports_add_menu_places_a_directive_on_its_net_in_one_undo_step() {
    use signex_app::panels::{NetParamsTab, PortNetParamsMsg};
    let (mut app, port) = app_with_selected_vcc_port();

    port_event(&mut app, PortNetParamsMsg::TabPicked(NetParamsTab::Rules));
    port_event(&mut app, PortNetParamsMsg::AddMenuToggled);
    let panel = app.document_view.panel_ctx.port_net_params.as_ref();
    let panel = panel.expect("the selected port has a section");
    assert_eq!(panel.tab, NetParamsTab::Rules);
    assert!(panel.add_open);
    assert!(panel.directives.is_empty());

    port_event(&mut app, PortNetParamsMsg::DirectiveAddChosen(port));
    assert_eq!(doc(&app).directives.len(), 1);
    let at = doc(&app).directives[0].anchor();
    assert_eq!((at.x, at.y), (0.0, 0.0), "at the port's connection point");
    let panel = app.document_view.panel_ctx.port_net_params.as_ref();
    let panel = panel.expect("the section follows the edit");
    assert_eq!(panel.directives.len(), 1, "listed on the net");
    assert!(!panel.add_open, "choosing closes the menu");

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(doc(&app).directives.is_empty(), "one undo step");
}

#[test]
fn go_to_directive_selects_the_listed_directive() {
    use signex_app::panels::PortNetParamsMsg;
    let (mut app, port) = app_with_selected_vcc_port();
    port_event(&mut app, PortNetParamsMsg::DirectiveAddChosen(port));
    let directive = doc(&app).directives[0].uuid();
    port_event(&mut app, PortNetParamsMsg::GoToDirectiveClicked(directive));
    let selected = &app.interaction_state.active_canvas().selected;
    assert!(
        selected
            .iter()
            .any(|i| i.uuid == directive && i.kind == SelectedKind::Directive),
        "{selected:?}"
    );
}

fn net_rows(app: &Signex, net: &str) -> Vec<(String, String)> {
    doc(app)
        .net_parameters
        .get(net)
        .into_iter()
        .flatten()
        .map(|p| (p.name.clone(), p.value.clone()))
        .collect()
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

/// #3482: Add, typing a value, renaming and removing a net's parameter are
/// engine commands: a run of typing is one undo step, the rest one each.
#[test]
fn a_nets_parameters_add_edit_rename_and_remove_undo_step_by_step() {
    use signex_app::panels::PortNetParamsMsg as M;
    let (mut app, _port) = app_with_selected_vcc_port();

    port_event(&mut app, M::ParameterAddChosen);
    assert_eq!(net_rows(&app, "VCC"), [pair("Parameter", "")]);
    for typed in ["3", "3.", "3.3"] {
        port_event(
            &mut app,
            M::ParameterValueTyped {
                name: "Parameter".into(),
                value: typed.into(),
            },
        );
    }
    port_event(
        &mut app,
        M::ParameterNameTyped {
            name: "Parameter".into(),
            text: "Voltage".into(),
        },
    );
    port_event(
        &mut app,
        M::ParameterNameSubmitted {
            name: "Parameter".into(),
        },
    );
    assert_eq!(net_rows(&app, "VCC"), [pair("Voltage", "3.3")]);
    let panel = app.document_view.panel_ctx.port_net_params.as_ref();
    let panel = panel.expect("the section follows the edits");
    assert_eq!(panel.parameters.len(), 1);
    assert!(panel.parameters[0].here);

    port_event(
        &mut app,
        M::ParameterRemoveClicked {
            net: "VCC".into(),
            name: "Voltage".into(),
        },
    );
    assert!(net_rows(&app, "VCC").is_empty());

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(
        net_rows(&app, "VCC"),
        [pair("Voltage", "3.3")],
        "the remove"
    );
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(
        net_rows(&app, "VCC"),
        [pair("Parameter", "3.3")],
        "the rename"
    );
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(
        net_rows(&app, "VCC"),
        [pair("Parameter", "")],
        "the typing run"
    );
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(net_rows(&app, "VCC").is_empty(), "the add");
}

/// #3482: a net label and a wire of the net show the same section as the
/// power port, and read the same list.
#[test]
fn a_label_and_a_wire_of_the_net_show_its_parameters() {
    use signex_app::panels::PortNetParamsMsg as M;
    use signex_types::schematic::SelectedItem;
    let (mut app, _port) = app_with_selected_vcc_port();
    port_event(&mut app, M::ParameterAddChosen);

    let label = doc(&app).labels[0].uuid;
    let wire = doc(&app).wires[0].uuid;
    for (id, kind) in [(label, SelectedKind::Label), (wire, SelectedKind::Wire)] {
        app.interaction_state.active_canvas_mut().selected = vec![SelectedItem::new(id, kind)];
        port_event(&mut app, M::AddMenuToggled);
        let panel = app.document_view.panel_ctx.port_net_params.as_ref();
        let panel = panel.unwrap_or_else(|| panic!("a section for {kind:?}"));
        assert_eq!((panel.owner, panel.net.as_str()), (id, "VCC"), "{kind:?}");
        assert_eq!(panel.parameters.len(), 1, "{kind:?}");
    }
}

/// #3482: a parameter whose net is not on the sheet stays, is listed as an
/// orphan and is removed only by its Remove button.
#[test]
fn a_parameter_of_a_net_not_on_the_sheet_is_kept_and_listed() {
    use signex_app::panels::PortNetParamsMsg as M;
    let (mut app, _port) = app_with_selected_vcc_port();
    // Park a list on a net the sheet does not have, through the engine.
    let path = PathBuf::from("directives.snxsch");
    let engine = app.document_state.engines.get_mut(&path).expect("engine");
    engine
        .execute(signex_engine::Command::AddNetParameter {
            net: "OLDNET".into(),
            name: "Voltage".into(),
            value: "1.8 V".into(),
        })
        .expect("add");
    port_event(
        &mut app,
        M::TabPicked(signex_app::panels::NetParamsTab::All),
    );
    let orphans = &app.document_view.panel_ctx.orphan_net_parameters;
    assert_eq!(orphans.len(), 1);
    assert_eq!(orphans[0].net, "OLDNET");

    port_event(
        &mut app,
        M::ParameterRemoveClicked {
            net: "OLDNET".into(),
            name: "Voltage".into(),
        },
    );
    assert!(net_rows(&app, "OLDNET").is_empty());
    assert!(app.document_view.panel_ctx.orphan_net_parameters.is_empty());
}
