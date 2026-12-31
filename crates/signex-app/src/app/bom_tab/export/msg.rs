//! What happened in the export part of BOM Studio: the popover, a file the
//! person picked to save to, and a `.snxbom` picked or read to open.

use std::path::PathBuf;
use std::sync::Arc;

use signex_types::bom_snapshot::Snapshot;

use super::settled::MadeFrom;
use super::state::Alternates;
use crate::app::state::ProjectId;

/// The three files the popover writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    Csv,
    Xlsx,
    Snapshot,
}

/// A file made at the moment of the request, waiting for its place.
#[derive(Debug, Clone)]
pub enum Prepared {
    /// The bytes of a CSV or an XLSX.
    Sheet(ExportKind, Arc<Vec<u8>>),
    /// A snapshot; its project path is made relative to the file's folder
    /// when the place is known.
    Snapshot(Box<Snapshot>),
}

/// An export event of BOM Studio.
#[derive(Debug, Clone)]
pub enum ExportEvent {
    /// The Export button was pressed, or a press outside closed its popover.
    MenuToggled { project_id: ProjectId },
    AlternatesPicked {
        project_id: ProjectId,
        alternates: Alternates,
    },
    /// CSV…, XLSX… or Save as .snxbom… was pressed.
    FileRequested {
        project_id: ProjectId,
        kind: ExportKind,
    },
    /// The save dialog answered; a `path` of `None` is a cancel. `made_from`
    /// is `None` for a snapshot tab's file, which reads no project.
    FilePicked {
        file: Prepared,
        made_from: Option<MadeFrom>,
        path: Option<crate::io_ports::SavePick>,
    },
    /// Open .snxbom… was pressed.
    SnapshotOpenRequested,
    /// The open dialog answered; `None` is a cancel.
    SnapshotPicked(Option<PathBuf>),
    /// The file was read off the UI thread.
    SnapshotRead {
        path: PathBuf,
        text: Result<String, String>,
    },
}
