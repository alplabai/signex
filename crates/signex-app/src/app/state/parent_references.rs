//! Which sheets place a renamed or re-saved sheet, and which of them follow
//! it, as core operations. Reading the sheets, the lease answers and what
//! Messages says are the shell's (`sheet_references.rs`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;

use super::library_entry::with_new_leaf;
use super::{CaseFold, DocumentState};
use crate::app::core::project::paths::path_key_with;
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};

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
}
