//! The core operations on the board faces and the strings' derived glyphs
//! (#4383, `app::core::board_faces`): the only writers of
//! `DocumentState::board_faces`. Rules: `docs/PCB_TOOLS.md`, "Fonts and
//! inverted strings".

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pcb_geom::ProjectFace;
use signex_types::pcb_text_face::DrawnGlyphs;

use super::LoadedProject;
use crate::app::core::board_faces::DiskBoardFaces;

/// The folder whose fonts the boards of `project` draw from. A project that
/// lists none has none to wait for: its families are missing at once.
pub(crate) fn board_font_dir(project: &LoadedProject) -> Option<PathBuf> {
    let listed = project.data.project_fonts().unwrap_or_default();
    (!listed.is_empty()).then(|| project.dir().to_path_buf())
}

impl super::DocumentState {
    /// The project at `project_dir` read its fonts: keep the faces the read
    /// gave and, per listed file on disk, the families it is listed under.
    pub(crate) fn keep_board_faces(
        &mut self,
        project_dir: &Path,
        faces: &[(String, Vec<ProjectFace>)],
        listing: crate::app::core::board_faces::Listing,
    ) {
        self.board_faces.keep_read(project_dir, faces, listing);
    }

    /// The read of the project `id` at `project_dir` that just landed was
    /// for the font list `listed` (#4408).
    pub(crate) fn note_board_fonts_read_for(
        &mut self,
        project_dir: &Path,
        id: super::ProjectId,
        listed: crate::app::core::board_faces::ListedFonts,
    ) {
        self.board_faces.note_read_for(project_dir, id, listed);
    }

    /// Each open project's font list as this update leaves it (#4408): a
    /// list that moved past the last read makes its boards' strings wait
    /// for the read of the new list, not miss their family. A stored list
    /// the last update left as it is is not read again.
    pub(crate) fn note_board_font_lists(&mut self) {
        for project in &self.projects {
            let (dir, id) = (project.dir(), project.id);
            let raw = project.data.project_fonts_raw();
            if self.board_faces.is_list_unchanged(dir, id, raw) {
                continue;
            }
            let fonts = project.data.project_fonts().unwrap_or_default();
            let listed = crate::app::core::board_faces::listed_fonts(&fonts);
            self.board_faces.note_listed(dir, id, listed);
            self.board_faces.note_listed_raw(dir, id, raw.cloned());
        }
    }

    /// The listed files the project at `project_dir` already found good for
    /// its board strings: its next font read does not read them again.
    pub(crate) fn board_verified_files(&self, project_dir: &Path) -> BTreeSet<String> {
        self.board_faces.verified_files(project_dir)
    }

    /// The faces a board of `project` read from disk is drawn from.
    pub(crate) fn disk_board_faces(&self, project: Option<&LoadedProject>) -> DiskBoardFaces {
        let Some(project) = project else {
            return DiskBoardFaces::Loose;
        };
        self.board_faces.capture(board_font_dir(project).as_deref())
    }

    /// The project faces a schematic export of `sheet` draws text in
    /// (#4410): its project's files the fonts tab accepted, the faces the
    /// texts of `exported` are in first. None before that project's font
    /// read lands: the export draws as before rather than wait. Nothing is
    /// parsed: each face's check came with the read.
    pub(crate) fn export_project_faces<'a>(
        &self,
        sheet: &Path,
        exported: impl IntoIterator<Item = &'a signex_types::schematic::SchematicSheet>,
    ) -> signex_output::ProjectFaces {
        let Some(dir) = self.document_project(sheet).and_then(board_font_dir) else {
            return signex_output::ProjectFaces::default();
        };
        let mut uses = signex_types::schematic::FontUses::default();
        for exported in exported {
            uses.add_sheet(exported);
        }
        let accepted = crate::fonts::project_fonts::accepted_files(&dir);
        (self.board_faces).export_faces(&dir, &accepted, |family| uses.texts_in(family) > 0)
    }

    /// Whether a schematic export of `sheet` comes before its project's
    /// font read landed, or while a read of its changed font list is still
    /// out (#4480), while a text of `exported` is in a family the project
    /// gives a file for (#4410): those texts print in the bundled default,
    /// and the export says so once.
    pub(crate) fn export_fonts_unread<'a>(
        &self,
        sheet: &Path,
        exported: impl IntoIterator<Item = &'a signex_types::schematic::SchematicSheet>,
    ) -> bool {
        let Some(project) = self.document_project(sheet) else {
            return false;
        };
        // Also while a read of a changed list is still out (#4480).
        let pending = board_font_dir(project)
            .is_some_and(|dir| self.board_faces.is_export_read_pending(&dir));
        if !pending {
            return false;
        }
        let mut uses = signex_types::schematic::FontUses::default();
        for exported in exported {
            uses.add_sheet(exported);
        }
        let listed = project.data.project_fonts().unwrap_or_default();
        (listed.iter()).any(|family| !family.files.is_empty() && uses.texts_in(&family.family) > 0)
    }

    /// The export checks a font read made of the faces it read (#4410).
    pub(crate) fn keep_export_checks(
        &mut self,
        checks: &[(
            signex_types::pcb_text_face::FaceRef,
            signex_output::FaceCheck,
        )],
    ) {
        self.board_faces.keep_export_checks(checks);
    }

    /// Whether `project` lists fonts whose read has not landed yet, the
    /// first or one of its changed list (#4546): its faces are not in the
    /// font systems, so what they hold is not known.
    pub(crate) fn project_fonts_pending(&self, project: &LoadedProject) -> bool {
        let Some(dir) = board_font_dir(project) else {
            return false;
        };
        let fonts = project.data.project_fonts().unwrap_or_default();
        let listed = crate::app::core::board_faces::listed_fonts(&fonts);
        (self.board_faces).is_face_read_pending(&dir, project.id, &listed)
    }

    /// Whether the fonts `project` lists now are read (#4408): true for a
    /// project that lists none, false while the read of a changed list is
    /// still out. What a step that needs the board strings as drawn (an
    /// export) waits on.
    #[cfg(test)]
    pub(crate) fn project_fonts_read_for_current_list(&self, project: &LoadedProject) -> bool {
        let Some(dir) = board_font_dir(project) else {
            return true;
        };
        let fonts = project.data.project_fonts().unwrap_or_default();
        let listed = crate::app::core::board_faces::listed_fonts(&fonts);
        (self.board_faces).is_read_for_current_list(&dir, project.id, &listed)
    }

    /// The project at `project_dir` closed: its boards draw from no face.
    pub(crate) fn forget_board_faces(&mut self, project_dir: &Path) {
        self.board_faces.forget_project(project_dir);
    }

    /// The folder of the project at `idx` is about to become `to`: its
    /// board faces follow. Call before the project's own folder is changed.
    pub(crate) fn rekey_board_faces(&mut self, idx: usize, to: &Path) {
        if let Some(project) = self.projects.get(idx) {
            self.board_faces.rekey_project(project.dir(), to);
        }
    }

    /// Whether boards of the project at `project_dir` may draw from a file.
    pub(crate) fn has_board_faces(&self, project_dir: &Path) -> bool {
        self.board_faces.draws_from_files(project_dir)
    }

    /// The font list or folder of the project `id` changed: the end of the
    /// update reads its fonts again.
    pub(crate) fn owe_font_read(&mut self, id: super::ProjectId) {
        self.board_faces.owe_read(id);
    }

    /// The projects owing a font read, no longer owed after this.
    pub(crate) fn take_owed_font_reads(&mut self) -> Vec<super::ProjectId> {
        self.board_faces.take_owed_reads()
    }

    /// The board at `board` had its glyph pass at `revision`.
    pub(crate) fn note_board_glyphs_synced(&mut self, board: &Path, revision: u64) {
        self.board_faces.note_synced(board, revision);
    }

    /// Whether `key` (a family or a string) of the board at `board` is
    /// said in Messages for the first time.
    pub(crate) fn first_board_font_note(&mut self, board: &Path, key: &str) -> bool {
        self.board_faces.first_missing_note(board, key)
    }

    /// `key` on the board at `board` no longer applies: said again if it
    /// comes back.
    pub(crate) fn forget_board_font_note(&mut self, board: &Path, key: &str) {
        self.board_faces.forget_note(board, key);
    }

    /// Put `glyphs` on the strings of the open board at `path`: not an edit
    /// (no undo step, never dirty, and no content change a save landing or
    /// an agent's revision check waits on), but derived data changed, so
    /// the board's fills, checks and canvas are worked out again.
    pub(crate) fn set_board_glyphs(
        &mut self,
        path: &Path,
        glyphs: Vec<(pcb_geom::GlyphTarget, Option<Arc<DrawnGlyphs>>)>,
    ) -> bool {
        let Some(engine) = self.board_engine_mut(path) else {
            return false;
        };
        if !engine.set_drawn_glyphs(glyphs) {
            return false;
        }
        let revision = engine.revision();
        self.note_pcb_revision(path, revision);
        true
    }
}
