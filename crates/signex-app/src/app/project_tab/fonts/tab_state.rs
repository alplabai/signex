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
    /// Listed font files the last read of the folder did not find (#3358).
    pub missing_files: Vec<String>,
    /// Font files already handed to the font system, so a reload reads only
    /// the new ones.
    pub loaded_files: HashSet<String>,
    /// Font files a read refused (a name the machine has, a family the
    /// project does not list for the file, a cap): not read or warned about
    /// again, they are named by their hash.
    pub rejected_files: HashSet<String>,
}

impl FontsTabState {
    /// Forget what was typed: the boxes show the stored values again.
    pub(crate) fn clear_drafts(&mut self) {
        self.license_drafts.clear();
        self.problem = None;
    }
}
