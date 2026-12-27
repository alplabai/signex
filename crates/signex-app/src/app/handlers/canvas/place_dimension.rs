//! The Linear and Aligned dimension tools (#1267): click the first point,
//! the second, then the line's place. A linear dimension is horizontal or
//! vertical by the drag direction. Dimensions are free once placed: they
//! never follow the objects they measured.

use signex_types::schematic::{
    DimensionArrows, DimensionDirection, DimensionUnits, Point, SchDimension, SchDrawing,
};

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit;

/// The text settings the next dimension is placed with (the tool
/// properties); Properties edits them while a dimension tool is armed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DimensionToolStyle {
    pub units: DimensionUnits,
    pub precision: u8,
    pub arrows: DimensionArrows,
    /// A direction picked in Properties; `None` follows the tool and drag.
    pub direction: Option<DimensionDirection>,
    /// The next dimension's typed value; it does not carry to the one after.
    pub override_text: Option<String>,
    /// Space put the line on the other side of the measured points.
    pub flipped: bool,
}

impl Default for DimensionToolStyle {
    fn default() -> Self {
        Self {
            units: DimensionUnits::Mm,
            precision: 2,
            arrows: DimensionArrows::FilledInside,
            direction: None,
            override_text: None,
            flipped: false,
        }
    }
}

impl DimensionToolStyle {
    /// The override the dimension is placed with; blank means the measured
    /// value.
    pub(crate) fn placed_override(&self) -> Option<String> {
        self.override_text
            .clone()
            .filter(|text| !text.trim().is_empty())
    }

    /// Drop what belongs to one dimension only.
    pub(crate) fn end_dimension(&mut self) {
        self.override_text = None;
        self.flipped = false;
    }
}

/// The Bezier and dimension tools' in-flight state.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct AnnotationTool {
    /// The points clicked so far.
    pub points: Vec<Point>,
    pub dimension: DimensionToolStyle,
    /// The values and points a Tab pause began with; Esc puts them back.
    pub paused_with: Option<Box<(DimensionToolStyle, Vec<Point>)>>,
    /// The Esc press that resumed from the Override box is still down, so
    /// its repeats are not new presses.
    pub is_resume_esc_held: bool,
    /// The window of a dimension's, Bezier's or curve's first point; `None`
    /// is main. Read through `held_points_window`, which ends with the
    /// points.
    pub(super) first_point_window: Option<iced::window::Id>,
}

impl crate::app::state::InteractionState {
    /// The window owning the held dimension, Bezier or curve points: `None`
    /// when none is under way, `Some(None)` for main.
    pub(crate) fn held_points_window(&self) -> Option<Option<iced::window::Id>> {
        let tool = self.current_tool;
        let is_window_owned = matches!(
            tool,
            Tool::LinearDimension | Tool::AlignedDimension | Tool::Bezier
        ) || super::curve_tool_of(tool).is_some();
        let state = &self.annotation_tool;
        (is_window_owned && !state.points.is_empty()).then_some(state.first_point_window)
    }

    /// Whether the held dimension, Bezier or curve points belong to another
    /// window.
    pub(crate) fn are_points_held_elsewhere(&self) -> bool {
        self.held_points_window()
            .is_some_and(|owner| owner != self.acting_window)
    }

    /// The window owning the held dimension or Bezier points: `None` when
    /// neither is under way, `Some(None)` for main.
    pub(crate) fn annotation_points_window(&self) -> Option<Option<iced::window::Id>> {
        let is_annotation = matches!(
            self.current_tool,
            Tool::LinearDimension | Tool::AlignedDimension | Tool::Bezier
        );
        self.held_points_window().filter(|_| is_annotation)
    }

    /// Whether the held dimension or Bezier points belong to another window.
    pub(crate) fn is_annotation_held_elsewhere(&self) -> bool {
        self.annotation_points_window()
            .is_some_and(|owner| owner != self.acting_window)
    }
}

/// The dimension `points` (first, second) and the third click `at` place.
pub(crate) fn dimension_from_clicks(
    tool: Tool,
    from: Point,
    to: Point,
    at: Point,
    style: DimensionToolStyle,
) -> SchDimension {
    let direction = style.direction.unwrap_or(match tool {
        Tool::AlignedDimension => DimensionDirection::Aligned,
        _ => SchDimension::linear_direction(from, to),
    });
    let mut d = SchDimension::new(uuid::Uuid::now_v7(), from, to, 0.0, direction);
    d.offset = d.offset_on_side(at, style.flipped);
    d.units = style.units;
    d.precision = style
        .precision
        .min(signex_types::schematic::DIMENSION_MAX_PRECISION);
    d.arrows = style.arrows;
    d.override_text = style.placed_override();
    d
}

impl Signex {
    /// Feed one snapped click to the Bezier, curve, dimension or table tool.
    pub(crate) fn annotation_tool_point(&mut self, tool: Tool, p: Point) {
        annotation_tool_point(self, tool, p)
    }

    fn dimension_tool_point(&mut self, tool: Tool, p: Point) {
        dimension_tool_point(self, tool, p)
    }

    /// Commit `d` to the sheet the edit targets, one undo step: what the
    /// third click and `place_linear_dimension` / `place_aligned_dimension`
    /// with operands both end in. `false` when nothing changed.
    pub(crate) fn place_sheet_dimension(&mut self, d: SchDimension) -> bool {
        place_sheet_dimension(self, d)
    }

    /// Add the click `p` to the dimension or Bezier under way, dropping one
    /// begun in another window first, and note the window of a first point.
    pub(super) fn take_annotation_point(&mut self, p: Point) -> &mut AnnotationTool {
        take_annotation_point(self, p)
    }

    /// A dimension or Bezier belongs to the window of its first point: a
    /// click from another one ends it, so the click starts a new one there
    /// (#2842 for the Bezier). Main's own slot is out of reach while a
    /// window acts: `end_main_canvas_work` clears it.
    fn drop_annotation_of_another_window(&mut self) {
        drop_annotation_of_another_window(self)
    }

    /// Mirror the annotation tool's points into the canvas preview, with the
    /// hint bar's text for the next click.
    pub(crate) fn sync_annotation_draft(&mut self) {
        sync_annotation_draft(self)
    }
}

fn annotation_tool_point(app: &mut Signex, tool: Tool, p: Point) {
    if let Some(curve) = super::curve_tool_of(tool) {
        return app.curve_tool_point(curve, p);
    }
    match tool {
        Tool::Table => app.place_table_click(p),
        Tool::Bezier => app.bezier_tool_point(p),
        Tool::LinearDimension | Tool::AlignedDimension => app.dimension_tool_point(tool, p),
        _ => {}
    }
}

fn dimension_tool_point(app: &mut Signex, tool: Tool, p: Point) {
    // A double-click arrives here without passing the click gate.
    if app.interaction_state.is_sheet_pause_elsewhere() {
        return;
    }
    let state = app.take_annotation_point(p);
    let style = state.dimension.clone();
    let clicked = if state.points.len() >= 3 {
        state.dimension.end_dimension();
        std::mem::take(&mut state.points)
    } else {
        Vec::new()
    };
    if let [from, to, at] = clicked[..] {
        app.drop_dimension_form_draft();
        let d = dimension_from_clicks(tool, from, to, at, style);
        // Two clicks on one spot measure nothing: nothing is placed.
        if d.measured_mm() > 0.0 {
            app.place_sheet_dimension(d);
        }
    }
    app.sync_annotation_draft();
}

fn place_sheet_dimension(app: &mut Signex, d: SchDimension) -> bool {
    row_edit(
        app,
        RunShown::PLACED,
        vec![signex_engine::Command::PlaceSchDrawing {
            drawing: SchDrawing::Dimension(d),
        }],
    )
}

fn take_annotation_point(app: &mut Signex, p: Point) -> &mut AnnotationTool {
    app.drop_annotation_of_another_window();
    let acting_window = app.interaction_state.acting_window;
    let state = &mut app.interaction_state.annotation_tool;
    if state.points.is_empty() {
        state.first_point_window = acting_window;
    }
    state.points.push(p);
    state
}

fn drop_annotation_of_another_window(app: &mut Signex) {
    let state = &mut app.interaction_state;
    if !state.is_annotation_held_elsewhere() {
        return;
    }
    let owner = state.annotation_tool.first_point_window;
    if let Some(slot) = owner.and_then(|id| state.canvases.get_mut(&id)) {
        slot.annotation_draft = None;
        slot.clear_overlay_cache();
    }
    let tool = &mut state.annotation_tool;
    tool.points.clear();
    tool.paused_with = None;
    tool.dimension.end_dimension();
    app.drop_dimension_form_draft();
    let owner_ctx = owner.and_then(|id| app.document_view.window_panel_ctx.get_mut(&id));
    if let Some(ctx) = owner_ctx {
        ctx.annotation.draft.take_if(|(id, _, _)| id.is_nil());
    }
}

fn sync_annotation_draft(app: &mut Signex) {
    use crate::canvas::{AnnotationDraft, AnnotationDraftKind, HintInk};
    use signex_i18n::{ids, t};
    app.document_view.panel_ctx.annotation.dimension_tool = app.dimension_tool_form();
    // Points paused in another window are not this canvas's to preview.
    if app.interaction_state.is_sheet_pause_elsewhere()
        || app.interaction_state.are_points_held_elsewhere()
    {
        app.interaction_state.active_canvas_mut().annotation_draft = None;
        return;
    }
    let tool = app.interaction_state.current_tool;
    let kind = match tool {
        Tool::Bezier => AnnotationDraftKind::Bezier,
        Tool::LinearDimension => AnnotationDraftKind::LinearDimension,
        Tool::AlignedDimension => AnnotationDraftKind::AlignedDimension,
        _ => match super::curve_tool_of(tool) {
            Some(curve) => AnnotationDraftKind::Curve(curve),
            None => {
                app.interaction_state.active_canvas_mut().annotation_draft = None;
                return;
            }
        },
    };
    let state = &app.interaction_state.annotation_tool;
    let i18n = &app.ui_state.i18n;
    let title = match kind {
        AnnotationDraftKind::Bezier => t!(i18n, ids::PROPERTIES_BEZIER_TITLE),
        AnnotationDraftKind::LinearDimension => t!(i18n, ids::PROPERTIES_DIMENSION_LINEAR),
        AnnotationDraftKind::AlignedDimension => t!(i18n, ids::PROPERTIES_DIMENSION_ALIGNED),
        AnnotationDraftKind::Curve(curve) => t!(i18n, super::place_curve::title_id(curve)),
    }
    .into_string();
    let step = state.points.len();
    let hint = match (kind, step) {
        (AnnotationDraftKind::Curve(curve), step) => {
            t!(i18n, super::place_curve::hint_id(curve, step))
        }
        (AnnotationDraftKind::Bezier, 0) => t!(i18n, ids::CANVAS_HINT_BEZIER_START),
        (AnnotationDraftKind::Bezier, 1) => t!(i18n, ids::CANVAS_HINT_BEZIER_C1),
        (AnnotationDraftKind::Bezier, 2) => t!(i18n, ids::CANVAS_HINT_BEZIER_C2),
        (AnnotationDraftKind::Bezier, _) => t!(i18n, ids::CANVAS_HINT_BEZIER_END),
        (_, 0) => t!(i18n, ids::CANVAS_HINT_DIMENSION_FIRST),
        (_, 1) => t!(i18n, ids::CANVAS_HINT_DIMENSION_SECOND),
        (_, _) => t!(i18n, ids::CANVAS_HINT_DIMENSION_LINE),
    }
    .into_string();
    let tokens = app.tokens_for(app.ui_state.preferences_draft_theme);
    let r = crate::styles::tokens::resolve(&tokens);
    let ink = HintInk {
        background: r.raised,
        border: r.line_strong,
        title: crate::styles::ti(tokens.text),
        caption: r.ink4,
        accent: crate::styles::ti(tokens.accent),
        on_accent: r.primary_ink,
    };
    let draft = AnnotationDraft {
        kind,
        points: state.points.clone(),
        title,
        hint,
        units: state.dimension.units,
        precision: state.dimension.precision,
        arrows: state.dimension.arrows,
        direction: state.dimension.direction,
        override_text: state.dimension.placed_override(),
        flipped: state.dimension.flipped,
        ink,
    };
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.annotation_draft = Some(draft);
    canvas.clear_overlay_cache();
}
