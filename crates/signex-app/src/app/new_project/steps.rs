//! The steps installed extensions add to the New Project dialog (#3073).
//!
//! Page 0 is the dialog's own page; page `n` is the `n`-th extension step,
//! in install order. Next on the dialog's page needs what Create needs, so
//! no step is shown for a project that cannot be made. A step edits its
//! extension's value in the draft; Skip puts that value back as it was when
//! the step was entered and moves on. Create, on the last page, writes each
//! value into the new project (`extensions.<name>`, #3074). With no step
//! the dialog never leaves page 0, and Create is where it always was.
//!
//! A step with a visibility hook (#3889) is shown while the hook says so:
//! the hooks are asked when the dialog opens, after each of its messages
//! and after each message to an extension, and a hidden step is skipped by
//! Next and Back and not counted. A step without a hook is always shown.
//! Cancel and Create tell the steps' extensions how the flow ended.

use std::collections::BTreeMap;
use std::path::Path;

use iced::Task;

use super::NewProjectMsg;
use crate::app::{Message, Signex};
use crate::extension::{NewProjectClosed, NewProjectDraft};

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
    /// Whether each step is shown, by step, as the hooks last answered. A
    /// step past its end is shown.
    shown: Vec<bool>,
    /// The name and folder the hooks and the step views read.
    pub(crate) draft: NewProjectDraft,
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

    /// Is page `page` shown? The dialog's own page always is.
    fn is_page_shown(&self, page: usize) -> bool {
        page.checked_sub(1)
            .is_none_or(|step| self.shown.get(step).copied().unwrap_or(true))
    }

    /// The first shown page after the one shown, of `pages` in all.
    fn next_page(&self, pages: usize) -> Option<usize> {
        (self.page + 1..pages).find(|&page| self.is_page_shown(page))
    }

    /// The last shown page before the one shown; 0 from the dialog's page.
    fn previous_page(&self) -> usize {
        (0..self.page)
            .rev()
            .find(|&page| self.is_page_shown(page))
            .unwrap_or(0)
    }

    /// The shown page's place among the shown pages, from 1.
    pub(crate) fn position(&self) -> usize {
        (0..=self.page)
            .filter(|&page| self.is_page_shown(page))
            .count()
    }
}

impl Signex {
    /// Every page, hidden or not: the dialog's own and one per step.
    fn new_project_page_total(&self) -> usize {
        1 + self.extensions.new_project_steps().len()
    }

    /// The number of shown pages: the dialog's own and one per step its
    /// hook does not hide.
    pub(crate) fn new_project_pages(&self) -> usize {
        let total = self.new_project_page_total();
        match self.ui_state.new_project.as_ref() {
            Some(state) => (0..total)
                .filter(|&page| state.steps.is_page_shown(page))
                .count(),
            None => total,
        }
    }

    /// Ask the step hooks again with the draft as it is now (#3889). A step
    /// hidden while it is shown gives way to the shown page before it.
    pub(crate) fn refresh_new_project_steps(&mut self) {
        if self.extensions.is_empty() {
            return;
        }
        let Some(state) = self.ui_state.new_project.as_mut() else {
            return;
        };
        let folder = state
            .project_file()
            .and_then(|file| file.parent().map(Path::to_path_buf));
        let draft = NewProjectDraft::new(state.folder_label_name().to_owned(), folder);
        let steps = self.extensions.new_project_steps();
        state.steps.shown = steps.iter().map(|step| step.is_shown(&draft)).collect();
        state.steps.draft = draft;
        if state.steps.is_page_shown(state.steps.page) {
            return;
        }
        let back = state.steps.previous_page();
        let extension = back
            .checked_sub(1)
            .and_then(|index| steps.get(index))
            .map(|step| step.extension);
        state.steps.show(back, extension);
    }

    /// Close the dialog without a project and tell the steps' extensions.
    /// Nothing is told when no dialog was open.
    pub(crate) fn cancel_new_project_dialog(&mut self) -> Task<Message> {
        if self.ui_state.new_project.take().is_none() {
            return Task::none();
        }
        self.extensions
            .new_project_closed(&NewProjectClosed::Cancelled)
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

    /// Is a shown page after the one shown? Then Next stands where Create
    /// does.
    pub(crate) fn new_project_has_next_page(&self) -> bool {
        let total = self.new_project_page_total();
        self.ui_state
            .new_project
            .as_ref()
            .is_some_and(|state| state.steps.next_page(total).is_some())
    }

    /// Next, or Enter: the following shown page when there is one, else
    /// Create. Leaving the dialog's own page needs what Create needs.
    pub(super) fn advance_new_project(&mut self) -> Task<Message> {
        let total = self.new_project_page_total();
        let Some(state) = self.ui_state.new_project.as_ref() else {
            return Task::none();
        };
        let Some(next) = state.steps.next_page(total) else {
            return self.create_project_from_dialog();
        };
        if !state.can_create() {
            return Task::none();
        }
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
                    .map_or(0, |state| state.steps.previous_page());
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
