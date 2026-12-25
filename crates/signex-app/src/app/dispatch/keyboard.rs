//! Router for the keyboard-input message family ([`InputMsg`]).

use iced::Task;

use super::super::*;

impl Signex {
    pub(crate) fn dispatch_input_message(&mut self, message: InputMsg) -> Task<Message> {
        dispatch_input_message(self, message)
    }

    /// Send `msg` to the footprint editor on the active tab; a no-op on any
    /// other tab, so a bare digit key never hijacks them. A mode switch
    /// goes through the same dispatch as the toolbar, so the sketch
    /// dispatcher's `SetMode` side effects fire.
    fn update_active_footprint_editor(
        &mut self,
        msg: crate::library::messages::FootprintEditorMsg,
    ) -> Task<Message> {
        update_active_footprint_editor(self, msg)
    }
}

fn dispatch_input_message(app: &mut Signex, message: InputMsg) -> Task<Message> {
    match message {
        // Esc means different things in different OS windows, so its
        // whole resolution lives in `dispatch/escape.rs` (#554).
        InputMsg::EscapePressed { window } => app.handle_escape_pressed(window),
        // Every other key the widgets didn't want. Which consumer
        // owns it is decided in `dispatch/input.rs` against live
        // state (#557 phase 1) — the subscription no longer decides
        // anything.
        InputMsg::KeyInput { window, event } => {
            // Mockup row 207: Ctrl (Cmd on macOS) held turns a tab
            // dropped on an edge into a second view.
            if let iced::keyboard::Event::ModifiersChanged(mods) = &event {
                app.ui_state.workspace_layouts.panes.second_view_held =
                    mods.control() || mods.command();
                // Shift+Enter in the notebook's find field steps back.
                app.ui_state.notebook_tabs.shift_held = mods.shift();
                // Ctrl+click on a reference in the notebook's page.
                app.ui_state.notebook_tabs.command_held = mods.command();
            }
            app.handle_key_input(window, event)
        }
        InputMsg::HeldEscapeEnded => {
            app.interaction_state.annotation_tool.is_resume_esc_held = false;
            Task::none()
        }
        InputMsg::FootprintModeShortcut(target) => app.update_active_footprint_editor(
            crate::library::messages::FootprintEditorMsg::SetMode(target),
        ),
        InputMsg::FootprintCourtyardOutlineRequested => app.update_active_footprint_editor(
            crate::library::messages::FootprintEditorMsg::RecomputeCourtyardOutline,
        ),
        InputMsg::FootprintStepAttachRequested => app.update_active_footprint_editor(
            crate::library::messages::FootprintEditorMsg::StepModel(
                crate::library::editor::footprint::step_attach::StepModelMsg::AttachRequested,
            ),
        ),
        InputMsg::FootprintRenumberRequested => app.update_active_footprint_editor(
            crate::library::messages::FootprintEditorMsg::Renumber(
                crate::library::editor::footprint::RenumberMsg::Started,
            ),
        ),
    }
}

fn update_active_footprint_editor(
    app: &mut Signex,
    msg: crate::library::messages::FootprintEditorMsg,
) -> Task<Message> {
    let path = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|t| t.kind.as_footprint_editor())
        .cloned();
    let Some(path) = path else {
        return Task::none();
    };
    app.update(Message::Library(
        crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
            path,
            msg: crate::library::messages::PrimitiveEdit::Footprint(msg),
        },
    ))
}
