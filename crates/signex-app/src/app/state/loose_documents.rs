//! Which documents in no open project are the person's own, whose folders
//! stay bound for them (write-ledger.md, B7). Binding and releasing the
//! folders is `app/loose_binding.rs`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_io::OriginClass;

use super::DocumentState;

impl DocumentState {
    /// Those of `shown`, the documents on show, that become the person's in
    /// an update of `origin`: each in no open project and not noted yet. An
    /// agent's update makes none: what it opens is not the person's until
    /// they show it.
    pub(crate) fn newly_shown_loose(&self, origin: &OriginClass, shown: &[&Path]) -> Vec<PathBuf> {
        if *origin != OriginClass::Person {
            return Vec::new();
        }
        (shown.iter())
            .filter(|path| !self.person_loose_documents.contains(**path))
            .filter(|path| self.project_owning(path).is_none())
            .map(|path| path.to_path_buf())
            .collect()
    }

    /// The person's loose documents to forget: nothing holds them any more,
    /// or an open project owns them now. One being saved stays until its
    /// write ended, and one whose folder is still written into or read from
    /// until that ended. `undocked`: the documents windows of their own
    /// show; `copying_into`: the folder a Save Project As writes into.
    pub(crate) fn closed_loose_documents(
        &self,
        undocked: &HashSet<PathBuf>,
        copying_into: Option<&Path>,
    ) -> Vec<PathBuf> {
        (self.person_loose_documents.iter())
            .filter(|path| {
                let is_held = self.is_held_open(path, undocked)
                    || self.engines.contains_key(*path)
                    || self.holds_pcb(path)
                    || self.document_saves.waits_for_bind(path)
                    || self.document_saves.is_saving(path);
                let is_done = !is_held || self.project_owning(path).is_some();
                is_done && !self.is_folder_in_use_beside(path, copying_into)
            })
            .cloned()
            .collect()
    }

    /// Whether the folder `path` stands in is still written into (a New
    /// Project, or a Save Project As into `copying_into`), or a document
    /// below it is being read: that read may be admitted under the folder
    /// (the first sheet of a project just written there).
    fn is_folder_in_use_beside(&self, path: &Path, copying_into: Option<&Path>) -> bool {
        if self.new_project_writes.contains(path) {
            return true;
        }
        let Some(folder) = path.parent() else {
            return false;
        };
        copying_into == Some(folder) || self.pending_opens.find_under(folder).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::handlers::menu::export::tests::app_workspace;
    use crate::app::{TabInfo, TabKind};

    const LOOSE: &str = "/w/loose/a.snxsch";

    /// A project at `/w/foo` is open; the person's own sheet [`LOOSE`] is
    /// noted, and nothing holds it.
    fn with_loose_sheet() -> DocumentState {
        let mut docs = app_workspace("/w/foo", &[]).document_state;
        docs.want_loose_document(Path::new(LOOSE));
        docs
    }

    fn closed(docs: &DocumentState) -> Vec<PathBuf> {
        docs.closed_loose_documents(&HashSet::new(), None)
    }

    #[test]
    fn a_sheet_the_person_sees_outside_every_project_becomes_theirs() {
        let mut docs = app_workspace("/w/foo", &["main.snxsch"]).document_state;
        let loose = Path::new(LOOSE);
        let shown = [loose, Path::new("/w/foo/main.snxsch")];

        let person = docs.newly_shown_loose(&OriginClass::Person, &shown);
        assert_eq!(person, [loose.to_path_buf()]);
        let agent = docs.newly_shown_loose(&OriginClass::Agent, &shown);
        assert!(agent.is_empty(), "an agent shows nothing to the person");

        docs.note_loose_documents(person);
        let again = docs.newly_shown_loose(&OriginClass::Person, &shown);
        assert!(again.is_empty(), "noted already");
    }

    #[test]
    fn a_loose_sheet_is_kept_while_a_tab_a_window_or_a_save_holds_it() {
        let mut docs = with_loose_sheet();
        let path = PathBuf::from(LOOSE);
        assert_eq!(
            closed(&docs),
            std::slice::from_ref(&path),
            "nothing holds it"
        );

        let undocked = HashSet::from([path.clone()]);
        let held = docs.closed_loose_documents(&undocked, None);
        assert!(held.is_empty(), "a window of its own");

        let _writing = docs.document_saves.begin(path.clone(), Vec::new());
        assert!(closed(&docs).is_empty(), "its write has not landed");
        docs.document_saves.finish(&path);

        docs.tabs.push(TabInfo {
            title: "a".into(),
            path,
            project_id: None,
            kind: TabKind::Schematic,
        });
        assert!(closed(&docs).is_empty(), "a tab");
    }

    #[test]
    fn a_loose_sheet_a_project_owns_now_is_forgotten_though_it_is_open() {
        let mut docs = app_workspace("/w/foo", &["main.snxsch"]).document_state;
        let path = PathBuf::from("/w/foo/main.snxsch");
        docs.want_loose_document(&path);
        let undocked = HashSet::from([path.clone()]);
        assert_eq!(docs.closed_loose_documents(&undocked, None), [path]);
    }

    #[test]
    fn a_closed_loose_sheet_keeps_its_folder_until_work_beside_it_ends() {
        let mut docs = with_loose_sheet();
        let into = |docs: &DocumentState, folder: &str| {
            docs.closed_loose_documents(&HashSet::new(), Some(Path::new(folder)))
        };
        assert!(into(&docs, "/w/loose").is_empty(), "a project copy");
        assert_eq!(into(&docs, "/w/other"), [PathBuf::from(LOOSE)]);

        docs.new_project_writes.insert(PathBuf::from(LOOSE));
        assert!(closed(&docs).is_empty(), "a New Project");
        docs.new_project_writes.clear();
        assert_eq!(closed(&docs), [PathBuf::from(LOOSE)]);

        docs.pending_opens
            .insert(PathBuf::from("/w/loose/new/b.snxsch"));
        assert!(closed(&docs).is_empty(), "a read below the folder");
    }
}
