//! Footprint-editor grid / guide / snap-view handlers — the methods
//! behind the `FpEditor*` dock-panel messages that manage the Snap
//! Options sub-tab + snapping mode, the multi-grid Manager (`FpGridMsg`:
//! add / activate / menu / color / origin / properties / move / delete /
//! drag to reorder), and the guide Manager (add / delete / toggle /
//! reposition) on the active `.snxfpt` editor. The dispatcher in `mod.rs`
//! routes these panel messages here.
//!
//! A change to the grid list is one undo step and is stored in the file
//! (`grid_store::edit_grids`, #3284).

use iced::Task;
use signex_i18n::{ids, t};

use super::super::*;
use crate::library::editor::footprint::grid_store::edit_grids;
use crate::library::editor::footprint::state::FootprintEditorState;
use crate::panels::{FpGridMsg, FpGuideMsg};

/// What a typed Origin or Name keeps one undo step for: the row and the
/// field, so typing "12.5" is one step.
fn field_key(field: &'static str, idx: usize) -> Option<(&'static str, u128)> {
    Some((field, idx as u128))
}

impl Signex {
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_set_props_page(
        &mut self,
        page: &crate::panels::FootprintPropsPage,
    ) -> bool {
        handle_fp_editor_set_props_page(self, page)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_set_snap_subtab(
        &mut self,
        tab: &crate::library::editor::footprint::state::SnapSubTab,
    ) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.snap_subtab = *tab;
        }
        self.refresh_panel_ctx();
        true
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_set_snapping_mode(
        &mut self,
        mode: &crate::library::editor::footprint::state::SnappingMode,
    ) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.snapping_mode = *mode;
            editor.gui.canvas_cache.clear();
        }
        self.refresh_panel_ctx();
        true
    }

    /// One Grid Manager message: view state changes stay out of history;
    /// every change to the list is one undo step.
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_grid_msg(
        &mut self,
        msg: &FpGridMsg,
    ) -> Task<Message> {
        handle_fp_editor_grid_msg(self, msg)
    }

    /// A mouse release anywhere ends a Grid Manager drag in every footprint
    /// editor: a release off the rows moves nothing.
    pub(crate) fn end_fp_grid_drags(&mut self) {
        end_fp_grid_drags(self)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_guide_manager_add(
        &mut self,
    ) -> bool {
        handle_fp_editor_guide_manager_add(self)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_guide_add_vertical(
        &mut self,
    ) -> bool {
        handle_fp_editor_guide_add_vertical(self)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_guide_add_horizontal(
        &mut self,
    ) -> bool {
        handle_fp_editor_guide_add_horizontal(self)
    }

    /// A new guide on `axis` at the position that reads 0: the footprint's
    /// zero, or on a board sketch the board origin.
    fn add_fp_editor_guide(
        &mut self,
        axis: crate::library::editor::footprint::state::GuideAxis,
    ) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            let position_mm = editor.gui.state.guide_model_mm(axis, 0.0);
            editor
                .gui
                .state
                .guides
                .push(crate::library::editor::footprint::state::Guide {
                    axis,
                    position_mm,
                    enabled: true,
                });
            editor.gui.canvas_cache.clear();
        }
        self.refresh_panel_ctx();
        true
    }

    /// The Guides header's + and its menu (#2727): a pick arms the next
    /// canvas click to place that guide, as the board's Place on Board does,
    /// and says so in Messages.
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_guide_msg(
        &mut self,
        msg: FpGuideMsg,
    ) -> bool {
        handle_fp_editor_guide_msg(self, msg)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_guide_delete(
        &mut self,
        idx: &usize,
    ) -> bool {
        handle_fp_editor_guide_delete(self, idx)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_guide_toggle(
        &mut self,
        idx: &usize,
    ) -> bool {
        handle_fp_editor_guide_toggle(self, idx)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_guide_set_position(
        &mut self,
        idx: &usize,
        raw: &str,
    ) -> bool {
        handle_fp_editor_guide_set_position(self, idx, raw)
    }
}

fn handle_fp_editor_set_props_page(
    app: &mut Signex,
    page: &crate::panels::FootprintPropsPage,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.props_page = Some(*page);
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_grid_msg(app: &mut Signex, msg: &FpGridMsg) -> Task<Message> {
    let mut open_dialog = false;
    if let Some(editor) = app.active_footprint_editor_mut() {
        match msg {
            FpGridMsg::Added => {
                edit_grids(editor, None, |state| {
                    state.add_grid();
                    true
                });
            }
            FpGridMsg::ActiveSet(idx) => {
                if editor.gui.state.activate_grid(*idx) {
                    editor.gui.canvas_cache.clear();
                }
            }
            FpGridMsg::MenuToggled(idx) => {
                let view = &mut editor.gui.state.grid_view;
                view.menu = (view.menu != Some(*idx)).then_some(*idx);
            }
            FpGridMsg::ColorStepped(idx) => {
                edit_grids(editor, None, |state| state.step_grid_color(*idx));
                editor.gui.state.grid_view.menu = None;
            }
            FpGridMsg::OriginToggled(idx) => {
                let view = &mut editor.gui.state.grid_view;
                view.menu = None;
                view.origin_editing = (view.origin_editing != Some(*idx)).then_some(*idx);
            }
            FpGridMsg::PropertiesToggled(idx) => {
                let view = &mut editor.gui.state.grid_view;
                view.menu = None;
                view.properties_editing = (view.properties_editing != Some(*idx)).then_some(*idx);
            }
            FpGridMsg::Moved { idx, up } => {
                edit_grids(editor, None, |state| state.move_grid(*idx, *up));
            }
            FpGridMsg::Deleted(idx) => {
                edit_grids(editor, None, |state| state.delete_grid(*idx));
            }
            FpGridMsg::NameTyped(idx, name) => {
                let key = FootprintEditorState::grid_buffer_key("name", *idx);
                editor.gui.state.numeric_buffers.insert(key, name.clone());
                edit_grids(editor, field_key("grid.name", *idx), |state| {
                    state.rename_grid(*idx, name)
                });
            }
            FpGridMsg::OriginXTyped(idx, text) => origin_typed(editor, *idx, 0, text),
            FpGridMsg::OriginYTyped(idx, text) => origin_typed(editor, *idx, 1, text),
            FpGridMsg::DisplayDialogOpened(idx) => {
                if editor.gui.state.activate_grid(*idx) {
                    editor.gui.canvas_cache.clear();
                    open_dialog = true;
                }
            }
            FpGridMsg::DragStarted(idx) => {
                let view = &mut editor.gui.state.grid_view;
                view.menu = None;
                view.drag = Some(*idx);
            }
            FpGridMsg::RowEntered(idx) => editor.gui.state.grid_view.hover = Some(*idx),
            FpGridMsg::RowLeft(idx) => {
                let view = &mut editor.gui.state.grid_view;
                if view.hover == Some(*idx) {
                    view.hover = None;
                }
            }
            FpGridMsg::DragEnded => end_drag(editor),
            FpGridMsg::Dropped { from, to } => {
                end_drag(editor);
                edit_grids(editor, None, |state| state.drop_grid(*from, *to));
            }
        }
    }
    app.refresh_panel_ctx();
    if open_dialog {
        // The Ctrl+G dialog reads the active grid's step and styles.
        return app.update(Message::GridProperties(GridPropertiesMsg::Open));
    }
    Task::none()
}

fn end_fp_grid_drags(app: &mut Signex) {
    for editor in app.document_state.footprint_editors.values_mut() {
        end_drag(editor);
    }
    app.refresh_panel_ctx();
}

fn handle_fp_editor_guide_manager_add(app: &mut Signex) -> bool {
    // v0.18.20 — bare "Add" button defaults to a vertical
    // guide at world X = 0; users can flip via the row's
    // axis label and edit the position field afterwards.
    app.add_fp_editor_guide(crate::library::editor::footprint::state::GuideAxis::Vertical)
}

fn handle_fp_editor_guide_add_vertical(app: &mut Signex) -> bool {
    app.add_fp_editor_guide(crate::library::editor::footprint::state::GuideAxis::Vertical)
}

fn handle_fp_editor_guide_add_horizontal(app: &mut Signex) -> bool {
    app.add_fp_editor_guide(crate::library::editor::footprint::state::GuideAxis::Horizontal)
}

fn handle_fp_editor_guide_msg(app: &mut Signex, msg: FpGuideMsg) -> bool {
    let picked = matches!(
        msg,
        FpGuideMsg::VerticalPicked | FpGuideMsg::HorizontalPicked
    );
    let mut armed = false;
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.guide_add.apply(msg);
        armed = picked;
    }
    if armed {
        let hint = t!(app.ui_state.i18n, ids::EDITORS_FP_PROPS_GUIDE_PLACE_HINT);
        crate::diagnostics::log_info(hint.into_string());
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_guide_delete(app: &mut Signex, idx: &usize) -> bool {
    let idx = *idx;
    if let Some(editor) = app.active_footprint_editor_mut()
        && idx < editor.gui.state.guides.len()
    {
        editor.gui.state.guides.remove(idx);
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_guide_toggle(app: &mut Signex, idx: &usize) -> bool {
    let idx = *idx;
    if let Some(editor) = app.active_footprint_editor_mut()
        && let Some(g) = editor.gui.state.guides.get_mut(idx)
    {
        g.enabled = !g.enabled;
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_guide_set_position(app: &mut Signex, idx: &usize, raw: &str) -> bool {
    let idx = *idx;
    if let Some(parsed) = crate::numeric_field::parse_field_f64(raw) {
        if let Some(editor) = app.active_footprint_editor_mut()
            && let Some(axis) = editor.gui.state.guides.get(idx).map(|g| g.axis)
        {
            let position_mm = editor.gui.state.guide_model_mm(axis, parsed);
            editor.gui.state.guides[idx].position_mm = position_mm;
            editor.gui.canvas_cache.clear();
        }
        app.refresh_panel_ctx();
    }
    // Invalid float (e.g. user typing "-") — silently drop
    // so the input keeps capturing keystrokes.
    true
}

/// The drag over: forget the dragged and the hovered row.
fn end_drag(editor: &mut crate::app::FootprintDocument) {
    let view = &mut editor.gui.state.grid_view;
    view.drag = None;
    view.hover = None;
}

/// A typed Origin coordinate of row `idx` (`axis` 0: x, 1: y). Text that is
/// not a finite number changes nothing, so the field keeps taking keystrokes.
fn origin_typed(editor: &mut crate::app::FootprintDocument, idx: usize, axis: usize, text: &str) {
    let (buffer, field) = if axis == 0 {
        ("origin_x", "grid.origin_x")
    } else {
        ("origin_y", "grid.origin_y")
    };
    let key = FootprintEditorState::grid_buffer_key(buffer, idx);
    editor
        .gui
        .state
        .numeric_buffers
        .insert(key, text.to_string());
    let Some(mm) = crate::numeric_field::parse_field_f64(text) else {
        return;
    };
    edit_grids(editor, field_key(field, idx), |state| {
        state.set_grid_origin(idx, axis, mm)
    });
}
