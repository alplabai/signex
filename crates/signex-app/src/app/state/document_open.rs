//! What opening a file does (ADR-0006), as core operations of
//! [`DocumentState`]: show the document that is open already, show the one
//! held without a tab, copy a stock part, read the file, or refuse. The shell
//! reads, shows the tab and says the refusal; its side is
//! `handlers/document_files/open.rs`, `open_document.rs` of the project tree,
//! `handlers/canvas/sheet_open.rs`, `dispatch/library/editor.rs` and
//! `block_diagram/io.rs`.
//!
//! Which spelling of a path is meant was settled before these are asked.

use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use signex_types::listed_files::{may_read_as_board, may_read_as_sheet};

use super::sheet_refs::file_label;
use super::{DocumentState, ProjectId};
use crate::app::document_read::ReadJob;
use crate::app::path_ops::refusal;
use crate::app::{TabInfo, TabKind};
use crate::library::stock_copy::StockPrimitiveKind;

/// What File > Open of a sheet or a board does first.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileOpen {
    /// A tab holds it: that tab comes to the front.
    ShowTab,
    /// A save of it still runs, so it is not opened: a read now would return
    /// the old bytes as a clean tab. The save lands as its tab.
    BeingSaved,
    /// Its read runs already and lands in front; a second one would give two
    /// tabs for one document.
    AlreadyReading,
    /// Its project first ([`DocumentState::plan_companion_open`]), then what the kind's
    /// `plan_..._without_tab` says.
    WithItsProject,
}

/// What an open does with a file that no tab holds.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NoTabOpen {
    /// The unsaved document held from a closed tab gets its tab back. Reading
    /// the file would drop its edits.
    ShowHeld,
    Read,
}

/// What opening a row of the project tree does.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TreeOpen {
    /// A library whose folder is gone: its browser says so, and Remove from
    /// Project is there.
    MissingLibrary,
    /// The tab at this place holds it.
    ShowTab(usize),
    /// A save of the sheet or board still runs, so it is not opened, as
    /// [`FileOpen::BeingSaved`] says.
    BeingSaved,
    /// What the kind that claims the name does, else the library browser,
    /// else the refusal of the name.
    ByItsKind,
}

/// What opening a sheet that no tab shows does first, when it is opened by a
/// link, a jump or a step to it and not by File > Open.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SheetStart {
    /// A save of it still runs, so it is not opened, as
    /// [`FileOpen::BeingSaved`] says.
    BeingSaved,
    Read,
}

/// What becomes of the project beside a sheet or board being opened. The
/// document opens whatever this says, and also when the project cannot be
/// loaded.
#[derive(Debug)]
pub(crate) enum CompanionOpen {
    /// There is none.
    NoProject,
    /// It is being moved or rewritten: the document opens without it.
    Busy(anyhow::Error),
    Load(PathBuf),
}

/// What opening a project file does.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ProjectOpen {
    /// It is open: it becomes the active project.
    Show(ProjectId),
    /// It is not open at this path. The shell asks the disk whether an open
    /// project is the same file under another path and shows that one; else
    /// it asks [`DocumentState::check_project_read`], claims it and reads it.
    AskLinks,
}

/// What the library and the build say about a symbol or footprint to open.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PrimitiveOpenAnswers {
    /// The kind of a file of the locked stock library; `None` for any other.
    pub(crate) stock: Option<StockPrimitiveKind>,
    /// Whether this build has the footprint editor.
    pub(crate) has_footprint_editor: bool,
    /// Asked from a row of the project tree.
    pub(crate) from_tree: bool,
}

/// What opening a symbol or footprint file does.
#[derive(Debug)]
pub(crate) enum PrimitiveOpen {
    /// A stock part is read-only: a copy of it is made and opened.
    CopyStock(StockPrimitiveKind),
    /// The tab at this place holds it.
    ShowTab(usize),
    /// Its unsaved draft, held from a closed tab, gets a tab of this kind.
    ShowHeld(TabKind),
    /// The tree's own read of a symbol.
    ReadTreeSymbol,
    Read(ReadJob),
    /// This build has no footprint editor; not a failure.
    NoFootprintEditor,
}

/// What opening a block diagram does.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DiagramOpen {
    /// It is held: its tab is shown.
    Show,
    AlreadyReading,
    /// Its read counts as running from here on.
    Read,
}

/// The ways of opening that put another document in the main slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocumentSwitch {
    /// The tab of a symbol or footprint that is not in front.
    PrimitiveTab,
    /// The unsaved symbol or footprint held from a closed tab.
    HeldPrimitive,
    /// Any file that is read first.
    Read,
    /// A sheet that is held already.
    HeldSheet,
    /// The sheet of an ERC finding.
    ErcSheet,
    /// A component row, with a tab or without.
    Row,
    LibraryBrowser,
}

/// Whether `switch` may be done. While an action runs inside an undocked
/// window, that window's canvas is in the main slot, so a switch would load
/// another document into it while the window keeps its own path. Only some
/// ways of opening are refused for that.
pub(crate) fn may_switch_document(switch: DocumentSwitch, in_undocked_window: bool) -> Result<()> {
    let what = match switch {
        DocumentSwitch::PrimitiveTab => "Opening a symbol or footprint",
        DocumentSwitch::Read => "Opening a document",
        DocumentSwitch::HeldSheet => "Switching to a sheet",
        DocumentSwitch::ErcSheet => "Showing a sheet",
        DocumentSwitch::HeldPrimitive | DocumentSwitch::Row | DocumentSwitch::LibraryBrowser => {
            return Ok(());
        }
    };
    if in_undocked_window {
        bail!("{what} was not done from inside an undocked window; do it in the main window.");
    }
    Ok(())
}

/// The project opened with the sheet or board at `path`: the project file of
/// the same name beside it, if there is one.
fn companion_project(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    let stem = path
        .file_stem()
        .and_then(|segment| segment.to_str())
        .unwrap_or("");
    Some(dir.join(format!("{stem}.snxprj")))
}

/// Why the project at `path` is not opened while a run without a window edits
/// it. `pid` is `None` until the run has written its `entry`.
pub(crate) fn held_by_run(path: &Path, pid: Option<u32>, entry: &str) -> anyhow::Error {
    let file = file_label(path);
    let Some(pid) = pid else {
        return anyhow!(
            "{file} is being edited by another signex-cli run, so it was not opened. \
             Open it again when that run has ended."
        );
    };
    anyhow!(
        "{file} is being edited by a headless signex-cli run (process {pid}), so it was \
         not opened. Open it again when that run has ended; if none is running, \
         remove {entry}"
    )
}

impl DocumentState {
    /// Refuse to start on `path` (`outcome` is "opened", ...) while a rename
    /// or delete of it, of a directory above it or of a file under it runs.
    pub(crate) fn refuse_start_while_path_op(&self, path: &Path, outcome: &str) -> Result<()> {
        match self.pending_path_ops.blocking_start(path) {
            Some(conflict) => Err(anyhow!(refusal(&conflict, path, outcome))),
            None => Ok(()),
        }
    }

    /// Whether a sheet or board at `path`, which no tab shows, waits for a
    /// running save of it ([`FileOpen::BeingSaved`]) when it is opened by
    /// another way than File > Open. A History restore writes under a save's
    /// claim too, but gives the restored version to a tab reopened meanwhile
    /// without edits (#859), so these ways do not wait for it.
    fn waits_for_save(&self, path: &Path) -> bool {
        self.document_saves.is_saving(path) && !self.pending_restores.contains(path)
    }

    /// What opening the sheet at `path` by a link, a jump or a step to it does
    /// first, once no tab was found to show it: a rename or delete of the file
    /// is asked about before a running save of it. A running read is found
    /// when the shell claims the read.
    pub(crate) fn plan_sheet_start(&self, path: &Path) -> Result<SheetStart> {
        self.refuse_start_while_path_op(path, "opened")?;
        if self.waits_for_save(path) {
            return Ok(SheetStart::BeingSaved);
        }
        Ok(SheetStart::Read)
    }

    /// What File > Open of the sheet or board at `path` does first, asked in
    /// this order: a rename or delete of the file, its tab, a running save of
    /// it, a running read of it.
    pub(crate) fn plan_file_open(&mut self, path: &Path) -> Result<FileOpen> {
        self.refuse_start_while_path_op(path, "opened")?;
        if self.tab_holding(path).is_some() {
            return Ok(FileOpen::ShowTab);
        }
        if self.document_saves.is_saving(path) {
            return Ok(FileOpen::BeingSaved);
        }
        if self.pending_opens.contains(path) {
            // One started behind the person's tab: they asked for the
            // document now, so it comes to the front when it lands (#3044).
            self.bring_pending_open_forward(path);
            return Ok(FileOpen::AlreadyReading);
        }
        Ok(FileOpen::WithItsProject)
    }

    /// What a double click on the project tree's row of the file at `path`
    /// does, asked in this order: a rename or delete of the file, a library
    /// whose folder is gone, its tab, a running save of a sheet or board,
    /// then its kind. `is_missing_library` looks at the disk, after the
    /// refusal.
    ///
    /// A sheet or board whose file would be read is refused during its save, as
    /// [`Self::plan_file_open`] refuses it, but not during its History restore.
    /// One held unsaved gets its tab back, as nothing is read. A running read
    /// is found when the shell claims the read.
    pub(crate) fn plan_tree_open(
        &self,
        path: &Path,
        is_missing_library: impl FnOnce(&Path) -> bool,
    ) -> Result<TreeOpen> {
        self.refuse_start_while_path_op(path, "opened")?;
        if is_missing_library(path) {
            return Ok(TreeOpen::MissingLibrary);
        }
        if let Some(tab) = self.tab_holding(path) {
            return Ok(TreeOpen::ShowTab(tab));
        }
        let reads_sheet =
            may_read_as_sheet(path).is_ok() && self.plan_sheet_without_tab(path) == NoTabOpen::Read;
        let reads_board =
            may_read_as_board(path).is_ok() && self.plan_board_without_tab(path) == NoTabOpen::Read;
        if (reads_sheet || reads_board) && self.waits_for_save(path) {
            return Ok(TreeOpen::BeingSaved);
        }
        Ok(TreeOpen::ByItsKind)
    }

    /// What becomes of the project of the sheet or board at `path`, which is
    /// being opened. `is_nothing_at` looks at the disk; a rename or delete of
    /// the project is asked about only when its file is there.
    pub(crate) fn plan_companion_open(
        &self,
        path: &Path,
        is_nothing_at: impl FnOnce(&Path) -> bool,
    ) -> CompanionOpen {
        let Some(companion) = companion_project(path) else {
            return CompanionOpen::NoProject;
        };
        if is_nothing_at(&companion) {
            return CompanionOpen::NoProject;
        }
        match self.refuse_start_while_path_op(&companion, "opened") {
            Ok(()) => CompanionOpen::Load(companion),
            Err(refusal) => CompanionOpen::Busy(refusal),
        }
    }

    /// The tab that holds the document at `path`.
    pub(crate) fn tab_holding(&self, path: &Path) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.path == path)
    }

    /// An open of the sheet at `path`, which no tab holds. One held without
    /// edits is stale: its file is read.
    pub(crate) fn plan_sheet_without_tab(&self, path: &Path) -> NoTabOpen {
        if self.holds_unsaved_sheet(path) {
            NoTabOpen::ShowHeld
        } else {
            NoTabOpen::Read
        }
    }

    /// The same for a board. One is held only when its tab closed unsaved
    /// (#2149).
    pub(crate) fn plan_board_without_tab(&self, path: &Path) -> NoTabOpen {
        if self.parked_pcb_boards.contains_key(path) {
            NoTabOpen::ShowHeld
        } else {
            NoTabOpen::Read
        }
    }

    /// What opening the project at `path` does.
    pub(crate) fn plan_project_open(&self, path: &Path) -> Result<ProjectOpen> {
        // A new library path would mount under a rename that may roll back.
        self.refuse_start_while_path_op(path, "opened")?;
        let open = self.projects.iter().find(|project| project.path == path);
        Ok(open.map_or(ProjectOpen::AskLinks, |open| ProjectOpen::Show(open.id)))
    }

    /// May the project at `path`, open under no path, be read now? Not while
    /// a save of the file still runs, for a project closed since: that would
    /// load the old bytes as clean. Asked last, so an open project is shown
    /// though that save runs.
    pub(crate) fn check_project_read(&self, path: &Path) -> Result<()> {
        if self.document_saves.is_saving(path) {
            bail!(
                "A save to that project file is still running, so it was not opened; \
                 try again once it finishes: {}",
                file_label(path)
            );
        }
        Ok(())
    }

    /// What opening the symbol or footprint at `path` does, asked in this
    /// order: a stock file, its tab, its unsaved draft, then the file. An
    /// unsaved draft is shown even when its file is gone; one without edits
    /// is stale and is replaced by the read.
    pub(crate) fn plan_primitive_open(
        &self,
        path: &Path,
        answers: PrimitiveOpenAnswers,
    ) -> Result<PrimitiveOpen> {
        if let Some(kind) = answers.stock {
            // The copy would open in the footprint editor too.
            let opens = kind == StockPrimitiveKind::Symbol || answers.has_footprint_editor;
            return Ok(if opens {
                PrimitiveOpen::CopyStock(kind)
            } else {
                PrimitiveOpen::NoFootprintEditor
            });
        }
        if let Some(tab) = self.tab_holding(path) {
            return Ok(PrimitiveOpen::ShowTab(tab));
        }
        if let Some(kind) = self.unsaved_draft_kind(path) {
            return Ok(PrimitiveOpen::ShowHeld(kind));
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        Ok(match ext.as_str() {
            "snxsym" if answers.from_tree => PrimitiveOpen::ReadTreeSymbol,
            "snxsym" => PrimitiveOpen::Read(ReadJob::DirectSymbol),
            "snxfpt" if answers.has_footprint_editor => PrimitiveOpen::Read(ReadJob::Footprint {
                from_tree: answers.from_tree,
            }),
            "snxfpt" => PrimitiveOpen::NoFootprintEditor,
            other => bail!(
                "{} is not a symbol or footprint file (.{other})",
                path.display()
            ),
        })
    }

    /// The tab kind of the unsaved symbol or footprint draft held at `path`.
    fn unsaved_draft_kind(&self, path: &Path) -> Option<TabKind> {
        if !self.is_document_dirty(path) {
            None
        } else if self.symbol_editors.contains_key(path) {
            Some(TabKind::SymbolEditor(path.to_path_buf()))
        } else if self.footprint_editors.contains_key(path) {
            Some(TabKind::FootprintEditor(path.to_path_buf()))
        } else {
            None
        }
    }

    /// Give the draft held at `path` a new active tab of `kind`; the draft
    /// and its edits stay as they are.
    pub(crate) fn reattach_held_draft(&mut self, path: PathBuf, kind: TabKind) {
        let title = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.show_in_new_tab(path, title, kind);
    }

    /// Show the document at `path` in a new active tab of `kind`, which is
    /// not a sheet's: no sheet stays in view behind it.
    pub(super) fn show_in_new_tab(&mut self, path: PathBuf, title: String, kind: TabKind) {
        let project_id = self.project_for_path(&path).map(|project| project.id);
        self.tabs.push(TabInfo {
            title,
            path,
            project_id,
            kind,
        });
        self.active_tab = self.tabs.len() - 1;
        self.active_path = None;
    }

    /// What opening the block diagram at `path` does.
    pub(crate) fn plan_diagram_open(&mut self, path: &Path) -> DiagramOpen {
        if self.block_diagrams.editors.contains_key(path) {
            return DiagramOpen::Show;
        }
        if self.block_diagrams.opening.insert(path.to_path_buf()) {
            DiagramOpen::Read
        } else {
            DiagramOpen::AlreadyReading
        }
    }

    /// The document open in a tab whose file is `real`, the file `path` leads
    /// to through a link: an open of `path` shows that one instead.
    pub(crate) fn open_through_link(&self, path: &Path, real: &Path) -> Option<PathBuf> {
        (self.document_saves).alias_of(path, real, |held| self.tab_holding(held).is_some())
    }
}

#[cfg(test)]
#[path = "document_open_tests.rs"]
mod tests;
