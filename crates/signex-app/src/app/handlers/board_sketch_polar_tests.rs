//! #2727 (Caner, 2026-12-16) through `Signex::update`: a polar pattern's
//! sweep on a board sketch reads Y up through the mirror its angle
//! dimensions use, and a typed sweep is stored mirrored. The stored text
//! changes only on an edit. A footprint sketch's sweep is as typed.

use signex_bake::array::PatternKind;
use signex_sketch::SketchData;
use signex_sketch::array::{Array, ArrayId, ArrayKind, NumberingScheme};
use signex_sketch::attr::MountingHoleAttr;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::tests::{
    board_sketch_data, footprint_sketch_data, footprint_sketching, send, sketch_edit,
    sketching_off_grid,
};
use crate::app::{EditMsg, FootprintDocument, Message, Signex};
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit_with_warnings;
use crate::library::editor::footprint::sketch_mode::{SketchCanvasMsg, SketchEdit};
use crate::library::editor::footprint::{PatternField, SketchTool, ValueTarget};
use crate::library::messages::FootprintEditorMsg;
use crate::panels::{ArrayKindSummary, ArrayParamField, PanelMsg};

/// A mounting hole at (30, 20) turned about (20, 20) by a polar pattern of
/// two sweeping `sweep`, and the parameter `sw = 90deg`.
fn polar_holes(sweep: &str) -> (SketchData, ArrayId) {
    let plane = PlaneId::new();
    let mut data = SketchData::default();
    data.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    data.parameters.insert("sw", "90deg");
    let mut add = |kind| {
        let id = SketchEntityId::new();
        data.entities.push(Entity::new(id, plane, kind));
        id
    };
    let centre = add(EntityKind::Point { x: 20.0, y: 20.0 });
    let hole_centre = add(EntityKind::Point { x: 30.0, y: 20.0 });
    let circle = add(EntityKind::Circle {
        center: hole_centre,
        radius: 1.6,
    });
    if let Some(hole) = data.entities.iter_mut().find(|e| e.id == circle) {
        hole.mounting_hole = Some(MountingHoleAttr::default());
    }
    let pattern = ArrayId::new();
    data.arrays.push(Array {
        id: pattern,
        kind: ArrayKind::Polar {
            source: circle,
            center: centre,
            count_expr: "2".into(),
            sweep_angle_expr: sweep.into(),
            depopulation: None,
        },
        numbering: NumberingScheme::default(),
        suppressed_pads: Default::default(),
    });
    (data, pattern)
}

fn install(editor: &mut FootprintDocument, data: SketchData) {
    editor.primitive_mut().sketch = Some(data);
    editor.with_parts(|state, content, primitive| {
        apply_sketch_edit_with_warnings(state, content, primitive, SketchEdit::ForceRebuild);
    });
    editor.mark_saved();
}

fn select(app: &mut Signex, path: &std::path::Path, pattern: ArrayId) {
    let msg = SketchCanvasMsg::PatternSelected(Some(pattern));
    sketch_edit(app, path, FootprintEditorMsg::SketchCanvas(msg));
}

/// [`polar_holes`] with its pattern made a linear one of two, 5 mm along X.
fn linear_holes() -> (SketchData, ArrayId) {
    let (mut data, pattern) = polar_holes("90deg");
    let source = data.arrays[0].kind.source();
    data.arrays[0].kind = ArrayKind::Linear {
        source,
        count_expr: "2".into(),
        dx_expr: "5mm".into(),
        dy_expr: "0mm".into(),
        depopulation: None,
    };
    (data, pattern)
}

/// The board in sketch mode on [`polar_holes`], its pattern selected.
fn on_board(sweep: &str) -> (Signex, tempfile::TempDir, std::path::PathBuf, ArrayId) {
    board_on(polar_holes(sweep))
}

/// The board in sketch mode on `data`, `pattern` selected.
fn board_on(
    (data, pattern): (SketchData, ArrayId),
) -> (Signex, tempfile::TempDir, std::path::PathBuf, ArrayId) {
    let (mut app, tmp) = sketching_off_grid();
    let path = app.active_tab_path().expect("the board tab");
    let session = app.interaction_state.board_sketch.as_mut().expect("on");
    install(&mut session.editor, data);
    select(&mut app, &path, pattern);
    (app, tmp, path, pattern)
}

/// A footprint tab in sketch mode on [`polar_holes`], its pattern selected.
fn on_footprint(sweep: &str) -> (Signex, std::path::PathBuf, ArrayId) {
    footprint_on(polar_holes(sweep))
}

/// A footprint tab in sketch mode on `data`, `pattern` selected.
fn footprint_on((data, pattern): (SketchData, ArrayId)) -> (Signex, std::path::PathBuf, ArrayId) {
    let (mut app, path) = footprint_sketching();
    let editor = app.document_state.footprint_editors.get_mut(&path);
    install(editor.expect("the editor"), data);
    select(&mut app, &path, pattern);
    (app, path, pattern)
}

fn stored_sweep(data: &SketchData) -> String {
    match &data.arrays[0].kind {
        ArrayKind::Polar {
            sweep_angle_expr, ..
        } => sweep_angle_expr.clone(),
        other => panic!("a polar pattern: {other:?}"),
    }
}

/// What the Properties sweep field shows.
fn sweep_field(app: &Signex) -> String {
    let ctx = app.document_view.panel_ctx.footprint_editor.as_deref();
    let pattern = ctx.and_then(|ctx| ctx.selected_array.as_ref());
    match &pattern.expect("the pattern form").kind {
        ArrayKindSummary::Polar {
            sweep_angle_expr, ..
        } => sweep_angle_expr.clone(),
        other => panic!("a polar form: {other:?}"),
    }
}

fn type_in_properties(app: &mut Signex, pattern: ArrayId, value: &str) {
    let msg = PanelMsg::FpEditorEditArrayParam {
        array_id: pattern,
        field: ArrayParamField::PolarSweepAngleExpr,
        value: value.into(),
    };
    send(app, Message::Dock(crate::dock::DockMessage::Panel(msg)));
}

/// Open the sweep's value on the drawing, replace its text with `text`,
/// press Enter.
fn type_on_canvas(app: &mut Signex, path: &std::path::Path, pattern: ArrayId, text: &str) {
    let mut canvas = |msg| sketch_edit(app, path, FootprintEditorMsg::SketchCanvas(msg));
    let target = ValueTarget::Pattern(pattern, PatternField::Sweep);
    canvas(SketchCanvasMsg::ValueEditOpened(target));
    for _ in 0..32 {
        canvas(SketchCanvasMsg::ValueErased);
    }
    for ch in text.chars() {
        canvas(SketchCanvasMsg::ValueTyped(ch));
    }
    canvas(SketchCanvasMsg::ValueCommitted);
}

/// The text the open value edit starts from.
fn opened_buffer(app: &mut Signex, path: &std::path::Path, pattern: ArrayId) -> String {
    let target = ValueTarget::Pattern(pattern, PatternField::Sweep);
    let msg = SketchCanvasMsg::ValueEditOpened(target);
    sketch_edit(app, path, FootprintEditorMsg::SketchCanvas(msg));
    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    let overlay = &session.editor.gui.state.sketch_overlay;
    let buffer = overlay
        .value_edit
        .as_ref()
        .expect("an open edit")
        .buffer
        .clone();
    sketch_edit(
        app,
        path,
        FootprintEditorMsg::SketchCanvas(SketchCanvasMsg::ValueEditCancelled),
    );
    buffer
}

/// The baked hole centres, sorted, in micrometres.
fn baked_holes(data: &SketchData) -> Vec<(i64, i64)> {
    let baked = signex_bake::board::bake_board(data, &[]).expect("the sketch bakes");
    let um = |v: f64| (v * 1000.0).round() as i64;
    let mut at: Vec<(i64, i64)> = baked
        .holes
        .iter()
        .map(|h| (um(h.position.x), um(h.position.y)))
        .collect();
    at.sort_unstable();
    at
}

/// A stored sweep opens unchanged and reads Y up; 180 typed in Properties
/// turns the second hole counter-clockwise on screen (up, less y), is
/// stored mirrored, and undoes in one step.
#[test]
fn a_typed_board_sweep_turns_counter_clockwise_on_screen() {
    let (mut app, _tmp, path, pattern) = on_board("90deg");
    assert_eq!(
        stored_sweep(&board_sketch_data(&app)),
        "90deg",
        "no rewrite"
    );
    assert_eq!(sweep_field(&app), "-90deg");
    assert_eq!(opened_buffer(&mut app, &path, pattern), "-90deg");

    type_in_properties(&mut app, pattern, "180deg");
    let data = board_sketch_data(&app);
    assert_eq!(stored_sweep(&data), "-180deg");
    assert_eq!(sweep_field(&app), "180deg");
    assert_eq!(baked_holes(&data), [(20_000, 10_000), (30_000, 20_000)]);

    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_sweep(&board_sketch_data(&app)), "90deg");
    assert_eq!(sweep_field(&app), "-90deg");
}

/// The Properties field edits on every keystroke: each half-typed text
/// reads back as typed, and the whole expression is stored mirrored.
#[test]
fn a_board_sweep_typed_key_by_key_reads_back_as_typed() {
    let (mut app, _tmp, _path, pattern) = on_board("90deg");
    let typed = "-(sw)";
    for end in 1..=typed.len() {
        type_in_properties(&mut app, pattern, &typed[..end]);
        assert_eq!(sweep_field(&app), typed[..end], "after {:?}", &typed[..end]);
    }
    assert_eq!(stored_sweep(&board_sketch_data(&app)), "sw");
}

/// On the drawing: a typed sweep is stored mirrored, and retyping the
/// value shown is no edit, so the one undo step is the first edit.
#[test]
fn a_board_sweep_typed_on_the_drawing_is_stored_mirrored() {
    let (mut app, _tmp, path, pattern) = on_board("90deg");
    type_on_canvas(&mut app, &path, pattern, "45deg");
    let edited = board_sketch_data(&app);
    assert_eq!(stored_sweep(&edited), "-45deg");
    assert_eq!(opened_buffer(&mut app, &path, pattern), "45deg");

    type_on_canvas(&mut app, &path, pattern, "0.25*180deg");
    assert_eq!(board_sketch_data(&app), edited, "the same value is no edit");

    send(&mut app, Message::Edit(EditMsg::Undo));
    assert_eq!(stored_sweep(&board_sketch_data(&app)), "90deg");
}

/// A footprint sketch stores and shows its sweep exactly as typed.
#[test]
fn a_footprint_sweep_is_stored_as_typed() {
    let (mut app, path, pattern) = on_footprint("90deg");
    assert_eq!(sweep_field(&app), "90deg");
    type_on_canvas(&mut app, &path, pattern, "45deg");
    assert_eq!(stored_sweep(&footprint_sketch_data(&app, &path)), "45deg");
    type_in_properties(&mut app, pattern, "-(sw)");
    assert_eq!(stored_sweep(&footprint_sketch_data(&app, &path)), "-(sw)");
    assert_eq!(sweep_field(&app), "-(sw)");
}

/// The Circular Pattern tool clicked once at (10, 10) on an empty sketch,
/// then, back on the Select tool, the one new pattern selected (a pattern
/// picked under a drawing tool does not select its source, so no form
/// shows); `data` reads the host's sketch.
fn place_polar(app: &mut Signex, path: &std::path::Path, data: fn(&Signex) -> SketchData) {
    let tool = FootprintEditorMsg::SketchSetTool(SketchTool::CircularPattern);
    sketch_edit(app, path, tool);
    let click = FootprintEditorMsg::SketchToolClick {
        x_mm: 10.0,
        y_mm: 10.0,
        snap_id: None,
    };
    sketch_edit(app, path, click);
    let sketch = data(app);
    assert_eq!(sketch.arrays.len(), 1, "one new pattern");
    let select_tool = FootprintEditorMsg::SketchSetTool(SketchTool::Select);
    sketch_edit(app, path, select_tool);
    select(app, path, sketch.arrays[0].id);
}

/// Caner, 2026-12-16 (#2727 Q1): a new polar pattern on a board sketch
/// stores -360deg, so it shows 360deg Y up.
#[test]
fn a_new_board_polar_pattern_stores_minus_360_and_shows_360() {
    let (mut app, _tmp) = sketching_off_grid();
    let path = app.active_tab_path().expect("the board tab");
    place_polar(&mut app, &path, board_sketch_data);
    let data = board_sketch_data(&app);
    assert_eq!(stored_sweep(&data), "-360deg");
    assert_eq!(sweep_field(&app), "360deg");
    assert_eq!(opened_buffer(&mut app, &path, data.arrays[0].id), "360deg");
}

/// A new polar pattern on a footprint sketch stores and shows 360deg.
#[test]
fn a_new_footprint_polar_pattern_stores_and_shows_360() {
    let (mut app, path) = footprint_sketching();
    let data = |app: &Signex| {
        let path = app.active_tab_path().expect("the footprint tab");
        footprint_sketch_data(app, &path)
    };
    place_polar(&mut app, &path, data);
    assert_eq!(stored_sweep(&data(&app)), "360deg");
    assert_eq!(sweep_field(&app), "360deg");
}

/// The Properties kind segment picks Polar for `pattern`, the click at
/// (40, 40) answers its centre pick, and the pattern is selected again.
fn switch_to_polar(app: &mut Signex, path: &std::path::Path, pattern: ArrayId) {
    let picked = PanelMsg::FpEditorPatternKindPicked(pattern, PatternKind::Polar);
    send(app, Message::Dock(crate::dock::DockMessage::Panel(picked)));
    let click = FootprintEditorMsg::SketchToolClick {
        x_mm: 40.0,
        y_mm: 40.0,
        snap_id: None,
    };
    sketch_edit(app, path, click);
    select(app, path, pattern);
}

/// Caner, 2026-12-16 (#2727): a pattern switched to Polar in Properties on
/// a board sketch stores -360deg, so it shows 360deg Y up.
#[test]
fn a_board_pattern_switched_to_polar_stores_minus_360_and_shows_360() {
    let (mut app, _tmp, path, pattern) = board_on(linear_holes());
    switch_to_polar(&mut app, &path, pattern);
    assert_eq!(stored_sweep(&board_sketch_data(&app)), "-360deg");
    assert_eq!(sweep_field(&app), "360deg");
    assert_eq!(opened_buffer(&mut app, &path, pattern), "360deg");
}

/// A pattern switched to Polar on a footprint sketch stores and shows
/// 360deg.
#[test]
fn a_footprint_pattern_switched_to_polar_stores_and_shows_360() {
    let (mut app, path, pattern) = footprint_on(linear_holes());
    switch_to_polar(&mut app, &path, pattern);
    assert_eq!(stored_sweep(&footprint_sketch_data(&app, &path)), "360deg");
    assert_eq!(sweep_field(&app), "360deg");
}
