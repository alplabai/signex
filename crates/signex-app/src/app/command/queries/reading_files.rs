//! The worker half of a query that reads files (`super::reading`): asking
//! where an open sheet resolves to, reading the wanted files through the
//! document store, and parsing each once.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_io::Failure;
use signex_types::format::SnxSchematic;
use signex_types::project::{ProjectLibSymbols, parse_project_bytes};
use signex_types::schematic::SchematicSheet;

use crate::app::core::ports::effect::{EffectResult, InstalledPorts, Issued};
use crate::app::document_ids::{NotReadable, readable_in, resolves_inside};
use crate::app::root_binding::run_effect;
use crate::app::state::SheetUnreadable;
use crate::app::state::reads::Wanted;
use crate::app::unread_sheets::UnreadReason;
use crate::io_ports::worker::run_job;

/// One file to read. `issued` is `None` for a file outside the project and
/// for a sheet without a sheet's name, which are not read: only why it is not
/// there or not taken is asked.
pub(super) struct WantedRead {
    pub(super) wanted: Wanted,
    pub(super) issued: Option<Issued>,
}

/// What a read landed as.
#[derive(Debug, Clone)]
pub(super) enum FileRead {
    Sheet(PathBuf, Result<Box<SchematicSheet>, UnreadReason>),
    /// The symbol bodies of a project file; `None` when it gave none.
    Bodies(PathBuf, Option<Arc<ProjectLibSymbols>>),
}

/// Why no file of the project can be read, whichever is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FolderLost {
    /// The folder there now is not the one that was bound.
    Changed,
    Gone,
}

/// What the store answered, or that its answer was lost.
type StoreAnswer = Result<EffectResult, String>;

/// Whether each of `sheets`, held open, may be taken by a caller confined to
/// `folder`: not one that resolves to a place outside it. Blocking; reads no
/// content.
pub(super) fn probe_sheets(
    folder: &Path,
    sheets: Vec<PathBuf>,
) -> Result<Vec<(PathBuf, bool)>, FolderLost> {
    let probe = |path: PathBuf| match resolves_inside(folder, &path) {
        Ok(()) | Err(NotReadable::NotThere(_)) => Ok((path, true)),
        Err(NotReadable::NoFolder(_)) => Err(FolderLost::Gone),
        Err(_) => Ok((path, false)),
    };
    sheets.into_iter().map(probe).collect()
}

/// Read and parse `reads`, one after the other, for a project in `folder`.
pub(super) async fn read_files(
    ports: Option<Arc<InstalledPorts>>,
    folder: PathBuf,
    reads: Vec<WantedRead>,
) -> Result<Vec<FileRead>, FolderLost> {
    let mut landed = Vec::with_capacity(reads.len());
    for WantedRead { wanted, issued } in reads {
        let answer = match issued {
            Some(issued) => Some(run_effect(ports.clone(), issued).await),
            None => None,
        };
        let (folder, asked) = (folder.clone(), wanted.clone());
        let read = run_job(move || file_read(&folder, asked, answer)).await;
        landed.push(match read {
            Ok(read) => read?,
            Err(_) => not_read(wanted, UnreadReason::ReadFailed),
        });
    }
    Ok(landed)
}

fn not_read(wanted: Wanted, reason: UnreadReason) -> FileRead {
    match wanted {
        Wanted::Sheet(path) => FileRead::Sheet(path, Err(reason)),
        Wanted::Bodies(path) => FileRead::Bodies(path, None),
    }
}

/// The wanted file parsed, or why it was not read. Blocking.
fn file_read(
    folder: &Path,
    wanted: Wanted,
    answer: Option<StoreAnswer>,
) -> Result<FileRead, FolderLost> {
    let bytes = match answer {
        Some(Ok(EffectResult::ReadDocument(Ok(bytes)))) => bytes,
        answer => {
            let found = readable_in(folder, wanted.path());
            let reason = match found {
                Ok(()) if !wanted.has_its_name() => UnreadReason::NotASheet,
                found => why_not_read(answer, found)?,
            };
            return Ok(not_read(wanted, reason));
        }
    };
    if bytes.len() as u64 > crate::headless::MAX_FILE_BYTES {
        return Ok(not_read(wanted, UnreadReason::Refused));
    }
    Ok(match wanted {
        Wanted::Sheet(path) => FileRead::Sheet(path, parsed_sheet(bytes)),
        Wanted::Bodies(path) => {
            let bodies = bodies_in(&path, &bytes);
            FileRead::Bodies(path, bodies)
        }
    })
}

/// Why a file has no bytes, from what the store answered (`None`: it was not
/// asked) and what is found at the path now. The store answers a link out of
/// the folder and a folder that was replaced alike; the path tells them
/// apart.
fn why_not_read(
    answer: Option<StoreAnswer>,
    found: Result<(), NotReadable>,
) -> Result<UnreadReason, FolderLost> {
    if matches!(found, Err(NotReadable::NoFolder(_))) {
        return Err(FolderLost::Gone);
    }
    let is_there = !matches!(found, Err(NotReadable::NotThere(_)));
    let failure = match answer {
        None if is_there => return Ok(UnreadReason::Refused),
        None => return Ok(UnreadReason::Missing),
        Some(Ok(EffectResult::ReadDocument(Err(failure)))) => failure,
        Some(_) => return Ok(UnreadReason::ReadFailed),
    };
    Ok(match (failure, found) {
        (Failure::RefusedReference, Err(NotReadable::NotThere(_)))
        | (Failure::NotFound | Failure::MissingParentDir, _) => UnreadReason::Missing,
        (Failure::RefusedReference, Err(NotReadable::Outside(_)))
        | (Failure::Io(_), Err(NotReadable::NotAFile(_) | NotReadable::TooLarge { .. })) => {
            UnreadReason::Refused
        }
        // The store says it is outside the bound folder, the path says it is
        // inside this one: another folder is at the path now.
        (Failure::RefusedReference, _) => return Err(FolderLost::Changed),
        _ => UnreadReason::ReadFailed,
    })
}

fn parsed_sheet(bytes: Vec<u8>) -> Result<Box<SchematicSheet>, UnreadReason> {
    let text = String::from_utf8(bytes).map_err(|_| UnreadReason::ReadFailed)?;
    match SnxSchematic::parse(&text) {
        Ok(parsed) => Ok(Box::new(parsed.sheet)),
        Err(error) => {
            let cause = SheetUnreadable::parse_failed(&error, error.to_string()).cause;
            Err(UnreadReason::of_cause(Some(cause)))
        }
    }
}

/// The symbol bodies in the project file `bytes` read from `path`.
fn bodies_in(path: &Path, bytes: &[u8]) -> Option<Arc<ProjectLibSymbols>> {
    let data = parse_project_bytes(path, bytes, |_| false).ok()?;
    data.gives_bodies().then(|| Arc::new(data.lib_symbols))
}
