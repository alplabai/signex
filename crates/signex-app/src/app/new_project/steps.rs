//! The steps installed extensions add to the New Project dialog (#3073).
//!
//! Page 0 is the dialog's own page; page `n` is the `n`-th extension step,
//! in install order. Next on the dialog's page needs what Create needs, so
//! no step is shown for a project that cannot be made. A step edits its
//! extension's value in the draft; Skip puts that value back as it was when
//! the step was entered and moves on. Create, on the last page, writes each
//! value into the new project (`extensions.<name>`, #3074). With no step
//! the dialog never leaves page 0, and Create is where it always was.

use std::collections::BTreeMap;

use iced::Task;

use super::NewProjectMsg;
use crate::app::{Message, Signex};

/// The extensions' part of the New Project draft.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExtensionSteps {
    /// The page shown: 0 is the dialog's own page.
    pub(crate) page: usize,
    /// Each extension's value as the steps left it, by extension name.
    pub(crate) values: BTreeMap<String, serde_json::Value>,
    /// The shown step's extension and its value when the step was entered:
    /// what Skip puts back.
    entered: Option<(String, Option<serde_json::Value>)>,
}

/// What happened on a step page of the New Project dialog.
#[derive(Debug, Clone)]
pub enum ExtensionStepMsg {
    /// Next: the following page.
    NextRequested,
    BackRequested,
    /// Skip: this step's edits are dropped and the following page shown.
    Skipped,
    /// The shown step sent its extension's new value.
    ValueEdited {
        extension: String,
        value: serde_json::Value,
    },
}

impl From<ExtensionStepMsg> for Message {
    fn from(msg: ExtensionStepMsg) -> Self {
        Message::from(NewProjectMsg::Step(msg))
    }
}

impl ExtensionSteps {
    /// Show `page`, whose step belongs to `extension` (`None` for page 0).
    fn show(&mut self, page: usize, extension: Option<&str>) {
        self.page = page;
        self.entered = extension.map(|name| (name.to_owned(), self.values.get(name).cloned()));
    }

    /// Put the shown step's extension value back as it was entered. The
    /// restore point stays until another page is shown, so a Skip that
    /// cannot move on (Create refused) still drops later edits next time.
    fn drop_step_edits(&mut self) {
        let Some((name, value)) = self.entered.clone() else {
            return;
        };
        match value {
            Some(value) => self.values.insert(name, value),
            None => self.values.remove(&name),
        };
    }
}

impl Signex {
    /// The number of pages: the dialog's own and one per extension step.
    pub(crate) fn new_project_pages(&self) -> usize {
        1 + self.extensions.new_project_steps().len()
    }

    /// The extension of page `page`'s step.
    fn step_extension(&self, page: usize) -> Option<String> {
        let steps = self.extensions.new_project_steps();
        page.checked_sub(1)
            .and_then(|index| steps.get(index))
            .map(|step| step.extension.to_owned())
    }

    /// Show page `page` of the open dialog.
    fn show_new_project_page(&mut self, page: usize) {
        let extension = self.step_extension(page);
        if let Some(state) = self.ui_state.new_project.as_mut() {
            state.steps.show(page, extension.as_deref());
        }
    }

    /// Is a page after the one shown? Then Next stands where Create does.
    pub(crate) fn new_project_has_next_page(&self) -> bool {
        self.ui_state
            .new_project
            .as_ref()
            .is_some_and(|state| state.steps.page + 1 < self.new_project_pages())
    }

    /// Next, or Enter: the following page when there is one, else Create.
    /// Leaving the dialog's own page needs what Create needs.
    pub(super) fn advance_new_project(&mut self) -> Task<Message> {
        let Some(state) = self.ui_state.new_project.as_ref() else {
            return Task::none();
        };
        if !self.new_project_has_next_page() {
            return self.create_project_from_dialog();
        }
        if !state.can_create() {
            return Task::none();
        }
        let next = state.steps.page + 1;
        self.show_new_project_page(next);
        Task::none()
    }

    pub(super) fn dispatch_new_project_step(&mut self, msg: ExtensionStepMsg) -> Task<Message> {
        match msg {
            ExtensionStepMsg::NextRequested => self.advance_new_project(),
            ExtensionStepMsg::Skipped => {
                if let Some(state) = self.ui_state.new_project.as_mut() {
                    state.steps.drop_step_edits();
                }
                self.advance_new_project()
            }
            ExtensionStepMsg::BackRequested => {
                let page = self
                    .ui_state
                    .new_project
                    .as_ref()
                    .map_or(0, |state| state.steps.page.saturating_sub(1));
                self.show_new_project_page(page);
                Task::none()
            }
            ExtensionStepMsg::ValueEdited { extension, value } => {
                if let Some(state) = self.ui_state.new_project.as_mut() {
                    state.steps.values.insert(extension, value);
                }
                Task::none()
            }
        }
    }
}
