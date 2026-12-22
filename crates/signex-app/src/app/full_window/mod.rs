//! The full-window extension surface (#3070): an extension's surface takes
//! the main window's working area for a focused mode. Entering keeps the
//! whole workspace as a snapshot (#3069); leaving, by Esc or the
//! `leave_full_window_surface` command, puts that snapshot back exactly. One
//! surface is on screen at a time. The extension point is
//! `extension::points::full_window`; the design is docs/EXTENSION_API.md,
//! "Full-window surfaces".

mod canvas_editors;
mod view;

#[cfg(test)]
mod canvas_editors_tests;
#[cfg(test)]
mod chrome_tests;
#[cfg(test)]
mod key_tests;
#[cfg(test)]
mod left_tests;
#[cfg(test)]
mod notice_tests;
#[cfg(test)]
mod overlay_tests;
#[cfg(test)]
mod panel_editors_tests;
#[cfg(test)]
mod route_tests;
#[cfg(test)]
mod tests;

use iced::Task;
use signex_i18n::{Translatable, ids, t};

use crate::app::command::enablement::edits_documents;
use crate::app::command::{CommandOutcome, steps_the_erc_rule_history};
use crate::app::dispatch::input::InputTarget;
use crate::app::{Message, Signex};
use crate::diagnostics::{log_info, log_warning};
use crate::extension::points::FullWindowSurfaceKind;
use crate::keymap::AppCommandId;
use crate::workspace_layouts::WorkspaceSnapshot;

/// The surface on screen and the workspace leaving it puts back.
#[derive(Debug, Clone)]
pub struct ActiveFullWindow {
    pub kind: FullWindowSurfaceKind,
    /// The workspace as it was when the first surface came up.
    pub restore: WorkspaceSnapshot,
}

/// Messages of the full-window surface, under `Message::Window`.
#[derive(Debug, Clone)]
pub enum FullWindowMsg {
    /// Show the surface: [`FullWindowSurfaceKind::enter_message`].
    EnterRequested(FullWindowSurfaceKind),
    /// Esc, the command, the header's Leave or
    /// [`FullWindowSurfaceKind::leave_message`]: put the workspace back.
    LeaveRequested,
    /// [`FullWindowSurfaceKind::notice_message`]: show a short notice of the
    /// surface as a shell toast (#3892).
    NoticeRequested {
        surface: FullWindowSurfaceKind,
        text: Translatable,
    },
}

impl Signex {
    pub(crate) fn dispatch_full_window_message(&mut self, msg: FullWindowMsg) -> Task<Message> {
        match msg {
            FullWindowMsg::EnterRequested(kind) => self.enter_full_window(kind),
            FullWindowMsg::LeaveRequested => self.leave_full_window(),
            FullWindowMsg::NoticeRequested { surface, text } => {
                self.post_full_window_notice(surface, text)
            }
        }
    }

    /// The full-window surface on screen, if any.
    pub fn full_window_surface(&self) -> Option<FullWindowSurfaceKind> {
        self.ui_state.full_window.as_ref().map(|active| active.kind)
    }

    /// Whether a key typed in `target` lands on the main window while a
    /// surface hides its documents. Such a key must not reach them: the user
    /// could not see the edit (docs/EXTENSION_API.md, "Full-window surfaces").
    pub(crate) fn surface_hides_documents_from(&self, target: InputTarget) -> bool {
        target == InputTarget::Main && self.ui_state.full_window.is_some()
    }

    /// Whether a keystroke in `target` must not run `command`: it changes a
    /// document and the documents are hidden behind a surface.
    pub(crate) fn surface_refuses_keystroke(
        &self,
        target: InputTarget,
        command: &AppCommandId,
    ) -> bool {
        self.surface_hides_documents_from(target) && edits_documents(command)
    }

    /// Whether the commands run from `window` act on documents a surface
    /// hides (#3175), whatever surface runs them: a key, a menu row, the
    /// palette. The main window's do, and so do a detached panel's, a
    /// detached dialog's and a Component Preview's, which act on the main
    /// window's active tab (a Preview's own Undo is routed before this
    /// gate). An undocked document window shows its own
    /// document and stays live, including a command it runs as the main
    /// window inside `run_in_window` (its Undo). The ERC dialog counts as
    /// showing its documents here, so its Undo / Redo, which step the rule
    /// history, stay enabled; [`Self::surface_refusal`] still refuses every
    /// other edit from it, which reaches the main window's active tab.
    pub(crate) fn surface_hides_documents_of_commands_from(
        &self,
        window: Option<iced::window::Id>,
    ) -> bool {
        if self.ui_state.full_window.is_none() {
            return false;
        }
        let window = window.or(self.interaction_state.acting_window);
        match self.input_target(window) {
            InputTarget::UndockedTab => false,
            InputTarget::DetachedModal(_) => !self.erc_dialog_takes_input(window),
            InputTarget::Main | InputTarget::DetachedPanel | InputTarget::ComponentEditor => true,
        }
    }

    /// The refusal of `command` from `window` when it would edit a document
    /// a surface hides (#3175). Checked after the own-document Undo / Redo
    /// steps and before the enablement gate, so a command whose handler
    /// explains why it did nothing does not run either. From the ERC dialog
    /// only Undo / Redo pass: they step the rule history, while Delete or
    /// Paste there would reach the hidden sheet.
    pub(crate) fn surface_refusal(
        &self,
        command: &AppCommandId,
        window: Option<iced::window::Id>,
    ) -> Option<CommandOutcome> {
        (self.surface_hides_documents_for(command, window) && edits_documents(command)).then(|| {
            CommandOutcome::Disabled {
                reason: ids::COMMAND_NEEDS_DOCUMENTS_SHOWN.into(),
            }
        })
    }

    /// Whether `command` run from `window` acts on a document a surface
    /// hides: [`Self::surface_hides_documents_of_commands_from`], and in the
    /// ERC dialog every command but the rule-history steps.
    fn surface_hides_documents_for(
        &self,
        command: &AppCommandId,
        window: Option<iced::window::Id>,
    ) -> bool {
        if self.surface_hides_documents_of_commands_from(window) {
            return true;
        }
        self.ui_state.full_window.is_some()
            && self.erc_dialog_takes_input(window.or(self.interaction_state.acting_window))
            && !steps_the_erc_rule_history(command)
    }

    /// Show `kind`. A surface already on screen is replaced, and the
    /// workspace kept when it came up stays the one leaving puts back. The
    /// surface replaced is told it left (#4178); entering the one already
    /// on screen tells nobody.
    fn enter_full_window(&mut self, kind: FullWindowSurfaceKind) -> Task<Message> {
        if !self.is_installed_surface(kind) {
            return self.finish_update();
        }
        if let Some(active) = self.ui_state.full_window.as_mut() {
            let replaced = std::mem::replace(&mut active.kind, kind);
            if replaced == kind {
                return self.finish_update();
            }
            let left = self.extensions.full_window_surface_left(replaced);
            return Task::batch([left, self.finish_update()]);
        }
        // The in-place editors commit and the canvas menus close (#4039); a
        // rich note that cannot be applied yet keeps the surface out.
        if let Err(why) = canvas_editors::settle_canvas_editors(self) {
            return Task::batch([self.show_notice_toast(why), self.finish_update()]);
        }
        // Menus and a tab drag belong to the area the surface covers.
        self.close_all_context_menus();
        self.ui_state.tab_dragging = None;
        let restore = self.capture_workspace_snapshot();
        self.ui_state.full_window = Some(Box::new(ActiveFullWindow { kind, restore }));
        self.finish_update()
    }

    /// Leave the surface on screen and put the workspace back exactly, then
    /// tell the surface it left (#4178), in this update so no queued
    /// message runs between the two.
    fn leave_full_window(&mut self) -> Task<Message> {
        let Some(active) = self.ui_state.full_window.take() else {
            let line = t!(self.ui_state.i18n, ids::WORKSPACE_LAYOUTS_FULL_WINDOW_NONE);
            log_info(line.into_string());
            return self.finish_update();
        };
        let restored = self.restore_workspace_snapshot(&active.restore);
        let left = self.extensions.full_window_surface_left(active.kind);
        Task::batch([restored, left])
    }

    /// Show `text` as a shell toast for `kind`: the look, the timeout and
    /// the dismissal of every shell toast. Posted whether or not the surface
    /// is on screen, so a notice sent as it leaves still shows.
    fn post_full_window_notice(
        &mut self,
        kind: FullWindowSurfaceKind,
        text: Translatable,
    ) -> Task<Message> {
        if !self.is_installed_surface(kind) {
            return Task::none();
        }
        self.show_notice_toast(text)
    }

    /// Whether `kind` is a surface an installed extension added; logs a
    /// warning when it is not.
    fn is_installed_surface(&self, kind: FullWindowSurfaceKind) -> bool {
        if self.extensions.full_window_surface(kind.key()) == Some(kind) {
            return true;
        }
        let line = t!(
            self.ui_state.i18n,
            ids::WORKSPACE_LAYOUTS_FULL_WINDOW_UNKNOWN
        );
        log_warning(line.into_string());
        false
    }
}
