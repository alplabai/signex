//! The board Properties panel with nothing selected (#2353). The selection
//! filter and the snap options are editor settings for the session
//! (`UiState`); the snap grid step is the board's own and changes through
//! one `BoardCommand::SetGridSize` undo step, the guides, extra grids and
//! sheet through `pcb_board_options` (#2374).

use iced::Task;
use pcb_geom::{ItemRef, Side};
use signex_engine::pcb::BoardCommand;
use signex_i18n::{ids, t};
use signex_types::measure::parse_length_field_mm;

use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{Message, OverlayMsg, Signex};
use crate::panels::{BoardTab, ComponentSide, PanelKind, PcbBoardMsg, pcb_board_properties};

impl Signex {
    pub(crate) fn handle_pcb_board_panel(&mut self, msg: &PcbBoardMsg) -> Task<Message> {
        handle_pcb_board_panel(self, msg)
    }

    /// Select the board's components on `side`, as a Board Information count
    /// asks. Those on a hidden layer are left out.
    fn select_pcb_components(&mut self, side: ComponentSide) {
        select_pcb_components(self, side)
    }

    /// Apply the typed grid step, in the panel's unit, as one undo step; a
    /// step that is not a length above zero, or a refused edit, is said in
    /// the Messages panel and changes nothing. A step typed on another board
    /// is dropped: a field left after a board switch edits nothing (#3477).
    fn apply_pcb_grid_step(&mut self) {
        apply_pcb_grid_step(self)
    }

    /// A Fast Grids button: the grid in effect becomes that fast grid.
    fn apply_pcb_fast_grid(&mut self, index: usize) {
        apply_pcb_fast_grid(self, index)
    }

    /// The board's snap step becomes a preset held as `f32`, without its
    /// float noise (0.1 stays 0.1, not 0.10000000149). One finer than a
    /// board takes is refused, not read as the default step.
    pub(crate) fn set_pcb_grid_preset(&mut self, mm: f32) {
        set_pcb_grid_preset(self, mm)
    }

    /// A status-bar pick or grid key: the extra grid in effect takes it,
    /// else the board's own step. One undo step.
    pub(crate) fn set_pcb_grid_in_effect(&mut self, mm: f32) {
        set_pcb_grid_in_effect(self, mm)
    }

    /// `mm` to the nanometre, or `None` when that is finer than a board
    /// takes (`BOARD_GRID_MIN_NM`) or beyond the range the geometry holds.
    pub(crate) fn board_grid_step(mm: f64) -> Option<f64> {
        board_grid_step(mm)
    }

    fn say_pcb_grid_refused(&self, why: impl std::fmt::Display) {
        say_pcb_grid_refused(self, why)
    }

    /// Say that `board_grid_step` refused a step, and the finest it takes.
    pub(crate) fn say_pcb_grid_too_fine(&self) {
        say_pcb_grid_too_fine(self)
    }

    /// Set the board's snap step as one undo step; the step it already has
    /// is no edit. A refusal is said in the Messages panel.
    fn set_pcb_grid_step(&mut self, grid_mm: f64) {
        set_pcb_grid_step(self, grid_mm)
    }

    /// Run catalog command `id` as its menu row does. Inside an undocked
    /// window's swap it runs now, on that window's board: a task would land
    /// on the main window.
    fn run_board_panel_command(&mut self, id: &str) -> Task<Message> {
        run_board_panel_command(self, id)
    }
}

fn handle_pcb_board_panel(app: &mut Signex, msg: &PcbBoardMsg) -> Task<Message> {
    let mut task = Task::none();
    let view = &mut app.ui_state.pcb_board_panel;
    match msg {
        // Boards hold no parameters yet: that tab stays disabled.
        PcbBoardMsg::TabPicked(BoardTab::Parameters) => {}
        PcbBoardMsg::TabPicked(tab) => view.tab = *tab,
        PcbBoardMsg::SearchChanged(text) => view.search = text.clone(),
        // The header button opens the Active Bar's filter dropdown (#2383).
        PcbBoardMsg::FilterMenuToggled => {
            let open = &mut app.interaction_state.pcb_bar_menu;
            *open = match *open {
                Some(crate::app::PcbBarMenu::Filter) => None,
                _ => Some(crate::app::PcbBarMenu::Filter),
            };
        }
        PcbBoardMsg::GridStepTyped(text) => {
            let typed_on = app.active_tab_path();
            let view = &mut app.ui_state.pcb_board_panel;
            view.grid_draft = Some(text.clone());
            view.grid_draft_board = typed_on;
        }
        PcbBoardMsg::GridStepSubmitted => app.apply_pcb_grid_step(),
        // #3519: Esc backs out; the blur that follows finds no draft.
        PcbBoardMsg::GridStepEscaped => {
            view.grid_draft = None;
            view.grid_draft_board = None;
        }
        PcbBoardMsg::FilterKindToggled(kind) => task = app.toggle_pcb_filter_kind(*kind),
        PcbBoardMsg::FilterAllToggled => {
            let all = app.ui_state.pcb_pick_filter.is_all_on();
            app.set_all_pcb_filter_kinds(!all);
        }
        PcbBoardMsg::FilterAllSet(on) => app.set_all_pcb_filter_kinds(*on),
        PcbBoardMsg::FilterPresetAdded => task = app.add_pcb_filter_preset(),
        PcbBoardMsg::FilterPresetApplied(idx) => app.click_pcb_filter_preset(*idx),
        PcbBoardMsg::FilterPresetRenamed(idx, name) => {
            task = app.rename_pcb_filter_preset(*idx, name.clone());
        }
        PcbBoardMsg::FilterPresetRemoved(idx) => task = app.remove_pcb_filter_preset(*idx),
        PcbBoardMsg::SnapToGridsToggled => {
            let snap = &mut app.ui_state.pcb_snap;
            snap.to_grids = !snap.to_grids;
        }
        PcbBoardMsg::SnapScopePicked(scope) => app.ui_state.pcb_snap.scope = *scope,
        PcbBoardMsg::SnappingCycled => {
            let snap = &mut app.ui_state.pcb_snap;
            snap.scope = snap.scope.next();
        }
        PcbBoardMsg::SnapObjectToggled(object) => app.ui_state.pcb_snap.toggle_object(*object),
        PcbBoardMsg::SnapToGuidesToggled => {
            let snap = &mut app.ui_state.pcb_snap;
            snap.to_guides = !snap.to_guides;
        }
        PcbBoardMsg::SnapToAxesToggled => {
            let snap = &mut app.ui_state.pcb_snap;
            snap.to_axes = !snap.to_axes;
        }
        PcbBoardMsg::FieldTyped(field, text) => {
            let typed_on = app.active_tab_path();
            let view = &mut app.ui_state.pcb_board_panel;
            // #3519: what was typed on another board is not this one's.
            if view.drafts_board != typed_on {
                view.drafts.clear();
                view.drafts_board = typed_on;
            }
            view.drafts.insert(*field, text.clone());
        }
        PcbBoardMsg::FieldSubmitted(field) => app.submit_pcb_board_field(*field),
        PcbBoardMsg::FieldEscaped(field) => {
            view.drafts.remove(field);
        }
        PcbBoardMsg::GuideAdded(kind) => {
            view.guide_add_open = false;
            app.add_pcb_guide(*kind);
        }
        PcbBoardMsg::GuidePlaceArmed(kind) => {
            view.guide_add_open = false;
            app.arm_pcb_guide_place(*kind);
        }
        PcbBoardMsg::GuideEnabledToggled(id) => app.toggle_pcb_guide(*id),
        PcbBoardMsg::GuideColorStepped(id) => app.step_pcb_guide_color(*id),
        PcbBoardMsg::GuideDeleted(id) => app.delete_pcb_guide(*id),
        PcbBoardMsg::GuideMenuToggled(id) => {
            view.guide_menu = (view.guide_menu != Some(*id)).then_some(*id);
        }
        PcbBoardMsg::GuideAddMenuToggled => view.guide_add_open = !view.guide_add_open,
        PcbBoardMsg::GuidePlaceModeToggled => view.guide_place = !view.guide_place,
        PcbBoardMsg::GridAdded => app.add_pcb_grid(),
        PcbBoardMsg::GridMenuToggled(card) => {
            view.grid_menu = (view.grid_menu != Some(*card)).then_some(*card);
        }
        PcbBoardMsg::GridEditToggled(card) => {
            view.grid_menu = None;
            view.grid_editing = (view.grid_editing != Some(*card)).then_some(*card);
        }
        PcbBoardMsg::GridOriginToggled(id) => {
            view.grid_menu = None;
            view.grid_origin_editing = (view.grid_origin_editing != Some(*id)).then_some(*id);
        }
        PcbBoardMsg::GridDragStarted(id) => {
            view.grid_menu = None;
            view.grid_drag = Some(*id);
        }
        PcbBoardMsg::GridRowEntered(id) => view.grid_hover = Some(*id),
        PcbBoardMsg::GridRowLeft(id) => {
            if view.grid_hover == Some(*id) {
                view.grid_hover = None;
            }
        }
        PcbBoardMsg::GridDropped { from, to } => {
            app.end_pcb_grid_drag();
            app.drop_pcb_grid(*from, *to);
        }
        PcbBoardMsg::GridMoved(id, up) => app.move_pcb_grid(*id, *up),
        PcbBoardMsg::GridDeleted(id) => app.delete_pcb_grid(*id),
        PcbBoardMsg::GridComponentsToggled(id) => app.toggle_pcb_grid_use(*id, true),
        PcbBoardMsg::GridNonComponentsToggled(id) => app.toggle_pcb_grid_use(*id, false),
        PcbBoardMsg::GridColorStepped(id) => app.step_pcb_grid_color(*id),
        PcbBoardMsg::PolygonNamingPicked(naming) => {
            let naming = *naming;
            app.edit_pcb_board_options(|o| {
                std::mem::replace(&mut o.polygon_naming, naming) != naming
            });
        }
        PcbBoardMsg::DesignatorDisplayPicked(display) => {
            let display = *display;
            app.edit_pcb_board_options(|o| {
                std::mem::replace(&mut o.designator_display, display) != display
            });
        }
        PcbBoardMsg::SheetFromBoardToggled => app.toggle_pcb_sheet_from_board(),
        // #2410: the Panel section's button runs the menu row's command.
        PcbBoardMsg::PanelRemoveClicked => {
            task = app.run_board_panel_command("remove_board_panel");
        }
        PcbBoardMsg::PanelSeparationPicked(separation) => {
            let separation = *separation;
            app.edit_active_board_panel(|panel| {
                Ok(std::mem::replace(&mut panel.separation, separation) != separation)
            });
        }
        PcbBoardMsg::FastGridApplied(index) => app.apply_pcb_fast_grid(*index),
        // #3672: one Board options undo step, as the naming pick.
        PcbBoardMsg::AngleStepPicked(step) => {
            let step = *step;
            app.edit_pcb_board_options(|o| std::mem::replace(&mut o.angle_step, step) != step);
        }
        PcbBoardMsg::ComponentsSelected(side) => app.select_pcb_components(*side),
        PcbBoardMsg::DrcResultsOpened => {
            // The check's results are listed in the Messages panel.
            task = Task::done(Message::Overlay(OverlayMsg::OpenPanel(PanelKind::Messages)));
        }
        // The button runs the BOM report's command, as its menu row does.
        PcbBoardMsg::ReportsOpened => {
            task = app.run_board_panel_command("board_report_bom");
        }
        // #2523: a field row or a callout of the board illustration.
        // Only the hover changes: patch the shown summary instead of
        // rebuilding it on every pointer crossing.
        PcbBoardMsg::IllustrationHovered(hover) => {
            view.illustration_hover.update(hover.clone());
            let hover = view.illustration_hover.clone();
            if let Some(board) = app.document_view.panel_ctx.pcb_board.as_mut() {
                board.view.illustration_hover = hover;
            }
            return task;
        }
        // #2523: the size follows the board shape; edit it in Board
        // sketch, as Design ▸ Board Sketch does.
        PcbBoardMsg::BoardShapeEditPressed => {
            task = app.run_board_panel_command("board_sketch");
        }
        // #2523, mockup row 176: the board's materials live in the Layer
        // Stack.
        PcbBoardMsg::LayerStackOpened => {
            task = app.run_board_panel_command(
                crate::app::handlers::pcb_layer_strip::LAYER_STACK_COMMAND,
            );
        }
    }
    app.sync_pcb_board_summary();
    task
}

fn select_pcb_components(app: &mut Signex, side: ComponentSide) {
    let Some(board) = app.active_pcb() else {
        return;
    };
    let items: Vec<ItemRef> = board
        .footprints
        .iter()
        .filter(|fp| match side {
            ComponentSide::All => true,
            ComponentSide::Top => Side::of_layer(&fp.layer) == Side::Top,
            ComponentSide::Bottom => Side::of_layer(&fp.layer) == Side::Bottom,
        })
        .map(|fp| ItemRef::Footprint(fp.uuid))
        .collect();
    let done = app.with_pcb_selection(|sel, board| sel.select_items(board, &items));
    if done.is_some_and(|d| d.changed) {
        app.refresh_pcb_highlight();
    }
}

fn apply_pcb_grid_step(app: &mut Signex) {
    let view = &mut app.ui_state.pcb_board_panel;
    let typed_on = view.grid_draft_board.take();
    let Some(text) = view.grid_draft.take() else {
        return;
    };
    if typed_on != app.active_tab_path() {
        return;
    }
    let unit = pcb_board_properties::shown_unit(app.ui_state.unit);
    let typed = parse_length_field_mm(&text, unit)
        .filter(|mm| *mm > 0.0 && Signex::board_grid_step(*mm).is_some());
    match typed {
        Some(grid_mm) => app.set_pcb_grid_step(grid_mm),
        None => app.say_pcb_grid_too_fine(),
    }
}

fn apply_pcb_fast_grid(app: &mut Signex, index: usize) {
    if let Some(mm) = app.ui_state.fast_grids_mm.get(index).copied() {
        app.set_pcb_grid_in_effect(mm);
    }
}

fn set_pcb_grid_preset(app: &mut Signex, mm: f32) {
    match Signex::board_grid_step(f64::from(mm)) {
        Some(step) => app.set_pcb_grid_step(step),
        None => app.say_pcb_grid_too_fine(),
    }
}

fn set_pcb_grid_in_effect(app: &mut Signex, mm: f32) {
    let owner = app.interaction_state.acting_window;
    let Some((path, board)) = app.active_tab_path().zip(app.active_pcb()) else {
        return;
    };
    let what = app.pcb_grid_use(&path, owner);
    // The step in effect is no edit, also when the file's own is finer than
    // a board takes now.
    if signex_engine::pcb::placement::grid_for(board, what).step_mm as f32 == mm {
        return;
    }
    let extra = board
        .options
        .grids
        .iter()
        .find(|grid| grid.applies_to(what))
        .map(|grid| grid.uuid);
    let Some(id) = extra else {
        app.set_pcb_grid_preset(mm);
        return;
    };
    let Some(step) = Signex::board_grid_step(f64::from(mm)) else {
        app.say_pcb_grid_too_fine();
        return;
    };
    app.edit_pcb_board_options(|options| {
        match options.grids.iter_mut().find(|grid| grid.uuid == id) {
            Some(grid) if grid.step_mm != step => {
                grid.step_mm = step;
                true
            }
            _ => false,
        }
    });
}

/// The finest grid step a board takes, 0.025 mm, so 1 mil (0.0254 mm) is
/// taken too. A board saved with a finer one keeps it until its grid is
/// changed.
const BOARD_GRID_MIN_NM: i64 = 25_000;

fn board_grid_step(mm: f64) -> Option<f64> {
    pcb_geom::mm_to_nm(mm, "grid step")
        .ok()
        .filter(|nm| *nm >= BOARD_GRID_MIN_NM)
        .map(pcb_geom::nm_to_mm)
}

fn say_pcb_grid_refused(app: &Signex, why: impl std::fmt::Display) {
    let line = t!(app.ui_state.i18n, ids::PCB_BOARD_GRID_REFUSED, "why" => why.to_string());
    crate::diagnostics::log_warning(line.into_string());
}

fn say_pcb_grid_too_fine(app: &Signex) {
    say_pcb_grid_refused(app, t!(app.ui_state.i18n, ids::PCB_BOARD_GRID_STEP_INVALID));
}

fn set_pcb_grid_step(app: &mut Signex, grid_mm: f64) {
    let Some(path) = app.active_tab_path() else {
        return;
    };
    let Some(engine) = app.document_state.board_engine(&path) else {
        return;
    };
    if signex_engine::pcb::placement::grid_step_mm(engine.board()) == grid_mm {
        return;
    }
    let label = t!(app.ui_state.i18n, ids::PCB_BOARD_GRID_UNDO).into_string();
    let step = CheckedStep {
        label: &label,
        expected_revision: engine.revision(),
    };
    let command = BoardCommand::SetGridSize { grid_mm };
    if let Err(error) = app.execute_board_commands(&path, vec![command], Some(step)) {
        app.say_pcb_grid_refused(error);
    }
}

fn run_board_panel_command(app: &mut Signex, id: &str) -> Task<Message> {
    let Ok(id) = crate::keymap::AppCommandId::new(id) else {
        return Task::none();
    };
    if app.interaction_state.acting_window.is_some() {
        return app.run_menu_command(&id, None);
    }
    Task::done(Message::Menu(crate::menu_bar::MenuMessage::Command(id)))
}

#[cfg(test)]
#[path = "pcb_board_panel_tests.rs"]
mod tests;

// The headless simulator runs in debug builds only, as the toolbar's does.
#[cfg(all(test, debug_assertions))]
#[path = "pcb_grid_step_tests.rs"]
mod grid_step_tests;
