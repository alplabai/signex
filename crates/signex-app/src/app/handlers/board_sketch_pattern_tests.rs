//! Mockup row 179e (#2894, #2772) through `Signex::update`: a 2 x 2 hole
//! pattern spaced by the size parameters. Its glyph opens the Rectangular
//! pattern form, Parameters lists the names it uses, the solve warns of no
//! pad, and the bake preview writes a hole per instance.

use iced::Size;
use signex_sketch::SketchData;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::MountingHoleAttr;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::tests::{board_sketch_data, send, sketch_edit, sketching_off_grid};
use crate::app::{BoardSketchMsg, EditMsg, Message, PcbMsg, Signex};
use crate::layout_probe;
use crate::library::editor::footprint::parameters_table::SketchParametersMsg;
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit_with_warnings;
use crate::library::editor::footprint::sketch_mode::{SketchCanvasMsg, SketchEdit};
use crate::library::editor::footprint::sketch_warning::{BakeWarning, SketchWarning};
use crate::library::messages::FootprintEditorMsg;
use crate::panels::ArrayParamField;

/// A mounting hole circle at (3.5, 3.5) and its 2 x 2 pattern spaced by
/// `board_w - 2*hole_inset` and `board_h - 2*hole_inset`.
fn hole_pattern() -> (SketchData, ArrayId) {
    hole_pattern_spaced("board_w - 2*hole_inset", "board_h - 2*hole_inset")
}

/// [`hole_pattern`] with the spacing `dx` and `dy`.
fn hole_pattern_spaced(dx: &str, dy: &str) -> (SketchData, ArrayId) {
    let plane = PlaneId::new();
    let mut data = SketchData::default();
    data.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    data.parameters.insert("board_w", "60mm");
    data.parameters.insert("board_h", "40mm");
    data.parameters.insert("hole_inset", "3.5mm");
    let center = SketchEntityId::new();
    data.entities.push(Entity::new(
        center,
        plane,
        EntityKind::Point { x: 3.5, y: 3.5 },
    ));
    let circle = SketchEntityId::new();
    let mut hole = Entity::new(
        circle,
        plane,
        EntityKind::Circle {
            center,
            radius: 1.6,
        },
    );
    hole.mounting_hole = Some(MountingHoleAttr::default());
    data.entities.push(hole);
    let pattern = ArrayId::new();
    data.arrays.push(Array {
        id: pattern,
        kind: ArrayKind::Grid {
            source: circle,
            nx_expr: "2".into(),
            ny_expr: "2".into(),
            dx_expr: dx.into(),
            dy_expr: dy.into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    (data, pattern)
}

/// The board in sketch mode on [`hole_pattern`], with the pattern's glyph
/// clicked.
fn pattern_selected() -> (Signex, tempfile::TempDir) {
    let (app, tmp, _) = pattern_selected_on(hole_pattern());
    (app, tmp)
}

/// The board in sketch mode on `sketch`, with its pattern's glyph clicked;
/// the pattern's id last.
fn pattern_selected_on(sketch: (SketchData, ArrayId)) -> (Signex, tempfile::TempDir, ArrayId) {
    let (mut app, tmp) = sketching_off_grid();
    let path = app.active_tab_path().expect("the board tab");
    let (data, pattern) = sketch;
    {
        let session = app.interaction_state.board_sketch.as_mut().expect("on");
        let editor = &mut session.editor;
        editor.primitive_mut().sketch = Some(data);
        editor.with_parts(|state, content, primitive| {
            apply_sketch_edit_with_warnings(state, content, primitive, SketchEdit::ForceRebuild);
        });
        editor.mark_saved();
    }
    sketch_edit(
        &mut app,
        &path,
        FootprintEditorMsg::SketchCanvas(SketchCanvasMsg::PatternSelected(Some(pattern))),
    );
    (app, tmp, pattern)
}

fn properties_texts(app: &Signex) -> Vec<String> {
    let ctx = &app.document_view.panel_ctx;
    let view = crate::panels::view_panel(crate::panels::PanelKind::Properties, ctx);
    layout_probe::lay_out_texts(view, Size::new(360.0, 6000.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn a_board_hole_pattern_glyph_opens_the_rectangular_pattern_form() {
    let (app, _tmp) = pattern_selected();
    let texts = properties_texts(&app);
    for shown in [
        "Rectangular pattern",
        "Circle · Mounting hole",
        "53.00 mm",
        "33.00 mm",
        "Bakes into 4 holes",
        "board_w",
        "board_h",
        "hole_inset",
    ] {
        assert!(texts.iter().any(|t| t == shown), "{shown:?}: {texts:#?}");
    }
}

/// The main window at the mock-ups' size, as the headless capture takes it.
const CAPTURE: Size = Size::new(1440.0, 900.0);

/// The main window's texts and input values, isolation marks stripped.
fn captured_words(app: &mut Signex) -> (Vec<String>, Vec<String>) {
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    let clean = |t: layout_probe::LaidOutText| t.text.replace(['\u{2068}', '\u{2069}'], "");
    let texts = layout_probe::lay_out_texts(app.view(window), CAPTURE)
        .into_iter()
        .map(clean)
        .collect();
    let inputs = layout_probe::lay_out_inputs(app.view(window), CAPTURE)
        .into_iter()
        .map(clean)
        .collect();
    (texts, inputs)
}

/// The main window drawn by the headless renderer.
fn captured_pixels(app: &mut Signex) -> Vec<u8> {
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    layout_probe::draw_pixels(app.view(window), CAPTURE)
}

/// #2932, mockup row 179e: the headless capture of the main window reaches
/// the selected hole pattern. Properties shows the Rectangular pattern
/// section with Spacing X and Y written as expressions of the size
/// parameters beside what they resolve to, and the window draws apart from
/// the one with nothing selected.
#[test]
fn the_main_window_capture_reaches_the_selected_hole_patterns_form() {
    // #4135: boots with no other test's saved scale, text size or dock.
    let _scope = crate::test_scope::TestScope::begin();
    let (mut app, _tmp) = pattern_selected();
    let (texts, inputs) = captured_words(&mut app);
    for shown in [
        "Rectangular pattern",
        "Spacing X",
        "53.00 mm",
        "Spacing Y",
        "33.00 mm",
        "Bakes into 4 holes",
    ] {
        assert!(texts.iter().any(|t| t == shown), "{shown:?}: {texts:#?}");
    }
    for spacing in ["board_w - 2*hole_inset", "board_h - 2*hole_inset"] {
        assert!(
            inputs.iter().any(|t| t == spacing),
            "{spacing:?}: {inputs:#?}"
        );
    }
    let selected = captured_pixels(&mut app);

    // Nothing selected: neither the pattern nor its source circle.
    let path = app.active_tab_path().expect("the board tab");
    sketch_edit(
        &mut app,
        &path,
        FootprintEditorMsg::SketchCanvas(SketchCanvasMsg::PatternSelected(None)),
    );
    sketch_edit(
        &mut app,
        &path,
        FootprintEditorMsg::SketchSelect {
            id: None,
            shift: false,
        },
    );
    let (texts, _) = captured_words(&mut app);
    assert!(
        !texts.iter().any(|t| t == "Rectangular pattern"),
        "{texts:#?}"
    );
    let unselected = captured_pixels(&mut app);
    assert_eq!(selected.len(), unselected.len());
    assert!(selected != unselected, "the form changes what is drawn");
}

#[test]
fn a_board_hole_pattern_bakes_a_hole_per_instance_without_a_pad_warning() {
    let (mut app, _tmp) = pattern_selected();
    {
        let session = app.interaction_state.board_sketch.as_ref().expect("on");
        let warnings = &session.editor.gui.state.solve_warnings;
        assert!(
            !warnings.iter().any(|w| matches!(
                w,
                SketchWarning::Bake(
                    BakeWarning::SourceNotPadOrSilk { .. }
                        | BakeWarning::ArraySourceMissing { .. }
                        | BakeWarning::ArrayOverCap { .. }
                        | BakeWarning::ArrayCountOverflows { .. }
                        | BakeWarning::ArrayCountNotANumber { .. }
                        | BakeWarning::LinearCountRefused { .. }
                        | BakeWarning::GridSizeRefused { .. }
                        | BakeWarning::PolarCountRefused { .. }
                        | BakeWarning::PolarSweepNotAnAngle { .. }
                        | BakeWarning::PolarCenterUnplaced { .. }
                        | BakeWarning::PolarSourceUnplaced { .. }
                )
            )),
            "a board pattern is not a pad pattern: {warnings:?}"
        );
    }
    send(
        &mut app,
        Message::Pcb(PcbMsg::Sketch(BoardSketchMsg::BakePreviewToggled)),
    );
    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    match session.preview.as_ref() {
        Some(crate::panels::BoardBakePreview::Writes(rows)) => {
            assert_eq!(rows.holes.len(), 4, "{rows:?}");
        }
        other => panic!("the preview writes: {other:?}"),
    }
}

/// #3243: with the pattern selected, Properties shows the Rectangular
/// pattern section with its counts and Bake as names the holes the pattern
/// bakes into, in both Graphite themes.
#[test]
fn the_pattern_section_and_bake_as_count_the_holes_in_both_themes() {
    use signex_types::theme::ThemeId;
    let (mut app, _tmp) = pattern_selected();
    let mut papers = Vec::new();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.ui_state.theme_id = theme;
        app.document_view.panel_ctx.tokens = app.tokens_for(theme);
        papers.push(app.document_view.panel_ctx.tokens.paper);
        let texts = properties_texts(&app);
        for shown in [
            "Rectangular pattern",
            "4 instances",
            "Bakes into 4 holes",
            "Count",
            "Spacing X",
            "Spacing Y",
            // The section header, drawn in capitals like every section.
            "BAKE AS",
            "Profile 1 · 1 edge · pattern of 4",
        ] {
            assert!(
                texts.iter().any(|t| t == shown),
                "{theme:?} {shown:?}: {texts:#?}"
            );
        }
        assert!(
            !texts.iter().any(|t| t == "Profile 1 · 1 edge"),
            "{theme:?}: the row counts the pattern: {texts:#?}"
        );
    }
    assert_ne!(papers[0], papers[1], "two themes were drawn");
}

/// The baked hole centres, sorted, in micrometres.
fn baked_centres(app: &Signex) -> Vec<(i64, i64)> {
    let data = board_sketch_data(app);
    let baked = signex_bake::board::bake_board(&data, &[]).expect("the sketch bakes");
    let um = |v: f64| (v * 1000.0).round() as i64;
    let mut at: Vec<(i64, i64)> = baked
        .holes
        .iter()
        .map(|h| (um(h.position.x), um(h.position.y)))
        .collect();
    at.sort_unstable();
    at
}

/// The distinct column and row positions of the baked holes, in micrometres.
fn columns_and_rows(app: &Signex) -> (Vec<i64>, Vec<i64>) {
    let at = baked_centres(app);
    let mut xs: Vec<i64> = at.iter().map(|p| p.0).collect();
    let mut ys: Vec<i64> = at.iter().map(|p| p.1).collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    (xs, ys)
}

fn panel(app: &mut Signex, msg: crate::panels::PanelMsg) {
    send(app, Message::Dock(crate::dock::DockMessage::Panel(msg)));
}

fn edit_pattern(app: &mut Signex, array_id: ArrayId, field: ArrayParamField, value: &str) {
    panel(
        app,
        crate::panels::PanelMsg::FpEditorEditArrayParam {
            array_id,
            field,
            value: value.into(),
        },
    );
}

fn grid_exprs(app: &Signex) -> [String; 4] {
    let data = board_sketch_data(app);
    match &data.arrays[0].kind {
        ArrayKind::Grid {
            nx_expr,
            ny_expr,
            dx_expr,
            dy_expr,
            ..
        } => [
            nx_expr.clone(),
            ny_expr.clone(),
            dx_expr.clone(),
            dy_expr.clone(),
        ],
        other => panic!("a grid: {other:?}"),
    }
}

/// #3243: Spacing X bound to the size parameters through the form moves the
/// baked holes, and so does a later edit of `board_w`; each edit undoes on
/// its own.
#[test]
fn a_spacing_bound_to_a_parameter_moves_the_baked_holes_and_each_edit_undoes() {
    let (mut app, _tmp, pattern) = pattern_selected_on(hole_pattern_spaced("5mm", "5mm"));
    let path = app.active_tab_path().expect("the board tab");
    let x0 = columns_and_rows(&app).0[0];
    assert_eq!(columns_and_rows(&app).0, [x0, x0 + 5_000]);

    edit_pattern(
        &mut app,
        pattern,
        ArrayParamField::GridDxExpr,
        "board_w - 2*hole_inset",
    );
    assert_eq!(grid_exprs(&app)[2], "board_w - 2*hole_inset");
    assert_eq!(columns_and_rows(&app).0, [x0, x0 + 53_000]);
    assert!(
        properties_texts(&app).iter().any(|t| t == "53.00 mm"),
        "the field shows what it resolves to"
    );

    sketch_edit(
        &mut app,
        &path,
        FootprintEditorMsg::SketchParameters(SketchParametersMsg::ExpressionEdited {
            name: "board_w".into(),
            expr: "70mm".into(),
        }),
    );
    assert_eq!(
        columns_and_rows(&app).0,
        [x0, x0 + 63_000],
        "board_w moved them"
    );
    assert!(properties_texts(&app).iter().any(|t| t == "63.00 mm"));

    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(
        board_sketch_data(&app).parameters.get_raw("board_w"),
        Some("60mm")
    );
    assert_eq!(columns_and_rows(&app).0, [x0, x0 + 53_000]);

    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(grid_exprs(&app)[2], "5mm");
    assert_eq!(columns_and_rows(&app).0, [x0, x0 + 5_000]);
}

/// #3243: a 2 x 3 pattern from the Count field bakes six holes at the grid's
/// places, Properties and Bake as count six, and undo takes it back to four.
#[test]
fn a_two_by_three_count_bakes_six_holes_and_undoes_to_four() {
    let (mut app, _tmp, pattern) = pattern_selected_on(hole_pattern_spaced("20mm", "7.5mm"));
    edit_pattern(&mut app, pattern, ArrayParamField::GridNyExpr, "3");

    assert_eq!(grid_exprs(&app)[..2], ["2".to_string(), "3".to_string()]);
    let at = baked_centres(&app);
    assert_eq!(at.len(), 6, "{at:?}");
    let (x0, y0) = at[0];
    let mut expected: Vec<(i64, i64)> = [0, 20_000]
        .iter()
        .flat_map(|&dx| [0, 7_500, 15_000].map(|dy| (x0 + dx, y0 + dy)))
        .collect();
    expected.sort_unstable();
    assert_eq!(at, expected);
    let texts = properties_texts(&app);
    for shown in ["Bakes into 6 holes", "Profile 1 · 1 edge · pattern of 6"] {
        assert!(texts.iter().any(|t| t == shown), "{shown:?}: {texts:#?}");
    }

    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(grid_exprs(&app)[1], "2");
    assert_eq!(baked_centres(&app).len(), 4);
    assert!(
        properties_texts(&app)
            .iter()
            .any(|t| t == "Profile 1 · 1 edge · pattern of 4")
    );
}
