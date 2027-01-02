//! `list_diff_pairs` (#2952): every differential pair of a project's sheets,
//! found by a directive or by name, with its class and where it was found,
//! so the pairs can be checked before Update PCB. The list is
//! `signex_net::listed_pairs`. A sheet that is not open is read first
//! (#4112), and one that could not be read is named in `unread_sheets` with
//! why (`app::unread_sheets`, #4122). Answer shape: `docs/CLI.md`,
//! "Differential pairs".

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n_ids::{Translatable, ids};
use signex_net::{ListedPair, PairFoundBy};
use signex_types::diff_pair_class::DiffPairClass;
use signex_types::schematic::SchematicSheet;

use super::sheet_set::TakenSet;
use super::sheets::{TakenSheet, owned_open_sheets};
use super::{AnswerJob, ProjectReads, ReadingQuery, SheetReads};
use crate::app::project_sheets::ProjectSheetSet;
use crate::app::state::queries::QueryRefusal;
use crate::app::state::queries::project_reads::named_project;
use crate::app::state::{DocumentState, LoadedProject};
use crate::app::unread_sheets::UnreadSheet;

/// `list_diff_pairs document=..`: the pairs of the project `document` is, or
/// belongs to.
pub(super) const LIST_DIFF_PAIRS: ReadingQuery = ReadingQuery {
    reads: ProjectReads::Sheets,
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
    sheets: TakenSet,
    /// The open sheets the project owns, listed even where no walk reaches
    /// them.
    owned: Vec<PathBuf>,
    classes: Vec<DiffPairClass>,
    project: PathBuf,
}

impl PairListing {
    fn of(docs: &DocumentState, project: &LoadedProject, reads: &SheetReads) -> Self {
        Self {
            sheets: TakenSet::of(docs, project, reads),
            owned: owned_open_sheets(docs, project),
            classes: project.data.schematic_design.diff_pair_classes.clone(),
            project: project.path.clone(),
        }
    }

    fn run(self) -> Value {
        let Some(set) = self.sheets.assembled() else {
            return answer(&self.project, &[], &[]);
        };
        let pairs = signex_net::listed_pairs(&self.named_sheets(&set), &self.classes);
        answer(&self.project, &pairs, &self.sheets.unread(&set))
    }

    /// The whole sheets `set` holds, and the project's open sheets it did not
    /// reach, by file name, in file-name order. One the caller may not take
    /// is not listed (#3080).
    fn named_sheets<'a>(&'a self, set: &'a ProjectSheetSet) -> Vec<(String, &'a SchematicSheet)> {
        let key = |path: &Path| self.sheets.key(path);
        let reached: HashSet<String> = set.sheets.keys().map(|path| key(path)).collect();
        let unreached = (self.owned.iter())
            .filter(|path| !reached.contains(&key(path)))
            .filter_map(|path| match self.sheets.sheet(path)? {
                TakenSheet::Whole(sheet) => Some((path, &**sheet)),
                TakenSheet::WithoutBodies(..) | TakenSheet::Unread(_) => None,
            });
        let mut sheets: Vec<(String, &SchematicSheet)> = (set.sheets.iter())
            .filter(|(path, _)| !self.sheets.is_without_bodies(path))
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
