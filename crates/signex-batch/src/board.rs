//! The project's saved board, read through the file port.
//!
//! `ProjectData::pcb_file` names the board relative to the project folder.
//! It is read as the app's headless board read does (`read_board` with a
//! confinement): the file must lie inside the project folder, and a board
//! the project declares but cannot hand over is an error, not a quiet skip.

use std::fmt;
use std::path::{Path, PathBuf};

use signex_net::assemble::{DeclaredPageRefusalKind, resolve_declared_page};
use signex_types::format::SnxPcb;
use signex_types::listed_files::may_read_as_board;
use signex_types::pcb::PcbBoard;

use crate::files::{FileError, MAX_FILE_BYTES, ProjectFiles};
use crate::project::Project;

#[cfg(test)]
mod tests;

/// The board a project declares, parsed.
pub(crate) struct LoadedBoard {
    /// The board file, inside the project folder.
    pub(crate) path: PathBuf,
    pub(crate) board: PcbBoard,
    /// Said on stderr when the board was saved by a newer Signex: it is read
    /// as it is, and a key this build does not know is not in it.
    pub(crate) note: Option<String>,
}

/// Why a declared board was not read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BoardLoadError {
    /// The declared path is outside the project folder (by its text or
    /// through a link): never read.
    Refused {
        entry: String,
        project: PathBuf,
        reason: &'static str,
    },
    /// The file's name is not a board's: never read.
    Misnamed {
        path: PathBuf,
        why: String,
    },
    /// The port could not give the file, which includes a file that is not
    /// there: the project declares a board, so its absence is a failure.
    Unreadable {
        path: PathBuf,
        why: FileError,
    },
    NotUtf8 {
        path: PathBuf,
    },
    Unparsable {
        path: PathBuf,
        why: String,
    },
}

impl fmt::Display for BoardLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused {
                entry,
                project,
                reason,
            } => write!(
                f,
                "the board '{entry}' of the project in {} was not read: {reason}",
                project.display()
            ),
            Self::Misnamed { path, why } => write!(f, "{} {why}", path.display()),
            Self::Unreadable { path, why } => {
                write!(f, "{} could not be read: {why}", path.display())
            }
            Self::NotUtf8 { path } => write!(f, "{} is not UTF-8 text", path.display()),
            Self::Unparsable { path, why } => {
                write!(f, "{} could not be parsed: {why}", path.display())
            }
        }
    }
}

impl std::error::Error for BoardLoadError {}

/// The project's board: `Ok(None)` when it declares none.
pub(crate) fn load_board(
    files: &dyn ProjectFiles,
    project: &Project,
) -> Result<Option<LoadedBoard>, BoardLoadError> {
    let Some(entry) = project.data.pcb_file.as_deref().map(str::trim) else {
        return Ok(None);
    };
    if entry.is_empty() {
        return Ok(None);
    }
    let refused = |reason| BoardLoadError::Refused {
        entry: entry.to_string(),
        project: project.dir.clone(),
        reason,
    };
    let path = resolve_declared_page(&project.dir, entry).map_err(|refusal| {
        refused(match refusal.kind {
            DeclaredPageRefusalKind::Absolute => "it is an absolute path",
            _ => "it leaves the project folder",
        })
    })?;
    if files.escapes_through_symlink(&project.dir, &path) {
        return Err(refused("it leads out of the project folder through a link"));
    }
    may_read_as_board(&path).map_err(|why| BoardLoadError::Misnamed {
        path: path.clone(),
        why,
    })?;
    let bytes =
        files
            .read_capped(&path, MAX_FILE_BYTES)
            .map_err(|why| BoardLoadError::Unreadable {
                path: path.clone(),
                why,
            })?;
    let text =
        String::from_utf8(bytes).map_err(|_| BoardLoadError::NotUtf8 { path: path.clone() })?;
    let parsed = SnxPcb::parse(&text).map_err(|e| BoardLoadError::Unparsable {
        path: path.clone(),
        why: e.to_string(),
    })?;
    let note = parsed
        .is_from_newer_minor()
        .then(|| newer_note(&path, &parsed));
    Ok(Some(LoadedBoard {
        path,
        board: parsed.board,
        note,
    }))
}

fn newer_note(path: &Path, parsed: &SnxPcb) -> String {
    let token = parsed
        .board
        .unknown
        .newer_minor_source
        .as_deref()
        .unwrap_or(&parsed.format);
    format!(
        "{} was saved by a newer Signex ({token}): its outputs are made from what this build reads, and may lack what it does not know",
        path.display()
    )
}
