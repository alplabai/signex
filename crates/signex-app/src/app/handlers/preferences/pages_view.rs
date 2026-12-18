//! View state of the Appearance and Editing pages (mockup rows 144 and 147): help texts
//! opened with More…, a preview filling the page, the Increment step
//! stepper and the pitch labels on the snap preview. A stepper press or a
//! pitch set on the drawing goes through the same draft message as its
//! control, so validation, the dirty flag and Save stay on one path.

use iced::Task;
use signex_widgets::dimension_label::DimensionLabelMessage;

use super::super::super::*;
use crate::preferences::{PagesViewMsg, PagesViewState, PrefMsg};

impl Signex {
    pub(crate) fn handle_preferences_pages_view(&mut self, msg: PagesViewMsg) -> Task<Message> {
        handle_preferences_pages_view(self, msg)
    }

    /// A pitch label event: a value set on the drawing becomes that fast
    /// grid's field text, and an opened label takes the keyboard.
    fn handle_preferences_snap_label(&mut self, message: DimensionLabelMessage) -> Task<Message> {
        handle_preferences_snap_label(self, message)
    }
}

fn handle_preferences_pages_view(app: &mut Signex, msg: PagesViewMsg) -> Task<Message> {
    match msg {
        PagesViewMsg::HelpExpandToggled(topic) => {
            app.ui_state.preferences_pages.pages_view.toggle_help(topic);
            Task::none()
        }
        PagesViewMsg::PreviewExpandToggled(kind) => {
            app.ui_state
                .preferences_pages
                .pages_view
                .toggle_preview(kind);
            Task::none()
        }
        PagesViewMsg::IncrementStepNudged(delta) => {
            let step = PagesViewState::nudged_increment_step(
                app.ui_state.preferences_draft_increment_step,
                delta,
            );
            app.handle_preferences_message(PrefMsg::DraftIncrementStep(step))
        }
        PagesViewMsg::SnapLabel(message) => app.handle_preferences_snap_label(message),
    }
}

fn handle_preferences_snap_label(
    app: &mut Signex,
    message: DimensionLabelMessage,
) -> Task<Message> {
    let drafts = app.ui_state.preferences_draft_fast_grids.clone();
    let i18n = std::sync::Arc::clone(&app.ui_state.i18n);
    let step = app
        .ui_state
        .preferences_pages
        .pages_view
        .snap_label_event(message, &drafts, &i18n);
    let committed = match step.committed {
        Some((index, text)) => app.handle_preferences_message(PrefMsg::DraftFastGrid(index, text)),
        None => Task::none(),
    };
    let focus = if step.focus_field {
        PagesViewState::focus_snap_field()
    } else {
        Task::none()
    };
    Task::batch([committed, focus])
}
