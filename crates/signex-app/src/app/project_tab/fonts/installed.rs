//! Add <family> to project and Add installed font... (Caner, 2026-12-02,
//! #3401 Q3, Q12, Q13): the installed family's own files are found in the
//! system font folders and copied into `assets/fonts/` off the UI thread,
//! each as Add font file... copies one (`store`). Then the faces of the
//! picked family, and only those, are listed as ONE step of the General
//! history, all or nothing: one file refused lists none, and the copies
//! made are removed. A collection (`.ttc`) is stored once and listed under
//! the picked family's faces only. A family whose files cannot be found
//! (a bundled face, a font served from memory) is said so in Messages.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_engine::ProjectFontCommand;
use signex_i18n::{Translatable, ids, t};

use super::{ProjectFontsMsg, StoredFont, message, problem_words, store};
use crate::app::handlers::document_files::store_create::{Creation, CreationFailed, StoreFiles};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// `font` with only the faces of `family`, whatever its case; `None` when
/// the file holds none of them.
fn faces_of(font: &StoredFont, family: &str) -> Option<StoredFont> {
    let wanted = family.trim();
    let mut picked = font.clone();
    picked
        .info
        .faces
        .retain(|face| face.family.trim().eq_ignore_ascii_case(wanted));
    (!picked.info.faces.is_empty()).then_some(picked)
}

impl Signex {
    /// Find and copy the installed `family`'s files into project
    /// `project_id`; refused at once for a project that may not change.
    pub(crate) fn store_installed_family(
        &mut self,
        project_id: ProjectId,
        family: String,
    ) -> Task<Message> {
        store_installed_family(self, project_id, family)
    }

    /// The copies landed: list the picked family's faces as one step, or
    /// list nothing and say why; remove the copies nothing lists; read the
    /// folder again so the family loads.
    pub(super) fn finish_installed_store(
        &mut self,
        project_id: ProjectId,
        family: &str,
        stored: &[(PathBuf, Result<StoredFont, Translatable>)],
        asked_by: &Subject,
    ) -> Task<Message> {
        finish_installed_store(self, project_id, family, stored, asked_by)
    }

    fn list_installed_family(
        &mut self,
        project_id: ProjectId,
        family: &str,
        stored: &[(PathBuf, Result<StoredFont, Translatable>)],
    ) {
        list_installed_family(self, project_id, family, stored)
    }
}

fn store_installed_family(
    app: &mut Signex,
    project_id: ProjectId,
    family: String,
) -> Task<Message> {
    let searched = family.clone();
    copy_family(app, project_id, family, move |dir, listed, writer| {
        let files = crate::fonts::catalog::installed_files(&searched);
        store::store_font_files(&files, dir, listed, writer)
    })
}

/// [`store_installed_family`] over the files `find` names, for a test that
/// brings its own.
#[cfg(test)]
pub(super) fn copy_family_files(
    app: &mut Signex,
    project_id: ProjectId,
    family: String,
    find: impl FnOnce(&str) -> Vec<PathBuf> + Send + 'static,
) -> Task<Message> {
    let searched = family.clone();
    copy_family(app, project_id, family, move |dir, listed, writer| {
        store::store_font_files(&find(&searched), dir, listed, writer)
    })
}

/// What came of each file of a family.
type StoredFamily = Vec<(PathBuf, Result<StoredFont, Translatable>)>;

/// Run `copy_files` for `family` on the worker, through the document store:
/// it gets the project's folder, the font paths its list names and the store.
/// The copies stay whatever comes of each: what is listed or removed is
/// decided once they land.
fn copy_family(
    app: &mut Signex,
    project_id: ProjectId,
    family: String,
    copy_files: impl FnOnce(&Path, &HashSet<String>, &mut StoreFiles) -> StoredFamily + Send + 'static,
) -> Task<Message> {
    let (dir, listed) = match app.font_store_dir(project_id) {
        Ok(target) => target,
        Err(reason) => {
            app.note_font_refusal(project_id, Path::new(&family), reason);
            return Task::none();
        }
    };
    app.fonts_tab(project_id).adding = true;
    let place = store::font_place(project_id, &dir, Path::new(&family));
    let asked_by = app.command_subject();
    let asker = asked_by.clone();
    let copy = move |files: &mut StoreFiles| Ok(copy_files(&dir, &listed, files));
    let landed = move |copied: Result<_, CreationFailed>| {
        let stored = copied.unwrap_or_else(|failed| {
            let refused = store::not_copied(&family, failed.why);
            vec![(PathBuf::from(&family), Err(refused))]
        });
        message(
            project_id,
            ProjectFontsMsg::InstalledFilesStored {
                family,
                stored: Arc::new(stored),
                asked_by,
            },
        )
    };
    Creation::new(place, asker, copy, landed).begin(app)
}

fn finish_installed_store(
    app: &mut Signex,
    project_id: ProjectId,
    family: &str,
    stored: &[(PathBuf, Result<StoredFont, Translatable>)],
    asked_by: &Subject,
) -> Task<Message> {
    app.list_installed_family(project_id, family, stored);
    let mut tasks: Vec<Task<Message>> = (stored.iter())
        .map(|(_, result)| app.discard_unlisted_copy(project_id, result, asked_by))
        .collect();
    tasks.push(app.load_project_fonts_task(project_id));
    Task::batch(tasks)
}

fn list_installed_family(
    app: &mut Signex,
    project_id: ProjectId,
    family: &str,
    stored: &[(PathBuf, Result<StoredFont, Translatable>)],
) {
    app.fonts_tab(project_id).adding = false;
    // All or nothing: the first refused file refuses the whole add.
    if let Some((source, Err(reason))) = stored.iter().find(|(_, result)| result.is_err()) {
        app.note_font_refusal(project_id, source, reason.clone());
        return;
    }
    let fonts: Vec<StoredFont> = (stored.iter())
        .filter_map(|(_, result)| result.as_ref().ok())
        .filter_map(|font| faces_of(font, family))
        .collect();
    if fonts.is_empty() {
        let line = t!(
            &app.ui_state.i18n,
            ids::PROJECT_FONTS_NO_INSTALLED_FILES,
            "family" => family
        );
        crate::diagnostics::log_warning(line.into_string());
        return;
    }
    let command = ProjectFontCommand::AddFiles {
        files: (fonts.iter())
            .map(|font| {
                (
                    font.path.clone(),
                    font.info.faces.clone(),
                    font.info.embedding,
                )
            })
            .collect(),
    };
    let source = Path::new(family);
    // Held since the copy began: nothing is listed.
    let held = (app.document_state.project_by_id(project_id))
        .and_then(|project| app.held_project_refusal(&project.path));
    if let Some(reason) = held {
        app.note_font_refusal(project_id, source, reason);
        return;
    }
    match app.apply_project_font(project_id, &command) {
        Ok(_) => {
            app.fonts_tab(project_id).problem = None;
            for font in &fonts {
                app.log_added_font(font);
            }
        }
        Err(problem) => app.note_font_refusal(project_id, source, problem_words(&problem)),
    }
}
