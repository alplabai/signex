//! The worker half of a query that reads files (`super::reading`): asking
//! where an open sheet resolves to, reading the wanted files through the
//! document store, and parsing each once.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_io::Failure;
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::pcb::PcbBoard;
use signex_types::project::{ProjectError, ProjectLibSymbols, parse_project_bytes};
use signex_types::schematic::SchematicSheet;

use crate::app::core::ports::effect::{EffectResult, InstalledPorts, Issued};
use crate::app::document_ids::{NotReadable, readable_in, resolves_inside};
use crate::app::root_binding::run_effect;
use crate::app::state::SheetUnreadable;
use crate::app::state::reads::{BoardUnread, BodiesRead, Wanted};
use crate::app::unread_sheets::UnreadReason;
use crate::io_ports::worker::run_job;

/// One file to read. `issued` is `None` for a file outside the project and
/// for a sheet or a board without the name of one, which are not read: only
/// why it is not there or not taken is asked.
pub(super) struct WantedRead {
    pub(super) wanted: Wanted,
    pub(super) issued: Option<Issued>,
}

/// What a read landed as.
#[derive(Debug, Clone)]
pub(super) enum FileRead {
    Sheet(PathBuf, Result<Box<SchematicSheet>, UnreadReason>),
    /// The symbol bodies of a project file.
    Bodies(PathBuf, BodiesRead),
    /// The board, or why it was not read.
    Board(PathBuf, Result<Arc<PcbBoard>, BoardUnread>),
}

/// What a read landed as, and the text of the system or the parser when the
/// file was not read.
struct Found {
    read: FileRead,
    said: Option<String>,
}

impl From<FileRead> for Found {
    fn from(read: FileRead) -> Self {
        Self { read, said: None }
    }
}

/// A file that did not parse: its reason word and the parser's text.
type NotParsed = (UnreadReason, String);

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
        Ok(()) | Err(NotReadable::NotThere(_) | NotReadable::Unresolved(_)) => Ok((path, true)),
        Err(NotReadable::NoFolder(_)) => Err(FolderLost::Gone),
        Err(_) => Ok((path, false)),
    };
    sheets.into_iter().map(probe).collect()
}

/// Read and parse `reads`, one after the other, for a project in `folder`.
/// With `logs_texts`, and for a board always, the text of a failed read goes
/// to Messages; the worker logs it, so the reply to a command client does not
/// carry it.
pub(super) async fn read_files(
    ports: Option<Arc<InstalledPorts>>,
    folder: PathBuf,
    reads: Vec<WantedRead>,
    logs_texts: bool,
) -> Result<Vec<FileRead>, FolderLost> {
    let mut landed = Vec::with_capacity(reads.len());
    for WantedRead { wanted, issued } in reads {
        let answer = match issued {
            Some(issued) => Some(run_effect(ports.clone(), issued).await),
            None => None,
        };
        let (folder, asked) = (folder.clone(), wanted.clone());
        let read = run_job(move || {
            let found = file_read(&folder, asked, answer)?;
            if logs_texts || matches!(found.read, FileRead::Board(..)) {
                log_text(&found);
            }
            Ok::<FileRead, FolderLost>(found.read)
        })
        .await;
        landed.push(match read {
            Ok(read) => read?,
            Err(_) => not_read(wanted, UnreadReason::ReadFailed),
        });
    }
    Ok(landed)
}

/// Log why a file was not read, in the words of the system or the parser.
/// The project file named for symbol bodies may be another project's, so its
/// path is left out.
fn log_text(found: &Found) {
    let Some(said) = &found.said else {
        return;
    };
    let not_read = |path: &Path, reason: UnreadReason| {
        format!(
            "{} was not read ({}): {said}",
            path.display(),
            reason.as_str()
        )
    };
    let line = match &found.read {
        FileRead::Sheet(path, Err(reason)) => not_read(path, *reason),
        FileRead::Board(path, Err(why)) => not_read(path, why.reason),
        FileRead::Bodies(_, Err(reason)) => format!(
            "The project file a sheet names for its symbols was not read ({}): {said}",
            reason.as_str()
        ),
        FileRead::Sheet(_, Ok(_)) | FileRead::Bodies(_, Ok(_)) | FileRead::Board(_, Ok(_)) => {
            return;
        }
    };
    crate::diagnostics::log_worded_warning(line);
}

fn not_read(wanted: Wanted, reason: UnreadReason) -> FileRead {
    match wanted {
        Wanted::Sheet(path) => FileRead::Sheet(path, Err(reason)),
        Wanted::Bodies(path) => FileRead::Bodies(path, Err(reason)),
        Wanted::Board(path) => FileRead::Board(path, Err(reason.into())),
    }
}

/// The wanted file parsed, or why it was not read. Blocking.
fn file_read(
    folder: &Path,
    wanted: Wanted,
    answer: Option<StoreAnswer>,
) -> Result<Found, FolderLost> {
    let bytes = match answer {
        Some(Ok(EffectResult::ReadDocument(Ok(bytes)))) => bytes,
        answer => {
            let found = readable_in(folder, wanted.path());
            if found.is_ok()
                && let Some((reason, rule)) = wanted.misnamed()
            {
                let (read, said) = (not_read(wanted, reason), Some(rule));
                return Ok(Found { read, said });
            }
            let said = answer.as_ref().and_then(store_text);
            let reason = why_not_read(answer, found)?;
            let read = not_read(wanted, reason);
            return Ok(Found { read, said });
        }
    };
    let size = bytes.len() as u64;
    if size > crate::headless::MAX_FILE_BYTES {
        return Ok(not_read(wanted, UnreadReason::OverLimit { bytes: size }).into());
    }
    Ok(match wanted {
        Wanted::Sheet(path) => {
            let (sheet, said) = text_apart(parsed_sheet(bytes));
            let read = FileRead::Sheet(path, sheet);
            Found { read, said }
        }
        Wanted::Board(path) => {
            let board = parsed_board(&bytes);
            let said = board.as_ref().err().map(|why| why.told.clone());
            let read = FileRead::Board(path, board);
            Found { read, said }
        }
        Wanted::Bodies(path) => {
            let (bodies, said) = text_apart(bodies_in(&path, &bytes));
            let read = FileRead::Bodies(path, bodies);
            Found { read, said }
        }
    })
}

/// The system's text in a failed answer of the store.
fn store_text(answer: &StoreAnswer) -> Option<String> {
    match answer {
        Ok(EffectResult::ReadDocument(Err(Failure::Io(text)))) | Err(text) => Some(text.clone()),
        Ok(_) => None,
    }
}

/// What was parsed or its reason word, and the parser's text beside it.
fn text_apart<T>(parsed: Result<T, NotParsed>) -> (Result<T, UnreadReason>, Option<String>) {
    match parsed {
        Ok(parsed) => (Ok(parsed), None),
        Err((reason, said)) => (Err(reason), Some(said)),
    }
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
    let failure = match answer {
        None => {
            let why = found.as_ref().err().map(UnreadReason::of_refusal);
            return Ok(why.unwrap_or(UnreadReason::Refused));
        }
        Some(Ok(EffectResult::ReadDocument(Err(failure)))) => failure,
        Some(_) => return Ok(UnreadReason::ReadFailed),
    };
    Ok(match (failure, found) {
        (Failure::NotFound | Failure::MissingParentDir, _) => UnreadReason::Missing,
        (
            Failure::RefusedReference,
            Err(
                why @ (NotReadable::NotThere(_)
                | NotReadable::Unresolved(_)
                | NotReadable::Outside(_)),
            ),
        )
        | (Failure::Io(_), Err(why @ (NotReadable::NotAFile(_) | NotReadable::TooLarge { .. }))) => {
            UnreadReason::of_refusal(&why)
        }
        // The store says it is outside the bound folder, the path says it is
        // inside this one: another folder is at the path now.
        (Failure::RefusedReference, _) => return Err(FolderLost::Changed),
        _ => UnreadReason::ReadFailed,
    })
}

fn parsed_sheet(bytes: Vec<u8>) -> Result<Box<SchematicSheet>, NotParsed> {
    let text =
        String::from_utf8(bytes).map_err(|error| (UnreadReason::ReadFailed, error.to_string()))?;
    match SnxSchematic::parse(&text) {
        Ok(parsed) => Ok(Box::new(parsed.sheet)),
        Err(error) => {
            let failed = SheetUnreadable::parse_failed(&error, error.to_string());
            Err((UnreadReason::of_cause(Some(failed.cause)), failed.detail))
        }
    }
}

fn parsed_board(bytes: &[u8]) -> Result<Arc<PcbBoard>, BoardUnread> {
    let text = std::str::from_utf8(bytes).map_err(|error| BoardUnread {
        reason: UnreadReason::ReadFailed,
        told: error.to_string(),
    })?;
    SnxPcb::parse(text)
        .map(|parsed| Arc::new(parsed.board))
        .map_err(|error| BoardUnread::not_parsed(&error))
}

/// The symbol bodies in the project file `bytes` read from `path`, if it
/// gives any. One that does not parse was not read; its text leaves the path
/// out.
fn bodies_in(path: &Path, bytes: &[u8]) -> Result<Option<Arc<ProjectLibSymbols>>, NotParsed> {
    let data = parse_project_bytes(path, bytes, |_| false).map_err(|error| {
        let said = match error {
            ProjectError::Corrupt { reason, .. } => reason,
            ProjectError::UnsupportedFormat { source, .. }
            | ProjectError::ReadOnly { source, .. } => source.to_string(),
            ProjectError::Io { source, .. } => source.to_string(),
            ProjectError::NotFound(_) => "it is not there".to_string(),
            ProjectError::UnsupportedExtension(kind) => format!("its extension is .{kind}"),
        };
        (UnreadReason::ReadFailed, said)
    })?;
    Ok(data.gives_bodies().then(|| Arc::new(data.lib_symbols)))
}
