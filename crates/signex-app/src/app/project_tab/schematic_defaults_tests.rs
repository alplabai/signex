//! #2026: a project default edited in the Project tab is a project edit (it
//! dirties the `.snxprj`, is saved in it and undoes), and the sheets of the
//! project draw and place with it.

use std::path::PathBuf;

use signex_types::project::SchematicDefaultField;

use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};

/// A project with one open sheet, shown in the main window.
fn app() -> (Signex, PathBuf, iced::window::Id) {
    let dir = std::env::temp_dir().join(format!("signex-prj-def-{}", uuid::Uuid::now_v7()));
    let mut app = app_workspace(&dir.to_string_lossy(), &["root.snxsch"]);
    let sheet = dir.join("root.snxsch");
    let a4 = signex_types::schematic::SchematicSheet {
        paper_size: "A4".into(),
        ..Default::default()
    };
    open_with(&mut app.document_state, &sheet, a4);
    app.open_project_tab(0);
    app.document_state.active_path = Some(sheet.clone());
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    (app, sheet, window)
}

fn edit(app: &mut Signex, field: SchematicDefaultField, text: &str) {
    let project_id = app.document_state.projects[0].id;
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::SchematicDefaultEdited {
            project_id,
            field,
            text: text.to_string(),
        },
    )));
}

fn project_dirty(app: &Signex) -> bool {
    let path = &app.document_state.projects[0].path;
    app.document_state.is_document_dirty(path)
}

#[test]
fn a_default_edit_dirties_saves_and_undoes() {
    let (mut app, _sheet, _window) = app();
    assert!(!project_dirty(&app));
    edit(&mut app, SchematicDefaultField::WireWidth, "0.3");
    assert!(project_dirty(&app));
    let bytes = signex_types::project::encode_project(&app.document_state.projects[0].data)
        .expect("encodes");
    let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(saved["schematic_defaults"]["wire_width_mm"], 0.3);

    let id = app.document_state.projects[0].id;
    assert!(app.step_project_tab_history(id, true));
    assert!(
        app.document_state.projects[0]
            .data
            .schematic_defaults
            .is_empty()
    );
    assert!(!project_dirty(&app), "undo returned to the saved state");
}

#[test]
fn the_sheet_draws_with_the_project_default() {
    let (mut app, _sheet, window) = app();
    assert_eq!(
        app.canvas_view_prefs(window)
            .schematic_defaults
            .wire_width_mm,
        0.254
    );
    edit(&mut app, SchematicDefaultField::WireWidth, "0.3");
    edit(&mut app, SchematicDefaultField::BusWidth, "0.9");
    let defaults = app.canvas_view_prefs(window).schematic_defaults;
    assert_eq!(defaults.wire_width_mm, 0.3);
    assert_eq!(defaults.bus_mm(), 0.9);
    assert_eq!(defaults.symbol_line_width_mm, 0.3, "pins follow the wire");
    // Clicks are hit at the drawn width, on the canvas and in app handlers.
    assert_eq!(
        app.canvas_view_prefs(window).wire_widths().defaults,
        defaults
    );
    assert_eq!(app.active_wire_widths().defaults, defaults);
}

#[test]
fn placement_starts_from_the_project_defaults() {
    let (mut app, _sheet, _window) = app();
    edit(&mut app, SchematicDefaultField::TextSize, "12");
    edit(&mut app, SchematicDefaultField::ShapeStroke, "0.4");
    let project_id = app.document_state.projects[0].id;
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::SchematicDefaultFontEdited {
            project_id,
            text: "Roboto".into(),
        },
    )));
    let pre = app.document_state.new_pre_placement(
        String::new(),
        crate::panels::PrePlacementKind::NetLabel,
        String::new(),
        (0.0, 0.0),
    );
    assert_eq!(pre.font_size_pt, 12);
    assert_eq!(pre.font, "Roboto");
    assert_eq!(
        app.document_state
            .active_schematic_defaults()
            .shape_stroke_mm(0.0),
        0.4
    );
}

fn tab(app: &mut Signex, msg: ProjectTabMsg) {
    let _ = app.update(Message::Project(ProjectMsg::Tab(msg)));
}

#[test]
fn line_style_and_shape_fill_defaults_reach_drawing_and_placement() {
    use signex_types::net_class::NetLineStyle;
    use signex_types::schematic::FillType;
    let (mut app, _sheet, window) = app();
    let project_id = app.document_state.projects[0].id;
    tab(
        &mut app,
        ProjectTabMsg::SchematicDefaultLineStylePicked {
            project_id,
            line: Some(NetLineStyle::Dashed),
        },
    );
    tab(
        &mut app,
        ProjectTabMsg::SchematicDefaultShapeFillPicked {
            project_id,
            fill: Some(FillType::Background),
        },
    );
    assert!(project_dirty(&app));
    let defaults = app.canvas_view_prefs(window).schematic_defaults;
    assert_eq!(defaults.wire_line(None), NetLineStyle::Dashed);
    let pre = app.document_state.new_pre_placement(
        String::new(),
        crate::panels::PrePlacementKind::Other,
        String::new(),
        (0.0, 0.0),
    );
    assert_eq!(pre.shape_fill, FillType::Background);
    assert!(app.step_project_tab_history(project_id, true));
    assert!(app.step_project_tab_history(project_id, true));
    assert!(
        app.document_state.projects[0]
            .data
            .schematic_defaults
            .is_empty()
    );
}

/// #2026: a label and a note placed on a project sheet store the project's
/// default font, as their size follows its default text size.
#[test]
fn placed_text_stores_the_project_font() {
    use crate::app::Tool;
    use crate::toolbar::ToolMessage;
    let (mut app, sheet, _window) = app();
    let project_id = app.document_state.projects[0].id;
    tab(
        &mut app,
        ProjectTabMsg::SchematicDefaultFontEdited {
            project_id,
            text: "Roboto".into(),
        },
    );
    // A size placement holds in whole points: every path rounds it alike.
    edit(&mut app, SchematicDefaultField::TextSize, "10.4");
    for (tool, at) in [(Tool::Label, (20.32, 20.32)), (Tool::Text, (40.64, 40.64))] {
        let _ = app.update(Message::Tool(ToolMessage::SelectTool(tool)));
        let _ = app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::Clicked {
            world_x: at.0,
            world_y: at.1,
        }));
    }
    let doc = app.document_state.engines[&sheet].document();
    assert_eq!(doc.labels.len(), 1, "a label was placed");
    assert_eq!(doc.labels[0].font_family.as_deref(), Some("Roboto"));
    assert_eq!(doc.text_notes.len(), 1, "a note was placed");
    assert_eq!(doc.text_notes[0].font_family.as_deref(), Some("Roboto"));
    let pp_mm = f64::from(
        app.document_state
            .new_pre_placement(
                String::new(),
                crate::panels::PrePlacementKind::NetLabel,
                String::new(),
                (0.0, 0.0),
            )
            .font_size_pt,
    ) * signex_types::schematic::SCHEMATIC_PT_TO_MM;
    assert_eq!(doc.labels[0].font_size, pp_mm, "label size = form size");
    assert_eq!(doc.text_notes[0].font_size, pp_mm, "note size = form size");
}

/// #2034: the pre-placement Position shows Y from the page origin, and
/// follows an origin change while the tool is armed; a typed Y is read from
/// the page origin too (#2532). Position is an edit field, so it shows a
/// length's field text (three decimals in mm).
#[test]
fn the_pre_placement_position_reads_y_from_the_page_origin() {
    use crate::panels::{PageOrigin, PositionField, PrePlacementPositionMsg};
    let (mut app, _sheet, _window) = app();
    // Positions in mm: the unit is pinned, not read from the shared prefs.
    app.ui_state.unit = signex_types::coord::Unit::Mm;
    app.document_view.panel_ctx.unit = signex_types::coord::Unit::Mm;
    app.document_view.panel_ctx.pre_placement = Some(app.document_state.new_pre_placement(
        String::new(),
        crate::panels::PrePlacementKind::Other,
        String::new(),
        (7.0, 8.0),
    ));
    let readout = |app: &Signex| {
        let pre = app
            .document_view
            .panel_ctx
            .pre_placement
            .as_ref()
            .expect("armed");
        let ([x, y, ..], _) =
            crate::panels::pre_placement::location_texts(pre, &app.document_view.panel_ctx);
        (x, y)
    };
    app.refresh_panel_ctx();
    assert_eq!(
        readout(&app),
        ("7.000".to_owned(), "202.000".to_owned()),
        "Lower Left, A4"
    );
    let set_origin = |app: &mut Signex, origin| {
        let _ = app.update(Message::Dock(crate::dock::DockMessage::Panel(
            crate::panels::PanelMsg::SetPageOrigin(origin),
        )));
    };
    set_origin(&mut app, PageOrigin::UpperLeft);
    assert_eq!(readout(&app), ("7.000".to_owned(), "8.000".to_owned()));

    set_origin(&mut app, PageOrigin::LowerLeft);
    let _ = app.update(Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::PrePlacementPosition(PrePlacementPositionMsg::FieldTyped(
            PositionField::Y,
            "200".to_owned(),
        )),
    )));
    let typed = app
        .document_view
        .panel_ctx
        .typed_coordinate(PositionField::Y);
    assert_eq!(typed, Some(10.0), "200 up from the bottom of A4 is 10 down");

    // #2640: the typed text is read again after an origin flip, so the
    // field reads 200 and stands for 200 down from the top.
    set_origin(&mut app, PageOrigin::UpperLeft);
    let typed = app
        .document_view
        .panel_ctx
        .typed_coordinate(PositionField::Y);
    assert_eq!(typed, Some(200.0), "200 down from the top");
    assert_eq!(readout(&app).1, "200", "the field still reads as typed");
}

/// Review of #2026: every defaults change (an edit, a pick, an undo) redraws
/// every schematic window, the undocked ones too.
#[test]
fn a_defaults_change_clears_every_schematic_canvas() {
    let (mut app, _sheet, _window) = app();
    let undocked = iced::window::Id::unique();
    app.interaction_state
        .canvases
        .insert(undocked, crate::canvas::CanvasSlot::new());
    let clears = |app: &Signex| {
        (
            app.interaction_state.canvas.content_cache_clears,
            app.interaction_state.canvases[&undocked].content_cache_clears,
        )
    };
    let project_id = app.document_state.projects[0].id;
    let check = |app: &mut Signex, change: &dyn Fn(&mut Signex)| {
        let before = clears(app);
        change(app);
        let after = clears(app);
        assert!(
            after.0 > before.0 && after.1 > before.1,
            "{before:?} -> {after:?}"
        );
    };
    check(&mut app, &|app| {
        edit(app, SchematicDefaultField::WireWidth, "1.0")
    });
    check(&mut app, &|app| {
        tab(
            app,
            ProjectTabMsg::SchematicDefaultLineStylePicked {
                project_id,
                line: Some(signex_types::net_class::NetLineStyle::Dotted),
            },
        )
    });
    check(&mut app, &|app| {
        assert!(app.step_project_tab_history(project_id, true));
    });
}

/// Caner (2026-11-22): a typed default outside its range is refused on every
/// field, the box keeps the text and names the range. A file value out of
/// range still resolves into it without being rewritten.
#[test]
fn an_out_of_range_default_is_refused_and_names_the_range() {
    use super::schematic_defaults::{FieldState, field_state, refused_range};
    let (mut app, _sheet, _window) = app();
    let project_id = app.document_state.projects[0].id;
    for field in SchematicDefaultField::ALL {
        let range = field.range();
        let (low, high) = (*range.start(), *range.end());
        edit(&mut app, field, &format!("{low}"));
        for bad in [format!("{}", low * 0.9), format!("{}", high * 1.1)] {
            edit(&mut app, field, &bad);
            let stored = app.document_state.projects[0]
                .data
                .schematic_defaults
                .get(field);
            assert_eq!(stored, Some(low), "{field:?} refuses {bad}");
            let draft = app.document_view.project_tabs[&project_id]
                .default_drafts
                .get(&field);
            assert_eq!(draft, Some(&bad), "{field:?} keeps the text");
            assert_eq!(refused_range(field, draft), Some((low, high)));
            assert_eq!(field_state(field, draft, Some(low)), FieldState::Invalid);
        }
    }

    let raw = signex_types::project::SchematicDefaultOverrides {
        bus_width_mm: Some(50.0),
        ..Default::default()
    };
    assert_eq!(
        raw.resolve().bus_width_mm,
        10.0,
        "a file value resolves clamped"
    );
    assert_eq!(raw.bus_width_mm, Some(50.0), "and is not rewritten");
}

/// Review of #2026: text that is not a usable number keeps the stored
/// default and the draft (`numeric_field`'s rule); only empty text clears.
/// A half-typed number joins the same undo step as the full one.
#[test]
fn unusable_input_keeps_the_default_and_only_empty_text_clears() {
    let (mut app, _sheet, _window) = app();
    let wire = |app: &Signex| {
        app.document_state.projects[0]
            .data
            .schematic_defaults
            .wire_width_mm
    };
    edit(&mut app, SchematicDefaultField::WireWidth, "0.");
    assert_eq!(wire(&app), None, "mid-edit changes nothing");
    edit(&mut app, SchematicDefaultField::WireWidth, "0.3");
    for text in ["0,4", "x", "-1", "0"] {
        edit(&mut app, SchematicDefaultField::WireWidth, text);
        assert_eq!(wire(&app), Some(0.3), "{text:?} keeps the default");
    }
    let project_id = app.document_state.projects[0].id;
    let draft = app.document_view.project_tabs[&project_id]
        .default_drafts
        .get(&SchematicDefaultField::WireWidth)
        .cloned();
    assert_eq!(draft.as_deref(), Some("0"), "the box keeps the typed text");
    assert!(app.step_project_tab_history(project_id, true));
    assert_eq!(wire(&app), None, "0. and 0.3 were one step");
    assert!(app.step_project_tab_history(project_id, false));
    assert_eq!(wire(&app), Some(0.3));
    edit(&mut app, SchematicDefaultField::WireWidth, "");
    assert_eq!(wire(&app), None, "empty text clears");
}

/// #2783: a junction default takes 0.2 to 2 mm. A value outside is refused:
/// the stored default stays, the box keeps the text and reads invalid.
#[test]
fn a_junction_default_outside_the_range_is_refused_with_the_text_kept() {
    use super::schematic_defaults::{FieldState, field_state, refused_range};
    let field = SchematicDefaultField::JunctionDiameter;
    assert_eq!(field.range(), 0.2..=2.0);
    let (mut app, _sheet, _window) = app();
    let stored = |app: &Signex| {
        app.document_state.projects[0]
            .data
            .schematic_defaults
            .junction_diameter_mm
    };
    for value in ["0.2", "0.3", "2"] {
        edit(&mut app, field, value);
        let want = value.parse::<f64>().expect("a number");
        assert_eq!(stored(&app), Some(want), "{value} is in range");
    }
    let project_id = app.document_state.projects[0].id;
    for bad in ["0.19", "2.01", "5"] {
        edit(&mut app, field, bad);
        assert_eq!(stored(&app), Some(2.0), "{bad} changes nothing");
        let draft = app.document_view.project_tabs[&project_id]
            .default_drafts
            .get(&field);
        assert_eq!(draft.map(String::as_str), Some(bad), "the text stays");
        assert_eq!(refused_range(field, draft), Some((0.2, 2.0)));
        assert_eq!(field_state(field, draft, Some(2.0)), FieldState::Invalid);
    }
}

/// #2783: a refused junction value names the range it needs and does not
/// claim a value was used.
#[test]
fn a_refused_junction_value_names_the_allowed_range() {
    use super::schematic_defaults::refused_range;
    use signex_i18n::{Arg, ids};
    let junction = SchematicDefaultField::JunctionDiameter;
    let typed = |text: &str| text.to_string();
    for bad in ["0.19", "2.01", "5", "0", "-1"] {
        assert_eq!(
            refused_range(junction, Some(&typed(bad))),
            Some((0.2, 2.0)),
            "{bad}"
        );
    }
    for fine in ["0.2", "1", "2", "x", ""] {
        assert_eq!(refused_range(junction, Some(&typed(fine))), None, "{fine}");
    }
    assert_eq!(
        refused_range(SchematicDefaultField::WireWidth, Some(&typed("12"))),
        Some((0.15, 5.0)),
        "every field names its range"
    );
    assert_eq!(
        refused_range(junction, Some(&typed("1e999"))),
        Some((0.2, 2.0)),
        "a number too large for f64 is outside the range too"
    );
    let i18n = signex_i18n::I18n::en_us();
    let args = [
        ("min", Arg::from("0.2".to_string())),
        ("max", Arg::from("2".to_string())),
    ];
    let words = i18n.message_plain(ids::PROJECT_DEFAULTS_REFUSED, &args);
    assert_eq!(words, "Not applied: enter 0.2 to 2 mm.");
    let points = i18n.message_plain(ids::PROJECT_DEFAULTS_REFUSED_PT, &args);
    assert_eq!(points, "Not applied: enter 0.2 to 2 pt.");
}

/// Review of #2026: a late edit for a project that is no longer loaded
/// creates no tab state for it.
#[test]
fn a_late_edit_for_a_closed_project_leaves_no_tab_state() {
    let (mut app, _sheet, _window) = app();
    let gone = app.document_state.mint_project_id();
    tab(
        &mut app,
        ProjectTabMsg::SchematicDefaultEdited {
            project_id: gone,
            field: SchematicDefaultField::WireWidth,
            text: "0.3".into(),
        },
    );
    assert!(!app.document_view.project_tabs.contains_key(&gone));
}

/// Review of #2026: a shape placed on a project sheet with Width untouched
/// stores the project's shape stroke default.
#[test]
fn a_rectangle_placed_on_a_project_sheet_stores_the_project_shape_stroke() {
    use crate::app::Tool;
    use crate::toolbar::ToolMessage;
    use signex_types::schematic::SchDrawing;
    let (mut app, sheet, _window) = app();
    edit(&mut app, SchematicDefaultField::ShapeStroke, "0.4");
    let _ = app.update(Message::Tool(ToolMessage::SelectTool(Tool::Rectangle)));
    for at in [(2.54, 2.54), (12.7, 7.62)] {
        let _ = app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::Clicked {
            world_x: at.0,
            world_y: at.1,
        }));
    }
    let doc = app.document_state.engines[&sheet].document();
    let [SchDrawing::Rect { width, .. }] = doc.drawings.as_slice() else {
        panic!("expected one rectangle, got {:?}", doc.drawings);
    };
    assert_eq!(*width, 0.4);
}

/// Mockup row 36: a field box is built-in while empty, edited while it holds
/// an override, and invalid when its typed text is refused.
#[test]
fn a_default_field_reads_built_in_edited_or_invalid() {
    use super::schematic_defaults::{FieldState, field_state};
    use signex_types::project::MAX_DEFAULT_WIDTH_MM;
    let wire = SchematicDefaultField::WireWidth;
    let typed = |text: &str| text.to_string();
    assert_eq!(field_state(wire, None, None), FieldState::BuiltIn);
    assert_eq!(
        field_state(wire, Some(&typed("")), None),
        FieldState::BuiltIn,
        "an emptied field is built-in"
    );
    assert_eq!(
        field_state(wire, None, Some(0.3)),
        FieldState::Edited,
        "an override read from the file"
    );
    assert_eq!(
        field_state(wire, Some(&typed("0.3")), Some(0.3)),
        FieldState::Edited,
        "a typed override"
    );
    for text in ["x", "0,4", "-1", "0"] {
        assert_eq!(
            field_state(wire, Some(&typed(text)), Some(0.3)),
            FieldState::Invalid,
            "{text:?} over an override"
        );
        assert_eq!(
            field_state(wire, Some(&typed(text)), None),
            FieldState::Invalid,
            "{text:?} over the built-in value"
        );
    }
    assert_eq!(
        field_state(wire, Some(&typed("12")), Some(MAX_DEFAULT_WIDTH_MM)),
        FieldState::Invalid,
        "a number outside the range"
    );
}

/// Mockup row 36: the reset button sends the empty-field edit, so it clears
/// the override and empties the box.
#[test]
fn the_reset_button_clears_the_override_like_an_empty_field() {
    use super::schematic_defaults::{FieldState, field_state, refused_range};
    let (mut app, _sheet, _window) = app();
    let bus = SchematicDefaultField::BusWidth;
    edit(&mut app, bus, "0.5");
    edit(&mut app, bus, "50");
    let project_id = app.document_state.projects[0].id;
    let state = |app: &Signex| {
        let draft = app.document_view.project_tabs[&project_id]
            .default_drafts
            .get(&bus);
        let stored = app.document_state.projects[0]
            .data
            .schematic_defaults
            .get(bus);
        (
            field_state(bus, draft, stored),
            refused_range(bus, draft),
            stored,
        )
    };
    let (look, note, stored) = state(&app);
    assert_eq!(look, FieldState::Invalid, "50 mm was refused");
    assert!(note.is_some());
    assert_eq!(stored, Some(0.5), "the stored default stays");
    // What the reset button sends.
    edit(&mut app, bus, "");
    assert_eq!(state(&app), (FieldState::BuiltIn, None, None));
}

/// Mockup row 36: the preview writes each value in effect beside its item,
/// grey while the field is empty. A refused draft is not a value in effect.
#[test]
fn the_preview_labels_read_built_in_or_set() {
    use super::schematic_defaults::{LabelLook, value_labels};
    use signex_types::project::{MAX_DEFAULT_WIDTH_MM, SchematicDefaultOverrides};
    let overrides = SchematicDefaultOverrides {
        bus_width_mm: Some(0.5),
        shape_stroke_mm: Some(MAX_DEFAULT_WIDTH_MM),
        ..Default::default()
    };
    let i18n = signex_i18n::I18n::en_us();
    let labels = value_labels(&overrides, &i18n);
    assert_eq!(labels.len(), SchematicDefaultField::ALL.len());
    let label = |field| {
        labels
            .iter()
            .find(|label| label.field == field)
            .expect("one label per field")
    };
    assert_eq!(
        label(SchematicDefaultField::WireWidth).look,
        LabelLook::BuiltIn
    );
    assert_eq!(label(SchematicDefaultField::BusWidth).look, LabelLook::Set);
    assert!(label(SchematicDefaultField::BusWidth).words.contains("0.5"));
    let stroke = label(SchematicDefaultField::ShapeStroke);
    assert_eq!(stroke.look, LabelLook::Set);
    assert!(stroke.words.contains('5'), "{}", stroke.words);
}

/// The Project tab's area in the audit's 1440 × 900 window.
const AUDIT_TAB: iced::Size = iced::Size::new(888.0, 900.0);

/// Where, on the row of the input showing `value`, a click resets `field`:
/// the x of the first such point between the input and `card_right`.
fn reset_click_x(
    app: &Signex,
    value: &str,
    field: SchematicDefaultField,
    card_right: f32,
) -> Option<f32> {
    let project_id = app.document_state.projects[0].id;
    let inputs = crate::layout_probe::lay_out_inputs(app.view_project_tab(project_id), AUDIT_TAB);
    let input = crate::layout_probe::find(&inputs, value).bounds;
    let xs: Vec<f32> = (input.x as u32..card_right as u32)
        .step_by(2)
        .map(|x| x as f32)
        .collect();
    let points: Vec<iced::Point> = xs
        .iter()
        .map(|x| iced::Point::new(*x, input.center_y()))
        .collect();
    let probes =
        crate::layout_probe::probe_points(app.view_project_tab(project_id), AUDIT_TAB, &points);
    xs.into_iter().zip(probes).find_map(|(x, probe)| {
        probe
            .clicked
            .iter()
            .any(|m| {
                matches!(
                    m,
                    Message::Project(ProjectMsg::Tab(ProjectTabMsg::SchematicDefaultEdited {
                        field: f,
                        text,
                        ..
                    })) if *f == field && text.is_empty()
                )
            })
            .then_some(x)
    })
}

/// #2996, mockup row 36: at the default tab width the reset button shows
/// inside its card beside an edited field and beside an invalid one, and a
/// click on it resets that field.
#[test]
fn the_reset_button_fits_beside_an_edited_and_an_invalid_field() {
    use crate::app::ProjectSection;
    let (mut app, _sheet, _window) = app();
    let project_id = app.document_state.projects[0].id;
    tab(
        &mut app,
        ProjectTabMsg::SectionSelected {
            project_id,
            section: ProjectSection::SchematicDefaults,
        },
    );
    edit(&mut app, SchematicDefaultField::BusWidth, "0.5");
    edit(&mut app, SchematicDefaultField::JunctionDiameter, "5");
    let texts = crate::layout_probe::lay_out_texts(app.view_project_tab(project_id), AUDIT_TAB);
    // A card's title spans its body's width, padding excluded.
    let inner_right = |title: &str| {
        let b = crate::layout_probe::find(&texts, title).bounds;
        b.x + b.width
    };
    let lines_right = inner_right("Lines");
    let markers_right = inner_right("Text and markers");
    let bus = reset_click_x(&app, "0.5", SchematicDefaultField::BusWidth, lines_right)
        .expect("the bus width reset button inside the Lines card");
    assert!(bus < lines_right);
    let junction = reset_click_x(
        &app,
        "5",
        SchematicDefaultField::JunctionDiameter,
        markers_right,
    )
    .expect("the junction reset button inside the Text and markers card");
    assert!(junction < markers_right);
    // A built-in field keeps the slot empty: no reset on its row. Its box
    // shows the built-in value as the placeholder.
    use super::schematic_defaults::{built_in_value, shown_number};
    let wire = SchematicDefaultField::WireWidth;
    let overrides = &app.document_state.projects[0].data.schematic_defaults;
    let placeholder = shown_number(built_in_value(wire, overrides));
    assert_eq!(reset_click_x(&app, &placeholder, wire, lines_right), None);
}
