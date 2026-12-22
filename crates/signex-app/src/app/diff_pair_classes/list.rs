//! `list_diff_pairs` (#2952): every differential pair of a project's sheets,
//! found by a directive or by name, with its class and where it was found,
//! so the pairs can be checked before Update PCB. A read-only query; the
//! list is `signex_net::listed_pairs`. A sheet that is not open is read from
//! disk off the UI thread, as the other project reads do (#4112), and a sheet
//! that could not be read is named in `unread_sheets` with why
//! (`app::unread_sheets`, #4122). Answer shape: `docs/CLI.md`, "Differential
//! pairs".

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::Translatable;
use signex_net::{ListedPair, PairFoundBy};
use signex_types::diff_pair_class::DiffPairClass;
use signex_types::schematic::SchematicSheet;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::project_sheets::{
    OpenSheets, ProjectSheetSet, assemble_project_sheets_guarded_from, open_sheets_snapshot_of,
    project_pages, project_root_sheet_path,
};
use crate::app::state::ProjectId;
use crate::app::state::scope::{CaseFold, path_key_with};
use crate::app::unread_sheets::{UnreadSheet, unread_sheets_with_reasons};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

impl Signex {
    /// `list_diff_pairs document=..`: the pairs of the project `document`
    /// is (or belongs to), answered once its sheets that are not open have
    /// been read; refused at once when `document` names no open project.
    pub(crate) fn list_diff_pairs(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> (CommandOutcome, Task<Message>) {
        let job = match list_job(self, args) {
            Ok(job) => job,
            Err(why) => {
                let reason = not_listed(why);
                return (CommandOutcome::Disabled { reason }, Task::none());
            }
        };
        let target = job.project.clone();
        self.answer_off_thread(command, args, target, not_listed, move || Ok(job.run()))
    }

    /// The open sheets of project `id`, by file name, in file-name order.
    pub(super) fn project_open_sheets(&self, id: ProjectId) -> Vec<(String, &SchematicSheet)> {
        let mut sheets: Vec<(String, &SchematicSheet)> = self
            .document_state
            .engines
            .iter()
            .filter(|(path, _)| {
                self.document_state
                    .document_project(path)
                    .is_some_and(|p| p.id == id)
            })
            .map(|(path, engine)| (file_name(path), engine.document()))
            .collect();
        sheets.sort_by(|a, b| a.0.cmp(&b.0));
        sheets
    }
}

/// A `list_diff_pairs` refusal, the reason under the command's own line.
fn not_listed(why: String) -> Translatable {
    Translatable::new(signex_i18n::ids::DIALOG_DPC_LIST_REFUSED).arg("why", why)
}

/// Everything the listing needs, captured from memory so the sheets that are
/// not open can be read off the UI thread.
struct ListJob {
    /// The project's open sheets (owned, declared or the root), with their
    /// unsaved edits.
    open: OpenSheets,
    /// The open sheets the project owns, listed even where no walk reaches
    /// them.
    owned: Vec<PathBuf>,
    pages: Vec<PathBuf>,
    root: Option<PathBuf>,
    fold: CaseFold,
    /// The folder a sheet that is not open must be read from, in a headless
    /// run or for a command client.
    confine: Option<PathBuf>,
    classes: Vec<DiffPairClass>,
    project: PathBuf,
}

fn list_job(app: &mut Signex, args: &CommandArgs) -> Result<ListJob, String> {
    let id = app.rules_project_named(args)?;
    let confined = app.is_confined();
    let docs = &app.document_state;
    let project = docs
        .project_by_id(id)
        .ok_or("the project is no longer open")?;
    let owned: Vec<PathBuf> = (docs.engines.keys())
        .filter(|path| docs.document_project(path).is_some_and(|p| p.id == id))
        .cloned()
        .collect();
    let pages = project_pages(Some(project));
    let root = project_root_sheet_path(project);
    // Only the project's own sheets are cloned off the UI thread.
    let held: Vec<PathBuf> = (owned.iter().chain(&pages).chain(&root)).cloned().collect();
    Ok(ListJob {
        open: open_sheets_snapshot_of(docs, &held),
        owned,
        pages,
        root,
        fold: crate::app::state::project_case::fold_of(Some(project)),
        confine: confined.then(|| project.dir().to_path_buf()),
        classes: project.data.schematic_design.diff_pair_classes.clone(),
        project: project.path.clone(),
    })
}

impl ListJob {
    /// Read the project's sheets and list their pairs. Blocking.
    fn run(self) -> Value {
        let declared: Vec<PathBuf> = self.pages.iter().chain(&self.root).cloned().collect();
        let Some(root) = self.root.clone().or_else(|| self.pages.first().cloned()) else {
            return answer(&self.project, &[], &[]);
        };
        let confine = self.confine.as_deref();
        let open = crate::app::document_ids::open_sheets_inside(&self.open, confine);
        // A sheet that is not open is read only inside the project folder,
        // as the power tree's job reads it.
        let guard = |path: &Path| {
            confine.map_or(Ok(()), |dir| {
                crate::app::document_ids::confined_read(dir, path)
                    .map_err(|why| format!("is not read: {why}"))
            })
        };
        let set =
            assemble_project_sheets_guarded_from(&open, &self.pages, &root, self.fold, &guard);
        let sheets = self.named_sheets(&set, &open);
        let pairs = signex_net::listed_pairs(&sheets, &self.classes);
        let unread = unread_sheets_with_reasons(&set, &declared);
        answer(&self.project, &pairs, &unread)
    }

    /// The sheets `set` read, and the project's open sheets in `open` it did
    /// not reach, by file name, in file-name order. `open` is the confined
    /// view, so a held sheet outside the project folder is not taken (#3080).
    fn named_sheets<'a>(
        &'a self,
        set: &'a ProjectSheetSet,
        open: &'a OpenSheets,
    ) -> Vec<(String, &'a SchematicSheet)> {
        let read: HashSet<String> = (set.sheets.keys())
            .map(|path| path_key_with(path, self.fold))
            .collect();
        let unreached = (self.owned.iter())
            .filter(|path| !read.contains(&path_key_with(path, self.fold)))
            .filter_map(|path| Some((path, open.get(path)?)));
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

#[cfg(test)]
#[path = "list_tests.rs"]
mod tests;
