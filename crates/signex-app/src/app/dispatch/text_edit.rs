use iced::Task;

use super::super::*;

impl Signex {
    pub(super) fn dispatch_text_edit_message(&mut self, message: TextEditMsg) -> Task<Message> {
        dispatch_text_edit_message(self, message)
    }

    /// The undocked window an open editor belongs to: its commit runs on
    /// that window's sheet, as an untagged message would find main's.
    pub(crate) fn text_edit_undocked_window(&self) -> Option<iced::window::Id> {
        text_edit_undocked_window(self)
    }
}

fn dispatch_text_edit_message(app: &mut Signex, message: TextEditMsg) -> Task<Message> {
    match message {
        TextEditMsg::Changed(text) => {
            if let Some(ref mut state) = app.interaction_state.editing_text {
                state.text = text;
            }
            app.finish_update()
        }
        TextEditMsg::Submit => {
            if let Some(window) = app.text_edit_undocked_window() {
                return app.run_in_window_document(window, |app| {
                    app.dispatch_text_edit_message(TextEditMsg::Submit)
                });
            }
            if let Some(state) = app.interaction_state.editing_text.take() {
                app.commit_text_edit(state);
            }
            app.finish_update()
        }
        TextEditMsg::Requested(target) => {
            let focus = app.request_text_edit(target);
            Task::batch([focus, app.finish_update()])
        }
        TextEditMsg::NextFieldRequested => {
            if let Some(window) = app.text_edit_undocked_window() {
                return app.run_in_window_document(window, |app| {
                    app.dispatch_text_edit_message(TextEditMsg::NextFieldRequested)
                });
            }
            let focus = app.advance_text_edit();
            Task::batch([focus, app.finish_update()])
        }
        TextEditMsg::RichNote(msg) => app.dispatch_rich_note_message(msg),
    }
}

fn text_edit_undocked_window(app: &Signex) -> Option<iced::window::Id> {
    app.interaction_state
        .editing_text
        .as_ref()
        .and_then(|state| state.sheet.as_deref())
        .and_then(|sheet| app.undocked_window_of_other_sheet(sheet))
}
