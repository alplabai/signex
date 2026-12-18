use iced::Task;

use super::super::super::*;

impl Signex {
    pub(super) fn handle_menu_panel_command(&mut self, msg: &MenuMessage) -> Option<Task<Message>> {
        handle_menu_panel_command(self, msg)
    }

    /// Open Preferences on `nav`: the Keyboard Shortcuts sheet's "Edit in
    /// Preferences…" and the first-run card's "change" link. An open
    /// Preferences keeps its drafts and only turns the page.
    pub(crate) fn open_preferences_on(
        &mut self,
        nav: crate::preferences::PrefNav,
    ) -> Task<Message> {
        open_preferences_on(self, nav)
    }
}

fn handle_menu_panel_command(app: &mut Signex, msg: &MenuMessage) -> Option<Task<Message>> {
    match msg {
        // Each of these used to name its own dock region, and the
        // regions disagreed with both the boot layout and the
        // status-bar panel list — which is how one kind ended up
        // docked twice. `show_panel` owns the placement now (#641).
        MenuMessage::OpenProjectsPanel => Some(app.show_panel(crate::panels::PanelKind::Projects)),
        MenuMessage::OpenComponentsPanel => {
            Some(app.show_panel(crate::panels::PanelKind::Components))
        }
        MenuMessage::OpenNavigatorPanel => {
            Some(app.show_panel(crate::panels::PanelKind::Navigator))
        }
        MenuMessage::OpenAnnotationsPanel => {
            Some(app.show_panel(crate::panels::PanelKind::Annotations))
        }
        MenuMessage::OpenPropertiesPanel => {
            let task = app.show_panel(crate::panels::PanelKind::Properties);
            app.interaction_state.context_menu = None;
            Some(task)
        }
        MenuMessage::OpenProjectOptions => {
            let active = app.document_state.active_document_project().map(|p| p.id);
            let index =
                active.and_then(|id| app.document_state.projects.iter().position(|p| p.id == id));
            match index {
                Some(index) => app.open_project_tab(index),
                // Reported in Messages instead of a silent no-op.
                None => crate::diagnostics::log_warning(
                    "Project Options: no project is open for the active document",
                ),
            }
            app.interaction_state.context_menu = None;
            Some(Task::none())
        }
        MenuMessage::OpenErcPanel => Some(app.show_panel(crate::panels::PanelKind::Erc)),
        MenuMessage::OpenMessagesPanel => Some(app.show_panel(crate::panels::PanelKind::Messages)),
        MenuMessage::OpenCommandLogPanel => {
            Some(app.show_panel(crate::panels::PanelKind::CommandLog))
        }
        MenuMessage::OpenLayersPanel => Some(app.show_panel(crate::panels::PanelKind::Layers)),
        MenuMessage::OpenUnionsPanel => Some(app.show_panel(crate::panels::PanelKind::Unions)),
        // #3666: the Modules panel, the Layout page and its canvas tools.
        MenuMessage::OpenModulesPanel => Some(app.show_panel(crate::panels::PanelKind::Modules)),
        MenuMessage::ToggleSheetKeepouts
        | MenuMessage::OpenSchematicLayoutRules
        | MenuMessage::DrawSheetKeepout
        | MenuMessage::NewModuleFromSelection => Some(app.handle_schematic_layout_menu(msg)),
        MenuMessage::OpenExtensionPanel(kind) => {
            Some(app.show_panel(crate::panels::PanelKind::Extension(*kind)))
        }
        MenuMessage::AscendToParentSheet => Some(app.ascend_to_parent_sheet()),
        MenuMessage::NextSheet => Some(app.step_schematic_sheet(true)),
        MenuMessage::NextDocumentTab => Some(app.step_document_tab(true)),
        MenuMessage::PreviousDocumentTab => Some(app.step_document_tab(false)),
        MenuMessage::PreviousSheet => Some(app.step_schematic_sheet(false)),
        MenuMessage::OpenPassiveCalculator => {
            Some(app.update(Message::Overlay(OverlayMsg::OpenPassiveCalculator)))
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
            let live = app.shortcut_contexts(None);
            let editor = [
                ShortcutContext::Footprint,
                ShortcutContext::Library,
                ShortcutContext::Pcb,
                ShortcutContext::Schematic,
            ]
            .into_iter()
            .find(|context| live.contains(context));
            app.ui_state.keyboard_shortcuts_open = true;
            app.ui_state.shortcut_sheet =
                ShortcutSheet::opened(ShortcutScope::for_active_editor(editor));
            app.ui_state.refresh_shortcut_sections();
            app.interaction_state.context_menu = None;
            app.ui_state.panel_list_open = false;
            Some(Task::none())
        }
        MenuMessage::OpenWelcomeTips => {
            // The one first-run card again (mockup row 14); its close,
            // Got it, Esc and a canvas gesture close it as on first launch.
            app.ui_state.first_run_tour_open = true;
            app.interaction_state.context_menu = None;
            app.ui_state.panel_list_open = false;
            Some(Task::none())
        }
        MenuMessage::OpenAbout => {
            app.ui_state.about_open = true;
            app.interaction_state.context_menu = None;
            app.ui_state.panel_list_open = false;
            Some(Task::none())
        }
        MenuMessage::OpenDocumentation => Some(crate::about::open_link(
            app.ui_state.io.opener,
            crate::about::ExternalLink::Documentation,
            |detail| Message::Overlay(OverlayMsg::LinkOpenFailed(detail)),
        )),
        MenuMessage::ReportIssue => Some(crate::about::open_link(
            app.ui_state.io.opener,
            crate::about::ExternalLink::IssueTracker,
            |detail| Message::Overlay(OverlayMsg::LinkOpenFailed(detail)),
        )),
        _ => None,
    }
}

fn open_preferences_on(app: &mut Signex, nav: crate::preferences::PrefNav) -> Task<Message> {
    let open = app.dispatch_preferences_message(PreferencesMsg::Open);
    let page = app.dispatch_preferences_message(PreferencesMsg::Nav(nav));
    Task::batch([open, page])
}
