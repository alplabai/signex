//! The TrueType faces board strings are drawn from (#4383): the faces of a
//! project's fonts folder, kept from the project font read, which already
//! reads those files for the canvas. Nothing here reads a file. A family
//! the project does not carry is drawn in the stroke font. Rules:
//! `docs/PCB_TOOLS.md`, "Board text fonts".

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pcb_geom::{FaceBytes, FaceLookup, FaceWanted};

/// One face of a project font file.
#[derive(Debug, Clone)]
pub(crate) struct ProjectFace {
    /// The family names the file registers, lower case.
    pub families: Vec<String>,
    pub face: FaceBytes,
}

/// The board faces of the open projects.
#[derive(Debug, Default)]
pub(crate) struct BoardFaces {
    /// Faces by font file, named by its hash as the fonts folder names it,
    /// so the same content is held once. A file is kept for the run, as
    /// the font system keeps it: a later read of it only checks it.
    by_file: BTreeMap<String, ProjectFace>,
    /// Per project folder whose font read landed, its files on disk.
    present: BTreeMap<PathBuf, BTreeSet<String>>,
    /// Per board, the families and strings already said in Messages.
    said_missing: BTreeSet<(PathBuf, String)>,
    /// Moves when the faces change: every board's glyphs are due again.
    generation: u64,
    /// Per board, the revision and face generation its glyphs were last
    /// worked out for, so an update that changed neither does no work.
    synced: BTreeMap<PathBuf, (u64, u64)>,
}

impl BoardFaces {
    /// The project at `project_dir` read its fonts: keep the new `faces`
    /// (by file) and which files it has on disk.
    pub(crate) fn keep_read(
        &mut self,
        project_dir: &Path,
        faces: &[(String, ProjectFace)],
        present: impl IntoIterator<Item = String>,
    ) {
        for (file, face) in faces {
            self.by_file.insert(file.clone(), face.clone());
        }
        let present = present.into_iter().collect();
        self.present.insert(project_dir.to_path_buf(), present);
        self.generation += 1;
    }

    /// The project at `project_dir` closed.
    pub(crate) fn forget_project(&mut self, project_dir: &Path) {
        self.present.remove(project_dir);
        self.generation += 1;
    }

    /// Whether the board at `board`, at `revision`, owes a glyph pass:
    /// it or the faces changed since the last one.
    pub(crate) fn is_due(&self, board: &Path, revision: u64) -> bool {
        self.synced.get(board) != Some(&(revision, self.generation))
    }

    /// The board at `board` had its glyph pass at `revision`.
    pub(crate) fn note_synced(&mut self, board: &Path, revision: u64) {
        let generation = self.generation;
        self.synced
            .insert(board.to_path_buf(), (revision, generation));
    }

    /// What is known of `wanted` for a board of the project at
    /// `project_dir` (None: a board in no project, which carries no fonts).
    /// The face of the weight and slant asked for, else the family's
    /// regular one, else any of its faces.
    pub(crate) fn lookup(&self, project_dir: Option<&Path>, wanted: &FaceWanted) -> FaceLookup<'_> {
        let Some(present) = project_dir.and_then(|dir| self.present.get(dir)) else {
            return match project_dir {
                Some(_) => FaceLookup::Unknown,
                None => FaceLookup::Missing,
            };
        };
        let faces: Vec<&FaceBytes> = (present.iter())
            .filter_map(|file| self.by_file.get(file))
            .filter(|face| face.families.contains(&wanted.family))
            .map(|face| &face.face)
            .collect();
        let styled = |bold: bool, italic: bool| {
            (faces.iter()).find(|face| face.is_bold() == bold && face.is_italic() == italic)
        };
        let chosen = styled(wanted.bold, wanted.italic)
            .or_else(|| styled(false, false))
            .or(faces.first());
        chosen.map_or(FaceLookup::Missing, |face| FaceLookup::Ready(face))
    }

    /// Whether `family` on the board at `board` is said missing for the
    /// first time; later calls for the pair say no.
    pub(crate) fn first_missing_note(&mut self, board: &Path, family: &str) -> bool {
        self.said_missing
            .insert((board.to_path_buf(), family.to_string()))
    }
}

impl super::DocumentState {
    /// Put `glyphs` on the strings of the open board at `path`: not an edit
    /// (no undo step, never dirty), but a new board revision when anything
    /// changed, so its fills and checks are worked out again.
    pub(crate) fn set_board_glyphs(
        &mut self,
        path: &Path,
        glyphs: Vec<(
            uuid::Uuid,
            Option<Arc<signex_types::pcb_text_face::DrawnGlyphs>>,
        )>,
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

impl ProjectFace {
    /// The face at `index` of a font file's `bytes`, registering
    /// `families`; None for bytes this build does not read. Checking a
    /// face parses it, so this runs in the read's job, off the update
    /// thread.
    pub(crate) fn checked(bytes: &[u8], index: usize, families: &[String]) -> Option<Self> {
        let face = FaceBytes::checked(Arc::from(bytes), u32::try_from(index).ok()?).ok()?;
        let families = families.iter().map(|f| f.trim().to_lowercase()).collect();
        Some(Self { families, face })
    }
}

#[cfg(test)]
#[path = "board_faces_tests.rs"]
mod tests;
