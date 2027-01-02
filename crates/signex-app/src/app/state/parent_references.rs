//! Which sheets place a renamed or re-saved sheet, and which of them follow
//! it, as core operations. Reading the sheets, the lease answers and what
//! Messages says are the shell's (`sheet_references.rs`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;

use super::library_entry::with_new_leaf;
use super::{CaseFold, DocumentState, ProjectId};
use crate::app::core::project::paths::path_key_with;
use crate::app::file_extension::has_extension;
use crate::app::parent_reference_disk::{ParentDisk, ParentDiskOutcomes};
use crate::app::path_ops::{ReferencePlan, ReferenceRewrite};

/// Every reference in `sheets` that resolves to `old`, to become `new_name`
/// in the same folder, and the read-only sheets among their parents. Which
/// sheets could not be read is the caller's to add.
pub(crate) fn plan_references(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    fold: CaseFold,
    old: &Path,
    new_name: &str,
) -> ReferencePlan {
    let old_key = path_key_with(old, fold);
    let mut plan = ReferencePlan::default();
    for (parent, sheet) in sheets {
        if path_key_with(parent, fold) == old_key {
            continue;
        }
        let parent_dir = parent.parent().unwrap_or_else(|| Path::new(""));
        for child in &sheet.child_sheets {
            if path_key_with(&parent_dir.join(&child.filename), fold) != old_key {
                continue;
            }
            plan.rewrites.push(ReferenceRewrite {
                parent: parent.clone(),
                from: child.filename.clone(),
                to: with_new_leaf(&child.filename, new_name),
            });
            if sheet.is_read_only() && !plan.read_only_parents.contains(parent) {
                plan.read_only_parents.push(parent.clone());
            }
        }
    }
    // Sort first so the dedupe is a single pass and the result order
    // does not depend on the hierarchy walk.
    plan.rewrites.sort();
    plan.rewrites.dedup();
    plan.read_only_parents.sort();
    plan
}

impl DocumentState {
    /// The rewrites of a Save As whose parent follows, being open or written
    /// on disk, and those whose parent stays behind.
    pub(crate) fn split_save_as_rewrites(
        &self,
        rewrites: Vec<ReferenceRewrite>,
        disk: &ParentDiskOutcomes,
    ) -> (Vec<ReferenceRewrite>, Vec<ReferenceRewrite>) {
        rewrites.into_iter().partition(|rewrite| {
            let on_disk = disk.get(&rewrite.parent);
            on_disk.is_some_and(ParentDisk::is_written)
                || self.engines.contains_key(&rewrite.parent)
        })
    }

    /// The saved file of `parent` names the new sheet and memory does not: an
    /// open parent then has something to save. `true` when it is open.
    pub(crate) fn note_parent_ahead_on_disk(&mut self, parent: &Path) -> bool {
        let is_open = self.engines.contains_key(parent);
        if is_open {
            self.mark_document_dirty(parent);
        }
        is_open
    }

    /// Is an open of `path` still reading it? Compared case-folded whatever
    /// the volume does: a spelling that differs only in case can only make
    /// this refuse more, never miss an open of the same file.
    fn is_open_in_flight(&self, path: &Path) -> bool {
        let key = |path: &Path| path_key_with(path, CaseFold::from_probe(true));
        let wanted = key(path);
        self.pending_opens.paths().any(|open| key(open) == wanted)
    }

    /// The saved parents scanned for references to the sheet `from`: those
    /// `plan` rewrites and every page of project `owner`, since a symbol
    /// deleted but not yet saved still names the file on disk. One another
    /// move or delete holds, whose open still reads the old bytes, or that
    /// `is_held` holds follows in memory instead. `is_held` is asked last.
    pub(crate) fn parents_to_scan(
        &self,
        owner: Option<ProjectId>,
        plan: &ReferencePlan,
        from: &Path,
        is_held: impl Fn(&Path) -> bool,
    ) -> Vec<PathBuf> {
        let is_sheet = |path: &Path| has_extension(path, "snxsch");
        // Only a sheet can be placed by a sheet symbol.
        if !is_sheet(from) {
            return Vec::new();
        }
        let mut parents: Vec<PathBuf> = plan.rewrites.iter().map(|r| r.parent.clone()).collect();
        if let Some(project) = owner.and_then(|id| self.project_by_id(id)) {
            let fold = project.case_fold;
            let pages = project.data.sheets.iter();
            parents.extend(
                pages
                    .map(|sheet| project.dir().join(&sheet.filename))
                    .filter(|page| is_sheet(page))
                    .filter(|page| path_key_with(page, fold) != path_key_with(from, fold)),
            );
        }
        parents.sort();
        parents.dedup();
        parents.retain(|parent| {
            self.pending_path_ops.blocking_start(parent).is_none()
                && !self.is_open_in_flight(parent)
        });
        parents.retain(|parent| !is_held(parent));
        parents
    }

    /// The parents `plan` rewrites that are not open: the worker reads them,
    /// so that its end never touches the disk.
    pub(crate) fn unopened_parents(&self, plan: &ReferencePlan) -> Vec<PathBuf> {
        let mut parents: Vec<PathBuf> = (plan.rewrites.iter())
            .map(|rewrite| rewrite.parent.clone())
            .filter(|parent| !self.engines.contains_key(parent))
            .collect();
        parents.sort();
        parents.dedup();
        parents
    }

    /// How `parent` follows a rewrite of its reference, `on_disk` when its
    /// saved file took it. An open of it that started before the rename read
    /// the old bytes and would install them as clean: refused.
    pub(crate) fn parent_follows(
        &self,
        parent: &Path,
        on_disk: bool,
    ) -> Result<ParentFollows, String> {
        if self.engines.contains_key(parent) {
            return Ok(ParentFollows::Open);
        }
        if self.is_open_in_flight(parent) {
            return Err("is still opening, so its reference was not updated".to_owned());
        }
        Ok(if on_disk {
            ParentFollows::SavedOnly
        } else {
            ParentFollows::Loaded
        })
    }

    /// The open `parent` names the new file now. When its saved one does too
    /// (`on_disk`) and it had nothing else unsaved, it is what is saved; any
    /// other has something to save.
    pub(crate) fn note_parent_followed(&mut self, parent: &Path, was_dirty: bool, on_disk: bool) {
        if on_disk && !was_dirty {
            self.mark_document_clean(parent);
        } else {
            self.mark_document_dirty(parent);
        }
    }
}

/// How a parent sheet follows the new name of a sheet it places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParentFollows {
    /// It is open: its engine is edited.
    Open,
    /// It is loaded for the edit.
    Loaded,
    /// Its saved file names it already, and nothing in memory has to.
    SavedOnly,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};
    use crate::app::path_ops::PathOpKind;

    #[test]
    fn a_reference_is_planned_once_by_the_file_it_resolves_to() {
        let mut read_only = sheet_with_net("R1", "N", &["../a.snxsch", "a.snxsch"]);
        read_only.unknown.newer_minor_source = Some("snxsch/1.99".into());
        let sheets = HashMap::from([
            (
                PathBuf::from("/w/top.snxsch"),
                sheet_with_net("R1", "N", &["a.snxsch", "a.snxsch", "b.snxsch"]),
            ),
            (PathBuf::from("/w/sub/x.snxsch"), read_only),
            (
                PathBuf::from("/w/a.snxsch"),
                sheet_with_net("R1", "N", &["a.snxsch"]),
            ),
        ]);

        let fold = CaseFold::from_probe(false);
        let plan = plan_references(&sheets, fold, Path::new("/w/sub/a.snxsch"), "c.snxsch");

        let rewrite = |parent: &str, from: &str, to: &str| ReferenceRewrite {
            parent: PathBuf::from(parent),
            from: from.to_string(),
            to: to.to_string(),
        };
        let expected = [rewrite("/w/sub/x.snxsch", "a.snxsch", "c.snxsch")];
        assert_eq!(plan.rewrites, expected);
        assert_eq!(plan.read_only_parents, [PathBuf::from("/w/sub/x.snxsch")]);

        let plan = plan_references(&sheets, fold, Path::new("/w/a.snxsch"), "c.snxsch");
        let top = rewrite("/w/top.snxsch", "a.snxsch", "c.snxsch");
        assert!(plan.rewrites.contains(&top), "{plan:?}");
        let of_top = plan.rewrites.iter().filter(|r| r.parent == top.parent);
        assert_eq!(of_top.count(), 1);
    }

    #[test]
    fn only_an_open_parent_ahead_on_disk_is_unsaved() {
        let mut docs = app_workspace("/w/foo", &["top.snxsch"]).document_state;
        let (open, closed) = ("/w/foo/top.snxsch", "/w/foo/b.snxsch");
        open_with(&mut docs, Path::new(open), sheet_with_net("R1", "N", &[]));
        assert!(!docs.note_parent_ahead_on_disk(Path::new(closed)));
        assert!(!docs.has_dirty_documents());
        assert!(docs.note_parent_ahead_on_disk(Path::new(open)));
        assert!(docs.is_document_dirty(Path::new(open)));
    }

    fn plan_of(parents: &[&str]) -> ReferencePlan {
        let rewrite = |parent: &&str| ReferenceRewrite {
            parent: PathBuf::from(*parent),
            from: "a.snxsch".into(),
            to: "b.snxsch".into(),
        };
        ReferencePlan {
            rewrites: parents.iter().map(rewrite).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_parent_in_use_is_not_scanned_on_disk() {
        let pages = [
            "a.snxsch",
            "top.snxsch",
            "moving.snxsch",
            "opening.snxsch",
            "held.snxsch",
        ];
        let mut docs = app_workspace("/w/foo", &pages).document_state;
        let (id, fold) = (docs.projects[0].id, docs.projects[0].case_fold);
        let (moving, opening) = ("/w/foo/moving.snxsch", "/w/foo/opening.snxsch");
        docs.pending_path_ops
            .begin(PathOpKind::Delete, vec![moving.into()], fold);
        docs.pending_opens.begin(opening.into());
        let plan = plan_of(&["/w/foo/top.snxsch", "/w/foo/sub/x.snxsch"]);
        let is_held = |path: &Path| path.ends_with("held.snxsch");

        let from = Path::new("/w/foo/a.snxsch");
        let scanned = docs.parents_to_scan(Some(id), &plan, from, is_held);
        let expected = ["/w/foo/sub/x.snxsch", "/w/foo/top.snxsch"];
        assert_eq!(scanned, expected.map(PathBuf::from));

        let board = Path::new("/w/foo/a.snxpcb");
        assert!(
            docs.parents_to_scan(Some(id), &plan, board, is_held)
                .is_empty()
        );
    }

    #[test]
    fn a_closed_parent_is_loaded_only_when_its_saved_file_did_not_follow() {
        let mut docs = app_workspace("/w/foo", &["top.snxsch"]).document_state;
        let (open, closed) = ("/w/foo/top.snxsch", "/w/foo/b.snxsch");
        open_with(&mut docs, Path::new(open), sheet_with_net("R1", "N", &[]));
        let plan = plan_of(&[closed, open, closed]);
        assert_eq!(docs.unopened_parents(&plan), [PathBuf::from(closed)]);

        for on_disk in [false, true] {
            let follows = docs.parent_follows(Path::new(open), on_disk);
            assert_eq!(follows, Ok(ParentFollows::Open));
        }
        let closed = Path::new(closed);
        assert_eq!(
            docs.parent_follows(closed, false),
            Ok(ParentFollows::Loaded)
        );
        assert_eq!(
            docs.parent_follows(closed, true),
            Ok(ParentFollows::SavedOnly)
        );
        docs.pending_opens.begin(PathBuf::from("/w/foo/B.snxsch"));
        assert!(docs.parent_follows(closed, true).is_err());
    }

    #[test]
    fn a_followed_parent_is_saved_only_with_no_other_edit_and_its_file_written() {
        let mut docs = app_workspace("/w/foo", &["top.snxsch"]).document_state;
        let top = Path::new("/w/foo/top.snxsch");
        open_with(&mut docs, top, sheet_with_net("R1", "N", &[]));
        for (was_dirty, on_disk) in [(false, true), (true, true), (false, false), (true, false)] {
            docs.note_parent_followed(top, was_dirty, on_disk);
            let is_saved = on_disk && !was_dirty;
            assert_eq!(docs.is_document_dirty(top), !is_saved);
        }
    }
}
