//! The sheets of a project as one set, made of what a query took
//! (`SheetReads::taken`), and which of them were not read. A query that lists
//! names the unread ones beside its answer; one whose result would be wrong
//! without a sheet is refused ([`TakenSet::whole`]; `docs/DECISIONS.md`,
//! 2026-12-30, a query that needs a closed sheet, point 4).

use std::path::{Path, PathBuf};

use signex_i18n_ids::{Translatable, ids};
use signex_types::path_key::CaseFold;
use signex_types::schematic::SchematicSheet;

use super::sheets::{TakenSheet, TakenSheets, references_of};
use super::{SheetReads, StartPage};
use crate::app::core::project::paths::{path_key_with, project_pages, project_root_sheet_path};
use crate::app::core::unreadable_cause::UnreadableCause;
use crate::app::project_sheets::{ProjectSheetSet, assemble_loaded_sheets};
use crate::app::state::queries::QueryRefusal;
use crate::app::state::variant_parts::WholeReadError;
use crate::app::state::{DocumentState, LoadedProject, SheetUnreadable};
use crate::app::unread_sheets::{
    UnreadReason, UnreadSheet, sheets_a_whole_result_lacks, unread_sheets_noted,
};

/// The sheets a query took of a project, with what makes a set of them.
pub(super) struct TakenSet {
    sheets: TakenSheets,
    /// The pages and the root sheet the project declares.
    pages: Vec<PathBuf>,
    declared_root: Option<PathBuf>,
    start: Option<StartPage>,
    fold: CaseFold,
}

impl TakenSet {
    pub(super) fn of(docs: &DocumentState, project: &LoadedProject, reads: &SheetReads) -> Self {
        Self {
            sheets: reads.taken(docs, project),
            pages: project_pages(Some(project)),
            declared_root: project_root_sheet_path(project),
            start: StartPage::of(project),
            fold: reads.fold(),
        }
    }

    pub(super) fn key(&self, path: &Path) -> String {
        path_key_with(path, self.fold)
    }

    pub(super) fn sheet(&self, path: &Path) -> Option<&TakenSheet> {
        self.sheets.get(&self.key(path))
    }

    /// The sheet the set is walked from.
    pub(super) fn start(&self) -> Option<&StartPage> {
        self.start.as_ref()
    }

    /// Whether the sheet at `path` was read without its symbol bodies.
    pub(super) fn is_without_bodies(&self, path: &Path) -> bool {
        matches!(self.sheet(path), Some(TakenSheet::WithoutBodies(..)))
    }

    /// The set, walked from the project's first sheet and its pages; `None`
    /// when the project has neither.
    pub(super) fn assembled(&self) -> Option<ProjectSheetSet> {
        let start = self.start.as_ref()?;
        let load = |path: &Path| match self.sheet(path) {
            Some(TakenSheet::Whole(sheet)) => Ok(Some((**sheet).clone())),
            Some(TakenSheet::WithoutBodies(sheet, _)) => Ok(Some(references_of(sheet))),
            Some(TakenSheet::Unread(UnreadReason::Missing)) => Ok(None),
            // `unread` takes the reason itself from the landed read.
            Some(TakenSheet::Unread(reason)) => Err(SheetUnreadable::new(
                UnreadableCause::ReadFailed,
                reason.as_str(),
            )),
            // Only a read says that a file is not there.
            None => Err(SheetUnreadable::new(
                UnreadableCause::ReadFailed,
                "was not read",
            )),
        };
        let set = assemble_loaded_sheets(&load, &self.pages, &start.path, self.fold);
        Some(set)
    }

    /// The set for an edit of a variant's parts, and the sheets in it whose
    /// parts it is without: one that waits for its symbol bodies, open or
    /// not, counts as not read, as for a query. Why a sheet was not read
    /// follows its name in a sentence.
    pub(super) fn for_parts(&self) -> Option<(ProjectSheetSet, Vec<WholeReadError>)> {
        let start = self.start.as_ref()?;
        let not_read = |why: String| format!("was not read ({why})");
        let unread = |reason: UnreadReason| {
            let why = not_read(reason.in_words());
            Err(SheetUnreadable::new(UnreadableCause::ReadFailed, why))
        };
        let load = |path: &Path| {
            if let Some((sheet, _)) = self.without_bodies(path) {
                return Ok(Some(references_of(sheet)));
            }
            match self.sheet(path) {
                Some(TakenSheet::Whole(sheet)) => Ok(Some((**sheet).clone())),
                Some(TakenSheet::Unread(UnreadReason::Missing)) => Ok(None),
                Some(TakenSheet::Unread(reason)) => unread(*reason),
                Some(TakenSheet::WithoutBodies(..)) | None => unread(UnreadReason::ReadFailed),
            }
        };
        let set = assemble_loaded_sheets(&load, &self.pages, &start.path, self.fold);
        let mut without: Vec<UnreadSheet> = (set.sheets.keys())
            .filter_map(|path| self.without_bodies(path))
            .map(|(_, sheet)| sheet)
            .collect();
        without.sort_by(|a, b| a.path.cmp(&b.path));
        let without = (without.into_iter())
            .map(|sheet| WholeReadError::SheetUnreadable {
                why: not_read(sheet.why_in_words()),
                path: sheet.path,
            })
            .collect();
        Some((set, without))
    }

    /// The sheet at `path` when it waits for its symbol bodies, with what
    /// says so.
    fn without_bodies(&self, path: &Path) -> Option<(&SchematicSheet, UnreadSheet)> {
        match self.sheet(path)? {
            TakenSheet::Whole(sheet) if sheet.unknown.bodies_pending => {
                Some((&**sheet, UnreadSheet::without_bodies(path, None)))
            }
            TakenSheet::WithoutBodies(sheet, file) => {
                Some((&**sheet, UnreadSheet::without_bodies(path, file.clone())))
            }
            TakenSheet::Whole(_) | TakenSheet::Unread(_) => None,
        }
    }

    /// The sheets of `set` that were not read, by path, each with the reason
    /// its read gave; also one read without its symbol bodies.
    pub(super) fn unread(&self, set: &ProjectSheetSet) -> Vec<UnreadSheet> {
        unread_sheets_noted(set, &self.declared(), &|path| self.noted(path))
    }

    /// The set with every sheet in it, or the refusal that names each one
    /// that was not read.
    pub(super) fn whole(&self) -> Result<ProjectSheetSet, QueryRefusal> {
        let set = self.assembled().ok_or_else(no_sheet_listed)?;
        refuse_over(&sheets_a_whole_result_lacks(
            &set,
            &self.declared(),
            &|path| self.noted(path),
        ))?;
        Ok(set)
    }

    fn declared(&self) -> Vec<PathBuf> {
        (self.pages.iter())
            .chain(&self.declared_root)
            .cloned()
            .collect()
    }

    /// What the read of the sheet at `path` came to, when it is not whole.
    fn noted(&self, path: &Path) -> Option<UnreadSheet> {
        match self.sheet(path)? {
            TakenSheet::Whole(_) => None,
            TakenSheet::WithoutBodies(_, file) => {
                Some(UnreadSheet::without_bodies(path, file.clone()))
            }
            TakenSheet::Unread(reason) => Some(UnreadSheet::new(path, *reason)),
        }
    }
}

/// The refusal of a whole-project query in a project that has neither a page
/// nor a root sheet.
pub(crate) fn no_sheet_listed() -> QueryRefusal {
    QueryRefusal::Text("the project lists no sheet".to_string())
}

/// Refused when a whole result lacks the sheets `unread`.
pub(crate) fn refuse_over(unread: &[UnreadSheet]) -> Result<(), QueryRefusal> {
    if unread.is_empty() {
        return Ok(());
    }
    Err(QueryRefusal::Named(sheets_unread(unread)))
}

/// The refusal of a query whose result needs the sheets `unread` too.
fn sheets_unread(unread: &[UnreadSheet]) -> Translatable {
    let named: Vec<String> = unread.iter().map(UnreadSheet::in_words).collect();
    Translatable::new(ids::COMMAND_NEEDS_READ_SHEETS_UNREAD).arg("sheets", named.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::handlers::menu::export::tests::app_workspace;

    /// A sheet no read landed for is not read; nothing says it is missing.
    #[test]
    fn a_sheet_no_read_landed_for_is_not_called_missing() {
        let app = app_workspace("/w", &["a.snxsch", "b.snxsch"]);
        let docs = &app.document_state;
        let project = &docs.projects[0];
        let set = TakenSet::of(docs, project, &SheetReads::new(CaseFold::default()));
        let assembled = set.assembled().expect("the project has pages");

        let unread: Vec<_> = (set.unread(&assembled).into_iter())
            .map(|sheet| sheet.reason)
            .collect();

        assert_eq!(unread, [UnreadReason::ReadFailed; 2]);
    }
}
