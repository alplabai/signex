//! The power rail renames waiting and running: plain state, UI-free
//! (ADR-0006). The steps that read and write sheets are in `app::rail_rename`.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::path_key::CaseFold;
use signex_types::project::ChannelNaming;
use signex_types::schematic::SchematicSheet;

use crate::app::core::file_stamp::DiskStamps;
use crate::app::core::project_id::ProjectId;

/// One rename: the port typed in, and the rail's old and new names.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RailRename {
    pub(crate) sheet: PathBuf,
    pub(crate) port: uuid::Uuid,
    pub(crate) old: String,
    pub(crate) new: String,
    /// Reads started and superseded so far.
    pub(crate) attempts: u8,
    /// Typed in the editor on the sheet: a close or a quit holds until it is
    /// done (#4571). One typed in Properties goes with its sheet (#3320).
    pub(crate) is_typed_in_place: bool,
}

impl RailRename {
    pub(crate) fn new(sheet: PathBuf, port: uuid::Uuid, old: String, new: String) -> Self {
        Self {
            sheet,
            port,
            old,
            new,
            attempts: 0,
            is_typed_in_place: false,
        }
    }
}

/// The project as the read found it.
#[derive(Debug, Default)]
pub struct RailRead {
    /// The project's sheets an engine held when the read started.
    pub(crate) open: Vec<PathBuf>,
    /// The closed sheets holding the rail.
    pub(crate) loaded: HashMap<PathBuf, SchematicSheet>,
    /// The stamp of each `loaded` file, taken just before it was read.
    pub(crate) stamps: DiskStamps,
    /// Sheets that exist but could not be parsed: `(path, why)`.
    pub(crate) unreadable: Vec<(PathBuf, String)>,
    /// For [`RailCheck`]: the path the project lists each `open` sheet under.
    pub(crate) listed: HashMap<PathBuf, PathBuf>,
    /// For [`RailCheck`]: the closed sheets not holding the rail.
    pub(crate) others: HashMap<PathBuf, SchematicSheet>,
    /// For [`RailCheck`]: the declared pages the root does not reach.
    pub(crate) pages_outside: Vec<PathBuf>,
    /// For [`RailCheck`]: the sheets placed or declared that are not there or
    /// are refused, as their references name them.
    pub(crate) missing: Vec<String>,
}

/// A finished rename whose project's nets are still to be compared, before
/// and after it. Sheets are under the paths the project lists them by.
pub(crate) struct RailCheck {
    pub(crate) rename: RailRename,
    pub(crate) read: Arc<RailRead>,
    /// The open sheets just before the rename.
    pub(crate) before: HashMap<PathBuf, SchematicSheet>,
    /// The sheets it changed, just after.
    pub(crate) after: HashMap<PathBuf, SchematicSheet>,
    pub(crate) root: PathBuf,
    /// The folder sheet keys are made relative to.
    pub(crate) base: Option<PathBuf>,
    pub(crate) fold: CaseFold,
    pub(crate) naming: ChannelNaming,
}

/// The rename whose read is running.
pub(crate) struct RunningRename {
    pub(crate) job: u64,
    pub(crate) rename: RailRename,
    pub(crate) epoch: u64,
    pub(crate) project: ProjectId,
    pub(crate) read: Option<Arc<RailRead>>,
}

/// Renames waiting for their project's sheets, one running at a time.
#[derive(Default)]
pub struct RailRenames {
    pub(crate) queue: VecDeque<RailRename>,
    pub(crate) running: Option<RunningRename>,
    pub(crate) next_job: u64,
    /// Finished renames whose nets the update loop has yet to compare.
    pub(crate) checks: Vec<RailCheck>,
}

impl RailRenames {
    pub(crate) fn is_running(&self, job: u64) -> bool {
        self.running.as_ref().is_some_and(|r| r.job == job)
    }

    /// The sheets with a rename typed in place, waiting or running.
    pub(crate) fn sheets_typed_in_place(&self) -> impl Iterator<Item = &Path> {
        let running = self.running.as_ref().map(|r| &r.rename);
        (self.queue.iter().chain(running))
            .filter(|rename| rename.is_typed_in_place)
            .map(|rename| rename.sheet.as_path())
    }

    /// Forget the renames typed on the sheets `matches` picks: a discard
    /// throws them away with the sheet's other edits.
    pub(crate) fn drop_where(&mut self, matches: &dyn Fn(&Path) -> bool) {
        self.queue.retain(|rename| !matches(&rename.sheet));
        if (self.running.as_ref()).is_some_and(|r| matches(&r.rename.sheet)) {
            self.running = None;
        }
    }

    /// A sheet was renamed or moved: the renames typed on it, waiting or
    /// running, follow it, so the rail is read and written under its new
    /// path (#3320). A running read is stale by then and is read again.
    pub(crate) fn rekey_sheet(&mut self, old: &Path, new: &Path) {
        let running = self.running.as_mut().map(|r| &mut r.rename);
        for rename in self.queue.iter_mut().chain(running) {
            if rename.sheet == old {
                rename.sheet = new.to_path_buf();
            }
        }
    }
}
