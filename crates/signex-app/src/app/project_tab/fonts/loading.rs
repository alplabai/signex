//! The update side of loading a project's fonts (#3358): start the read,
//! register what it found, hand the faces to iced, and forget the families
//! when the project closes. Rules: `docs/PROJECT_TAB.md`, "Fonts".

use std::borrow::Cow;
use std::sync::Arc;

use iced::Task;
use signex_engine::ProjectGeneralCommand;
use signex_i18n::{ids, t};

use super::load::{self, ProjectFontRead};
use super::{ProjectFontsMsg, message};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// Read the project's listed font files off the UI thread. Run when the
    /// project opens and after every add or remove; a file already in the
    /// font system (this run, any project) is only checked, not read again.
    pub(crate) fn load_project_fonts_task(&self, project_id: ProjectId) -> Task<Message> {
        load_project_fonts_task(self, project_id)
    }

    /// The read landed: register the families that can draw, remember which
    /// listed files are gone, and load the new faces into iced.
    pub(super) fn finish_project_fonts_read(
        &mut self,
        project_id: ProjectId,
        read: Arc<ProjectFontRead>,
    ) -> Task<Message> {
        finish_project_fonts_read(self, project_id, read)
    }

    /// One Messages warning per file this read refused, naming the file.
    fn warn_refused_project_fonts(&self, read: &ProjectFontRead) {
        warn_refused_project_fonts(self, read)
    }

    /// A face reached iced's font system: redraw what names it.
    pub(super) fn finish_project_face_load(&mut self, loaded: bool) {
        finish_project_face_load(self, loaded)
    }

    /// Set `family` as the Schematic defaults font: new text is placed in
    /// it, placed text keeps its own. The same one-step General edit as
    /// typing the font in Schematic defaults, so undo and save behave alike.
    pub(super) fn set_family_as_schematic_default(
        &mut self,
        project_id: ProjectId,
        family: String,
    ) {
        set_family_as_schematic_default(self, project_id, family)
    }
}

fn load_project_fonts_task(app: &Signex, project_id: ProjectId) -> Task<Message> {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return Task::none();
    };
    let dir = project.dir().to_path_buf();
    // An unreadable list is kept as it is and loads nothing.
    let fonts = project.data.project_fonts().unwrap_or_default();
    // A project with no fonts, none registered and none its boards draw
    // from has nothing to load or forget: no task (opening a plain project
    // starts only its own work).
    if fonts.is_empty()
        && crate::fonts::project_fonts::of_project(&dir).is_empty()
        && !app.document_state.has_board_faces(&dir)
    {
        return Task::none();
    }
    // Read-only: opening a project makes no tab state of its own.
    let rejected = app
        .document_view
        .project_tabs
        .get(&project_id)
        .map(|tab| tab.fonts.rejected_files.clone())
        .unwrap_or_default();
    let verified = app.document_state.board_verified_files(&dir);
    let read_for = crate::app::core::board_faces::listed_fonts(&fonts);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                use crate::fonts::project_fonts;
                // The scan (if it has not landed) runs here, not in
                // `update`: a project font may not take an installed name.
                let catalog = crate::fonts::catalog::installed_blocking();
                // Held: another project registered the name from other
                // content (the same file under the same name is fine).
                let held = |family: &str, content: Option<&str>| {
                    project_fonts::registered_by_other(&dir, family, content)
                };
                let verified_here = |path: &str| verified.contains(path);
                let plan = load::ReadPlan {
                    held_elsewhere: &held,
                    board_verified: &verified_here,
                    ..load::ReadPlan::new(&fonts, &rejected, &project_fonts::loaded_content)
                };
                // Reserved: bundled or installed.
                let read = load::read_font_files(&dir, &plan, &|family| {
                    load::is_reserved_family(catalog, family)
                });
                for file in &read.files {
                    // The measurer is a second font system: teach it too,
                    // with a copy of its own so `update` can move the
                    // original into iced without copying it again.
                    crate::fonts::measure::add_font(Arc::new(file.bytes.to_vec()));
                    // Remembered for the process: a reopened project, or
                    // another one carrying the file, does not load it again.
                    project_fonts::note_loaded(&file.path, file.loaded_content());
                }
                read
            })
            .await
            .unwrap_or_default()
        },
        move |read| {
            let read = ProjectFontRead { read_for, ..read };
            message(project_id, ProjectFontsMsg::FontsRead(Arc::new(read)))
        },
    )
}

fn finish_project_fonts_read(
    app: &mut Signex,
    project_id: ProjectId,
    read: Arc<ProjectFontRead>,
) -> Task<Message> {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return Task::none();
    };
    let fonts = project.data.project_fonts().unwrap_or_default();
    let dir = project.dir().to_path_buf();
    // The message is normally the only holder; a shared one is cloned
    // (the bytes inside are `Arc`s, so that copies no font).
    let read = Arc::try_unwrap(read).unwrap_or_else(|shared| (*shared).clone());
    crate::fonts::project_fonts::register_sourced(&dir, load::present_sources(&fonts, &read));
    app.warn_refused_project_fonts(&read);
    // Board strings in these families are drawn at the end of this update,
    // from every listed file on disk, refused by the fonts tab or not.
    let present = load::board_listing(&fonts, &read);
    (app.document_state).keep_board_faces(&dir, &read.board_faces, present);
    (app.document_state).note_board_fonts_read_for(&dir, project_id, read.read_for.clone());
    // A read started for an older list (one that landed after a later
    // read, #4408) owes another, so the boards settle on the list as it is.
    // An empty list its boards draw nothing from starts no read: it is read.
    let now = crate::app::core::board_faces::listed_fonts(&fonts);
    if now != read.read_for {
        if now.is_empty() && !app.document_state.has_board_faces(&dir) {
            (app.document_state).note_board_fonts_read_for(&dir, project_id, now);
        } else {
            app.document_state.owe_font_read(project_id);
        }
    }
    // What a schematic export may embed of each face, checked by the read.
    (app.document_state).keep_export_checks(&read.export_checks);
    let tab = app.fonts_tab(project_id);
    tab.missing_files = read.missing.clone();
    tab.rejected_files = read.refused.iter().cloned().collect();
    // A face that landed may leave a bold text on a closed sheet without
    // its weight: the project is scanned again (#4475 review).
    (app.document_view.missing_fonts).rescan_bold(&project_id.to_string());
    // Text that names a project family draws in it from the next frame;
    // the same redraw re-checks every open document for missing fonts.
    app.handle_installed_fonts_scanned();
    // Only accepted faces reach iced. The bytes move in: `update` makes
    // no copy of a font.
    Task::batch(read.files.into_iter().map(|file| {
        let bytes = Arc::try_unwrap(file.bytes).unwrap_or_else(|shared| (*shared).clone());
        iced::font::load(Cow::Owned(bytes)).map(move |loaded| {
            message(
                project_id,
                ProjectFontsMsg::FaceLoaded {
                    loaded: loaded.is_ok(),
                },
            )
        })
    }))
}

fn warn_refused_project_fonts(app: &Signex, read: &ProjectFontRead) {
    let i18n = &app.ui_state.i18n;
    for refused in &read.warnings {
        let line = t!(
            i18n,
            ids::PROJECT_FONTS_NOT_LOADED,
            "file" => refused.path.clone(),
            "why" => refused.why.render(&**i18n)
        );
        crate::diagnostics::log_warning(line.into_string());
    }
}

fn finish_project_face_load(app: &mut Signex, loaded: bool) {
    if loaded {
        app.handle_installed_fonts_scanned();
    } else {
        crate::diagnostics::log_warning(
            "Project fonts: a font file could not be loaded into the font system",
        );
    }
}

fn set_family_as_schematic_default(app: &mut Signex, project_id: ProjectId, family: String) {
    app.apply_project_general(
        project_id,
        ProjectGeneralCommand::SetSchematicDefaultFont(Some(family)),
    );
}
