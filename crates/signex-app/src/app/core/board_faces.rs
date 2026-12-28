//! The TrueType faces board strings are drawn from (#4383): the faces of a
//! project's fonts folder, taken from the bytes the project font read
//! already holds, so nothing here reads a file. A board string draws from
//! the project's own file even when the same family is installed, bundled
//! or held by another open project (maintainer decision of 2026-12-28);
//! which faces a file gives, and which one a string takes, is the rule
//! `signex-batch` reads too (`pcb_geom::project_faces`,
//! `pcb_geom::project_face_lookup`). Written only by the `DocumentState`
//! operations of `app/state/board_faces.rs`. Rules: `docs/PCB_TOOLS.md`,
//! "Fonts and inverted strings".

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use pcb_geom::{FaceLookup, FaceWanted, ListedFile, ProjectFace};

/// The board faces of the open projects.
#[derive(Debug, Default)]
pub(crate) struct BoardFaces {
    /// Faces by font file, named by its hash as the fonts folder names it,
    /// so the same content is held once. A file is kept for the run, as
    /// the font system keeps it: a later read of the project finds it
    /// loaded and does not read it again, so its faces live only here.
    by_file: BTreeMap<String, Vec<ProjectFace>>,
    /// Per project folder whose font read landed, its listed files on disk
    /// and the families (lower case) the project lists each under.
    present: BTreeMap<PathBuf, BTreeMap<String, Vec<String>>>,
    /// Per board, the families and strings already said in Messages.
    said_missing: BTreeSet<(PathBuf, String)>,
    /// Moves when the faces change: every board's glyphs are due again.
    generation: u64,
    /// Per board, the revision and face generation its glyphs were last
    /// worked out for, so an update that changed neither does no work.
    synced: BTreeMap<PathBuf, (u64, u64)>,
}

impl BoardFaces {
    /// The project at `project_dir` read its fonts: keep the faces of the
    /// files it read now (by file) and, per listed file on disk, the
    /// families it is listed under.
    pub(crate) fn keep_read(
        &mut self,
        project_dir: &Path,
        faces: &[(String, Vec<ProjectFace>)],
        present: BTreeMap<String, Vec<String>>,
    ) {
        // A file is named by its content's hash, so the first faces kept
        // for a name stay: another project's file under the same name that
        // fails the hash check gives none and cannot replace them.
        for (file, of_file) in faces.iter().filter(|(_, of_file)| !of_file.is_empty()) {
            (self.by_file)
                .entry(file.clone())
                .or_insert_with(|| of_file.clone());
        }
        self.present.insert(project_dir.to_path_buf(), present);
        self.generation += 1;
    }

    /// The project at `project_dir` closed. The faces stay with their
    /// file: a reopened project finds the file loaded and reads none again.
    pub(crate) fn forget_project(&mut self, project_dir: &Path) {
        self.present.remove(project_dir);
        self.said_missing
            .retain(|(board, _)| !board.starts_with(project_dir));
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
    pub(crate) fn lookup(&self, project_dir: Option<&Path>, wanted: &FaceWanted) -> FaceLookup<'_> {
        let Some(present) = project_dir.and_then(|dir| self.present.get(dir)) else {
            return match project_dir {
                Some(_) => FaceLookup::Unknown,
                None => FaceLookup::Missing,
            };
        };
        let files = (present.iter()).filter_map(|(file, listed)| {
            let faces = self.by_file.get(file)?;
            Some(ListedFile { faces, listed })
        });
        pcb_geom::project_face_lookup(files, wanted)
    }

    /// Whether `key` (a family or a string) on the board at `board` is
    /// said for the first time; later calls for the pair say no.
    pub(crate) fn first_missing_note(&mut self, board: &Path, key: &str) -> bool {
        self.said_missing
            .insert((board.to_path_buf(), key.to_string()))
    }

    /// `key` on the board at `board` no longer applies: the next
    /// [`Self::first_missing_note`] for it says yes again.
    pub(crate) fn forget_note(&mut self, board: &Path, key: &str) {
        if self.said_missing.is_empty() {
            return;
        }
        self.said_missing
            .remove(&(board.to_path_buf(), key.to_string()));
    }
}

#[cfg(test)]
#[path = "board_faces_tests.rs"]
mod tests;
