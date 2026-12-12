//! Steps an extension adds to the New Project dialog (#3073). A GUI
//! adapter: it stays out of `app/core/` (ADR-0006).
//!
//! The dialog's own page comes first; the extensions' steps follow it, in
//! install order, then in the order each extension added them. Each step
//! can be skipped. A step edits its extension's project data (the
//! `extensions.<name>` value of the `.snxprj`, #3074), which Create writes
//! into the new project. With no step added the dialog is the built-in one.
//!
//! A step may be shown only while its hook says so (#3889); the draft's
//! name and folder reach the hook and the step's view, and the extensions
//! that added a step are told how the flow ended.

use std::fmt;
use std::path::PathBuf;

use signex_i18n::MessageId;

use super::{RegisterError, claim};
use crate::extension::{ExtensionId, ProjectDataView};

/// What the New Project dialog holds so far, as a step's visibility hook
/// and its view read it. Read-only: a copy the application refreshes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct NewProjectDraft {
    /// The project name as typed, without surrounding spaces.
    pub name: String,
    /// The folder the project's `.snxprj` goes in; `None` while the name or
    /// the location cannot make a project.
    pub folder: Option<PathBuf>,
}

impl NewProjectDraft {
    pub(crate) fn new(name: String, folder: Option<PathBuf>) -> Self {
        Self { name, folder }
    }
}

/// The payload of the message that tells an extension which added a New
/// Project step how the flow ended. Only the application makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum NewProjectClosed {
    /// The flow closed without making a project.
    Cancelled,
    /// The project was written.
    Created {
        /// The written `.snxprj`.
        project: PathBuf,
    },
}

/// A step's visibility hook: `true` while the step is shown.
type Visibility = dyn Fn(&NewProjectDraft) -> bool + Send + 'static;

/// One registered step: its key, its title, its view and its hook.
struct StepEntry {
    key: &'static str,
    title: MessageId,
    view: Box<dyn ProjectDataView>,
    /// `None`: always shown.
    visible: Option<Box<Visibility>>,
}

/// One step as the dialog reads it.
pub(crate) struct StepParts<'a> {
    pub key: &'static str,
    pub title: MessageId,
    pub view: &'a (dyn ProjectDataView + 'static),
    pub visible: Option<&'a Visibility>,
}

/// The New Project steps one extension adds, in the order it added them.
#[non_exhaustive]
pub struct NewProjectSteps {
    owner: ExtensionId,
    entries: Vec<StepEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for NewProjectSteps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.keys()).finish()
    }
}

impl NewProjectSteps {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            entries: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add the step `key` (`ext.<name>.<local>`) under the heading `title`
    /// (a catalog message), drawn by `view`. Refused, and recorded so
    /// install refuses the set, when the key is not under the owner's
    /// prefix or was added already.
    pub fn add(
        &mut self,
        key: &'static str,
        title: MessageId,
        view: impl ProjectDataView,
    ) -> Result<(), RegisterError> {
        self.push(key, title, Box::new(view), None)
    }

    /// [`Self::add`], with the step shown only while `visible` answers
    /// `true` for the draft. The application asks it when the dialog opens,
    /// after each message of the dialog and after each `Message::Extension`
    /// while the dialog is open. A hidden step is skipped by Next and Back
    /// and not counted. Called inside the update loop: it answers from what
    /// it holds and never blocks.
    pub fn add_shown_when(
        &mut self,
        key: &'static str,
        title: MessageId,
        view: impl ProjectDataView,
        visible: impl Fn(&NewProjectDraft) -> bool + Send + 'static,
    ) -> Result<(), RegisterError> {
        self.push(key, title, Box::new(view), Some(Box::new(visible)))
    }

    fn push(
        &mut self,
        key: &'static str,
        title: MessageId,
        view: Box<dyn ProjectDataView>,
        visible: Option<Box<Visibility>>,
    ) -> Result<(), RegisterError> {
        let taken = self.keys().any(|taken| taken == key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        self.entries.push(StepEntry {
            key,
            title,
            view,
            visible,
        });
        Ok(())
    }

    /// Were no steps added?
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The step keys, in the order they were added.
    pub fn keys(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.entries.iter().map(|entry| entry.key)
    }

    /// The steps, in order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = StepParts<'_>> + '_ {
        self.entries.iter().map(|entry| StepParts {
            key: entry.key,
            title: entry.title,
            view: &*entry.view,
            visible: entry.visible.as_deref(),
        })
    }
}
