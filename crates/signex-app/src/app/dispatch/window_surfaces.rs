//! What an undocked window opens besides panels: the Find dialog, the command
//! palette and the Projects menu each belong to the window they were opened
//! in, and go away with it (#2037).

use super::super::*;

impl Signex {
    /// Close the Find dialog, command palette and Projects menu that
    /// `window` opened, when it closes or reattaches: nothing else would clear
    /// them, and they would then act on a sheet that window no longer shows.
    pub(crate) fn close_surfaces_owned_by(&mut self, window: iced::window::Id) {
        close_surfaces_owned_by(self, window)
    }

    /// Forget what the undocked tab window `id` held (its canvases, wire and
    /// pause) and show its tab in the main window again; `tab` is `None` when
    /// the window was not an undocked tab. The tab itself stays in
    /// `document_state.tabs`.
    pub(crate) fn drop_undocked_window(
        &mut self,
        id: iced::window::Id,
        tab: Option<&std::path::Path>,
    ) {
        drop_undocked_window(self, id, tab)
    }
}

fn close_surfaces_owned_by(app: &mut Signex, window: iced::window::Id) {
    if app.ui_state.find_replace.window == Some(window) {
        let find = &mut app.ui_state.find_replace;
        find.open = false;
        find.window = None;
        find.matches.clear();
        find.selected_index = None;
        app.cancel_replace_job("the window it searched was closed");
    }
    if app.ui_state.command_palette.window == Some(window) {
        app.ui_state.command_palette.open = false;
        app.ui_state.command_palette.window = None;
    }
    let interaction = &mut app.interaction_state;
    let picker = interaction.grid_picker.as_ref();
    if picker.is_some_and(|picker| picker.owner == Some(window)) {
        interaction.grid_picker = None;
    }
    if interaction
        .project_tree_context_menu
        .as_ref()
        .is_some_and(|menu| menu.window == Some(window))
    {
        interaction.project_tree_context_menu = None;
        interaction.context_submenu = None;
    }
}

fn drop_undocked_window(app: &mut Signex, id: iced::window::Id, tab: Option<&std::path::Path>) {
    app.end_wire_of_window(id);
    app.end_pause_of_window(id);
    app.interaction_state.canvases.remove(&id);
    app.interaction_state.pcb_canvases.remove(&id);
    app.interaction_state.pcb_selections.remove(&id);
    app.forget_pcb_carry_of_window(id);
    if let Some(path) = tab {
        app.show_redocked_tab(path);
    }
    app.settle_document_tiling();
}
