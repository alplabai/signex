use super::super::*;
use super::dock::row_edit::row_edit;
use crate::app::command::{CommandOutcome, OperandValue, RunShown, translator};
use crate::app::sheet_in_view::engine_in_view;
use crate::app::state::typed_value_was_the_step;
use signex_types::schematic::{SelectedItem, SelectedKind};

impl Signex {
    /// Delete the selection. `true` when something was deleted.
    pub(crate) fn handle_selection_delete_requested(&mut self) -> bool {
        handle_selection_delete_requested(self)
    }

    /// Delete on a sheet: the objects of the selection run
    /// `delete_selection`'s operand handler on the sheet in view
    /// (`command::translator`), and the selection clears when something
    /// went. A selection holding nothing the sheet has does nothing.
    pub(crate) fn delete_sheet_selection(&mut self) -> Task<Message> {
        delete_sheet_selection(self)
    }

    /// Undo in the main window: whatever its tab shows (see
    /// [`Signex::undo_target`]).
    pub(crate) fn handle_undo_requested(&mut self) {
        handle_undo_requested(self)
    }

    /// Redo in the main window, see [`Self::handle_undo_requested`].
    pub(crate) fn handle_redo_requested(&mut self) {
        handle_redo_requested(self)
    }

    /// One undo of the active sheet: its newest net-class pick or engine edit
    /// (net colours are engine edits), whichever came last. Whether a step ran.
    pub(crate) fn undo_active_sheet(&mut self) -> bool {
        undo_active_sheet(self)
    }

    /// Whether the active sheet's next step (`undo`) is a net-class pick of
    /// a held project file, so no step may run (#3076).
    fn active_pick_refused(&mut self, undo: bool) -> bool {
        let Some(path) = self.sheet_in_view().map(std::path::Path::to_path_buf) else {
            return false;
        };
        self.refuse_pick_if_project_leased(&path, undo).is_some()
    }

    /// One redo of the active sheet, see [`Self::undo_active_sheet`].
    pub(crate) fn redo_active_sheet(&mut self) -> bool {
        redo_active_sheet(self)
    }

    pub(crate) fn handle_update_drawing_field(
        &mut self,
        target_uuid: uuid::Uuid,
        edit: crate::app::contracts::DrawingFieldEdit,
    ) -> iced::Task<crate::app::Message> {
        handle_update_drawing_field(self, target_uuid, edit)
    }

    /// The active sheet's drawing `target` with `edit` applied. `None` when
    /// it is not there, or the edit does not fit it or is refused (#2767).
    pub(crate) fn drawing_with_edit(
        &self,
        target: uuid::Uuid,
        edit: crate::app::contracts::DrawingFieldEdit,
    ) -> Option<signex_types::schematic::SchDrawing> {
        drawing_with_edit(self, target, edit)
    }
}

fn handle_selection_delete_requested(app: &mut Signex) -> bool {
    // A timing source being typed lands first, so the undo of the
    // delete brings the typed text back (#3522).
    app.commit_active_timing_drafts();
    let items = app.interaction_state.active_canvas().selected.clone();
    let has_any = engine_in_view(app).is_some_and(|engine| engine.has_selected_items(&items));
    let command = signex_engine::Command::DeleteSelection { items };
    if has_any && run_one_edit(app, RunShown::ONE_EDIT, command) {
        app.interaction_state.active_canvas_mut().selected.clear();
        return true;
    }
    false
}

/// Run the one command of a gesture on the sheet in view, shown as `shown`,
/// as one undo step. Whether the sheet changed; a refusal is in Messages.
pub(crate) fn run_one_edit(
    app: &mut Signex,
    shown: RunShown,
    command: signex_engine::Command,
) -> bool {
    row_edit(app, shown, vec![command])
}

fn delete_sheet_selection(app: &mut Signex) -> Task<Message> {
    // As for any delete: a typed timing source lands first (#3522).
    app.commit_active_timing_drafts();
    let selected = &app.interaction_state.active_canvas().selected;
    let (Some(path), Some(engine)) = (
        app.sheet_in_view().map(std::path::Path::to_path_buf),
        engine_in_view(app),
    ) else {
        return Task::none();
    };
    if !engine.has_selected_items(selected) {
        return Task::none();
    }
    let ids = (selected.iter())
        .filter_map(|item| delete_target(engine, item))
        .collect();
    let operands = vec![("ids", OperandValue::Targets(ids))];
    let (outcome, task) = translator::run(app, "delete_selection", &path, operands);
    if let CommandOutcome::Answered(answer) = &outcome
        && answer["changed"].as_bool() == Some(true)
    {
        app.interaction_state.active_canvas_mut().selected.clear();
    }
    task
}

fn handle_undo_requested(app: &mut Signex) {
    app.close_text_edit("the document was undone");
    let target = app.undo_target(None);
    app.step_undo_target(&target, true);
}

fn handle_redo_requested(app: &mut Signex) {
    app.close_text_edit("the document was redone");
    let target = app.undo_target(None);
    app.step_undo_target(&target, false);
}

/// What is still typed lands before an undo (`undoing`) or a redo. `true`
/// when that was the whole step.
fn typed_values_take_the_step(app: &mut Signex, undoing: bool) -> bool {
    let went_back = app.commit_live_drawing_edit();
    if typed_value_was_the_step(undoing, went_back) {
        return true;
    }
    // A timing source being typed lands as its own step first, so this
    // undo takes it back and a redo brings it again (#3522 W5).
    app.commit_timing_drafts_where(&|_| true);
    false
}

fn undo_active_sheet(app: &mut Signex) -> bool {
    if typed_values_take_the_step(app, true) {
        return true;
    }
    if app.active_pick_refused(true) {
        return false;
    }
    if app.step_net_class_pick(true) {
        return true;
    }
    let undone = app.apply_engine_undo(true);

    if undone {
        app.interaction_state.active_canvas_mut().selected.clear();
        // A multi-click buffer anchors at the end of the segment the
        // undo just removed; drawing on from it would leave an orphan
        // (#1831). The tool stays armed, the next click starts afresh.
        app.clear_drawing_buffers_after_undo();
    }
    undone
}

fn redo_active_sheet(app: &mut Signex) -> bool {
    if typed_values_take_the_step(app, false) {
        return true;
    }
    if app.active_pick_refused(false) {
        return false;
    }
    if app.step_net_class_pick(false) {
        return true;
    }
    let redone = app.apply_engine_redo(true);

    if redone {
        app.interaction_state.active_canvas_mut().selected.clear();
    }
    redone
}

fn handle_update_drawing_field(
    app: &mut Signex,
    target_uuid: uuid::Uuid,
    edit: crate::app::contracts::DrawingFieldEdit,
) -> iced::Task<crate::app::Message> {
    if let crate::app::contracts::DrawingFieldEdit::Placement(placement) = edit {
        let command = signex_engine::Command::SetDrawingPlacement {
            ids: vec![target_uuid],
            placement,
        };
        run_one_edit(app, RunShown::ONE_EDIT, command);
        return iced::Task::none();
    }
    if let Some(drawing) = app.drawing_with_edit(target_uuid, edit) {
        let command = signex_engine::Command::UpdateSchDrawing { drawing };
        run_one_edit(app, RunShown::ONE_EDIT, command);
    }
    iced::Task::none()
}

fn drawing_with_edit(
    app: &Signex,
    target: uuid::Uuid,
    edit: crate::app::contracts::DrawingFieldEdit,
) -> Option<signex_types::schematic::SchDrawing> {
    let engine = engine_in_view(app)?;
    let drawings = &engine.document().drawings;
    let current = drawings.iter().find(|d| d.uuid() == target).cloned()?;
    apply_drawing_edit(current, edit)
}

/// Patch a `SchDrawing` with a single field edit. Mutates a cloned
/// copy in place to avoid rebuilding every SchDrawing variant — and
/// to preserve every future field (stroke_color et al) automatically.
/// Returns `None` when the edit is incompatible with the drawing
/// variant (e.g. `ArcRadius` on a Rect). Arc edits convert the
/// Altium-style (center, radius, start/end angle) fields back to
/// Standard's stored (start, mid, end) triple.
fn apply_drawing_edit(
    current: signex_types::schematic::SchDrawing,
    edit: crate::app::contracts::DrawingFieldEdit,
) -> Option<signex_types::schematic::SchDrawing> {
    use crate::app::contracts::DrawingFieldEdit as E;
    use signex_types::schematic::{Point, SchDrawing, circumcircle};
    if !edit.is_valid() {
        return None;
    }
    let mut next = current;
    match (&mut next, edit) {
        // Stroke width applies to every variant.
        (
            SchDrawing::Line { width, .. }
            | SchDrawing::Rect { width, .. }
            | SchDrawing::Circle { width, .. }
            | SchDrawing::Arc { width, .. }
            | SchDrawing::Polyline { width, .. },
            E::Width(w),
        ) => {
            *width = w;
        }
        // Fill applies to filled variants only.
        (
            SchDrawing::Rect { fill, .. }
            | SchDrawing::Circle { fill, .. }
            | SchDrawing::Polyline { fill, .. },
            E::Fill(f),
        ) => {
            *fill = f;
        }
        // Stroke colour: every variant carries an Option<StrokeColor>.
        (
            SchDrawing::Line { stroke_color, .. }
            | SchDrawing::Rect { stroke_color, .. }
            | SchDrawing::Circle { stroke_color, .. }
            | SchDrawing::Arc { stroke_color, .. }
            | SchDrawing::Polyline { stroke_color, .. },
            E::StrokeColor(c),
        ) => {
            *stroke_color = c;
        }
        // Line endpoints
        (SchDrawing::Line { start, .. }, E::LineStartX(v)) => start.x = v,
        (SchDrawing::Line { start, .. }, E::LineStartY(v)) => start.y = v,
        (SchDrawing::Line { end, .. }, E::LineEndX(v)) => end.x = v,
        (SchDrawing::Line { end, .. }, E::LineEndY(v)) => end.y = v,
        // Rect position / size — preserved by repositioning start/end.
        (SchDrawing::Rect { start, end, .. }, E::RectStartX(v)) => {
            let w_mm = (start.x.max(end.x)) - (start.x.min(end.x));
            let y0 = start.y.min(end.y);
            let y1 = start.y.max(end.y);
            *start = Point::new(v, y0);
            *end = Point::new(v + w_mm, y1);
        }
        (SchDrawing::Rect { start, end, .. }, E::RectStartY(v)) => {
            let h_mm = (end.y - start.y).abs();
            let x0 = start.x.min(end.x);
            let x1 = start.x.max(end.x);
            *start = Point::new(x0, v);
            *end = Point::new(x1, v + h_mm);
        }
        (SchDrawing::Rect { start, end, .. }, E::RectWidthMm(v)) => {
            let x0 = start.x.min(end.x);
            let y0 = start.y.min(end.y);
            let y1 = start.y.max(end.y);
            *start = Point::new(x0, y0);
            *end = Point::new(x0 + v, y1);
        }
        (SchDrawing::Rect { start, end, .. }, E::RectHeightMm(v)) => {
            let x0 = start.x.min(end.x);
            let x1 = start.x.max(end.x);
            let y0 = start.y.min(end.y);
            *start = Point::new(x0, y0);
            *end = Point::new(x1, y0 + v);
        }
        // Circle
        (SchDrawing::Circle { center, .. }, E::CircleCenterX(v)) => center.x = v,
        (SchDrawing::Circle { center, .. }, E::CircleCenterY(v)) => center.y = v,
        (SchDrawing::Circle { radius, .. }, E::CircleRadius(v)) => *radius = v,
        // Arc — needs full (start,mid,end) reconstruction so it's
        // handled separately (original values live inside `next`).
        (
            SchDrawing::Arc { .. },
            edit @ (E::ArcCenterX(_)
            | E::ArcCenterY(_)
            | E::ArcRadius(_)
            | E::ArcStartAngle(_)
            | E::ArcEndAngle(_)),
        ) => {
            if let SchDrawing::Arc {
                start, mid, end, ..
            } = &mut next
            {
                let (cx, cy, r) =
                    circumcircle(*start, *mid, *end).unwrap_or((start.x, start.y, 1.0));
                let mut ncx = cx;
                let mut ncy = cy;
                let mut nr = r;
                let mut nsa = (start.y - cy).atan2(start.x - cx);
                let mut nea = (end.y - cy).atan2(end.x - cx);
                match edit {
                    E::ArcCenterX(v) => ncx = v,
                    E::ArcCenterY(v) => ncy = v,
                    E::ArcRadius(v) => nr = v,
                    E::ArcStartAngle(deg) => nsa = deg.to_radians(),
                    E::ArcEndAngle(deg) => nea = deg.to_radians(),
                    _ => {}
                }
                // Preserve original sweep proportion for mid.
                let orig_sweep = {
                    let s = normalize_rad((start.y - cy).atan2(start.x - cx));
                    let m = normalize_rad((mid.y - cy).atan2(mid.x - cx));
                    let e = normalize_rad((end.y - cy).atan2(end.x - cx));
                    let s_to_m = norm_ccw(s, m);
                    let s_to_e = norm_ccw(s, e);
                    if s_to_e.abs() < 1e-9 {
                        0.5
                    } else {
                        s_to_m / s_to_e
                    }
                };
                let ccw = norm_ccw(normalize_rad(nsa), normalize_rad(nea));
                let mid_angle = nsa + ccw * orig_sweep;
                *start = Point::new(ncx + nr * nsa.cos(), ncy + nr * nsa.sin());
                *mid = Point::new(ncx + nr * mid_angle.cos(), ncy + nr * mid_angle.sin());
                *end = Point::new(ncx + nr * nea.cos(), ncy + nr * nea.sin());
            }
        }
        _ => return None,
    }
    Some(next)
}

fn normalize_rad(a: f64) -> f64 {
    use std::f64::consts::TAU;
    let mut t = a % TAU;
    if t < 0.0 {
        t += TAU;
    }
    t
}

/// The uuid Delete names `item` by on its sheet, or none when it deletes
/// nothing. A designator or value field is no object: it is passed, as its
/// part, only when that part is locked, so the lock is named as before;
/// an object the sheet does not hold is left out, as the engine skipped it.
fn delete_target(engine: &signex_engine::Engine, item: &SelectedItem) -> Option<uuid::Uuid> {
    let one = std::slice::from_ref(item);
    let kept = match item.kind {
        SelectedKind::SymbolRefField
        | SelectedKind::SymbolValField
        | SelectedKind::SymbolParamField => engine.all_locked(one),
        _ => engine.has_selected_items(one),
    };
    kept.then_some(item.uuid)
}

fn norm_ccw(a: f64, b: f64) -> f64 {
    use std::f64::consts::TAU;
    let d = b - a;
    if d < 0.0 { d + TAU } else { d }
}

pub(crate) mod move_selection_dialog;
#[cfg(test)]
mod net_color_clear_all_tests;
#[cfg(test)]
pub(crate) mod net_color_driver;
#[cfg(test)]
mod net_color_guard_tests;
pub(crate) mod net_color_palette;
#[cfg(test)]
mod net_color_palette_derive_tests;
#[cfg(test)]
mod net_color_palette_tests;
#[cfg(test)]
mod net_color_persist_tests;
#[cfg(test)]
mod net_color_timeline_tests;
#[cfg(test)]
mod net_color_undo_order_tests;
mod net_colors;
#[cfg(test)]
mod rect_edit_tests;
#[cfg(test)]
mod selection_run_order_tests;
mod sheet_on;
#[cfg(test)]
mod undo_save_point_tests;
