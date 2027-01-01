//! What a canvas click places, per tool (#1930): pinned before the placement
//! commits moved out of `handle_canvas_clicked`, and the reference the
//! plain-value `place_*_at` methods are compared against.

use signex_types::schematic::{
    FillType, HAlign, LabelType, Point, SCHEMATIC_PT_TO_MM, SCHEMATIC_TEXT_MM, SchDrawing,
    SchematicSheet, VAlign,
};

use super::super::super::*;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;
use crate::panels::{PrePlacementData, PrePlacementKind};

/// An off-grid click; it snaps to grid point (8, 16).
const OFF_GRID: (f64, f64) = (10.3, 20.2);

/// Grid point (`i`, `j`) of the 1.27 mm grid, as the snap computes it.
pub(crate) fn grid(i: f64, j: f64) -> Point {
    let g = crate::canvas::grid::pitch_mm_exact(1.27);
    Point::new(i * g, j * g)
}

/// An empty grid-snapping sheet with `tool` armed.
pub(crate) fn app_with_tool(tool: Tool) -> Signex {
    let path = std::path::PathBuf::from("placement.snxsch");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 1.27;
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(SchematicSheet::default()).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "placement".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app.interaction_state.current_tool = tool;
    app
}

pub(crate) fn click(app: &mut Signex, (x, y): (f64, f64)) {
    let _task = app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::Clicked {
        world_x: x,
        world_y: y,
    }));
}

pub(crate) fn doc(app: &Signex) -> &SchematicSheet {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
}

/// The sheet as a value with every uuid removed, so placements made in two
/// apps compare equal when they placed the same things.
pub(crate) fn sheet_shape(app: &Signex) -> serde_json::Value {
    shape_of(doc(app))
}

/// [`sheet_shape`] of a sheet held outside an app.
pub(crate) fn shape_of(sheet: &SchematicSheet) -> serde_json::Value {
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                map.retain(|key, _| !key.ends_with("uuid") && !key.ends_with("uuids"));
                map.values_mut().for_each(strip);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(sheet).expect("sheet serialises");
    strip(&mut value);
    value
}

/// Two apps set up by `setup`: one placed by a click at `OFF_GRID`, the other
/// by `place` with the snapped point. Their sheets must match.
fn assert_method_matches_click(
    tool: Tool,
    setup: impl Fn(&mut Signex),
    place: impl FnOnce(&mut Signex, Point),
) {
    assert_method_matches_clicks(tool, &[OFF_GRID], setup, place);
}

/// [`assert_method_matches_click`] for a placement made by several clicks.
fn assert_method_matches_clicks(
    tool: Tool,
    clicks: &[(f64, f64)],
    setup: impl Fn(&mut Signex),
    place: impl FnOnce(&mut Signex, Point),
) {
    let mut clicked = app_with_tool(tool);
    setup(&mut clicked);
    for at in clicks {
        click(&mut clicked, *at);
    }
    let mut direct = app_with_tool(tool);
    setup(&mut direct);
    place(&mut direct, on_grid());
    assert_ne!(
        sheet_shape(&direct),
        sheet_shape(&app_with_tool(tool)),
        "placed nothing"
    );
    assert_eq!(sheet_shape(&direct), sheet_shape(&clicked));
}

fn on_grid() -> Point {
    grid(8.0, 16.0)
}

fn form(kind: PrePlacementKind, text: &str) -> PrePlacementData {
    PrePlacementData::new("tool".into(), kind, text.into(), 0.0, 0.0)
}

#[test]
fn a_label_click_places_a_net_label_with_the_defaults() {
    let mut app = app_with_tool(Tool::Label);
    click(&mut app, OFF_GRID);
    let label = &doc(&app).labels[0];
    assert_eq!(label.label_type, LabelType::Net);
    assert_eq!(label.text, "NET");
    assert_eq!(label.position, on_grid());
    assert_eq!(label.rotation, 0.0);
    assert_eq!(label.font_size, SCHEMATIC_TEXT_MM);
    assert_eq!(
        (label.justify, label.justify_v),
        (HAlign::Left, VAlign::Bottom)
    );
}

#[test]
fn a_pending_port_kind_picks_the_label_type_and_its_default_text() {
    for (kind, shape, text) in [
        (LabelType::Global, "input", "PORT"),
        (LabelType::Hierarchical, "output", "SHEET"),
        (LabelType::Net, "", "NET"),
    ] {
        let mut app = app_with_tool(Tool::Label);
        app.interaction_state.pending_port = Some((kind, shape.to_string()));
        click(&mut app, OFF_GRID);
        let label = &doc(&app).labels[0];
        assert_eq!((label.label_type, label.shape.as_str()), (kind, shape));
        assert_eq!(label.text, text);
    }
}

#[test]
fn the_pre_placement_form_sets_text_rotation_size_and_justification() {
    let mut app = app_with_tool(Tool::Label);
    let mut pre = form(PrePlacementKind::NetLabel, " D0 ");
    pre.rotation = 90.0;
    pre.font_size_pt = 12;
    pre.justify_h = HAlign::Right;
    pre.justify_v = VAlign::Top;
    app.document_view.panel_ctx.pre_placement = Some(pre);
    click(&mut app, OFF_GRID);
    let label = &doc(&app).labels[0];
    assert_eq!(label.text, "D0");
    assert_eq!(label.rotation, 90.0);
    assert_eq!(label.font_size, 12.0 * SCHEMATIC_PT_TO_MM);
    assert_eq!(
        (label.justify, label.justify_v),
        (HAlign::Right, VAlign::Top)
    );
    // The repeat bookkeeping steps the form's text for the next click.
    let next = app.document_view.panel_ctx.pre_placement.as_ref().unwrap();
    assert_eq!(next.label_text, "D1");
}

#[test]
fn a_text_click_places_the_form_text_and_returns_to_select() {
    let mut app = app_with_tool(Tool::Text);
    app.document_view.panel_ctx.pre_placement = Some(form(PrePlacementKind::TextNote, "Note"));
    click(&mut app, OFF_GRID);
    let note = &doc(&app).text_notes[0];
    assert_eq!((note.text.as_str(), note.position), ("Note", on_grid()));
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
}

#[test]
fn a_power_click_places_the_pending_power_port() {
    let mut app = app_with_tool(Tool::Component);
    app.interaction_state.pending_power = Some(("GND".into(), "power:GND".into()));
    click(&mut app, OFF_GRID);
    let symbol = doc(&app)
        .symbols
        .iter()
        .find(|s| s.is_power)
        .expect("a power port");
    assert_eq!(
        (symbol.value.as_str(), symbol.lib_id.as_str()),
        ("GND", "power:GND")
    );
    assert_eq!(symbol.position, on_grid());
}

#[test]
fn point_tools_place_at_the_snapped_click() {
    let mut app = app_with_tool(Tool::NoConnect);
    click(&mut app, OFF_GRID);
    assert_eq!(doc(&app).no_connects[0].position, on_grid());

    let mut app = app_with_tool(Tool::Junction);
    click(&mut app, OFF_GRID);
    click(&mut app, OFF_GRID);
    assert_eq!(
        doc(&app).junctions.len(),
        1,
        "a second dot on the point is not stacked"
    );
    assert_eq!(doc(&app).junctions[0].position, on_grid());

    let mut app = app_with_tool(Tool::NoErcDirective);
    click(&mut app, OFF_GRID);
    assert_eq!(doc(&app).no_erc_directives[0].position, on_grid());
}

#[test]
fn wire_and_bus_tools_place_a_segment_on_the_second_click() {
    let mut app = app_with_tool(Tool::Wire);
    click(&mut app, OFF_GRID);
    click(&mut app, (30.4, 20.2));
    let wire = &doc(&app).wires[0];
    assert_eq!((wire.start, wire.end), (on_grid(), grid(24.0, 16.0)));

    let mut app = app_with_tool(Tool::Bus);
    click(&mut app, OFF_GRID);
    click(&mut app, (30.4, 20.2));
    let bus = &doc(&app).buses[0];
    assert_eq!((bus.start, bus.end), (on_grid(), grid(24.0, 16.0)));

    let mut app = app_with_tool(Tool::BusEntry);
    click(&mut app, OFF_GRID);
    let entry = &doc(&app).bus_entries[0];
    assert_eq!(entry.position, on_grid());
    assert_eq!(entry.size, app.interaction_state.bus_entry_size);
}

#[test]
fn shape_tools_place_a_drawing_with_the_form_width() {
    let mut app = app_with_tool(Tool::Line);
    click(&mut app, OFF_GRID);
    click(&mut app, (30.4, 20.2));
    match &doc(&app).drawings[0] {
        SchDrawing::Line {
            start, end, width, ..
        } => {
            // No form width: the project's shape default (#2026).
            let default_width = app
                .document_state
                .active_schematic_defaults()
                .shape_stroke_mm(0.0);
            assert_eq!(
                (*start, *end, *width),
                (on_grid(), grid(24.0, 16.0), default_width)
            );
        }
        other => panic!("{other:?}"),
    }

    let mut app = app_with_tool(Tool::Rectangle);
    let mut pre = form(PrePlacementKind::Rectangle, "");
    pre.shape_width_mm = 0.4;
    pre.shape_fill = FillType::Outline;
    app.document_view.panel_ctx.pre_placement = Some(pre);
    click(&mut app, OFF_GRID);
    click(&mut app, (30.4, 30.4));
    match &doc(&app).drawings[0] {
        SchDrawing::Rect {
            start,
            end,
            width,
            fill,
            ..
        } => {
            assert_eq!((*start, *end), (on_grid(), grid(24.0, 24.0)));
            assert_eq!((*width, *fill), (0.4, FillType::Outline));
        }
        other => panic!("{other:?}"),
    }

    let mut app = app_with_tool(Tool::Circle);
    click(&mut app, OFF_GRID);
    click(&mut app, (15.2, 20.2));
    match &doc(&app).drawings[0] {
        SchDrawing::Circle { center, radius, .. } => {
            assert_eq!(*center, on_grid());
            assert!((radius - grid(4.0, 0.0).x).abs() < 1e-9, "{radius}");
        }
        other => panic!("{other:?}"),
    }

    let mut app = app_with_tool(Tool::Arc);
    for at in [OFF_GRID, (15.2, 25.3), (20.3, 20.2)] {
        click(&mut app, at);
    }
    match &doc(&app).drawings[0] {
        SchDrawing::Arc {
            start, mid, end, ..
        } => {
            assert_eq!(*start, on_grid());
            assert_eq!(*mid, grid(12.0, 20.0));
            assert_eq!(*end, grid(16.0, 16.0));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn place_label_at_matches_a_label_click() {
    let setup = |app: &mut Signex| {
        app.interaction_state.pending_port = Some((LabelType::Global, "input".into()));
        let mut pre = form(PrePlacementKind::GlobalPort, "CLK");
        pre.rotation = 180.0;
        app.document_view.panel_ctx.pre_placement = Some(pre);
    };
    assert_method_matches_click(Tool::Label, setup, |app, at| {
        let spec = app.label_spec_from_form();
        assert!(app.place_label_at(at, spec));
    });
}

#[test]
fn place_text_at_matches_a_text_click() {
    let setup = |app: &mut Signex| {
        app.document_view.panel_ctx.pre_placement = Some(form(PrePlacementKind::TextNote, "Note"));
    };
    assert_method_matches_click(Tool::Text, setup, |app, at| {
        place_from_operands(app, "place_text", at, &["text=Note"]);
    });
}

/// Run the point placement `id` at `at` with `operands`, as a command client
/// does.
fn place_from_operands(app: &mut Signex, id: &str, at: Point, operands: &[&str]) {
    let id = AppCommandId::new(id).expect("a catalog id");
    let at = format!("at={},{}", at.x, at.y);
    let mut given = vec![at.as_str()];
    given.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&id, &given).expect("operands");
    let outcome = app.run_operands_settled(&id, &args).0;
    assert!(matches!(outcome, CommandOutcome::Ran), "{outcome:?}");
}

#[test]
fn place_power_at_matches_a_power_click() {
    let setup = |app: &mut Signex| {
        app.interaction_state.pending_power = Some(("GND".into(), "power:GND".into()));
    };
    assert_method_matches_click(Tool::Component, setup, |app, at| {
        let operands = ["net_name=GND", "lib_id=power:GND"];
        place_from_operands(app, "place_power_symbol", at, &operands);
    });
}

#[test]
fn point_placements_match_their_clicks() {
    let none = |_: &mut Signex| {};
    assert_method_matches_click(Tool::NoConnect, none, |app, at| {
        assert!(app.place_no_connect_at(at));
    });
    assert_method_matches_click(Tool::Junction, none, |app, at| {
        assert!(app.place_junction_at(at));
        assert!(!app.place_junction_at(at), "a second dot is not stacked");
    });
    assert_method_matches_click(Tool::NoErcDirective, none, |app, at| {
        assert!(app.place_no_erc_directive_at(at));
    });
}

#[test]
fn wire_and_bus_placements_match_their_clicks() {
    let none = |_: &mut Signex| {};
    let two = [OFF_GRID, (30.4, 25.3)];
    assert_method_matches_clicks(Tool::Wire, &two, none, |app, at| {
        let mode = app.interaction_state.corner_rule;
        let (end, _) = app.place_wire_at(at, grid(24.0, 20.0), mode);
        assert_eq!(end, grid(24.0, 20.0));
    });
    assert_method_matches_clicks(Tool::Bus, &two, none, |app, at| {
        let mode = app.interaction_state.corner_rule;
        app.place_bus_at(at, grid(24.0, 20.0), mode);
    });
    // A bus half a grid step off the click: both paths snap the entry onto it.
    let with_bus = |app: &mut Signex| {
        let mode = app.interaction_state.corner_rule;
        app.place_bus_at(grid(0.0, 16.5), grid(30.0, 16.5), mode);
    };
    assert_method_matches_click(Tool::BusEntry, with_bus, |app, at| {
        let size = app.interaction_state.bus_entry_size;
        assert!(app.place_bus_entry_at(at, size));
        let entry = &doc(app).bus_entries[0];
        assert_eq!(entry.position.y, grid(0.0, 16.5).y, "snapped onto the bus");
    });
}

#[test]
fn shape_placements_match_their_clicks() {
    let form_shape = |app: &mut Signex| {
        let mut pre = form(PrePlacementKind::Rectangle, "");
        pre.shape_width_mm = 0.4;
        pre.shape_fill = FillType::Outline;
        app.document_view.panel_ctx.pre_placement = Some(pre);
    };
    let second = (30.4, 30.4);
    assert_method_matches_clicks(Tool::Line, &[OFF_GRID, second], form_shape, |app, at| {
        assert!(app.place_line_at(at, grid(24.0, 24.0), 0.4));
    });
    assert_method_matches_clicks(
        Tool::Rectangle,
        &[OFF_GRID, second],
        form_shape,
        |app, at| {
            assert!(app.place_rect_at(at, grid(24.0, 24.0), 0.4, FillType::Outline));
        },
    );
    assert_method_matches_clicks(
        Tool::Circle,
        &[OFF_GRID, (15.2, 20.2)],
        form_shape,
        |app, at| {
            let edge = grid(12.0, 16.0);
            let radius =
                ((edge.x - at.x) * (edge.x - at.x) + (edge.y - at.y) * (edge.y - at.y)).sqrt();
            assert!(app.place_circle_at(at, radius, 0.4, FillType::Outline));
            assert!(
                !app.place_circle_at(at, 0.0, 0.4, FillType::Outline),
                "too small to see"
            );
            assert!(
                !app.place_circle_at(at, f64::NAN, 0.4, FillType::Outline),
                "a NaN radius places nothing"
            );
        },
    );
    let arc = [OFF_GRID, (15.2, 25.3), (20.3, 20.2)];
    assert_method_matches_clicks(Tool::Arc, &arc, form_shape, |app, at| {
        let points = [at, grid(12.0, 20.0), grid(16.0, 16.0)];
        assert!(app.place_arc_at(points, 0.4, FillType::Outline));
    });
}

/// #2026 carried through the extraction: a text or label click on a project
/// sheet takes the project's default text size and font.
#[test]
fn text_and_label_clicks_take_the_project_text_defaults() {
    use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
    use signex_types::project::SchematicDefaultField;
    let dir = std::env::temp_dir().join(format!("signex-1930-def-{}", uuid::Uuid::now_v7()));
    let mut app = app_workspace(&dir.to_string_lossy(), &["root.snxsch"]);
    let sheet = dir.join("root.snxsch");
    open_with(&mut app.document_state, &sheet, SchematicSheet::default());
    app.document_state.active_path = Some(sheet.clone());
    let project_id = app.document_state.projects[0].id;
    for msg in [
        ProjectTabMsg::SchematicDefaultEdited {
            project_id,
            field: SchematicDefaultField::TextSize,
            text: "14".into(),
        },
        ProjectTabMsg::SchematicDefaultFontEdited {
            project_id,
            text: "Roboto".into(),
        },
    ] {
        let _edit = app.update(Message::Project(ProjectMsg::Tab(msg)));
    }
    let size = app
        .document_state
        .active_schematic_defaults()
        .placed_text_mm();
    assert_ne!(size, SCHEMATIC_TEXT_MM, "the project default differs");
    for tool in [Tool::Text, Tool::Label] {
        app.interaction_state.current_tool = tool;
        click(&mut app, OFF_GRID);
    }
    let doc = app.document_state.engines[&sheet].document();
    assert_eq!(doc.text_notes[0].font_size, size);
    assert_eq!(doc.text_notes[0].font_family.as_deref(), Some("Roboto"));
    assert_eq!(doc.labels[0].font_size, size);
    assert_eq!(doc.labels[0].font_family.as_deref(), Some("Roboto"));
}

/// #3482: a font and look set in the form before the click are what the
/// placed label and note carry; an untouched form keeps inheriting.
#[test]
fn a_font_set_before_placing_is_the_placed_texts_font() {
    let styled = |kind| {
        let mut pre = form(kind, "X");
        pre.font = "Roboto".into();
        pre.font_size_pt = 14;
        pre.rotation = 90.0;
        pre.justify_h = HAlign::Right;
        pre.justify_v = VAlign::Top;
        pre
    };
    let size = 14.0 * SCHEMATIC_PT_TO_MM;

    let mut app = app_with_tool(Tool::Label);
    app.document_view.panel_ctx.pre_placement = Some(styled(PrePlacementKind::NetLabel));
    click(&mut app, OFF_GRID);
    let label = &doc(&app).labels[0];
    assert_eq!(label.font_family.as_deref(), Some("Roboto"));
    assert_eq!(label.font_size, size);

    let mut app = app_with_tool(Tool::Text);
    app.document_view.panel_ctx.pre_placement = Some(styled(PrePlacementKind::TextNote));
    click(&mut app, OFF_GRID);
    let note = &doc(&app).text_notes[0];
    assert_eq!(note.font_family.as_deref(), Some("Roboto"));
    assert_eq!(note.font_size, size);
    assert_eq!(note.rotation, 90.0);
    assert_eq!(
        (note.justify_h, note.justify_v),
        (HAlign::Right, VAlign::Top)
    );

    // The form starts on the sheet's default font: placed text stores none.
    for (tool, kind) in [
        (Tool::Label, PrePlacementKind::NetLabel),
        (Tool::Text, PrePlacementKind::TextNote),
    ] {
        let mut app = app_with_tool(tool);
        app.document_view.panel_ctx.pre_placement = Some(form(kind, "X"));
        click(&mut app, OFF_GRID);
        let sheet = doc(&app);
        let family = match tool {
            Tool::Label => sheet.labels[0].font_family.clone(),
            _ => sheet.text_notes[0].font_family.clone(),
        };
        assert_eq!(family, None, "{tool:?}");
    }
}

/// The Tab form's Font row, as the panel sends it.
fn pick_form_font(app: &mut Signex, family: &str) {
    let _task = app.update(Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::SetPrePlacementFont(family.into()),
    )));
}

/// #3482: a font picked in a port's form is the font its name is placed
/// in, for each port kind; a power port names its net with its value.
#[test]
fn a_font_picked_in_the_form_reaches_every_port_kind() {
    let ports = [
        (PrePlacementKind::GlobalPort, LabelType::Global),
        (PrePlacementKind::HierPort, LabelType::Hierarchical),
    ];
    for (kind, label_type) in ports {
        let mut app = app_with_tool(Tool::Label);
        app.interaction_state.pending_port = Some((label_type, "input".into()));
        app.document_view.panel_ctx.pre_placement = Some(form(kind, "P"));
        pick_form_font(&mut app, "Roboto");
        click(&mut app, OFF_GRID);
        let label = &doc(&app).labels[0];
        assert_eq!(label.font_family.as_deref(), Some("Roboto"), "{kind:?}");
    }

    let mut app = app_with_tool(Tool::Component);
    app.interaction_state.pending_power = Some(("GND".into(), "power:GND".into()));
    app.document_view.panel_ctx.pre_placement = Some(form(PrePlacementKind::PowerPort, "GND"));
    pick_form_font(&mut app, "Roboto");
    click(&mut app, OFF_GRID);
    let port = doc(&app)
        .symbols
        .iter()
        .find(|s| s.is_power)
        .expect("a power port");
    let name = port.val_text.as_ref().expect("the port's net name");
    assert_eq!(name.font_family.as_deref(), Some("Roboto"));
}

/// A part on the cursor of the sheet `app` edits, its designator and value
/// in `family`, armed as a library pick arms it.
fn arm_part_in(app: &mut Signex, family: Option<&str>) {
    let text = |dy: f64| signex_types::schematic::TextProp {
        position: Point::new(0.0, dy),
        rotation: 0.0,
        font_size: SCHEMATIC_TEXT_MM,
        font_family: family.map(str::to_string),
        style: Default::default(),
        justify_h: HAlign::Center,
        justify_v: VAlign::default(),
        hidden: false,
    };
    let part = signex_types::schematic::Symbol {
        lib_id: "lib:r".into(),
        reference: "R?".into(),
        value: "10k".into(),
        unit: 1,
        ref_text: Some(text(-2.54)),
        val_text: Some(text(2.54)),
        ..Default::default()
    };
    let fragment = SchematicSheet {
        symbols: vec![part],
        ..SchematicSheet::default()
    };
    let path = app.document_state.active_path.clone().expect("a sheet");
    app.arm_placement_session(
        signex_engine::PlacementPayload::new(fragment),
        &path,
        crate::app::state::PlacementKind::Part { prefix: "R".into() },
    );
}

/// The fonts of the placed part's designator and value.
fn part_fonts(app: &Signex) -> [Option<String>; 2] {
    let part = &doc(app).symbols[0];
    [&part.ref_text, &part.val_text].map(|t| t.as_ref().and_then(|t| t.font_family.clone()))
}

/// #3482: a font picked in a part's Tab form is the font its designator
/// and value are placed in; a form left on the default keeps the part's own.
#[test]
fn a_font_picked_in_the_form_reaches_a_part() {
    let mut app = app_with_tool(Tool::Select);
    arm_part_in(&mut app, None);
    app.document_view.panel_ctx.pre_placement = Some(form(PrePlacementKind::Component, "10k"));
    pick_form_font(&mut app, "Roboto");
    click(&mut app, OFF_GRID);
    let roboto = Some("Roboto".to_string());
    assert_eq!(part_fonts(&app), [roboto.clone(), roboto]);

    let mut app = app_with_tool(Tool::Select);
    arm_part_in(&mut app, Some("Inter"));
    app.document_view.panel_ctx.pre_placement = Some(form(PrePlacementKind::Component, "10k"));
    click(&mut app, OFF_GRID);
    let inter = Some("Inter".to_string());
    assert_eq!(part_fonts(&app), [inter.clone(), inter]);
}

/// #4435: a placed part whose library body text names a font this machine
/// lacks raises the missing-font notice when it lands, not at the next open
/// or scan. The part's designator and value keep the default font.
#[test]
fn a_placed_part_in_a_missing_font_is_said_at_once() {
    use signex_types::schematic::{Graphic, LibGraphic, LibSymbol};
    const GHOST: &str = "Ghost Sans 4435";
    crate::fonts::catalog::install(
        crate::fonts::catalog::FontCatalog::from_families::<_, &str>([]),
    );
    let mut app = app_with_tool(Tool::Select);
    let mut body: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "lib:vref" })).expect("lib symbol");
    body.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Text {
            text: "VREF".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            font_size: SCHEMATIC_TEXT_MM,
            bold: false,
            italic: false,
            font_family: Some(GHOST.into()),
            justify_h: HAlign::Left,
            justify_v: VAlign::Bottom,
        },
        authored_fill: None,
    });
    let mut fragment = SchematicSheet {
        symbols: vec![signex_types::schematic::Symbol {
            lib_id: body.id.clone(),
            reference: "U?".into(),
            unit: 1,
            ..Default::default()
        }],
        ..SchematicSheet::default()
    };
    fragment.lib_symbols.insert(body.id.clone(), body);
    let path = app.document_state.active_path.clone().expect("a sheet");
    app.arm_placement_session(
        signex_engine::PlacementPayload::new(fragment),
        &path,
        crate::app::state::PlacementKind::Part { prefix: "U".into() },
    );
    let mark = crate::diagnostics::newest_entry_id();
    click(&mut app, OFF_GRID);
    assert_eq!(part_fonts(&app), [None, None], "no form or field font");
    let placed = doc(&app);
    assert!(
        placed.body_of(&placed.symbols[0]).is_some(),
        "placed with its body"
    );
    let said = (crate::diagnostics::entries_since(mark).entries.into_iter())
        .filter(|entry| entry.message.contains(GHOST))
        .count();
    assert_eq!(said, 1);
}
