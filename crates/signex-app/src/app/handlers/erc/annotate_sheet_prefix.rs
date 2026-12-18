//! The Annotate dialog's sheet prefix fields (#3458): under the Custom
//! prefix per sheet scheme each sheet row takes the prefix its designators
//! carry. A field holds what is typed as a draft; Enter checks it and stores
//! it in the project as one step of the General history.
//!
//! A prefix is stored under the sheet's project key
//! (`project_sheets::sheet_key_with` from the project folder, under the
//! project's `CaseFold`), never under an absolute path: a sheet outside the
//! project folder gets no prefix.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use signex_types::designator::{NumberingScheme, SheetPrefixes, normalize_sheet_prefix};
use signex_types::project::ProjectData;

use super::annotate_placements::per_unit;
use crate::app::Signex;
use crate::app::project_sheets::sheet_key_with;
use crate::app::state::scope::CaseFold;
use crate::app::state::{DocumentState, LoadedProject};

/// The key a sheet file's custom prefix is stored under: the project's own
/// sheet key from its folder under its `CaseFold`. `None` for a file outside
/// the folder (or a never-saved sheet), which gets no prefix.
pub(crate) fn sheet_prefix_key(project_dir: &Path, path: &Path, fold: CaseFold) -> Option<String> {
    if path.as_os_str().is_empty() || path.strip_prefix(project_dir).is_err() {
        return None;
    }
    Some(
        sheet_key_with(path, Some(project_dir), fold)
            .as_str()
            .to_owned(),
    )
}

/// The prefix stored in `data` for the sheet file `path`, compared by key
/// under `fold` (a stored key spelt in another case still matches where the
/// volume folds case). Empty for none. Reads in place, copies no map.
fn stored_prefix_in(data: &ProjectData, dir: &Path, fold: CaseFold, path: &Path) -> String {
    let Some(key) = sheet_prefix_key(dir, path, fold) else {
        return String::new();
    };
    let Some(settings) = data.annotation.as_ref() else {
        return String::new();
    };
    settings
        .sheet_prefixes
        .keys()
        .find(|stored| {
            sheet_prefix_key(dir, &dir.join(stored), fold).as_deref() == Some(key.as_str())
        })
        .and_then(|stored| data.sheet_prefix(stored))
        .unwrap_or_default()
}

/// The active document's project when it numbers by sheet prefix.
fn sheet_prefix_project(documents: &DocumentState) -> Option<&LoadedProject> {
    documents
        .active_document_project()
        .filter(|project| project.data.annotate_numbering() == NumberingScheme::SheetPrefix)
}

/// The active project's usable sheet prefixes (#3458) when it numbers by
/// sheet prefix: its folder, its `CaseFold` and the prefixes by folded key.
/// Built once per preview load or run, off the render path.
#[derive(Debug, Clone)]
pub(crate) struct StoredSheetPrefixes {
    dir: PathBuf,
    fold: CaseFold,
    by_key: BTreeMap<String, String>,
}

impl StoredSheetPrefixes {
    /// `None` with no project or under another scheme.
    pub(crate) fn of(documents: &DocumentState) -> Option<Self> {
        let project = sheet_prefix_project(documents)?;
        let (dir, fold) = (project.dir().to_path_buf(), project.case_fold);
        let by_key = project
            .data
            .sheet_prefixes()
            .into_iter()
            .filter_map(|(stored, prefix)| {
                Some((sheet_prefix_key(&dir, &dir.join(stored), fold)?, prefix))
            })
            .collect();
        Some(Self { dir, fold, by_key })
    }

    /// The prefix of the sheet file `path`; empty for none or a file
    /// outside the project folder.
    pub(crate) fn prefix_of(&self, path: &Path) -> String {
        sheet_prefix_key(&self.dir, path, self.fold)
            .and_then(|key| self.by_key.get(&key).cloned())
            .unwrap_or_default()
    }

    /// The prefix of each of `paths`, in order.
    pub(crate) fn prefixes_for(&self, paths: &[PathBuf]) -> Vec<String> {
        paths.iter().map(|path| self.prefix_of(path)).collect()
    }

    /// Every stored prefix, the heads read as a sheet prefix.
    pub(crate) fn known(&self) -> SheetPrefixes {
        SheetPrefixes::new(self.by_key.values().cloned())
    }

    /// [`Self::known`] with each numbering unit of a walk over `paths`
    /// (`first_unit` as `WalkDocs` gives it) given its sheet's prefix.
    pub(crate) fn for_walk(
        &self,
        paths: &[PathBuf],
        first_unit: &[usize],
        units: usize,
    ) -> SheetPrefixes {
        let per_file = self.prefixes_for(paths);
        self.known()
            .with_units(per_unit(&per_file, first_unit, units))
    }
}

/// Hash what the stored sheet prefixes of the active project are, in place
/// (no copy), for the Annotate preview's fingerprint.
pub(super) fn hash_sheet_prefixes(documents: &DocumentState, h: &mut impl Hasher) {
    let stored = sheet_prefix_project(documents)
        .and_then(|project| project.data.annotation.as_ref())
        .map(|settings| &settings.sheet_prefixes);
    stored.hash(h);
}

/// Carry a renamed or moved sheet's stored prefix to its new key (#3458).
/// `false` when the sheet had none. A sheet moved out of the project folder
/// keeps no prefix: the stored entry stays as it was and Messages says why.
pub(crate) fn rekey_sheet_prefix(
    data: &mut ProjectData,
    dir: &Path,
    fold: CaseFold,
    from: &Path,
    to: &Path,
) -> bool {
    let Some(from_key) = sheet_prefix_key(dir, from, fold) else {
        return false;
    };
    let stored = data.annotation.as_ref().and_then(|settings| {
        settings
            .sheet_prefixes
            .keys()
            .find(|stored| {
                sheet_prefix_key(dir, &dir.join(stored), fold).as_deref() == Some(from_key.as_str())
            })
            .cloned()
    });
    let Some(stored) = stored else {
        return false;
    };
    match sheet_prefix_key(dir, to, fold) {
        Some(to_key) => data.rename_sheet_prefix(&stored, &to_key),
        None => {
            crate::diagnostics::log_warning(format!(
                "Annotate: {} moved out of the project folder, so its sheet prefix no longer \
                 applies; move it back or set a prefix for it in the Annotate dialog.",
                to.display()
            ));
            false
        }
    }
}

impl Signex {
    /// A prefix field was edited: the text is held until Enter, and a
    /// refusal shown for the field goes.
    pub(crate) fn handle_annotate_sheet_prefix_edited(&mut self, path: PathBuf, text: String) {
        handle_annotate_sheet_prefix_edited(self, path, text)
    }

    /// Enter in a prefix field: a prefix the check refuses stays in the field
    /// with why; a good one (or an empty one, which removes it) is stored as
    /// `SetAnnotateSheetPrefix`. A sheet outside the project folder is
    /// refused in Messages. Ignored with no draft, with no project or another
    /// scheme, and while a run holds the sheets.
    pub(crate) fn handle_annotate_sheet_prefix_submitted(&mut self, path: PathBuf) {
        handle_annotate_sheet_prefix_submitted(self, path)
    }

    /// A typed prefix waits for Enter: Accept Changes, the resets and a run
    /// stay off until it is applied or typed back, so a run never ignores
    /// what the field shows. Reads the project in place: no map is copied.
    pub(crate) fn annotate_prefix_drafts_pending(&self) -> bool {
        annotate_prefix_drafts_pending(self)
    }
}

fn handle_annotate_sheet_prefix_edited(app: &mut Signex, path: PathBuf, text: String) {
    let session = &mut app.ui_state.annotate_session;
    if session
        .prefix_problem
        .as_ref()
        .is_some_and(|(refused, _)| *refused == path)
    {
        session.prefix_problem = None;
    }
    session.prefix_drafts.insert(path, text);
}

fn handle_annotate_sheet_prefix_submitted(app: &mut Signex, path: PathBuf) {
    if app.ui_state.annotate_runs.is_running() {
        return;
    }
    let Some(typed) = app.ui_state.annotate_session.prefix_drafts.get(&path) else {
        return;
    };
    let typed = typed.clone();
    let Some(project) = sheet_prefix_project(&app.document_state) else {
        return;
    };
    let project_id = project.id;
    let Some(sheet) = sheet_prefix_key(project.dir(), &path, project.case_fold) else {
        crate::diagnostics::log_warning(format!(
            "Annotate: {} is not in the project folder, so it cannot have a sheet prefix; \
                 nothing was stored.",
            path.display()
        ));
        return;
    };
    if let Err(problem) = normalize_sheet_prefix(&typed) {
        app.ui_state.annotate_session.prefix_problem = Some((path, problem));
        return;
    }
    let command = signex_engine::ProjectSectionCommand::SetAnnotateSheetPrefix {
        sheet,
        prefix: typed,
    };
    if let Err(problem) = app.apply_project_section(project_id, &command) {
        crate::diagnostics::log_warning(format!("Annotate: {problem}"));
        return;
    }
    let session = &mut app.ui_state.annotate_session;
    session.prefix_drafts.remove(&path);
    session.prefix_problem = None;
}

fn annotate_prefix_drafts_pending(app: &Signex) -> bool {
    let session = &app.ui_state.annotate_session;
    if session.prefix_drafts.is_empty() {
        return false;
    }
    let Some(project) = sheet_prefix_project(&app.document_state) else {
        return false;
    };
    let (dir, fold) = (project.dir(), project.case_fold);
    session.prefix_drafts.iter().any(|(path, typed)| {
        // A refused prefix is pending too: it is not what is stored.
        match normalize_sheet_prefix(typed) {
            Ok(typed) => typed != stored_prefix_in(&project.data, dir, fold, path),
            Err(_) => true,
        }
    })
}
