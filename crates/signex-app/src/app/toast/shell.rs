//! The shell's toasts (#3350): what an edit did and its Undo, which takes
//! back that one step while it is still the newest of its history, or a link
//! to where it can be changed (#3475), or a full-window surface's notice
//! alone (#3892). Each times out after
//! [`TOAST_DURATION`]; a newer toast stacks below the older ones, at most
//! [`MAX_SHELL_TOASTS`]. The view is `view::overlays::toasts`.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::Translatable;
use signex_types::block_diagram::BlockDiagram;

use super::{MAX_SHELL_TOASTS, TOAST_DURATION, ToastMsg, expire_after};
use crate::app::{Message, ProjectId, ProjectMsg, RulesTabMsg, Signex, UiMsg};

/// The one step a toast's Undo takes back.
#[derive(Debug, Clone)]
pub enum ToastUndo {
    /// A step of the project's General history that left it at `position`
    /// (`ProjectGeneralHistory::position`).
    ProjectGeneral { project: ProjectId, position: usize },
    /// A step of the block diagram at `path` that left it as `after`, with
    /// `steps` undo steps kept.
    BlockDiagram {
        path: PathBuf,
        steps: usize,
        after: Box<BlockDiagram>,
    },
}

/// What a toast's link opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastOpens {
    /// "Change…": the Rules tab of the project (#3475).
    ProjectRules(ProjectId),
}

/// One toast of the shell: its Undo, or its link, or both, or neither (a
/// notice).
#[derive(Debug, Clone)]
pub struct ShellToast {
    pub id: u64,
    pub text: Translatable,
    pub undo: Option<ToastUndo>,
    pub opens: Option<ToastOpens>,
}

/// The shell's toasts, the oldest first.
#[derive(Debug, Default)]
pub struct Toasts {
    shown: Vec<ShellToast>,
    last_id: u64,
}

impl Toasts {
    pub fn shown(&self) -> &[ShellToast] {
        &self.shown
    }

    /// Show `text` with the Undo of `undo`, below the others; the oldest goes
    /// past [`MAX_SHELL_TOASTS`]. The new toast's id.
    pub(crate) fn push(&mut self, text: Translatable, undo: ToastUndo) -> u64 {
        self.push_toast(text, Some(undo), None)
    }

    /// Show `text` with a link to what `opens` names, as [`Self::push`].
    pub(crate) fn push_link(&mut self, text: Translatable, opens: ToastOpens) -> u64 {
        self.push_toast(text, None, Some(opens))
    }

    /// Show `text` alone, with no Undo and no link, as [`Self::push`].
    pub(crate) fn push_notice(&mut self, text: Translatable) -> u64 {
        self.push_toast(text, None, None)
    }

    fn push_toast(
        &mut self,
        text: Translatable,
        undo: Option<ToastUndo>,
        opens: Option<ToastOpens>,
    ) -> u64 {
        self.last_id += 1;
        let id = self.last_id;
        self.shown.push(ShellToast {
            id,
            text,
            undo,
            opens,
        });
        let extra = self.shown.len().saturating_sub(MAX_SHELL_TOASTS);
        self.shown.drain(..extra);
        id
    }

    /// Close the toast `id`; the toast, when it still showed.
    pub(crate) fn take(&mut self, id: u64) -> Option<ShellToast> {
        let at = self.shown.iter().position(|toast| toast.id == id)?;
        Some(self.shown.remove(at))
    }

    /// The General history of `project` stepped to `position`: a toast of a
    /// step above it was undone, so it closes. A later edit at the same
    /// position is another step, which its Undo must not take back.
    pub(crate) fn drop_undone(&mut self, project: ProjectId, position: usize) {
        self.shown.retain(|toast| {
            !matches!(
                toast.undo,
                Some(ToastUndo::ProjectGeneral { project: of, position: at }) if of == project && at > position
            )
        });
    }
}

impl Signex {
    /// Show a toast saying `text` whose Undo takes back `undo`, and time it
    /// out. The Undo names no key: the edits that raise one were made away
    /// from the history they step (a sheet's Ctrl+Z steps the sheet).
    pub(crate) fn show_undo_toast(&mut self, text: Translatable, undo: ToastUndo) -> Task<Message> {
        let id = self.ui_state.toasts.push(text, undo);
        expire_after(
            TOAST_DURATION,
            Message::Ui(UiMsg::Toast(ToastMsg::Expired(id))),
        )
    }

    /// Show a toast saying `text` whose link opens what `opens` names, and
    /// time it out.
    pub(crate) fn show_link_toast(
        &mut self,
        text: Translatable,
        opens: ToastOpens,
    ) -> Task<Message> {
        let id = self.ui_state.toasts.push_link(text, opens);
        expire_after(
            TOAST_DURATION,
            Message::Ui(UiMsg::Toast(ToastMsg::Expired(id))),
        )
    }

    /// Show a toast saying `text` alone (a full-window surface's notice,
    /// #3892), and time it out.
    pub(crate) fn show_notice_toast(&mut self, text: Translatable) -> Task<Message> {
        let id = self.ui_state.toasts.push_notice(text);
        expire_after(
            TOAST_DURATION,
            Message::Ui(UiMsg::Toast(ToastMsg::Expired(id))),
        )
    }

    pub(crate) fn dispatch_toast_message(&mut self, msg: ToastMsg) -> Task<Message> {
        match msg {
            ToastMsg::Expired(id) => {
                self.ui_state.toasts.take(id);
            }
            // The toast closes either way; its step is taken back only while
            // it is still the newest.
            ToastMsg::UndoPressed(id) => {
                let Some(toast) = self.ui_state.toasts.take(id) else {
                    return Task::none();
                };
                if let Some(undo) = toast.undo.as_ref()
                    && self.toast_undo_is_live(Some(undo))
                {
                    self.take_back(undo);
                }
            }
            // The toast closes and its link opens.
            ToastMsg::LinkPressed(id) => {
                let Some(opens) = self.ui_state.toasts.take(id).and_then(|toast| toast.opens)
                else {
                    return Task::none();
                };
                return Task::done(opened_by(opens));
            }
        }
        Task::none()
    }

    /// Whether `undo`'s step is still the newest of its history, so the
    /// toast's Undo would take back that step and no other. A toast with no
    /// Undo has none to take.
    pub(crate) fn toast_undo_is_live(&self, undo: Option<&ToastUndo>) -> bool {
        match undo {
            None => false,
            Some(ToastUndo::ProjectGeneral { project, position }) => self
                .document_state
                .general_history
                .get(project)
                .is_some_and(|history| history.can_undo() && history.position() == *position),
            Some(ToastUndo::BlockDiagram { path, steps, after }) => self
                .document_state
                .block_diagrams
                .editors
                .get(path)
                .is_some_and(|editor| {
                    !editor.is_read_only()
                        && editor.undo.len() == *steps
                        && editor.diagram == **after
                }),
        }
    }

    /// One undo of `undo`'s history, as Edit ▸ Undo on its document runs it.
    fn take_back(&mut self, undo: &ToastUndo) {
        match undo {
            ToastUndo::ProjectGeneral { project, .. } => {
                self.step_project_tab_history(*project, true);
            }
            ToastUndo::BlockDiagram { path, .. } => {
                self.step_block_diagram(path, true);
            }
        }
    }
}

/// The message a pressed link sends: what `opens` names, as its own entry
/// point opens it.
fn opened_by(opens: ToastOpens) -> Message {
    match opens {
        ToastOpens::ProjectRules(project) => {
            Message::Project(ProjectMsg::Rules(RulesTabMsg::OpenRequested {
                project: Some(project),
            }))
        }
    }
}
