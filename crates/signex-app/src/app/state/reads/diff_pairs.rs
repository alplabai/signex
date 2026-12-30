//! `list_diff_pairs` (#2952): every differential pair of a project's sheets,
//! found by a directive or by name, with its class and where it was found,
//! so the pairs can be checked before Update PCB. The list is
//! `signex_net::listed_pairs`. A sheet that is not open is read first
//! (#4112), and one that could not be read is named in `unread_sheets` with
//! why (`app::unread_sheets`, #4122). Answer shape: `docs/CLI.md`,
//! "Differential pairs".

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use signex_i18n_ids::{Translatable, ids};
use signex_net::{ListedPair, PairFoundBy};
use signex_types::diff_pair_class::DiffPairClass;
use signex_types::path_key::CaseFold;
use signex_types::schematic::SchematicSheet;

use super::sheets::{TakenSheets, first_sheet, owned_open_sheets};
use super::{AnswerJob, ReadingQuery, SheetReads};
use crate::app::core::project::paths::{path_key_with, project_pages, project_root_sheet_path};
use crate::app::core::unreadable_cause::UnreadableCause;
use crate::app::project_sheets::{ProjectSheetSet, assemble_loaded_sheets};
use crate::app::state::queries::QueryRefusal;
use crate::app::state::queries::project_reads::named_project;
use crate::app::state::{DocumentState, LoadedProject, SheetUnreadable};
use crate::app::unread_sheets::{UnreadReason, UnreadSheet, unread_sheets_with_reasons};

/// `list_diff_pairs document=..`: the pairs of the project `document` is, or
/// belongs to.
pub(super) const LIST_DIFF_PAIRS: ReadingQuery = ReadingQuery {
    project: |docs, call, operands| {
        named_project(docs, call, operands)
            .map(|project| project.id)
            .map_err(|why| {
                let line = Translatable::new(ids::DIALOG_DPC_LIST_REFUSED);
                QueryRefusal::Named(line.arg("why", why))
            })
    },
    wants: |docs, _call, _operands, project, reads| Ok(reads.wanted(docs, project)),
    answer: |docs, _call, _operands, project, reads| {
        let listing = PairListing::of(docs, project, reads);
        Ok(Box::new(move || Ok(listing.run().into())) as AnswerJob)
    },
};

/// Everything the listing needs, taken from memory and the landed reads.
struct PairListing {
    sheets: TakenSheets,
    /// The open sheets the project owns, listed even where no walk reaches
    /// them.
    owned: Vec<PathBuf>,
    pages: Vec<PathBuf>,
    declared_root: Option<PathBuf>,
    first: Option<PathBuf>,
    fold: CaseFold,
    classes: Vec<DiffPairClass>,
    project: PathBuf,
}

impl PairListing {
    fn of(docs: &DocumentState, project: &LoadedProject, reads: &SheetReads) -> Self {
        Self {
            sheets: reads.taken(docs, project),
            owned: owned_open_sheets(docs, project),
            pages: project_pages(Some(project)),
            declared_root: project_root_sheet_path(project),
            first: first_sheet(project),
            fold: reads.fold(),
            classes: project.data.schematic_design.diff_pair_classes.clone(),
            project: project.path.clone(),
        }
    }

    fn sheet(&self, path: &Path) -> Option<&Result<Arc<SchematicSheet>, UnreadReason>> {
        self.sheets.get(&path_key_with(path, self.fold))
    }

    fn run(self) -> Value {
        let Some(first) = &self.first else {
            return answer(&self.project, &[], &[]);
        };
        let load = |path: &Path| match self.sheet(path) {
            Some(Ok(sheet)) => Ok(Some((**sheet).clone())),
            Some(Err(UnreadReason::Missing)) | None => Ok(None),
            // The reason itself is taken from the landed read below.
            Some(Err(reason)) => Err(SheetUnreadable::new(
                UnreadableCause::ReadFailed,
                reason.as_str(),
            )),
        };
        let set = assemble_loaded_sheets(&load, &self.pages, first, self.fold);
        let pairs = signex_net::listed_pairs(&self.named_sheets(&set), &self.classes);
        answer(&self.project, &pairs, &self.unread(&set))
    }

    /// The sheets that were not read, each with the reason its read gave.
    fn unread(&self, set: &ProjectSheetSet) -> Vec<UnreadSheet> {
        let declared: Vec<PathBuf> = (self.pages.iter())
            .chain(&self.declared_root)
            .cloned()
            .collect();
        unread_sheets_with_reasons(set, &declared)
            .into_iter()
            .map(|sheet| match self.sheet(&sheet.path) {
                Some(Err(reason)) => UnreadSheet {
                    reason: *reason,
                    ..sheet
                },
                _ => sheet,
            })
            .collect()
    }

    /// The sheets `set` holds, and the project's open sheets it did not
    /// reach, by file name, in file-name order. One the caller may not take
    /// is not listed (#3080).
    fn named_sheets<'a>(&'a self, set: &'a ProjectSheetSet) -> Vec<(String, &'a SchematicSheet)> {
        let key = |path: &Path| path_key_with(path, self.fold);
        let reached: HashSet<String> = set.sheets.keys().map(|path| key(path)).collect();
        let unreached = (self.owned.iter())
            .filter(|path| !reached.contains(&key(path)))
            .filter_map(|path| Some((path, self.sheet(path)?.as_deref().ok()?)));
        let mut sheets: Vec<(String, &SchematicSheet)> = (set.sheets.iter())
            .chain(unreached)
            .map(|(path, sheet)| (file_name(path), sheet))
            .collect();
        sheets.sort_by(|a, b| a.0.cmp(&b.0));
        sheets
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn answer(project: &Path, pairs: &[ListedPair], unread: &[UnreadSheet]) -> Value {
    json!({
        "project": project.display().to_string(),
        "count": pairs.len(),
        "incomplete": !unread.is_empty(),
        "unread_sheets": unread.iter().map(UnreadSheet::to_json).collect::<Vec<_>>(),
        "pairs": pairs.iter().map(pair_json).collect::<Vec<_>>(),
    })
}

/// One pair of the answer. A missing half is `null`.
fn pair_json(pair: &ListedPair) -> Value {
    let (found_by, directive) = match pair.found_by {
        PairFoundBy::Directive(uuid) => ("directive", Some(uuid.to_string())),
        PairFoundBy::Suffix => ("suffix", None),
    };
    json!({
        "name": pair.name,
        "positive": pair.positive,
        "negative": pair.negative,
        "class": pair.class,
        "found_by": found_by,
        "directive": directive,
        "sheet": pair.sheet,
    })
}
