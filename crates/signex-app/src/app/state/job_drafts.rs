//! The one way the content of a held Export Job is edited, by a command and
//! by its tab, as a core operation of [`DocumentState`] (#2326).

use std::path::Path;

use signex_types::output_job::OutputJob;

use super::DocumentState;

/// An edit a held job took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EditedJob<T> {
    /// What the edit itself answers.
    pub(crate) answer: T,
    /// Whether the draft is another one now.
    pub(crate) is_changed: bool,
}

impl DocumentState {
    /// Change the draft of `job` with `edit`, and mark the job unsaved when
    /// it changed. An edit that refuses leaves the draft as it was. A draft
    /// that cannot be saved yet (a folder half typed) is kept: its tab names
    /// the fault, and Save and Run refuse it.
    ///
    /// The outer `Err` hands `edit` back: no draft of `job` is held.
    pub(crate) fn edit_output_job<T, E>(
        &mut self,
        job: &Path,
        edit: E,
    ) -> Result<Result<EditedJob<T>, String>, E>
    where
        E: FnOnce(&mut OutputJob) -> Result<T, String>,
    {
        let Some(draft) = self.output_jobs.get_mut(job) else {
            return Err(edit);
        };
        let before = draft.clone();
        let answer = match edit(draft) {
            Ok(answer) => answer,
            Err(why) => {
                *draft = before;
                return Ok(Err(why));
            }
        };
        let is_changed = *draft != before;
        if is_changed {
            self.mark_document_dirty(job);
        }
        Ok(Ok(EditedJob { answer, is_changed }))
    }
}
