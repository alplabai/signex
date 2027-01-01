//! A paused placement ends when its sheet is read again (mockup row 157): the
//! clicked points go, the canvas unfreezes and the tool stays armed. What was
//! typed for the next placement stays. An unpaused dimension, Bezier or curve
//! on that sheet ends too: its points may no longer fit the content (#2842;
//! curves: DECISIONS 2026-11-29).

use std::path::{Path, PathBuf};

use super::super::super::*;
use crate::app::state::WindowKind;

impl Signex {
    /// The sheet `window` shows (`None` is main). Main's sheet is out of
    /// reach while a window acts.
    fn sheet_of_window(&self, window: Option<iced::window::Id>) -> Option<PathBuf> {
        sheet_of_window(self, window)
    }

    /// End the sheet pause, or else the unpaused dimension, Bezier or curve
    /// under way, when `is_changed` says its sheet was read again.
    pub(crate) fn end_pause_on_sheet(
        &mut self,
        is_changed: impl Fn(&Path) -> bool,
    ) -> Task<Message> {
        end_pause_on_sheet(self, is_changed)
    }

    /// The unpaused dimension, Bezier or curve under way (its held points,
    /// `held_points_window`) ends when its sheet was read again; the tool
    /// stays armed and what was typed for the next one stays. A curve's
    /// preview goes with its points (Caner, 2026-11-29): a curve tool shows
    /// none until its first click, so the refreshed form must not put an
    /// empty one back.
    fn end_points_on_sheet(&mut self, is_changed: impl Fn(&Path) -> bool) -> Task<Message> {
        end_points_on_sheet(self, is_changed)
    }

    /// Drop the annotation preview of `window`'s canvas (`None` is main).
    fn clear_annotation_draft_of(&mut self, window: Option<iced::window::Id>) {
        clear_annotation_draft_of(self, window)
    }

    /// The tool's form after its points went: main's here, and that of
    /// `window` when it is an undocked window not acting now.
    fn refresh_tool_form_of(&mut self, window: Option<iced::window::Id>) -> Task<Message> {
        refresh_tool_form_of(self, window)
    }
}

fn sheet_of_window(app: &Signex, window: Option<iced::window::Id>) -> Option<PathBuf> {
    match window {
        Some(id) => match app.ui_state.windows.get(&id)? {
            WindowKind::UndockedTab { path, .. } => Some(path.clone()),
            _ => None,
        },
        None if app.interaction_state.acting_window.is_none() => {
            app.sheet_in_view().map(std::path::Path::to_path_buf)
        }
        None => None,
    }
}

fn end_pause_on_sheet(app: &mut Signex, is_changed: impl Fn(&Path) -> bool) -> Task<Message> {
    let Some(owner) = app.interaction_state.pause_owner() else {
        return app.end_points_on_sheet(is_changed);
    };
    let Some(path) = app.sheet_of_window(owner) else {
        return Task::none();
    };
    if !is_changed(&path) {
        return Task::none();
    }
    let state = &mut app.interaction_state;
    state.placement_pause = None;
    state.annotation_tool.paused_with = None;
    // A wire begun in another window before the pause is that window's.
    // Held dimension, Bezier or curve points are always the owner's: Tab
    // over another window's points is refused and a pause takes no click
    // from another window.
    let keep_wire = state.wire_drawing && state.wire_window != owner;
    let acting = state.acting_window;
    let slot = if owner == acting {
        Some(&mut state.canvas)
    } else {
        owner.and_then(|id| state.canvases.get_mut(&id))
    };
    if let Some(slot) = slot {
        slot.placement_paused = false;
        slot.clear_overlay_cache();
    }
    app.clear_drawing_buffers_keeping(keep_wire, false);
    let window_form = app.refresh_tool_form_of(owner);
    let released = crate::app::handlers::detached_modals::unfocus_text_inputs();
    Task::batch([window_form, released])
}

fn end_points_on_sheet(app: &mut Signex, is_changed: impl Fn(&Path) -> bool) -> Task<Message> {
    let Some(window) = app.interaction_state.held_points_window() else {
        return Task::none();
    };
    let path = app.sheet_of_window(window);
    if !path.is_some_and(|path| is_changed(&path)) {
        return Task::none();
    }
    let state = &mut app.interaction_state;
    let tool = &mut state.annotation_tool;
    tool.points.clear();
    tool.paused_with = None;
    tool.dimension.end_dimension();
    app.clear_annotation_draft_of(window);
    let refreshed = app.refresh_tool_form_of(window);
    if super::curve_tool_of(app.interaction_state.current_tool).is_some() {
        app.clear_annotation_draft_of(window);
    }
    refreshed
}

fn clear_annotation_draft_of(app: &mut Signex, window: Option<iced::window::Id>) {
    let state = &mut app.interaction_state;
    let slot = if window == state.acting_window {
        Some(&mut state.canvas)
    } else {
        window.and_then(|id| state.canvases.get_mut(&id))
    };
    if let Some(slot) = slot {
        slot.annotation_draft = None;
        slot.clear_overlay_cache();
    }
}

fn refresh_tool_form_of(app: &mut Signex, window: Option<iced::window::Id>) -> Task<Message> {
    app.drop_dimension_form_draft();
    app.sync_annotation_draft();
    let acting = app.interaction_state.acting_window;
    let Some(id) = window.filter(|id| acting != Some(*id)) else {
        return Task::none();
    };
    app.run_in_window_document(id, |app| {
        app.drop_dimension_form_draft();
        app.sync_annotation_draft();
        Task::none()
    })
}
