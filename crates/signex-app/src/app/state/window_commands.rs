//! Which document a command typed in a window acts on (ADR-0006, #1787,
//! #1794): Close, Save, Save As, Print and the tab stepper. What the window
//! shows comes in as an argument; the app side, which knows the windows and
//! says the refusals, is `command/window_document.rs`.

use super::DocumentState;

/// The window a command comes from, by what it shows. A tab is its place in
/// `tabs`, `None` when it is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskingWindow {
    /// The main window, or no window the app knows.
    Main,
    /// A detached panel or dialog, which shows no document of its own.
    Tool,
    /// An undocked document window.
    Document(Option<usize>),
    /// A Component Preview window.
    Preview(Option<usize>),
}

/// What Close Document does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowClose {
    /// It closes the main window's tab.
    MainTab,
    /// Nothing: closing the main window's tab from a tool window is
    /// surprising (#1792).
    Nothing,
    Tab(usize),
    /// It closes the window, as its close button does.
    Window,
    /// Nothing: the window's document is no longer open.
    DocumentGone,
}

impl AskingWindow {
    pub(crate) fn plan_close(self) -> WindowClose {
        match self {
            Self::Main => WindowClose::MainTab,
            Self::Tool => WindowClose::Nothing,
            Self::Document(Some(tab)) | Self::Preview(Some(tab)) => WindowClose::Tab(tab),
            Self::Preview(None) => WindowClose::Window,
            Self::Document(None) => WindowClose::DocumentGone,
        }
    }
}

/// A command, besides Close, that acts on the document its window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowCommand {
    /// Save, Save As, Print.
    UsesFile,
    StepsTabs,
}

impl WindowCommand {
    /// What the command `id` is; `None` when its window does not matter here.
    pub(crate) fn of(id: &str) -> Option<Self> {
        match id {
            "save_document" | "save_document_as" | "print" => Some(Self::UsesFile),
            "next_document_tab" | "previous_document_tab" => Some(Self::StepsTabs),
            _ => None,
        }
    }
}

/// What a [`WindowCommand`] runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowRun {
    /// The main window's document; a tool window edits that one.
    MainDocument,
    /// The window's own document, never the main window's.
    OwnDocument,
    /// Nothing: the window's document is no longer open.
    DocumentGone,
    /// Nothing, for this reason.
    Refused(NotInWindow),
}

/// Why a document window does not take a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotInWindow {
    /// It shows one document, so there is no tab to step to.
    OneDocument,
    /// A Component Preview has no file of its own; the main window's Save
    /// there would write the project instead.
    NoFile,
    /// Its tab went since the window was looked up.
    NoTab,
}

impl DocumentState {
    /// What `command` runs on when `window` asks.
    pub(crate) fn plan_window_command(
        &self,
        command: WindowCommand,
        window: AskingWindow,
    ) -> WindowRun {
        let shown = match window {
            AskingWindow::Main | AskingWindow::Tool => return WindowRun::MainDocument,
            AskingWindow::Document(tab) | AskingWindow::Preview(tab) => tab,
        };
        let Some(tab) = shown else {
            return WindowRun::DocumentGone;
        };
        if command == WindowCommand::StepsTabs {
            return WindowRun::Refused(NotInWindow::OneDocument);
        }
        match self.tabs.get(tab) {
            Some(tab) if tab.kind.is_component_editor() => WindowRun::Refused(NotInWindow::NoFile),
            Some(_) => WindowRun::OwnDocument,
            None => WindowRun::Refused(NotInWindow::NoTab),
        }
    }
}

#[cfg(test)]
#[path = "window_commands_tests.rs"]
mod tests;
