//! Which sheet placements a netlist export walks, and whether a remembered
//! placement still exists.
//!
//! The `.NET` file keys every component on its designator, and a sheet file
//! placed twice can carry a different designator per placement (#829), so the
//! exporter needs one entry per placement, not one per file. The placement
//! list and the page copies are built by `signex_output::context`.

use std::path::{Path, PathBuf};

use signex_net::{ChannelDesignators, SheetOccurrence};

use crate::app::state::scope::CaseFold;
pub(crate) use signex_output::context::{netlist_placements, stamp_channel_designators};
use signex_types::schematic::{InstancePath, SchematicSheet};

/// The occurrences the stitcher walked, with how sheet paths key against them:
/// the authority on whether a remembered placement (#1133) still exists. A
/// sheet-symbol deletion, a rebind to another file, an undo or a reload all
/// change the walk, so a placement recorded earlier is checked here, not
/// trusted.
#[derive(Default)]
pub(crate) struct LiveOccurrences {
    occurrences: Vec<SheetOccurrence>,
    keying: Option<(Option<PathBuf>, CaseFold)>,
    channels: ChannelDesignators,
}

impl LiveOccurrences {
    pub(super) fn new(
        occurrences: Vec<SheetOccurrence>,
        keying: Option<(Option<PathBuf>, CaseFold)>,
        channels: ChannelDesignators,
    ) -> Self {
        Self {
            occurrences,
            keying,
            channels,
        }
    }

    /// Give a page's render copy its channel designators at `placement`.
    pub(super) fn stamp_channels(&self, sheet: &mut SchematicSheet, placement: &InstancePath) {
        self.channels.stamp(sheet, placement);
    }

    /// Whether the walk reached the sheet at `path` through `placement`. With
    /// no derived hierarchy nothing is live.
    pub(crate) fn contains(&self, path: &Path, placement: &InstancePath) -> bool {
        let Some((base_dir, fold)) = &self.keying else {
            return false;
        };
        let key = crate::app::project_sheets::sheet_key_with(path, base_dir.as_deref(), *fold);
        self.occurrences
            .iter()
            .any(|o| o.key == key && &o.instance_path == placement)
    }
}
