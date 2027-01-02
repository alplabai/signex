//! Whose project a numbering run and its preview follow, and the read of its
//! sheets. A sheet no open project is known to hold may still be placed by a
//! closed page of the project whose folder it is in; the read then decides
//! (`docs/architecture/path-ops.md`, "Whose project").

use std::path::{Path, PathBuf};

use crate::app::Signex;
use crate::app::project_sheets::{self, ProjectSheetPlan, ProjectSheetSet};
use crate::app::sheet_in_view::last_active_project;
use crate::app::state::scope::{CaseFold, path_key_with};
use crate::app::state::{DocumentState, LoadedProject, ProjectId};

/// The project of the document in view, which a command that names no sheet
/// stands for; with no document in view the active project.
pub(crate) fn project_in_view(app: &Signex) -> Option<&LoadedProject> {
    match app.sheet_in_view() {
        Some(sheet) => app.document_state.open_document_project(sheet),
        None => last_active_project(app),
    }
}

/// [`project_in_view`] for the Annotate dialog: also the project its preview
/// found to hold the sheet in view when it read the sheets.
pub(crate) fn dialog_project(app: &Signex) -> Option<&LoadedProject> {
    project_in_view(app).or_else(|| {
        let found = app
            .ui_state
            .annotate_preview
            .found_project(app.sheet_in_view()?)?;
        app.document_state.project_by_id(found)
    })
}

/// An open project whose folder has the sheet, and which may hold it.
struct FolderProject {
    id: ProjectId,
    name: String,
    plan: ProjectSheetPlan,
}

/// What a worker reads to number one sheet's project.
pub(super) struct NumberingPlan {
    sheet: PathBuf,
    /// The project known to hold the sheet, `None` for a loose sheet.
    known: Option<ProjectId>,
    /// The sheets of that project, else the sheet and what it places.
    own: ProjectSheetPlan,
    /// Asked first, in load order. Empty when the project is known.
    may_hold: Vec<FolderProject>,
}

/// The sheets a run numbers and the project it numbers them by.
pub(super) struct NumberedSheets {
    /// `None` for a loose sheet.
    pub project: Option<ProjectId>,
    pub set: ProjectSheetSet,
    /// The pages and the root sheet `set` was read from.
    pub declared: Vec<PathBuf>,
}

/// The pages of `plan` and its root sheet, the root last.
fn declared_in(plan: &ProjectSheetPlan) -> Vec<PathBuf> {
    let root = std::iter::once(plan.root().to_path_buf());
    plan.pages().iter().cloned().chain(root).collect()
}

/// The project known to hold `sheet`, and those that may, asked in order.
fn candidates<'a>(
    documents: &'a DocumentState,
    sheet: &Path,
) -> (Option<&'a LoadedProject>, Vec<&'a LoadedProject>) {
    let known = documents.open_document_project(sheet);
    (known, documents.projects_in_doubt(sheet))
}

/// The project a run on `sheet` reads first ([`NumberingPlan::of`]), and so
/// waits for; `None` for a loose sheet.
pub(super) fn numbered_project<'a>(
    documents: &'a DocumentState,
    sheet: &Path,
) -> Option<&'a LoadedProject> {
    let (known, may_hold) = candidates(documents, sheet);
    known.or_else(|| may_hold.into_iter().next())
}

impl NumberingPlan {
    pub(super) fn of(documents: &DocumentState, sheet: &Path) -> Self {
        let (known, may_hold) = candidates(documents, sheet);
        let may_hold = (may_hold.into_iter())
            .filter_map(|project| {
                // Never from `sheet` itself, which would then be in the set
                // whether the project holds it or not.
                let start = project_sheets::project_root_sheet_path(project).or_else(|| {
                    project_sheets::project_pages(Some(project))
                        .into_iter()
                        .next()
                })?;
                Some(FolderProject {
                    id: project.id,
                    name: project.data.name.clone(),
                    plan: project_sheets::plan_project_sheets_of(documents, Some(project), &start),
                })
            })
            .collect();
        Self {
            sheet: sheet.to_path_buf(),
            known: known.map(|project| project.id),
            own: project_sheets::plan_project_sheets_of(documents, known, sheet),
            may_hold,
        }
    }

    pub(super) fn known(&self) -> Option<ProjectId> {
        self.known
    }

    /// The root sheet as far as the project is known without a read.
    pub(super) fn root(&self) -> &Path {
        self.own.root()
    }

    /// Every sheet the read starts from, [`Self::root`] last.
    pub(super) fn known_sheets(&self) -> Vec<PathBuf> {
        let folder = self.may_hold.iter().map(|project| &project.plan);
        (folder.chain([&self.own])).flat_map(declared_in).collect()
    }

    pub(super) fn fold(&self) -> CaseFold {
        let folder = self.may_hold.first();
        folder.map_or(self.own.fold(), |project| project.plan.fold())
    }

    /// Read the sheets on a worker. `Err`: a sheet of the folder's project
    /// cannot be read, so it stays unknown whether the project holds this one.
    pub(super) fn read(&self) -> Result<NumberedSheets, String> {
        for folder in &self.may_hold {
            let set = folder.plan.assemble();
            if holds(&set, &self.sheet) {
                return Ok(NumberedSheets {
                    project: Some(folder.id),
                    set,
                    declared: declared_in(&folder.plan),
                });
            }
            if let Some((page, why)) = set.unreadable.first() {
                return Err(format!(
                    "it cannot be told whether {} is a sheet of the project '{}': {} {why}. \
                     Repair that sheet, or add this one to the project",
                    self.sheet.display(),
                    folder.name,
                    page.display()
                ));
            }
        }
        Ok(NumberedSheets {
            project: self.known,
            set: self.own.assemble(),
            declared: declared_in(&self.own),
        })
    }
}

fn holds(set: &ProjectSheetSet, sheet: &Path) -> bool {
    let wanted = path_key_with(sheet, set.fold);
    (set.sheets.keys()).any(|path| path_key_with(path, set.fold) == wanted)
}
