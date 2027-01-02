//! Whether a file may leave its project, as a core operation of
//! [`DocumentState`]. The shell asks it before it drops a draft, a tab or an
//! edit of the file, and says the refusal; its side is `exclude_dirty.rs` and
//! `remove.rs` of `handlers/dock/project_navigation`.
//!
//! What the project itself refuses (it is read-only or in use by an
//! extension, or it does not list the file) is asked there first, by
//! `refuse_remove`. Whether the unsaved edits of the file are needed elsewhere
//! (`are_edits_needed`) is the finished answer of `discard_block` of
//! `exclude_dirty.rs`, which the shell still works out.

use std::path::Path;

use super::DocumentState;

/// Why a file stays in its project, with everything held for it.
#[derive(Debug)]
pub(crate) enum ExclusionRefusal {
    /// Its unsaved edits may not be discarded.
    EditsNeeded,
    /// A rename, a delete or a read of the project's files runs on it. It
    /// may be asked again when that has ended.
    Busy(anyhow::Error),
}

impl DocumentState {
    /// Whether the file at `target` may leave its project now, asked in the
    /// order of [`ExclusionRefusal`]. Nothing is dropped for an exclusion
    /// that is refused (#4565).
    ///
    /// `are_edits_needed`: the person discards the file's unsaved edits, and
    /// another project uses them or a sheet still places the file.
    pub(crate) fn plan_exclusion(
        &self,
        target: &Path,
        are_edits_needed: bool,
    ) -> Result<(), ExclusionRefusal> {
        if are_edits_needed {
            return Err(ExclusionRefusal::EditsNeeded);
        }
        self.refuse_start_while_path_op(target, "excluded")
            .map_err(ExclusionRefusal::Busy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Signex;
    use crate::app::path_ops::PathOpKind;
    use crate::app::state::scope::CaseFold;

    #[test]
    fn an_exclusion_is_refused_by_the_first_thing_that_stands_against_it() {
        let sheet = Path::new("/w/a.snxsch");
        let mut docs = Signex::new().0.document_state;
        assert!(docs.plan_exclusion(sheet, false).is_ok());

        let paths = vec![sheet.to_path_buf()];
        (docs.pending_path_ops).begin(PathOpKind::ProjectRead, paths, CaseFold::PRESERVE);
        let Err(ExclusionRefusal::Busy(why)) = docs.plan_exclusion(sheet, false) else {
            panic!("the project's sheets are being read");
        };
        assert_eq!(
            why.to_string(),
            "A project-wide read of a.snxsch is still running, so it was not excluded. \
             Try again once it finishes."
        );
        let other = Path::new("/w/b.snxsch");
        assert!(docs.plan_exclusion(other, false).is_ok());

        let refused = docs.plan_exclusion(sheet, true);
        assert!(matches!(refused, Err(ExclusionRefusal::EditsNeeded)));
    }
}
