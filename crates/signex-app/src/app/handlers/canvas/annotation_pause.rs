//! A paused sheet tool belongs to its window (mockup row 157), whatever the
//! tool: wires, parts, labels, shapes, Beziers and dimensions alike (#2842).
//! Only that window's Esc acts on it, other canvases ignore clicks, other
//! Properties forms are read-only, a detached Properties follows it (its Tab
//! included), and picking another tool from any window ends it. The pause
//! is read through [`InteractionState::pause_owner`].

use super::super::super::*;
use crate::app::state::{InteractionState, WindowKind};
use crate::panels::{
    DimensionToolForm, PanelContext, PanelKind, PrePlacementData, PrePlacementKind,
};

impl InteractionState {
    /// No placement tool is armed, so a stored pre-placement form waits for
    /// the next one instead of taking Properties.
    pub(crate) fn is_placement_form_idle(&self) -> bool {
        self.current_tool == Tool::Select && self.placement.is_none()
    }
}

/// What every Properties context is brought in line with.
struct ToolFormSync {
    /// The window of the paused sheet tool.
    pause_owner: Option<Option<iced::window::Id>>,
    is_dimension: bool,
    /// No placement tool is armed: a stored form waits, unshown.
    is_form_idle: bool,
    /// The kind of form a Tab would build for the armed tool.
    form_kind: Option<PrePlacementKind>,
    /// The holder of an unpaused dimension, and the form for everyone else.
    held: Option<(Option<iced::window::Id>, Box<DimensionToolForm>)>,
}

/// Whether `form` was built for another kind of tool than the armed one, so
/// it is not shown until such a tool is armed again (#2842). Tools that
/// share a kind (every tool of `PrePlacementKind::Other`) share its form.
fn is_form_of_another_tool(
    form: Option<&PrePlacementData>,
    armed: Option<PrePlacementKind>,
) -> bool {
    form.zip(armed)
        .is_some_and(|(form, kind)| form.kind != kind)
}

/// One Properties context's view of the tool; `this` is its window.
fn sync_form(ctx: &mut PanelContext, this: Option<iced::window::Id>, sync: &ToolFormSync) {
    let is_stale_form = is_form_of_another_tool(ctx.pre_placement.as_ref(), sync.form_kind);
    let annotation = &mut ctx.annotation;
    let owner = sync.pause_owner;
    annotation.is_tool_paused_elsewhere = owner.is_some_and(|owner| owner != this);
    annotation.is_placement_form_idle = sync.is_form_idle || is_stale_form;
    if !sync.is_dimension {
        annotation.dimension_tool = None;
        annotation.draft.take_if(|(id, _, _)| id.is_nil());
        return;
    }
    let held_elsewhere = sync.held.as_ref().filter(|(holder, _)| *holder != this);
    if let Some((_, form)) = held_elsewhere
        && annotation.dimension_tool.is_some()
    {
        annotation.dimension_tool = Some(form.clone());
        annotation.draft.take_if(|(id, _, _)| id.is_nil());
    }
    if let Some(form) = annotation.dimension_tool.as_mut() {
        form.is_paused = owner == Some(this);
        form.is_held_elsewhere = held_elsewhere.is_some();
    }
}

impl Signex {
    /// The window an input came from: the one acting, else `window` with
    /// main as `None`.
    fn input_window(&self, window: Option<iced::window::Id>) -> Option<iced::window::Id> {
        input_window(self, window)
    }

    /// Whether a paused sheet tool belongs to a window other than the one
    /// this input came from.
    pub(crate) fn is_pause_of_another(&self, window: Option<iced::window::Id>) -> bool {
        is_pause_of_another(self, window)
    }

    /// Whether a canvas input from `window` meets a pause: its own canvas is
    /// paused, or the pause belongs to another window. Either way no tool
    /// takes it.
    pub(crate) fn is_canvas_input_paused(&self, window: Option<iced::window::Id>) -> bool {
        is_canvas_input_paused(self, window)
    }

    /// Whether a Properties form is shown for no tool: none is armed, or it
    /// was built for another tool than the armed one.
    pub(crate) fn is_placement_form_idle_for(&self, form: Option<&PrePlacementData>) -> bool {
        is_placement_form_idle_for(self, form)
    }

    /// The kind of form a Tab would build for the armed tool; `None` with no
    /// tool armed.
    fn armed_form_kind(&self) -> Option<PrePlacementKind> {
        armed_form_kind(self)
    }

    /// Esc in `window` with a sheet tool paused: the owner resumes, any
    /// other window leaves it alone. `None` when nothing is paused.
    pub(in crate::app) fn escape_sheet_pause(
        &mut self,
        window: Option<iced::window::Id>,
    ) -> Option<Task<Message>> {
        escape_sheet_pause(self, window)
    }

    /// Another tool was picked, in any window: the pause ends and its window
    /// unfreezes. Main's slot is out of reach while a window acts:
    /// `end_main_canvas_work` clears it.
    pub(crate) fn end_sheet_pause(&mut self) {
        end_sheet_pause(self)
    }

    /// Bring every Properties context in line with the pause. Skipped inside
    /// a window's swap, where the main slot holds that window's context.
    pub(in crate::app) fn sync_paused_tool_forms(&mut self) {
        sync_paused_tool_forms(self)
    }

    /// The undocked window whose pause a detached Properties follows.
    pub(crate) fn detached_properties_owner(&self, kind: PanelKind) -> Option<iced::window::Id> {
        detached_properties_owner(self, kind)
    }

    /// The window a command typed in `window` runs for. Tab in a detached
    /// Properties that follows an undocked window's pause runs in that
    /// window, as Enter in its form does (#2842); anything else stays.
    pub(in crate::app) fn command_window(
        &self,
        message: &Message,
        window: Option<iced::window::Id>,
    ) -> Option<iced::window::Id> {
        command_window(self, message, window)
    }
}

fn input_window(app: &Signex, window: Option<iced::window::Id>) -> Option<iced::window::Id> {
    let main = app.ui_state.main_window_id;
    app.interaction_state
        .acting_window
        .or(window.filter(|id| main != Some(*id)))
}

fn is_pause_of_another(app: &Signex, window: Option<iced::window::Id>) -> bool {
    app.interaction_state
        .pause_owner()
        .is_some_and(|owner| owner != app.input_window(window))
}

fn is_canvas_input_paused(app: &Signex, window: Option<iced::window::Id>) -> bool {
    app.interaction_state.active_canvas().placement_paused || app.is_pause_of_another(window)
}

fn is_placement_form_idle_for(app: &Signex, form: Option<&PrePlacementData>) -> bool {
    app.interaction_state.is_placement_form_idle()
        || is_form_of_another_tool(form, app.armed_form_kind())
}

fn armed_form_kind(app: &Signex) -> Option<PrePlacementKind> {
    (app.interaction_state.current_tool != Tool::Select).then(|| app.tab_form_fields(None).0)
}

fn escape_sheet_pause(app: &mut Signex, window: Option<iced::window::Id>) -> Option<Task<Message>> {
    let owner = app.interaction_state.pause_owner()?;
    let typed_in = app.input_window(window);
    if owner != typed_in {
        if typed_in.is_none() && app.has_active_pcb() {
            app.clear_pcb_selection();
        }
        return Some(Task::none());
    }
    Some(match owner {
        Some(id) if app.interaction_state.acting_window != Some(id) => {
            app.run_in_window_document(id, Signex::resume_placement_without_edits)
        }
        _ => app.resume_placement_without_edits(),
    })
}

fn end_sheet_pause(app: &mut Signex) {
    let state = &mut app.interaction_state;
    let Some(owner) = state.pause_owner() else {
        return;
    };
    state.placement_pause = None;
    let slot = if owner == state.acting_window {
        Some(&mut state.canvas)
    } else {
        owner.and_then(|id| state.canvases.get_mut(&id))
    };
    if let Some(slot) = slot {
        slot.placement_paused = false;
        slot.tool_preview = None;
        slot.clear_overlay_cache();
    }
}

fn sync_paused_tool_forms(app: &mut Signex) {
    let state = &app.interaction_state;
    if state.acting_window.is_some() {
        return;
    }
    let sync = ToolFormSync {
        pause_owner: state.pause_owner(),
        is_dimension: matches!(
            state.current_tool,
            Tool::LinearDimension | Tool::AlignedDimension
        ),
        is_form_idle: state.is_placement_form_idle(),
        form_kind: app.armed_form_kind(),
        held: app.form_for_other_windows(),
    };
    let document = &mut app.document_view;
    sync_form(&mut document.panel_ctx, None, &sync);
    for (window, ctx) in &mut document.window_panel_ctx {
        sync_form(ctx, Some(*window), &sync);
    }
}

fn detached_properties_owner(app: &Signex, kind: PanelKind) -> Option<iced::window::Id> {
    (kind == PanelKind::Properties)
        .then(|| app.interaction_state.pause_owner())
        .flatten()
        .flatten()
        .filter(|window| app.is_document_window(*window))
}

fn command_window(
    app: &Signex,
    message: &Message,
    window: Option<iced::window::Id>,
) -> Option<iced::window::Id> {
    let is_tab = matches!(message, Message::Tool(ToolMessage::PrePlacementTab));
    let from_detached_properties = window.is_some_and(|id| {
        matches!(
            app.ui_state.windows.get(&id),
            Some(WindowKind::DetachedPanel(PanelKind::Properties))
        )
    });
    if is_tab
        && from_detached_properties
        && let Some(owner) = app.detached_properties_owner(PanelKind::Properties)
    {
        return Some(owner);
    }
    window
}
