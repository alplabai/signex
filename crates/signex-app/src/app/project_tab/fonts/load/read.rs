//! What a read of the project's font files is asked to do and what it found
//! (#3358): the plan handed to the worker, and the files it accepted,
//! kept, found missing or refused.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use signex_i18n::Translatable;
use signex_types::pcb_text_face::FaceRef;
use signex_types::project::{
    MAX_PROJECT_FONT_FILES, MAX_PROJECT_FONT_TOTAL_BYTES, ProjectFontFamily,
};

use crate::fonts::project_fonts::{LoadedContent, LoadedFace};

/// One font file read from the project's folder and accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFontFile {
    /// Relative to the project folder, as the font list stores it.
    pub path: String,
    pub bytes: Arc<Vec<u8>>,
    /// Every family name the font database registers for it.
    pub families: Vec<String>,
    /// The size of the file on disk, the whole collection when `bytes` is
    /// one face of it: what counts toward the caps.
    pub file_bytes: u64,
    /// The face's index in the file; 0 for a file handed over whole.
    pub index: usize,
    /// The size of `bytes` when they were cut out of a collection, which
    /// counts toward the byte cap too; 0 for a file handed over whole.
    pub cut_bytes: u64,
}

impl ReadFontFile {
    /// What the process-wide record keeps once this face is in the font
    /// system: a later read keeps the file and charges what this one did.
    pub fn loaded_content(&self) -> LoadedContent {
        LoadedContent {
            bytes: self.file_bytes,
            families: self.families.clone(),
            faces: vec![LoadedFace {
                index: self.index,
                families: self.families.clone(),
                cut_bytes: self.cut_bytes,
            }],
        }
    }
}

/// A file this read refused, and why, for the Messages line.
#[derive(Debug, Clone)]
pub struct RefusedFont {
    pub path: String,
    pub why: Translatable,
}

/// What reading the listed font files found.
#[derive(Debug, Clone, Default)]
pub struct ProjectFontRead {
    /// Files read and accepted now: not loaded into the font system yet.
    pub files: Vec<ReadFontFile>,
    /// Files already in the font system and still on disk; not read again.
    pub kept: Vec<String>,
    /// Listed paths with no file to read: gone, not a regular file, or not a
    /// path this build reads. A file too large or unreadable is a warning.
    pub missing: Vec<String>,
    /// Files refused now or by an earlier read; never loaded.
    pub refused: Vec<String>,
    /// The files refused by this read, for the Messages lines.
    pub warnings: Vec<RefusedFont>,
    /// Per accepted or kept path, the family names the file contains: only
    /// these can be registered for it.
    pub names: HashMap<String, Vec<String>>,
    /// The faces board strings can be drawn in (#4383), per file read now:
    /// every file named by its hash, a file the fonts tab refuses for a
    /// reserved or held name too, since a board string draws from the
    /// project's own file (maintainer decision of 2026-12-28).
    pub(crate) board_faces: Vec<(String, Vec<pcb_geom::ProjectFace>)>,
    /// What a schematic export may embed of each face of `board_faces`
    /// (#4410), checked here, off the UI thread, by file and face.
    pub(crate) export_checks: Vec<(FaceRef, signex_output::FaceCheck)>,
    /// Files read now that give board strings no face (not named by their
    /// hash, or no font this build draws from): left out of the project's
    /// board listing, so it never borrows the faces another project's file
    /// under the same name gave.
    pub(crate) board_faceless: Vec<String>,
    /// The font list the read was started for (#4408): until a read of the
    /// project's list as it is now lands, its boards wait.
    pub(crate) read_for: crate::app::core::board_faces::ListedFonts,
}

impl ProjectFontRead {
    /// Every listed path that is on disk and loaded or about to be.
    pub fn loaded_paths(&self) -> HashSet<String> {
        self.files
            .iter()
            .map(|file| file.path.clone())
            .chain(self.kept.iter().cloned())
            .collect()
    }
}

/// What to read, and what is already decided.
pub(in crate::app::project_tab::fonts) struct ReadPlan<'a> {
    pub fonts: &'a [ProjectFontFamily],
    /// Paths an earlier read of this tab refused: named by their hash, so
    /// the verdict holds and they are not read or warned about again.
    pub rejected: &'a HashSet<String>,
    /// The content already in the font system under a path (process-wide).
    pub loaded: &'a dyn Fn(&str) -> Option<LoadedContent>,
    /// Whether another open project registered a family (first argument)
    /// from different content than the file named by the second (`None`: a
    /// file not loaded yet).
    pub held_elsewhere: &'a dyn Fn(&str, Option<&str>) -> bool,
    /// Whether this project's own read already found the file under a path
    /// good for its board strings (#4383). A loaded path it did not is read
    /// again, so a file under another project's hash name is checked for
    /// this project too.
    pub board_verified: &'a dyn Fn(&str) -> bool,
    pub max_files: usize,
    pub max_total_bytes: u64,
}

fn never_held(_: &str, _: Option<&str>) -> bool {
    false
}

fn all_verified(_: &str) -> bool {
    true
}

impl<'a> ReadPlan<'a> {
    pub(in crate::app::project_tab::fonts) fn new(
        fonts: &'a [ProjectFontFamily],
        rejected: &'a HashSet<String>,
        loaded: &'a dyn Fn(&str) -> Option<LoadedContent>,
    ) -> Self {
        Self {
            fonts,
            rejected,
            loaded,
            held_elsewhere: &never_held,
            board_verified: &all_verified,
            max_files: MAX_PROJECT_FONT_FILES,
            max_total_bytes: MAX_PROJECT_FONT_TOTAL_BYTES,
        }
    }
}
