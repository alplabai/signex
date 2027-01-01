//! Fonts section of the Project tab (#1178, mockup row 205): the fonts the
//! project carries in `assets/fonts/`, one row per family with its styles,
//! embedding permission and license. Add font file... reads, checks and
//! copies the file off the UI thread, then lists it as one step of the
//! project's General history; Remove and the license are steps too. The
//! `.snxprj` is dirty until Save; the copied file is on disk at once
//! (`store`). Catalog commands: `commands`. Rules: `docs/PROJECT_TAB.md`,
//! "Fonts".

mod board_uses;
mod collection;
mod commands;
mod installed;
mod load;
mod loading;
mod reach;
mod store;
mod tab_state;
mod uses;
mod view;

#[cfg(test)]
mod collection_tests;
#[cfg(test)]
mod export_check_tests;
#[cfg(test)]
mod face_names_tests;
#[cfg(test)]
mod late_work_tests;
#[cfg(test)]
mod read_errors_tests;
#[cfg(test)]
mod tests;

/// Test fonts for the font notices' tests, which read a real collection.
#[cfg(test)]
pub(crate) use tests::{collection as font_collection, spare_font};

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use serde_json::{Value, json};
use signex_commands::admission::Subject;
use signex_engine::ProjectFontCommand;
use signex_i18n::{Translatable, ids, t};
use signex_types::project::{
    FontEmbedding, MAX_FONT_LICENSE_CHARS, ProjectData, ProjectFontProblem,
};

pub(super) use board_uses::board_strings;
pub(crate) use commands::{project_add_font, project_remove_font};
pub use load::ProjectFontRead;
pub use store::StoredFont;
pub use tab_state::FontsTabState;
pub(super) use view::view;

use super::ProjectTabMsg;
use crate::app::agent::WaitingCommand;
use crate::app::command::CommandOutcome;
use crate::app::handlers::document_files::store_create::{Creation, CreationFailed, StoreFiles};
use crate::app::state::ProjectId;
use crate::app::state::commands::project_lists::fonts_block;
use crate::app::{Message, ProjectMsg, Signex};
use crate::ignore::IgnoreResult;

/// Messages of the Fonts section, under `ProjectTabMsg::Fonts`.
#[derive(Debug, Clone)]
pub enum ProjectFontsMsg {
    /// Add font file...: the file picker.
    AddRequested,
    /// The picker answered; `None` is a cancel.
    FilePicked(Option<PathBuf>),
    /// The file was read, checked and copied off the UI thread, or why not.
    /// `waiting` is the command run with operands answered now; `None` for
    /// the picker's file. `asked_by` asked for the add.
    FileStored {
        source: PathBuf,
        stored: Arc<Result<StoredFont, Translatable>>,
        waiting: Option<Box<WaitingCommand>>,
        asked_by: Subject,
    },
    /// Add <family> to project (#3401): the installed family's own files
    /// were found and copied off the UI thread, each with what came of it;
    /// none found is an empty list. `asked_by` asked for the add.
    InstalledFilesStored {
        family: String,
        stored: Arc<Vec<(PathBuf, Result<StoredFont, Translatable>)>>,
        asked_by: Subject,
    },
    Removed {
        family: String,
    },
    LicenseEdited {
        family: String,
        text: String,
    },
    /// Enter in a license box: commit what was typed.
    LicenseSubmitted {
        family: String,
    },
    /// The project's font files were read off the UI thread (#3358).
    FontsRead(Arc<ProjectFontRead>),
    /// The removal of an unlisted copy ended on its worker (#3743); `left`
    /// is the copy that is still there, and why.
    CopyRemoved {
        left: Option<(PathBuf, String)>,
    },
    /// iced took a face into its font system, or could not.
    FaceLoaded {
        loaded: bool,
    },
    /// Use this family for new schematic text (#3358): the Schematic
    /// defaults font.
    SetSchematicDefault {
        family: String,
    },
    /// Use this family for new board text (#3379); `None` clears it.
    SetBoardDefault {
        family: Option<String>,
    },
    /// The project's texts were counted by family off the UI thread, at
    /// sheet content `epoch` (#3455, the Used by column).
    UsesRead {
        epoch: u64,
        uses: Arc<signex_types::schematic::FontUses>,
    },
}

/// `msg` for the Fonts section of `project_id`.
pub(super) fn message(project_id: ProjectId, msg: ProjectFontsMsg) -> Message {
    Message::Project(ProjectMsg::Tab(ProjectTabMsg::Fonts { project_id, msg }))
}

/// What the font read of `fonts` from the folder `dir` on disk lands as for
/// the project `project_id`: the app's own read, reserving the bundled
/// families only (a machine with no fonts installed), for tests that land
/// it through `update` (#4480).
#[cfg(test)]
pub(crate) fn fonts_read_from(
    project_id: ProjectId,
    dir: &Path,
    fonts: &[signex_types::project::ProjectFontFamily],
) -> Message {
    let rejected = HashSet::new();
    let plan = load::ReadPlan::new(fonts, &rejected, &|_| None);
    let read = load::read_font_files(dir, &plan, &signex_types::font::is_bundled_family);
    let read_for = crate::app::core::board_faces::listed_fonts(fonts);
    let read = ProjectFontRead { read_for, ..read };
    message(project_id, ProjectFontsMsg::FontsRead(Arc::new(read)))
}

/// The draft key of a family: names compare without case.
fn draft_key(family: &str) -> String {
    family.trim().to_lowercase()
}

/// The words of a refused font edit.
pub(crate) fn problem_words(problem: &ProjectFontProblem) -> Translatable {
    match problem {
        ProjectFontProblem::Unreadable => Translatable::new(ids::PROJECT_FONTS_LIST_UNREADABLE),
        ProjectFontProblem::Restricted { family } => {
            Translatable::new(ids::PROJECT_FONTS_RESTRICTED).arg("family", family.clone())
        }
        ProjectFontProblem::NoSuchFamily { family } => {
            Translatable::new(ids::PROJECT_FONTS_NO_SUCH_FAMILY).arg("family", family.clone())
        }
        ProjectFontProblem::NotAnAssetPath { path } => {
            Translatable::new(ids::PROJECT_FONTS_BAD_PATH).arg("path", path.clone())
        }
        ProjectFontProblem::LicenseTooLong => {
            Translatable::new(ids::PROJECT_FONTS_LICENSE_TOO_LONG)
                .arg("max", MAX_FONT_LICENSE_CHARS)
        }
        ProjectFontProblem::NoFamily => Translatable::new(ids::PROJECT_FONTS_NO_FAMILY),
        ProjectFontProblem::UnreadableBoardTextFont => {
            Translatable::new(ids::PROJECT_FONTS_BOARD_TEXT_FONT_UNREADABLE)
        }
        ProjectFontProblem::Held(line) => crate::app::state::untranslated(line.as_str()),
    }
}

/// The catalog word of an embedding permission.
pub(super) fn embedding_word(embedding: FontEmbedding) -> signex_i18n::MessageId {
    match embedding {
        FontEmbedding::Installable => ids::PROJECT_FONTS_EMBEDDING_INSTALLABLE,
        FontEmbedding::Editable => ids::PROJECT_FONTS_EMBEDDING_EDITABLE,
        FontEmbedding::PreviewAndPrint => ids::PROJECT_FONTS_EMBEDDING_PREVIEW_AND_PRINT,
        FontEmbedding::Restricted => ids::PROJECT_FONTS_EMBEDDING_RESTRICTED,
    }
}

impl Signex {
    pub(super) fn dispatch_project_fonts(
        &mut self,
        project_id: ProjectId,
        msg: ProjectFontsMsg,
    ) -> Task<Message> {
        dispatch_project_fonts(self, project_id, msg)
    }

    /// A late message for a closed project (#3743). An add waiting on its
    /// copy is answered Disabled, never left to time out, and the file the
    /// copy made is removed by path: no project lists it.
    fn drop_closed_fonts_message(
        &mut self,
        project_id: ProjectId,
        msg: ProjectFontsMsg,
    ) -> Task<Message> {
        drop_closed_fonts_message(self, project_id, msg)
    }

    fn fonts_tab(&mut self, project_id: ProjectId) -> &mut FontsTabState {
        fonts_tab(self, project_id)
    }

    /// The file picker of Add font file..., for fonts only.
    fn pick_project_font(&mut self, project_id: ProjectId) -> Task<Message> {
        pick_project_font(self, project_id)
    }

    /// Start the off-thread read, check and copy of `source` into project
    /// `project_id`'s font folder. Refused at once for a project that may
    /// not change: read-only, a font list it cannot read, a folder on the
    /// move.
    pub(super) fn begin_font_store(
        &mut self,
        project_id: ProjectId,
        source: PathBuf,
        waiting: Option<Box<WaitingCommand>>,
    ) -> Result<Task<Message>, Translatable> {
        begin_font_store(self, project_id, source, waiting)
    }

    /// The folder of project `project_id` an add copies into, with the font
    /// paths its list names, or why the project may not change: read-only, a
    /// font list it cannot read, a folder on the move, a held project file.
    fn font_store_dir(
        &mut self,
        project_id: ProjectId,
    ) -> Result<(PathBuf, HashSet<String>), Translatable> {
        font_store_dir(self, project_id)
    }

    /// The copy landed: list the file, or keep why not, and answer the
    /// command that waited for it.
    fn finish_font_store(
        &mut self,
        project_id: ProjectId,
        source: &Path,
        stored: &Result<StoredFont, Translatable>,
        waiting: Option<Box<WaitingCommand>>,
        asked_by: &Subject,
    ) -> Task<Message> {
        finish_font_store(self, project_id, source, stored, waiting, asked_by)
    }

    /// A file this add copied that the project then did not list (refused
    /// after the copy, a held project file among the reasons, #3076): it is
    /// ours and nothing names it, so it is removed on a worker. A file that
    /// was already there, or that the list names or cannot be read for, is
    /// left alone. A project that closed lists nothing, so its copy is
    /// removed from the folder it was stored in.
    ///
    /// The removal is admitted for `asked_by`, who asked for the add. It
    /// counts as a running write for its open project until it ends
    /// (`CopyRemoved`), so a branch switch does not start meanwhile.
    fn discard_unlisted_copy(
        &mut self,
        project_id: ProjectId,
        stored: &Result<StoredFont, Translatable>,
        asked_by: &Subject,
    ) -> Task<Message> {
        discard_unlisted_copy(self, project_id, stored, asked_by)
    }

    /// List a copied file under its families as one General step and say so
    /// in Messages; on a refusal, say why there and keep it for the tab.
    /// Answers with the font list.
    fn list_stored_font(
        &mut self,
        project_id: ProjectId,
        source: &Path,
        stored: &Result<StoredFont, Translatable>,
    ) -> Result<Value, Translatable> {
        list_stored_font(self, project_id, source, stored)
    }

    /// The Messages lines of a listed font: what it was added as, and the
    /// license it names.
    fn log_added_font(&self, font: &StoredFont) {
        log_added_font(self, font)
    }

    /// Why an add may not change the held project file at `project_path`
    /// (#3076), for the add's own refusal line; `None` when it may.
    fn held_project_refusal(&self, project_path: &Path) -> Option<Translatable> {
        held_project_refusal(self, project_path)
    }

    /// A refused add: the Messages line, kept whole since a reason can name
    /// a project font path, and the reason kept for the tab.
    fn note_font_refusal(&mut self, project_id: ProjectId, source: &Path, reason: Translatable) {
        note_font_refusal(self, project_id, source, reason)
    }

    /// Apply `command` from the tab and keep its refusal for the section.
    fn edit_fonts_from_tab(
        &mut self,
        project_id: ProjectId,
        command: &ProjectFontCommand,
    ) -> Result<bool, ProjectFontProblem> {
        edit_fonts_from_tab(self, project_id, command)
    }

    /// Apply one Fonts edit to the project's data as one step of its General
    /// history and mark the `.snxprj` dirty: the tab's and the catalog
    /// commands' one commit path. `Ok(false)` when nothing changed or the
    /// project is no longer loaded. A held project file (#3076) is a
    /// refusal, so the tab keeps what was typed and shows why.
    pub(crate) fn apply_project_font(
        &mut self,
        project_id: ProjectId,
        command: &ProjectFontCommand,
    ) -> Result<bool, ProjectFontProblem> {
        let edit = crate::extension::EditKind::Edit;
        if let Some(line) = self.refuse_if_project_leased(project_id, edit) {
            return Err(ProjectFontProblem::Held(line));
        }
        let document = &mut self.document_state;
        document.note_project_clean_state(project_id);
        let Some(project) = document.projects.iter_mut().find(|p| p.id == project_id) else {
            crate::diagnostics::log_warning(
                "Project tab: the project was closed; the edit was dropped",
            );
            return Ok(false);
        };
        let history = document.general_history.entry(project_id).or_default();
        if !history.apply_font(&mut project.data, command)? {
            return Ok(false);
        }
        document.sync_project_history_dirty(project_id, true);
        self.after_project_general_change(false);
        Ok(true)
    }

    /// The fonts of project `id` as stored, and whether the list can be
    /// read.
    pub(crate) fn project_fonts_json(&self, id: ProjectId) -> Value {
        project_fonts_json(self, id)
    }
}

fn dispatch_project_fonts(
    app: &mut Signex,
    project_id: ProjectId,
    msg: ProjectFontsMsg,
) -> Task<Message> {
    // A late message for a closed project must not recreate its state.
    if app.document_state.project_by_id(project_id).is_none() {
        return app.drop_closed_fonts_message(project_id, msg);
    }
    match msg {
        ProjectFontsMsg::AddRequested => return app.pick_project_font(project_id),
        ProjectFontsMsg::FilePicked(None) => {}
        ProjectFontsMsg::FilePicked(Some(source)) => {
            match app.begin_font_store(project_id, source.clone(), None) {
                Ok(task) => return task,
                Err(reason) => app.note_font_refusal(project_id, &source, reason),
            }
        }
        ProjectFontsMsg::FileStored {
            source,
            stored,
            waiting,
            asked_by,
        } => return app.finish_font_store(project_id, &source, &stored, waiting, &asked_by),
        ProjectFontsMsg::InstalledFilesStored {
            family,
            stored,
            asked_by,
        } => return app.finish_installed_store(project_id, &family, &stored, &asked_by),
        ProjectFontsMsg::Removed { family } => {
            app.edit_fonts_from_tab(project_id, &ProjectFontCommand::Remove { family })
                .ignore("the refusal is kept in the tab and shown under the table");
            return app.load_project_fonts_task(project_id);
        }
        ProjectFontsMsg::FontsRead(read) => {
            return app.finish_project_fonts_read(project_id, read);
        }
        ProjectFontsMsg::CopyRemoved { left } => {
            say_copy_left(app, left);
            let tab = app.fonts_tab(project_id);
            tab.removals = tab.removals.saturating_sub(1);
        }
        ProjectFontsMsg::FaceLoaded { loaded } => app.finish_project_face_load(loaded),
        ProjectFontsMsg::UsesRead { epoch, uses } => {
            app.install_font_uses(project_id, epoch, uses);
        }
        ProjectFontsMsg::SetSchematicDefault { family } => {
            app.set_family_as_schematic_default(project_id, family);
        }
        ProjectFontsMsg::SetBoardDefault { family } => {
            let command = ProjectFontCommand::SetBoardTextFont { family };
            app.edit_fonts_from_tab(project_id, &command)
                .ignore("the refusal is kept in the tab and shown under the table");
        }
        ProjectFontsMsg::LicenseEdited { family, text } => {
            let tab = app.fonts_tab(project_id);
            tab.license_drafts.insert(draft_key(&family), text);
            tab.problem = None;
        }
        ProjectFontsMsg::LicenseSubmitted { family } => {
            let key = draft_key(&family);
            let Some(text) = app.fonts_tab(project_id).license_drafts.get(&key) else {
                return Task::none();
            };
            let command = ProjectFontCommand::SetLicense {
                family,
                license: text.clone(),
            };
            if app.edit_fonts_from_tab(project_id, &command).is_ok() {
                app.fonts_tab(project_id).license_drafts.remove(&key);
            }
        }
    }
    Task::none()
}

fn drop_closed_fonts_message(
    app: &mut Signex,
    project_id: ProjectId,
    msg: ProjectFontsMsg,
) -> Task<Message> {
    match msg {
        ProjectFontsMsg::CopyRemoved { left } => {
            say_copy_left(app, left);
            Task::none()
        }
        ProjectFontsMsg::FileStored {
            source,
            stored,
            waiting,
            asked_by,
        } => {
            let answered = match waiting {
                Some(waiting) => {
                    app.finish_completed_command(*waiting, &source, |_| CommandOutcome::Disabled {
                        reason: Translatable::new(ids::PROJECT_FONTS_PROJECT_GONE),
                    })
                }
                None => Task::none(),
            };
            let removal = app.discard_unlisted_copy(project_id, &stored, &asked_by);
            Task::batch([answered, removal])
        }
        _ => {
            crate::diagnostics::log_warning(
                "Project tab: the project was closed; the fonts edit was dropped",
            );
            Task::none()
        }
    }
}

fn fonts_tab(app: &mut Signex, project_id: ProjectId) -> &mut FontsTabState {
    &mut app
        .document_view
        .project_tabs
        .entry(project_id)
        .or_default()
        .fonts
}

fn pick_project_font(app: &mut Signex, project_id: ProjectId) -> Task<Message> {
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::PROJECT_FONTS_DIALOG_TITLE)
        .filter_in(
            i18n,
            ids::PROJECT_FONTS_FILTER,
            &signex_types::project::PROJECT_FONT_EXTENSIONS,
        );
    Task::perform(dialog.pick_file(), move |path| {
        message(project_id, ProjectFontsMsg::FilePicked(path))
    })
}

fn begin_font_store(
    app: &mut Signex,
    project_id: ProjectId,
    source: PathBuf,
    waiting: Option<Box<WaitingCommand>>,
) -> Result<Task<Message>, Translatable> {
    let (dir, listed) = app.font_store_dir(project_id)?;
    app.fonts_tab(project_id).adding = true;
    let place = store::font_place(project_id, &dir, &source);
    let reading = source.clone();
    let asked_by = app.command_subject();
    let asker = asked_by.clone();
    let copy =
        move |files: &mut StoreFiles| Ok(store::store_font_file(&reading, &dir, &listed, files));
    let landed = move |copied: Result<_, CreationFailed>| {
        let stored = copied.unwrap_or_else(|failed| {
            let file = source.file_name().unwrap_or(source.as_os_str());
            Err(store::not_copied(file.to_string_lossy(), failed.why))
        });
        message(
            project_id,
            ProjectFontsMsg::FileStored {
                source,
                stored: Arc::new(stored),
                waiting,
                asked_by,
            },
        )
    };
    Ok(Creation::new(place, asker, copy, landed).begin(app))
}

fn font_store_dir(
    app: &mut Signex,
    project_id: ProjectId,
) -> Result<(PathBuf, HashSet<String>), Translatable> {
    let project = app
        .document_state
        .project_by_id(project_id)
        .ok_or_else(|| Translatable::new(ids::PROJECT_FONTS_PROJECT_GONE))?;
    if project.data.unknown.newer_minor_source.is_some() {
        return Err(Translatable::new(ids::PROJECT_FONTS_READ_ONLY));
    }
    let listed = match listed_font_paths(&project.data) {
        Ok(listed) => listed,
        Err(problem) => return Err(problem_words(&problem)),
    };
    let project_path = project.path.clone();
    let dir = project.dir().to_path_buf();
    if app
        .refuse_while_project_moves(&project_path, "add a font to")
        .is_err()
    {
        return Err(Translatable::new(ids::PROJECT_FONTS_PROJECT_MOVING));
    }
    if let Some(reason) = app.held_project_refusal(&project_path) {
        return Err(reason);
    }
    Ok((dir, listed))
}

fn finish_font_store(
    app: &mut Signex,
    project_id: ProjectId,
    source: &Path,
    stored: &Result<StoredFont, Translatable>,
    waiting: Option<Box<WaitingCommand>>,
    asked_by: &Subject,
) -> Task<Message> {
    let Some(waiting) = waiting else {
        app.list_stored_font(project_id, source, stored)
            .ignore("the outcome is in Messages and the tab");
        let discard = app.discard_unlisted_copy(project_id, stored, asked_by);
        return Task::batch([discard, app.load_project_fonts_task(project_id)]);
    };
    let target = app
        .document_state
        .project_by_id(project_id)
        .map_or_else(|| source.to_path_buf(), |project| project.path.clone());
    let answered = app.finish_waiting_command(*waiting, &target, |app| {
        match app.list_stored_font(project_id, source, stored) {
            Ok(answer) => CommandOutcome::Answered(answer),
            Err(reason) => CommandOutcome::Disabled { reason },
        }
    });
    let discard = app.discard_unlisted_copy(project_id, stored, asked_by);
    Task::batch([answered, discard, app.load_project_fonts_task(project_id)])
}

fn discard_unlisted_copy(
    app: &mut Signex,
    project_id: ProjectId,
    stored: &Result<StoredFont, Translatable>,
    asked_by: &Subject,
) -> Task<Message> {
    let font = match stored {
        Ok(font) if font.copied => font,
        _ => return Task::none(),
    };
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return remove_closed_projects_copy(app, font);
    };
    // A list that cannot be read may name it: left alone.
    let listed = match listed_font_paths(&project.data) {
        Ok(paths) => paths.contains(&font.path),
        Err(_) => true,
    };
    if listed {
        return Task::none();
    }
    let dir = project.dir().to_path_buf();
    app.fonts_tab(project_id).removals += 1;
    store::take_back_copy(app, project_id, &dir, font, asked_by.clone())
}

/// Remove `font`'s copy from the folder it was stored in: its project closed.
fn remove_closed_projects_copy(app: &Signex, font: &StoredFont) -> Task<Message> {
    let dir = font.dir.clone();
    store::remove_unlisted_copy(dir, font.path.clone(), Arc::clone(&app.ui_state.i18n))
}

/// Say in Messages which copy an ended removal left, if it left one.
fn say_copy_left(app: &Signex, left: Option<(PathBuf, String)>) {
    if let Some((copy, why)) = left {
        store::say_copy_left(&copy, &why, &app.ui_state.i18n);
    }
}

fn list_stored_font(
    app: &mut Signex,
    project_id: ProjectId,
    source: &Path,
    stored: &Result<StoredFont, Translatable>,
) -> Result<Value, Translatable> {
    app.fonts_tab(project_id).adding = false;
    let font = match stored {
        Ok(font) => font,
        Err(reason) => {
            app.note_font_refusal(project_id, source, reason.clone());
            return Err(reason.clone());
        }
    };
    let command = ProjectFontCommand::AddFile {
        path: font.path.clone(),
        faces: font.info.faces.clone(),
        embedding: font.info.embedding,
    };
    // Held since the copy began: the file is not listed.
    let held = (app.document_state.project_by_id(project_id))
        .and_then(|project| app.held_project_refusal(&project.path));
    if let Some(reason) = held {
        app.note_font_refusal(project_id, source, reason.clone());
        return Err(reason);
    }
    let changed = match app.apply_project_font(project_id, &command) {
        Ok(changed) => changed,
        Err(problem) => {
            let reason = problem_words(&problem);
            app.note_font_refusal(project_id, source, reason.clone());
            return Err(reason);
        }
    };
    app.fonts_tab(project_id).problem = None;
    app.log_added_font(font);
    let mut answer = app.project_fonts_json(project_id);
    if let Value::Object(map) = &mut answer {
        map.insert("changed".into(), json!(changed));
        map.insert("added".into(), added_json(font));
    }
    Ok(answer)
}

fn log_added_font(app: &Signex, font: &StoredFont) {
    let i18n = &app.ui_state.i18n;
    let families = family_names(font).join(", ");
    let embedding = t!(i18n, embedding_word(font.info.embedding)).into_string();
    let line = t!(
        i18n,
        ids::PROJECT_FONTS_ADDED,
        "file" => font.file_name.clone(),
        "families" => families,
        "embedding" => embedding,
        "path" => font.path.clone()
    );
    crate::diagnostics::log_info(line.into_string());
    if let Some(license) = &font.info.license_hint {
        let line = t!(
            i18n,
            ids::PROJECT_FONTS_LICENSE_HINT,
            "file" => font.file_name.clone(),
            "license" => license.clone()
        );
        crate::diagnostics::log_info(line.into_string());
    }
}

fn held_project_refusal(app: &Signex, project_path: &Path) -> Option<Translatable> {
    let edit = crate::extension::EditKind::Edit;
    let (_, line) = app.lease_refusal_line(project_path, edit)?;
    Some(crate::app::state::untranslated(line))
}

fn note_font_refusal(app: &mut Signex, project_id: ProjectId, source: &Path, reason: Translatable) {
    let file = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| source.display().to_string());
    let line = t!(
        &app.ui_state.i18n,
        ids::PROJECT_FONTS_REFUSED,
        "file" => file,
        "why" => reason.render(&*app.ui_state.i18n)
    );
    crate::diagnostics::log_worded_warning(line.into_string());
    let tab = app.fonts_tab(project_id);
    tab.adding = false;
    tab.problem = Some(reason);
}

fn edit_fonts_from_tab(
    app: &mut Signex,
    project_id: ProjectId,
    command: &ProjectFontCommand,
) -> Result<bool, ProjectFontProblem> {
    let outcome = app.apply_project_font(project_id, command);
    app.fonts_tab(project_id).problem = outcome.as_ref().err().map(problem_words);
    outcome
}

fn project_fonts_json(app: &Signex, id: ProjectId) -> Value {
    let docs = &app.document_state;
    docs.project_by_id(id)
        .map_or_else(|| json!({}), |project| fonts_block(docs, project))
}

/// The font file paths the project's list names: an add's copy at one of
/// them is the project's and never replaced (Q8), any other is a leftover
/// (Q14), and an unlisted copy is ours to remove.
fn listed_font_paths(data: &ProjectData) -> Result<HashSet<String>, ProjectFontProblem> {
    let families = data.project_fonts()?;
    Ok((families.into_iter())
        .flat_map(|family| family.files)
        .map(|file| file.path)
        .collect())
}

/// The families a stored file was listed under, each once, in file order.
fn family_names(font: &StoredFont) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for face in &font.info.faces {
        if !names
            .iter()
            .any(|seen| seen.eq_ignore_ascii_case(&face.family))
        {
            names.push(face.family.clone());
        }
    }
    names
}

/// The `added` part of an add's answer.
fn added_json(font: &StoredFont) -> Value {
    let faces: Vec<Value> = font
        .info
        .faces
        .iter()
        .map(|face| json!({ "family": face.family, "style": face.style }))
        .collect();
    json!({
        "file": font.file_name,
        "path": font.path,
        "faces": faces,
        "embedding": font.info.embedding.token(),
        "license_hint": font.info.license_hint,
        "copied": font.copied,
    })
}
