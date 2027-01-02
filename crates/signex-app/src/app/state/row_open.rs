//! What opening a component row does (ADR-0006), as core operations of
//! [`DocumentState`]: show the tab that holds it, take its edit lock on a
//! library server first, or read it at once. What the library says comes in
//! as an answer. A broken symbol or footprint link of the row holds the open
//! before this is asked; that is the library's rule. The shell's side is
//! `dispatch/library/browser/mod.rs` and `row_locks.rs`.

use super::DocumentState;
use crate::app::{ComponentEditorTab, TabInfo, TabKind};
use crate::library::state::EditorAddress;

/// What is known of the library of a row to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowLibrary {
    NotOpen,
    /// It answers over the network, and its rows have edit locks.
    OnServer,
    Local,
}

/// What opening a component row does.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RowOpen {
    /// The tab at this place holds it.
    ShowTab(usize),
    LibraryNotOpen,
    /// Its lock is taken and it is read off the update thread; once both are
    /// back, [`DocumentState::is_row_still_to_open`] is asked.
    LockAndRead,
    Read,
}

impl DocumentState {
    /// What opening the row at `address` does: its tab comes before anything
    /// the library says.
    pub(crate) fn plan_row_open(&self, address: &EditorAddress, library: RowLibrary) -> RowOpen {
        if let Some(tab) = self.tab_holding(&address.synthetic_tab_path()) {
            return RowOpen::ShowTab(tab);
        }
        match library {
            RowLibrary::NotOpen => RowOpen::LibraryNotOpen,
            RowLibrary::OnServer => RowOpen::LockAndRead,
            RowLibrary::Local => RowOpen::Read,
        }
    }

    /// Whether the row read at `address` still gets a tab. Not when its
    /// library closed, or its tab opened some other way, while the lock was
    /// being taken; the lock is then given up.
    pub(crate) fn is_row_still_to_open(
        &self,
        address: &EditorAddress,
        is_library_open: bool,
    ) -> bool {
        is_library_open && self.tab_holding(&address.synthetic_tab_path()).is_none()
    }

    /// Give the row at `address`, whose draft is held, a new active tab.
    pub(crate) fn attach_row_tab(&mut self, address: &EditorAddress, title: String) {
        let path = address.synthetic_tab_path();
        let project_id = self.project_for_path(&path).map(|project| project.id);
        self.tabs.push(TabInfo {
            title,
            path,
            project_id,
            kind: TabKind::ComponentEditor(ComponentEditorTab {
                library_path: address.library_path.clone(),
                table: address.table.clone(),
                row_id: address.row_id,
            }),
        });
        self.active_tab = self.tabs.len() - 1;
        self.active_path = None;
    }
}

#[cfg(test)]
mod tests {
    use signex_library::RowId;

    use super::*;
    use crate::app::Signex;

    const ANY: [RowLibrary; 3] = [RowLibrary::NotOpen, RowLibrary::OnServer, RowLibrary::Local];

    fn docs() -> DocumentState {
        Signex::new().0.document_state
    }

    fn row(id: u128) -> EditorAddress {
        let id = RowId::from_uuid(uuid::Uuid::from_u128(id));
        EditorAddress::new("/w/lib.snxlib".into(), "Resistors".into(), id)
    }

    #[test]
    fn a_row_opens_as_its_library_says() {
        let docs = docs();
        let plans = ANY.map(|library| docs.plan_row_open(&row(1), library));
        let want = [RowOpen::LibraryNotOpen, RowOpen::LockAndRead, RowOpen::Read];
        assert_eq!(plans, want);
    }

    /// Also when the library closed meanwhile: an unsaved row keeps its tab.
    #[test]
    fn the_tab_of_a_row_is_shown_whatever_its_library_says() {
        let mut docs = docs();
        docs.active_path = Some("/w/a.snxsch".into());
        docs.attach_row_tab(&row(1), "R-1".into());
        docs.attach_row_tab(&row(2), "R-2".into());
        let (shown, held) = (docs.active_tab, docs.active_tab - 1);
        assert_eq!(docs.tabs[shown].title, "R-2");
        assert_eq!(docs.active_path, None, "no sheet is in view");

        for library in ANY {
            let plan = docs.plan_row_open(&row(1), library);
            assert_eq!(plan, RowOpen::ShowTab(held));
            let plan = docs.plan_row_open(&row(2), library);
            assert_eq!(plan, RowOpen::ShowTab(shown));
        }
        assert_eq!(
            docs.plan_row_open(&row(3), RowLibrary::Local),
            RowOpen::Read
        );
    }

    #[test]
    fn a_row_read_late_opens_only_if_its_library_is_open_and_its_tab_is_not() {
        let mut docs = docs();
        assert!(docs.is_row_still_to_open(&row(1), true));
        assert!(!docs.is_row_still_to_open(&row(1), false), "it closed");
        docs.attach_row_tab(&row(1), "R-1".into());
        assert!(!docs.is_row_still_to_open(&row(1), true), "it has a tab");
        assert!(docs.is_row_still_to_open(&row(2), true), "another row");
    }
}
