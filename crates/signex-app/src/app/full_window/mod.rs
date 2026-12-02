//! The full-window extension surface (#3070): an extension's surface takes
//! the main window's working area for a focused mode. Entering keeps the
//! whole workspace as a snapshot (#3069); leaving, by Esc or the
//! `leave_full_window_surface` command, puts that snapshot back exactly. One
//! surface is on screen at a time. The extension point is
//! `extension::points::full_window`; the design is docs/EXTENSION_API.md,
//! "Full-window surfaces".

mod view;

#[cfg(test)]
mod key_tests;
#[cfg(test)]
mod tests;

use iced::Task;
use signex_i18n::{ids, t};

use crate::app::dispatch::input::InputTarget;
use crate::app::{Message, Signex};
use crate::command::catalog::metadata_for;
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
}

impl Signex {
    pub(crate) fn dispatch_full_window_message(&mut self, msg: FullWindowMsg) -> Task<Message> {
        match msg {
            FullWindowMsg::EnterRequested(kind) => self.enter_full_window(kind),
            FullWindowMsg::LeaveRequested => self.leave_full_window(),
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
        self.surface_hides_documents_from(target)
            && metadata_for(command).is_some_and(|meta| meta.flags.mutates_doc)
    }

    /// Show `kind`. A surface already on screen is replaced, and the
    /// workspace kept when it came up stays the one leaving puts back.
    fn enter_full_window(&mut self, kind: FullWindowSurfaceKind) -> Task<Message> {
        if self.extensions.full_window_surface(kind.key()) != Some(kind) {
            let line = t!(
                self.ui_state.i18n,
                ids::WORKSPACE_LAYOUTS_FULL_WINDOW_UNKNOWN
            );
            log_warning(line.into_string());
            return self.finish_update();
        }
        if let Some(active) = self.ui_state.full_window.as_mut() {
            active.kind = kind;
            return self.finish_update();
        }
        // Menus and a tab drag belong to the area the surface covers.
        self.close_all_context_menus();
        self.ui_state.tab_dragging = None;
        let restore = self.capture_workspace_snapshot();
        self.ui_state.full_window = Some(Box::new(ActiveFullWindow { kind, restore }));
        self.finish_update()
    }

    /// Leave the surface on screen and put the workspace back exactly.
    fn leave_full_window(&mut self) -> Task<Message> {
        let Some(active) = self.ui_state.full_window.take() else {
            let line = t!(self.ui_state.i18n, ids::WORKSPACE_LAYOUTS_FULL_WINDOW_NONE);
            log_info(line.into_string());
            return self.finish_update();
        };
        self.restore_workspace_snapshot(&active.restore)
    }
}
