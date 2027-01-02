use iced::Task;

use crate::dock::DockMessage;
use crate::panels::PanelMsg;

use super::super::super::*;

impl Signex {
    /// Step the grid to the next preset — shared by `UiMsg::GridCycle` and the
    /// `next_grid` command, which View > Cycle Grid Size runs (#791).
    ///
    /// Same preset list as the grid pickers: on a board the board's Grid
    /// popover presets (#3251), else the schematic list. The snap grid (the
    /// size the status bar shows) steps; the visible grid follows it unless
    /// the user set the two apart.
    pub(crate) fn cycle_grid_size(&mut self, forward: bool) -> Task<Message> {
        cycle_grid_size(self, forward)
    }

    /// Snap to the user's fast grid `index` (`fast_grid_1` / `fast_grid_2`),
    /// set in Preferences (#1672).
    pub(crate) fn pick_fast_grid(&mut self, index: usize) -> Task<Message> {
        pick_fast_grid(self, index)
    }

    /// `cycle_fast_grid`: step to the next fast grid, wrapping; from a grid
    /// that is not a fast grid, land on fast grid 1. A fast grid finer than
    /// a board takes is passed over there.
    pub(crate) fn cycle_fast_grid(&mut self) -> Task<Message> {
        cycle_fast_grid(self)
    }

    /// The snap grid of the document in view: a board's grid in effect, else
    /// the app-wide one.
    fn snap_grid_in_view(&self) -> f32 {
        snap_grid_in_view(self)
    }

    /// Set the snap grid. On a board it is the grid in effect, one undo
    /// step. Elsewhere the visible grid follows unless the user set the two
    /// apart. The board's Grid popover picks through it too (#2460).
    pub(crate) fn set_snap_grid(&mut self, next: f32) -> Task<Message> {
        set_snap_grid(self, next)
    }

    pub(super) fn handle_menu_view_command(&mut self, msg: &MenuMessage) -> Option<Task<Message>> {
        handle_menu_view_command(self, msg)
    }
}

fn cycle_grid_size(app: &mut Signex, forward: bool) -> Task<Message> {
    let current = app.snap_grid_in_view();
    if app.has_active_pcb() {
        let next = crate::status_bar::board_stepped_pitch(current, forward);
        return app.set_snap_grid(next);
    }
    let sizes = crate::canvas::grid::GRID_SIZES_MM;
    let i = sizes
        .iter()
        .position(|s| (s - current).abs() < f32::EPSILON)
        .unwrap_or(sizes.len() - 1);
    let next = if forward {
        sizes[(i + 1) % sizes.len()]
    } else {
        sizes[(i + sizes.len() - 1) % sizes.len()]
    };
    app.set_snap_grid(next)
}

fn pick_fast_grid(app: &mut Signex, index: usize) -> Task<Message> {
    match app.ui_state.fast_grids_mm.get(index) {
        Some(&size) => app.set_snap_grid(size),
        None => Task::none(),
    }
}

fn cycle_fast_grid(app: &mut Signex) -> Task<Message> {
    let fast = app.ui_state.fast_grids_mm;
    let current = app.snap_grid_in_view();
    let on_board = app.has_active_pcb();
    let taken: Vec<f32> = fast
        .into_iter()
        .filter(|mm| !on_board || Signex::board_grid_step(f64::from(*mm)).is_some())
        .collect();
    let next = taken
        .iter()
        .position(|s| (s - current).abs() < f32::EPSILON)
        .map_or(0, |i| (i + 1) % taken.len());
    match taken.get(next).copied() {
        Some(mm) if taken.len() == fast.len() || mm != current => app.set_snap_grid(mm),
        // The board refuses every other fast grid: say why nothing changes.
        _ => {
            app.say_pcb_grid_too_fine();
            Task::none()
        }
    }
}

fn snap_grid_in_view(app: &Signex) -> f32 {
    let owner = app.interaction_state.acting_window;
    match app.active_tab_path().zip(app.active_pcb()) {
        Some((path, board)) => {
            let what = app.pcb_grid_use(&path, owner);
            signex_engine::pcb::placement::grid_for(board, what).step_mm as f32
        }
        None => app.ui_state.grid_size_mm,
    }
}

fn set_snap_grid(app: &mut Signex, next: f32) -> Task<Message> {
    if app.has_active_pcb() {
        app.set_pcb_grid_in_effect(next);
        return Task::none();
    }
    let current = app.ui_state.grid_size_mm;
    let linked = (app.ui_state.visible_grid_mm - current).abs() < f32::EPSILON;
    let mut tasks = vec![
        app.update(Message::Dock(DockMessage::Panel(PanelMsg::SetGridSize(
            next,
        )))),
    ];
    if linked {
        tasks.push(app.update(Message::Dock(DockMessage::Panel(
            PanelMsg::SetVisibleGridSize(next),
        ))));
    }
    app.interaction_state.pcb_canvas.visible_grid_mm = app.ui_state.visible_grid_mm as f64;
    Task::batch(tasks)
}

fn handle_menu_view_command(app: &mut Signex, msg: &MenuMessage) -> Option<Task<Message>> {
    match msg {
        MenuMessage::ZoomIn | MenuMessage::ZoomOut => {
            let zoom_in = matches!(msg, MenuMessage::ZoomIn);
            let step = app.ui_state.effective_zoom_step();
            if app.has_active_schematic() {
                let canvas = app.interaction_state.active_canvas_mut();
                if canvas.zoom_about_centre(zoom_in, step) {
                    canvas.clear_bg_cache();
                    canvas.clear_content_cache();
                }
            } else if app.has_active_pcb() {
                let canvas = &mut app.interaction_state.pcb_canvas;
                if canvas.zoom_about_centre(zoom_in, step) {
                    canvas.clear_bg_cache();
                    canvas.clear_content_cache();
                }
            }
            Some(Task::none())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A board open in the main window, its own tab active.
    fn board_app() -> Signex {
        let (mut app, _boot) = Signex::new();
        app.ui_state.first_run_tour_open = false;
        let _ = app.update(Message::File(crate::app::FileMsg::PcbOpenFinished {
            disk: None,
            path: std::path::PathBuf::from("/w/grid-cycle.snxpcb"),
            title: "grid-cycle".to_string(),
            result: Ok(Box::new(
                crate::app::handlers::document_files::save_async_tests::empty_board(),
            )),
        }));
        app.sync_pcb_canvas_from_visible_board();
        assert!(app.has_active_pcb());
        app
    }

    /// #3251: G on a board steps through the board's Grid presets, the ones
    /// its popover lists, not the schematic grid list.
    #[test]
    fn g_on_a_board_steps_through_the_board_grid_presets() {
        let mut app = board_app();
        let _ = app.set_snap_grid(0.25);
        assert_eq!(app.snap_grid_in_view(), 0.25);
        let mut seen = Vec::new();
        for _ in 0..3 {
            let _ = app.cycle_grid_size(true);
            seen.push(app.snap_grid_in_view());
        }
        assert_eq!(seen, [0.5, 1.27, 0.1]);
        let _ = app.cycle_grid_size(false);
        assert_eq!(app.snap_grid_in_view(), 1.27, "back from the first wraps");
    }

    /// #3251: from a custom pitch between two presets, G steps to the next
    /// one up and Shift+G to the next one down, as the popover lists them.
    #[test]
    fn g_from_a_custom_board_pitch_steps_to_its_neighbours() {
        let mut app = board_app();
        let _ = app.set_snap_grid(0.2);
        let _ = app.cycle_grid_size(true);
        assert_eq!(app.snap_grid_in_view(), 0.25);
        let _ = app.set_snap_grid(0.2);
        let _ = app.cycle_grid_size(false);
        assert_eq!(app.snap_grid_in_view(), 0.1);
    }

    /// #3251 (Caner, 2026-11-28): G on a board marks the board changed and
    /// is one undo step, as the board grid is document data.
    #[test]
    fn g_on_a_board_marks_it_changed_and_undoes_in_one_step() {
        let mut app = board_app();
        let path = std::path::Path::new("/w/grid-cycle.snxpcb");
        let before = app.snap_grid_in_view();
        let _ = app.cycle_grid_size(true);
        assert_ne!(app.snap_grid_in_view(), before, "G stepped the grid");
        assert!(
            app.document_state.is_board_unsaved(path),
            "the board reads changed"
        );
        let _ = app.update(Message::Edit(crate::app::EditMsg::Undo));
        assert_eq!(app.snap_grid_in_view(), before, "one Undo takes G back");
    }
}
