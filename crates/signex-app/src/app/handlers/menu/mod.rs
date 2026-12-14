use iced::Task;

use super::super::*;

mod editing;
pub(crate) mod export;
mod file_commands;
mod panel_commands;
mod placement;
pub(crate) mod save_target;
mod view_commands;

impl Signex {
    pub(crate) fn handle_menu_message(&mut self, msg: MenuMessage) -> Task<Message> {
        // A row that carries a command id runs it like its shortcut does.
        if let MenuMessage::Command(id) = &msg {
            return self.run_menu_command(id, None);
        }
        // Its row is greyed under a full-window surface; a click that still
        // arrives (a native menu built before the surface came up) is
        // refused, not run on the hidden document (#3175).
        if self.ui_state.full_window.is_some() && msg.edits_the_active_document() {
            let reason = signex_i18n::t!(
                self.ui_state.i18n,
                signex_i18n::ids::COMMAND_NEEDS_DOCUMENTS_SHOWN
            );
            crate::diagnostics::log_info(reason.into_string());
            return Task::none();
        }
        // Tools ▸ External Tools ▸ a tool (docs/MENU_BAR.md).
        if let MenuMessage::RunExternalTool(index) = msg {
            return self.run_external_tool(index);
        }
        // View ▸ Window ▸ Layouts ▸ one of your layouts (mockup row 166).
        if let MenuMessage::WorkspaceLayoutChosen(id) = &msg {
            return self
                .apply_workspace_layout(&crate::workspace_layouts::LayoutId::User(id.clone()));
        }
        if let Some(task) = self.handle_menu_file_command(&msg) {
            return task;
        }
        if let Some(task) = self.handle_menu_view_command(&msg) {
            return task;
        }
        if let Some(task) = self.handle_menu_panel_command(&msg) {
            return task;
        }
        if let Some(task) = self.handle_menu_editing_command(&msg) {
            return task;
        }
        if let Some(task) = self.handle_menu_placement_command(&msg) {
            return task;
        }

        Task::none()
    }
}
