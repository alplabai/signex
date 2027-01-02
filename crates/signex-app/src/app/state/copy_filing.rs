//! When the recovery copy of a document moves to another key of it (#4512),
//! as core operations of [`DocumentState`]: at the first save, which gives
//! the document a file, and when a save of its project writes another id. The
//! app side, which moves the copies, is `handlers/autosave_filing.rs`.

use std::path::{Path, PathBuf};

use super::{DocumentState, ProjectId};
use crate::app::core::recovery_filing::{Filed, Refile};
use crate::app::core::recovery_names::CopyKey;
use crate::app::state::CommitBytes;

/// What the end of a move to another key leaves to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RefileEnd {
    Settled,
    /// The copy was saved or discarded meanwhile: remove it, filed under
    /// this key.
    Remove(CopyKey),
    /// The key changed again: move the copy on.
    Onward {
        from: CopyKey,
        to: CopyKey,
    },
}

impl DocumentState {
    /// From now on the copy of `path` is filed under `to`. The answer is the
    /// move of the one under `from`; nothing is written or read for `path`
    /// until it ended ([`Self::copy_refiled`]). Then the next tick writes this
    /// session's edits again, so they are kept also when the move failed.
    /// `None` while an earlier move still runs, whose end sends the copy on.
    pub(crate) fn refile_copy(
        &mut self,
        path: &Path,
        from: CopyKey,
        to: CopyKey,
    ) -> Option<Refile> {
        self.autosave.file_copy_under(path, to);
        self.autosave.copy_outdated(path);
        let refile = self.autosave.begin_refile(path, from, to)?;
        self.autosave.begin_remove(path);
        Some(refile)
    }

    /// The document at `path` has a file: from now on its copy is filed by
    /// its path.
    pub(crate) fn file_copy_by_path(&mut self, path: &Path) {
        self.autosave.file_copy_under(path, CopyKey::Path);
    }

    /// The file `project` was read from holds no id, so the next run looks
    /// for the copies of its never-saved documents without one.
    pub(crate) fn note_project_file_without_id(&mut self, project: ProjectId) {
        self.document_ids.project_id_replaced(project, None);
    }

    /// The file of `project` was written with `saved`. When it holds another
    /// id now, the next run looks for the copies of the project's never-saved
    /// documents under that one: they are due a move
    /// ([`Self::take_due_refiles`]).
    pub(super) fn note_project_id_in_file(&mut self, project: ProjectId, saved: &CommitBytes) {
        let id = signex_types::format::document_id_in_header("snxprj", &saved.bytes);
        let held = (self.project_by_id(project)).and_then(|project| project.data.document_id);
        let before = self.document_ids.id_in_project_file(project, held);
        self.document_ids.project_id_written(project, id);
        if let (Some(before), Some(id)) = (before, id)
            && before != id
        {
            self.autosave.project_id_changed(project, before, id);
        }
    }

    /// The moves that landed saves of projects made due.
    pub(crate) fn take_due_refiles(&mut self) -> Vec<Refile> {
        let due = self.autosave.take_changed_keys();
        if self.autosave.dir().is_none() {
            return Vec::new();
        }
        let start = |(path, from): (PathBuf, CopyKey)| {
            let to = self.autosave.copy_key(&path);
            self.refile_copy(&path, from, to)
        };
        due.into_iter().filter_map(start).collect()
    }

    /// The move `refile` ended; `has_landed` says whether it brought a copy
    /// to its new key, `None` that it failed and the copy is where it was.
    pub(crate) fn copy_refiled(&mut self, refile: &Refile, has_landed: Option<bool>) -> RefileEnd {
        self.autosave.finish_remove(&refile.path);
        self.autosave.finish_refile(refile);
        let at = match has_landed {
            Some(_) => refile.to,
            None => refile.from,
        };
        if refile.is_discarded() {
            return match has_landed {
                // A copy that was there before is not this move's to remove.
                Some(false) => RefileEnd::Settled,
                Some(true) | None => RefileEnd::Remove(at),
            };
        }
        let now = self.autosave.copy_key(&refile.path);
        if now != refile.to {
            return RefileEnd::Onward { from: at, to: now };
        }
        if has_landed.is_none() && self.autosave.has_unanswered_copy(&refile.path) {
            // The answer reads or removes the copy where it is. After it the
            // document goes on under its key of then.
            self.autosave.file_copy_under(&refile.path, refile.from);
        }
        RefileEnd::Settled
    }

    /// The key the copy of `path` is still filed under and the one the next
    /// run looks under, when that run would not find it. So it is for a copy
    /// kept where it was when its move failed.
    pub(crate) fn copy_left_behind(&self, path: &Path) -> Option<(CopyKey, CopyKey)> {
        let filed = self.autosave.copy_filed(path);
        let now = self.key_of_next_run(path, filed)?;
        (!now.looked_up().contains(&filed.key())).then_some((filed.key(), now))
    }

    /// The key the next run looks under for the copy of `path`, filed as
    /// `filed`; `None` for a document never saved when the project it was
    /// made in is not open.
    fn key_of_next_run(&self, path: &Path, filed: Filed) -> Option<CopyKey> {
        if self.never_saved(path).is_none() {
            return Some(CopyKey::Path);
        }
        let project = self.project_by_id(filed.project()?)?;
        let held = project.data.document_id;
        let project = self.document_ids.id_in_project_file(project.id, held);
        Some(CopyKey::NeverSaved { project })
    }

    /// The copy of `path` is being removed: the next one goes where the next
    /// run looks.
    pub(crate) fn file_next_copy(&mut self, path: &Path) {
        if let Some((_, now)) = self.copy_left_behind(path) {
            self.autosave.file_copy_under(path, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use signex_types::document_id::DocumentId;

    use super::*;
    use crate::app::Signex;

    fn key() -> CopyKey {
        let project = Some(DocumentId::new());
        CopyKey::NeverSaved { project }
    }

    /// A save or a discard while the copy moves: the copy goes from where
    /// it ended up, and one that was at the new key before stays.
    #[test]
    fn a_copy_removed_while_it_moves_goes_from_where_it_ended_up() {
        let path = Path::new("/w/a.snxblk");
        let (from, to) = (key(), key());
        for (has_landed, end) in [
            (Some(true), RefileEnd::Remove(to)),
            (Some(false), RefileEnd::Settled),
            (None, RefileEnd::Remove(from)),
        ] {
            let (mut app, _) = Signex::new();
            let docs = &mut app.document_state;
            let refile = docs.refile_copy(path, from, to).expect("it starts");
            docs.autosave.forget(path);
            assert_eq!(docs.copy_refiled(&refile, has_landed), end);
        }
    }

    /// A failed move leaves the copy where it was. One nobody answered yet is
    /// found there by the answer; after that the document, which has a file,
    /// goes on under its path. This session's own copy is written again at
    /// the new key.
    #[test]
    fn an_unanswered_copy_keeps_its_key_when_its_move_fails() {
        let path = Path::new("/w/a.snxblk");
        for is_unanswered in [true, false] {
            let (mut app, _) = Signex::new();
            let docs = &mut app.document_state;
            let from = key();
            let refile = docs.refile_copy(path, from, CopyKey::Path);
            let refile = refile.expect("it starts");
            if is_unanswered {
                docs.autosave.defer(path);
            }
            assert_eq!(docs.copy_refiled(&refile, None), RefileEnd::Settled);
            let (filed_as, left) = match is_unanswered {
                true => (from, Some((from, CopyKey::Path))),
                false => (CopyKey::Path, None),
            };
            assert_eq!(docs.autosave.copy_key(path), filed_as);
            assert_eq!(docs.copy_left_behind(path), left);
            docs.file_next_copy(path);
            assert_eq!(docs.autosave.copy_key(path), CopyKey::Path);
        }
    }

    /// The first save lands while the copy still moves to the new id of the
    /// project: one move at a time, and the end of the first sends it on.
    #[test]
    fn a_key_that_changes_while_the_copy_moves_sends_it_on() {
        let path = Path::new("/w/a.snxblk");
        let (old, new) = (key(), key());
        for (has_landed, at) in [(Some(true), new), (None, old)] {
            let (mut app, _) = Signex::new();
            let docs = &mut app.document_state;
            let refile = docs.refile_copy(path, old, new).expect("it starts");
            assert!(docs.refile_copy(path, new, CopyKey::Path).is_none());
            let end = docs.copy_refiled(&refile, has_landed);
            let (from, to) = (at, CopyKey::Path);
            assert_eq!(end, RefileEnd::Onward { from, to });
            assert!(docs.refile_copy(path, from, to).is_some(), "it starts");
        }
    }
}
