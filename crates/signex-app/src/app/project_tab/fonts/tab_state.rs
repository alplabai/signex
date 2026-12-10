//! The Project tab Fonts section's own state (#1178, mockup row 205): the
//! licenses as typed, the last refusal and whether a file is being copied.
//! The section's adapter state, outside the core (ADR-0006 H7); never saved.

use std::collections::{HashMap, HashSet};

use signex_i18n_ids::Translatable;

/// The Fonts section's state, per project.
#[derive(Debug, Clone, Default)]
pub struct FontsTabState {
    /// Licenses as typed, by family (lower case), until Enter commits them
    /// or a section switch shows the stored values again.
    pub license_drafts: HashMap<String, String>,
    /// Why the last add or edit was refused; cleared by the next one.
    pub problem: Option<Translatable>,
    /// A file is being read and copied.
    pub adding: bool,
    /// Unlisted copies being removed on a worker.
    pub removals: usize,
    /// Listed font files the last read of the folder did not find (#3358).
    pub missing_files: Vec<String>,
    /// Font files a read of this tab refused (a name the machine has, a
    /// family the project does not list for the file): not read or warned
    /// about again until the project is reopened. What is already in the
    /// font system, and the caps, are process-wide (`fonts::project_fonts`).
    pub rejected_files: HashSet<String>,
    /// The texts of the project's sheets by family, with the sheet content
    /// epoch it was read at (#3455, the Used by column); `None` until read.
    pub uses: Option<(u64, std::sync::Arc<signex_types::schematic::FontUses>)>,
    /// The sheet content epoch of the Used by read under way, so the
    /// in-view refresh starts one read per epoch.
    pub uses_reading: Option<u64>,
}

impl FontsTabState {
    /// Whether a font file is being copied into the project or removed from
    /// it: a branch switch waits for it.
    pub(crate) fn is_writing(&self) -> bool {
        self.adding || self.removals > 0
    }

    /// Forget what was typed: the boxes show the stored values again.
    pub(crate) fn clear_drafts(&mut self) {
        self.license_drafts.clear();
        self.problem = None;
    }
}
