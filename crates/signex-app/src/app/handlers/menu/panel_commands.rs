use iced::Task;

use super::super::super::*;

impl Signex {
    pub(super) fn handle_menu_panel_command(&mut self, msg: &MenuMessage) -> Option<Task<Message>> {
        match msg {
            // Each of these used to name its own dock region, and the
            // regions disagreed with both the boot layout and the
            // status-bar panel list — which is how one kind ended up
            // docked twice. `show_panel` owns the placement now (#641).
            MenuMessage::OpenProjectsPanel => {
                Some(self.show_panel(crate::panels::PanelKind::Projects))
            }
            MenuMessage::OpenComponentsPanel => {
                Some(self.show_panel(crate::panels::PanelKind::Components))
            }
            MenuMessage::OpenNavigatorPanel => {
                Some(self.show_panel(crate::panels::PanelKind::Navigator))
            }
            MenuMessage::OpenAnnotationsPanel => {
                Some(self.show_panel(crate::panels::PanelKind::Annotations))
            }
            MenuMessage::OpenPropertiesPanel => {
                let task = self.show_panel(crate::panels::PanelKind::Properties);
                self.interaction_state.context_menu = None;
                Some(task)
            }
            MenuMessage::OpenProjectOptions => {
                let active = self.document_state.active_document_project().map(|p| p.id);
                let index = active
                    .and_then(|id| self.document_state.projects.iter().position(|p| p.id == id));
                match index {
                    Some(index) => self.open_project_tab(index),
                    // Reported in Messages instead of a silent no-op.
                    None => crate::diagnostics::log_warning(
                        "Project Options: no project is open for the active document",
                    ),
                }
                self.interaction_state.context_menu = None;
                Some(Task::none())
            }
            MenuMessage::OpenErcPanel => Some(self.show_panel(crate::panels::PanelKind::Erc)),
            MenuMessage::OpenMessagesPanel => {
                Some(self.show_panel(crate::panels::PanelKind::Messages))
            }
            MenuMessage::OpenCommandLogPanel => {
                Some(self.show_panel(crate::panels::PanelKind::CommandLog))
            }
            MenuMessage::OpenLayersPanel => Some(self.show_panel(crate::panels::PanelKind::Layers)),
            MenuMessage::OpenUnionsPanel => Some(self.show_panel(crate::panels::PanelKind::Unions)),
            // #3666: the Modules panel, the Layout page and its canvas tools.
            MenuMessage::OpenModulesPanel => {
                Some(self.show_panel(crate::panels::PanelKind::Modules))
            }
            MenuMessage::ToggleSheetKeepouts
            | MenuMessage::OpenSchematicLayoutRules
            | MenuMessage::DrawSheetKeepout
            | MenuMessage::NewModuleFromSelection => Some(self.handle_schematic_layout_menu(msg)),
            MenuMessage::OpenExtensionPanel(kind) => {
                Some(self.show_panel(crate::panels::PanelKind::Extension(*kind)))
            }
            MenuMessage::AscendToParentSheet => Some(self.ascend_to_parent_sheet()),
            MenuMessage::NextSheet => Some(self.step_schematic_sheet(true)),
            MenuMessage::NextDocumentTab => Some(self.step_document_tab(true)),
            MenuMessage::PreviousDocumentTab => Some(self.step_document_tab(false)),
            MenuMessage::PreviousSheet => Some(self.step_schematic_sheet(false)),
            MenuMessage::OpenPassiveCalculator => {
                Some(self.update(Message::Overlay(OverlayMsg::OpenPassiveCalculator)))
            }
            MenuMessage::OpenKeyboardShortcuts => {
                // Single-flag toggle — opening the modal is enough; the
                // close path goes through
                // `Message::Overlay(OverlayMsg::CloseKeyboardShortcuts)`.
                // It opens with no filter, on the active editor's scope.
                use crate::keyboard_shortcuts_modal::{ShortcutScope, ShortcutSheet};
                use crate::keymap::ShortcutContext;
                // The editor in front, as the main window's live shortcut
                // contexts say; a footprint or library editor wins, since
                // neither scope lists its rows.
                let live = self.shortcut_contexts(None);
                let editor = [
                    ShortcutContext::Footprint,
                    ShortcutContext::Library,
                    ShortcutContext::Pcb,
                    ShortcutContext::Schematic,
                ]
                .into_iter()
                .find(|context| live.contains(context));
                self.ui_state.keyboard_shortcuts_open = true;
                self.ui_state.shortcut_sheet =
                    ShortcutSheet::opened(ShortcutScope::for_active_editor(editor));
                self.ui_state.refresh_shortcut_sections();
                self.interaction_state.context_menu = None;
                self.ui_state.panel_list_open = false;
                Some(Task::none())
            }
            MenuMessage::OpenWelcomeTips => {
                // The one first-run card again (mockup row 14); its close,
                // Got it, Esc and a canvas gesture close it as on first launch.
                self.ui_state.first_run_tour_open = true;
                self.interaction_state.context_menu = None;
                self.ui_state.panel_list_open = false;
                Some(Task::none())
            }
            MenuMessage::OpenAbout => {
                self.ui_state.about_open = true;
                self.interaction_state.context_menu = None;
                self.ui_state.panel_list_open = false;
                Some(Task::none())
            }
            MenuMessage::OpenDocumentation => Some(crate::about::open_link(
                self.ui_state.io.opener,
                crate::about::ExternalLink::Documentation,
                |detail| Message::Overlay(OverlayMsg::LinkOpenFailed(detail)),
            )),
            MenuMessage::ReportIssue => Some(crate::about::open_link(
                self.ui_state.io.opener,
                crate::about::ExternalLink::IssueTracker,
                |detail| Message::Overlay(OverlayMsg::LinkOpenFailed(detail)),
            )),
            _ => None,
        }
    }

    /// Open Preferences on `nav`: the Keyboard Shortcuts sheet's "Edit in
    /// Preferences…" and the first-run card's "change" link. An open
    /// Preferences keeps its drafts and only turns the page.
    pub(crate) fn open_preferences_on(
        &mut self,
        nav: crate::preferences::PrefNav,
    ) -> Task<Message> {
        let open = self.dispatch_preferences_message(PreferencesMsg::Open);
        let page = self.dispatch_preferences_message(PreferencesMsg::Nav(nav));
        Task::batch([open, page])
    }
}
