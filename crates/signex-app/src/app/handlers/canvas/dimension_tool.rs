//! The armed dimension tool's Properties (mockup row 157): the form shows
//! what the next dimension is placed with, Tab pauses to edit it and Space
//! flips the side of the dimension line.

use signex_types::schematic::{DimensionDirection, Point, SchDimension, SchDrawing};

use super::super::super::*;
use crate::app::dispatch::input::ESCAPE_KEY;
use crate::app::sch_tables::{AnnotationEdit, apply_annotation_edit};
use crate::app::sheet_in_view::engine_in_view;
use crate::app::state::commands::dimensions::SheetDimensionStyle;
use crate::panels::{AnnotationField, AnnotationPanelMsg, DimensionToolForm};

/// The span the form's drawing shows until two points are clicked (mm).
const SAMPLE_SPAN_MM: f64 = 12.7;
const SAMPLE_OFFSET_MM: f64 = -2.54;

/// Whether `event` shows the Esc press that resumed is no longer down: its
/// release, or a window event after which that release may never arrive.
pub(crate) fn ends_held_resume_esc(event: &iced::Event) -> bool {
    match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyReleased { key, .. }) => {
            ESCAPE_KEY.matches(key)
        }
        iced::Event::Window(iced::window::Event::Unfocused | iced::window::Event::Closed) => true,
        _ => false,
    }
}

/// The form showing `points` and the values the next dimension takes. With
/// From clicked, To shows `cursor` (the snapped pointer) until it is clicked.
fn dimension_form(
    tool: Tool,
    style: &SheetDimensionStyle,
    points: &[Point],
    cursor: Option<Point>,
    is_paused: bool,
) -> Box<DimensionToolForm> {
    let from = points.first().copied();
    let to = points.get(1).copied();
    let following = from.and(cursor).filter(|_| to.is_none());
    let shown_from = from.unwrap_or(Point::new(0.0, 0.0));
    let shown_to = to
        .or(following)
        .unwrap_or(Point::new(shown_from.x + SAMPLE_SPAN_MM, shown_from.y));
    let is_aligned = tool == Tool::AlignedDimension;
    let direction = style.direction.unwrap_or(if is_aligned {
        DimensionDirection::Aligned
    } else {
        SchDimension::linear_direction(shown_from, shown_to)
    });
    let mut dimension = SchDimension::new(
        uuid::Uuid::nil(),
        shown_from,
        shown_to,
        SAMPLE_OFFSET_MM,
        direction,
    );
    dimension.units = style.units;
    dimension.precision = style.precision;
    dimension.arrows = style.arrows;
    dimension.override_text = style.override_text.clone();
    Box::new(DimensionToolForm {
        dimension,
        is_aligned,
        has_from: from.is_some(),
        has_to: to.is_some(),
        is_to_following: following.is_some(),
        is_paused,
        is_held_elsewhere: false,
    })
}

/// The form of a window that does not hold the dimension under way: the
/// tool's settings, without that dimension's points and Override, whose box
/// is read-only here.
fn form_without_points(
    tool: Tool,
    style: &SheetDimensionStyle,
    is_paused: bool,
) -> Box<DimensionToolForm> {
    let mut settings = style.clone();
    settings.end_dimension();
    let mut form = dimension_form(tool, &settings, &[], None, is_paused);
    form.is_held_elsewhere = true;
    form
}

impl Signex {
    /// The dimension tool armed on a schematic sheet.
    fn armed_dimension_tool(&self) -> Option<Tool> {
        armed_dimension_tool(self)
    }

    /// What Properties shows while a dimension tool is armed.
    pub(crate) fn dimension_tool_form(&self) -> Option<Box<DimensionToolForm>> {
        dimension_tool_form(self)
    }

    /// The pointer moved: while To follows it, Properties shows the span
    /// the next click would place (mockup row 157).
    pub(crate) fn dimension_tool_cursor_moved(&mut self) {
        dimension_tool_cursor_moved(self)
    }

    /// The form for windows that do not hold the unpaused dimension under
    /// way, with the window that does.
    pub(crate) fn form_for_other_windows(
        &self,
    ) -> Option<(Option<iced::window::Id>, Box<DimensionToolForm>)> {
        form_for_other_windows(self)
    }

    /// Whether the Properties form belongs to the armed dimension tool.
    pub(crate) fn is_dimension_tool_form_shown(&self) -> bool {
        is_dimension_tool_form_shown(self)
    }

    /// Whether `msg` edits what belongs to a dimension held in another
    /// window: its points, its Override text.
    fn edits_dimension_held_elsewhere(&self, msg: &AnnotationPanelMsg) -> bool {
        edits_dimension_held_elsewhere(self, msg)
    }

    /// A message of the armed tool's form: it edits the tool, never the sheet.
    pub(crate) fn handle_dimension_tool_panel(&mut self, msg: AnnotationPanelMsg) -> Task<Message> {
        handle_dimension_tool_panel(self, msg)
    }

    /// Enter in the form: the typed value stands and a paused tool goes on
    /// placing, as a second Tab does. Text that does not read, in whichever
    /// box of the form holds it, stays there and keeps the pause.
    fn submit_dimension_tool_field(&mut self, field: AnnotationField) -> Task<Message> {
        submit_dimension_tool_field(self, field)
    }

    /// Whether this key event is a repeat of the Esc press that resumed from
    /// the Override box. A new Esc press or its release ends that hold; the
    /// release is read here too because a quick tap can arrive before the
    /// held-Esc listener is live.
    pub(crate) fn is_repeat_of_resuming_esc(&mut self, event: &iced::keyboard::Event) -> bool {
        is_repeat_of_resuming_esc(self, event)
    }

    /// Whether the armed tool's form holds text that does not read, in any
    /// of its boxes: Tab keeps the pause for it (mockup row 157).
    pub(crate) fn dimension_form_holds_refused_text(&self) -> bool {
        dimension_form_holds_refused_text(self)
    }

    /// Whether the text typed in the form, if any, reads for its own box.
    fn dimension_form_draft_reads(&self) -> bool {
        dimension_form_draft_reads(self)
    }

    fn apply_dimension_tool_edit(&mut self, edit: &AnnotationEdit) {
        apply_dimension_tool_edit(self, edit)
    }

    /// Space while a dimension is under way: the line goes to the other side
    /// of the measured points. `false` leaves the key to its usual action.
    pub(crate) fn flip_dimension_side(&mut self) -> bool {
        flip_dimension_side(self)
    }

    /// Text typed in the form belongs to the dimension under way.
    pub(crate) fn drop_dimension_form_draft(&mut self) {
        drop_dimension_form_draft(self)
    }

    /// The tool changed: a picked direction and a pause's saved values
    /// belong to the tool they were made under.
    pub(crate) fn leave_dimension_tool(&mut self) {
        leave_dimension_tool(self)
    }

    /// Tab paused the armed tool: keep what Esc puts back.
    pub(crate) fn note_dimension_tool_pause(&mut self) {
        note_dimension_tool_pause(self)
    }

    /// Tab paused the armed tool: the keys go to the Override box.
    pub(crate) fn focus_dimension_override(&self) -> Task<Message> {
        focus_dimension_override(self)
    }

    /// The pause ended: the box lets go, so Space and Tab reach the tool, and
    /// text it refused does not outlive the pause it was typed in.
    pub(crate) fn release_dimension_override(&mut self) -> Task<Message> {
        release_dimension_override(self)
    }

    /// Esc while paused: drop the form's edits.
    pub(crate) fn restore_dimension_tool_pause(&mut self) {
        restore_dimension_tool_pause(self)
    }
}

fn armed_dimension_tool(app: &Signex) -> Option<Tool> {
    let tool = app.interaction_state.current_tool;
    (matches!(tool, Tool::LinearDimension | Tool::AlignedDimension)
        && !app.has_active_pcb()
        && engine_in_view(app).is_some())
    .then_some(tool)
}

fn dimension_tool_form(app: &Signex) -> Option<Box<DimensionToolForm>> {
    let tool = app.armed_dimension_tool()?;
    let state = &app.interaction_state;
    let is_paused = state.active_canvas().placement_paused;
    let annotation = &state.annotation_tool;
    if state.is_annotation_held_elsewhere() && !state.is_sheet_pause_elsewhere() {
        return Some(form_without_points(tool, &annotation.dimension, is_paused));
    }
    // Paused, nothing follows the pointer, as on the canvas.
    let cursor = (!is_paused).then(|| {
        let (x, y) = app.snap_to_grid(app.ui_state.cursor_x, app.ui_state.cursor_y);
        Point::new(x, y)
    });
    Some(dimension_form(
        tool,
        &annotation.dimension,
        &annotation.points,
        cursor,
        is_paused,
    ))
}

fn dimension_tool_cursor_moved(app: &mut Signex) {
    if app.armed_dimension_tool().is_none()
        || app.interaction_state.annotation_tool.points.len() != 1
    {
        return;
    }
    let form = app.dimension_tool_form();
    if app.document_view.panel_ctx.annotation.dimension_tool != form {
        app.document_view.panel_ctx.annotation.dimension_tool = form;
    }
}

fn form_for_other_windows(
    app: &Signex,
) -> Option<(Option<iced::window::Id>, Box<DimensionToolForm>)> {
    let state = &app.interaction_state;
    let owner = state.annotation_points_window()?;
    if state.pause_owner().is_some() {
        return None;
    }
    let form = form_without_points(state.current_tool, &state.annotation_tool.dimension, false);
    Some((owner, form))
}

fn is_dimension_tool_form_shown(app: &Signex) -> bool {
    app.armed_dimension_tool().is_some()
}

fn edits_dimension_held_elsewhere(app: &Signex, msg: &AnnotationPanelMsg) -> bool {
    use AnnotationField::{DimensionPoint, OverrideText};
    app.interaction_state.is_annotation_held_elsewhere()
        && matches!(
            msg,
            AnnotationPanelMsg::FieldTyped(DimensionPoint(..) | OverrideText, _)
                | AnnotationPanelMsg::FieldSubmitted(DimensionPoint(..) | OverrideText)
                | AnnotationPanelMsg::Picked(
                    AnnotationEdit::DimensionPoint(..)
                        | AnnotationEdit::OverrideEnabled(_)
                        | AnnotationEdit::OverrideText(_)
                )
        )
}

fn handle_dimension_tool_panel(app: &mut Signex, msg: AnnotationPanelMsg) -> Task<Message> {
    // The values of a dimension paused in another window are that
    // window's form to edit, and a held point is its window's alone.
    if app.interaction_state.is_sheet_pause_elsewhere() || app.edits_dimension_held_elsewhere(&msg)
    {
        return Task::none();
    }
    let id = uuid::Uuid::nil();
    match msg {
        AnnotationPanelMsg::FieldTyped(field, text) => {
            let edit = engine_in_view(app).and_then(|engine| {
                let sheet = engine.document();
                field.edit(&text, |y| sheet.page_y(y))
            });
            app.document_view.panel_ctx.annotation.draft = Some((id, field, text));
            if let Some(edit) = edit {
                app.apply_dimension_tool_edit(&edit);
            }
        }
        AnnotationPanelMsg::FieldSubmitted(field) => {
            return app.submit_dimension_tool_field(field);
        }
        AnnotationPanelMsg::Picked(edit) => {
            app.document_view.panel_ctx.annotation.draft = None;
            app.apply_dimension_tool_edit(&edit);
        }
        // The box captured the key: this is the press's one Esc. Only the
        // pause answers, so no menu or dialog of any window closes.
        AnnotationPanelMsg::OverrideEscaped => {
            app.cancel_pending_chord();
            if app.interaction_state.active_canvas().placement_paused {
                app.interaction_state.annotation_tool.is_resume_esc_held = true;
                return app.resume_placement_without_edits();
            }
            return Task::none();
        }
        AnnotationPanelMsg::CsvImportRequested
        | AnnotationPanelMsg::CsvExportRequested
        | AnnotationPanelMsg::Image(_)
        | AnnotationPanelMsg::Timing(_) => {}
    }
    app.sync_annotation_draft();
    Task::none()
}

fn submit_dimension_tool_field(app: &mut Signex, field: AnnotationField) -> Task<Message> {
    let is_paused = app.interaction_state.active_canvas().placement_paused;
    if is_paused && !app.dimension_form_draft_reads() {
        return Task::none();
    }
    let draft = &mut app.document_view.panel_ctx.annotation.draft;
    draft.take_if(|(id, f, _)| id.is_nil() && *f == field);
    app.sync_annotation_draft();
    if !is_paused {
        return Task::none();
    }
    app.update(Message::Tool(ToolMessage::PrePlacementTab))
}

fn is_repeat_of_resuming_esc(app: &mut Signex, event: &iced::keyboard::Event) -> bool {
    use iced::keyboard::Event::{KeyPressed, KeyReleased};
    let held = &mut app.interaction_state.annotation_tool.is_resume_esc_held;
    match event {
        KeyPressed { key, repeat, .. } if ESCAPE_KEY.matches(key) => {
            *held &= *repeat;
            *held
        }
        KeyReleased { key, .. } if ESCAPE_KEY.matches(key) => {
            *held = false;
            false
        }
        _ => false,
    }
}

fn dimension_form_holds_refused_text(app: &Signex) -> bool {
    app.armed_dimension_tool().is_some() && !app.dimension_form_draft_reads()
}

fn dimension_form_draft_reads(app: &Signex) -> bool {
    let draft = app.document_view.panel_ctx.annotation.draft.as_ref();
    draft
        .filter(|(id, _, _)| id.is_nil())
        .is_none_or(|(_, field, text)| {
            engine_in_view(app).is_some_and(|engine| {
                let sheet = engine.document();
                field.edit(text, |y| sheet.page_y(y)).is_some()
            })
        })
}

fn apply_dimension_tool_edit(app: &mut Signex, edit: &AnnotationEdit) {
    let Some(form) = app.dimension_tool_form() else {
        return;
    };
    // This window's form has no Override of the dimension held elsewhere.
    let keeps_override = app.interaction_state.is_annotation_held_elsewhere();
    let tool = &mut app.interaction_state.annotation_tool;
    match edit {
        // A pick pins the direction even when it matches the drag's.
        AnnotationEdit::Direction(direction) => {
            tool.dimension.direction = Some(*direction);
            return;
        }
        // An emptied box holds nothing typed: Override is off again.
        AnnotationEdit::OverrideText(text) if form.is_paused && text.is_empty() => {
            tool.dimension.override_text = None;
            app.document_view.panel_ctx.annotation.draft = None;
            return;
        }
        // Nothing is measured yet, so there is no value to start from.
        AnnotationEdit::OverrideEnabled(true) if !form.has_to => {
            tool.dimension.override_text = Some(String::new());
            return;
        }
        _ => {}
    }
    let drawing = SchDrawing::Dimension(form.dimension);
    let Some(SchDrawing::Dimension(next)) = apply_annotation_edit(&drawing, edit) else {
        return;
    };
    if let AnnotationEdit::DimensionPoint(second, _, _) = edit {
        let (index, value) = if *second {
            (1, next.to)
        } else {
            (0, next.from)
        };
        if let Some(point) = tool.points.get_mut(index) {
            *point = value;
        }
        return;
    }
    tool.dimension.units = next.units;
    tool.dimension.precision = next.precision;
    tool.dimension.arrows = next.arrows;
    if !keeps_override {
        tool.dimension.override_text = next.override_text;
    }
}

fn flip_dimension_side(app: &mut Signex) -> bool {
    if app.armed_dimension_tool().is_none()
        || app.interaction_state.annotation_tool.points.is_empty()
    {
        return false;
    }
    if !app.interaction_state.active_canvas().placement_paused
        && !app.interaction_state.is_sheet_pause_elsewhere()
        && !app.interaction_state.is_annotation_held_elsewhere()
    {
        let style = &mut app.interaction_state.annotation_tool.dimension;
        style.flipped = !style.flipped;
        app.sync_annotation_draft();
    }
    true
}

fn drop_dimension_form_draft(app: &mut Signex) {
    let draft = &mut app.document_view.panel_ctx.annotation.draft;
    if matches!(draft, Some((id, _, _)) if id.is_nil()) {
        *draft = None;
    }
}

fn leave_dimension_tool(app: &mut Signex) {
    let tool = &mut app.interaction_state.annotation_tool;
    tool.dimension.direction = None;
    tool.paused_with = None;
}

fn note_dimension_tool_pause(app: &mut Signex) {
    let is_armed = app.armed_dimension_tool().is_some();
    let tool = &mut app.interaction_state.annotation_tool;
    tool.paused_with = is_armed.then(|| Box::new((tool.dimension.clone(), tool.points.clone())));
    if is_armed {
        // A folded section has no box to take the keys.
        app.document_view
            .panel_ctx
            .collapsed_sections
            .remove(crate::panels::DIMENSION_TEXT_SECTION);
        app.sync_annotation_draft();
    }
}

fn focus_dimension_override(app: &Signex) -> Task<Message> {
    if app.armed_dimension_tool().is_none() {
        return Task::none();
    }
    iced::widget::operation::focus(iced::widget::Id::new(
        crate::panels::DIMENSION_OVERRIDE_INPUT,
    ))
}

fn release_dimension_override(app: &mut Signex) -> Task<Message> {
    if app.armed_dimension_tool().is_none()
        || app.interaction_state.active_canvas().placement_paused
    {
        return Task::none();
    }
    app.drop_dimension_form_draft();
    app.sync_annotation_draft();
    super::super::detached_modals::unfocus_text_inputs()
}

fn restore_dimension_tool_pause(app: &mut Signex) {
    let tool = &mut app.interaction_state.annotation_tool;
    if let Some(values) = tool.paused_with.take() {
        (tool.dimension, tool.points) = *values;
        app.document_view.panel_ctx.annotation.draft = None;
        app.sync_annotation_draft();
    }
}
