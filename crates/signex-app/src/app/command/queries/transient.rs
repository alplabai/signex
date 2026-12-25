//! A headless query on a project sheet that is not loaded (#2172).
//!
//! The sheet is read and held in a tabless engine only while the query
//! answers, the way Replace does for a closed sheet, then dropped: it owns no
//! path afterwards, so a later open reads the disk. No tab is made and no
//! window, focus or selection is touched. A sheet that cannot be read is named
//! in Messages and left out; `read_document` then refuses it with the reason.
//!
//! In a headless run a read that names one sheet keeps it (#4056): the sheet
//! stays loaded tabless for the rest of the run, as a sheet an agent step
//! joins does, so the `revision` the read answers is one a following edit's
//! `expect_revision` can match without `open_document`. It is never shown,
//! is written only by a save of an edit, and goes with the run. Project-wide
//! searches still drop what they load, and the app's agent channel keeps
//! today's answer (`revision: null`).

use std::path::{Path, PathBuf};

use iced::Task;

use super::{CommandArgs, CommandOutcome, OperandValue, query_command_ids};
use crate::app::document_ids::{DocumentEntry, DocumentKind};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// The queries that read the one document their `document` operand names.
const ONE_DOCUMENT_READS: [&str; 4] = [
    "read_document",
    "query_pins",
    "query_net_ties",
    "find_similar_items",
];

/// Read and parse the sheet at `path`, a 1.6 sheet with its project's
/// bodies (#2212), carrying the hash of the bytes read as its source hash.
fn read_sheet(path: &Path) -> Result<signex_types::schematic::SchematicSheet, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let hash = crate::persist::ContentHash::of(text.as_bytes()).to_raw();
    crate::app::project_bodies::parse_sheet(&text, path)
        .map(|parsed| with_source_hash(parsed.sheet, hash))
        .map_err(|error| error.to_string())
}

/// `sheet` with `hash`, the hash of the bytes it was read from.
fn with_source_hash(
    mut sheet: signex_types::schematic::SchematicSheet,
    hash: [u8; 32],
) -> signex_types::schematic::SchematicSheet {
    sheet.unknown.source_hash = Some(Box::new(hash));
    sheet
}

/// What a query's read of one sheet made: an engine loaded only for the
/// answer, or the sheet a headless read keeps (#4056).
enum SheetRead {
    Transient(Box<signex_engine::Engine>),
    Kept(Box<signex_types::schematic::SchematicSheet>),
}

impl Signex {
    /// [`Self::run_query`] for the headless entry: the unloaded project sheets
    /// the query needs are loaded for the answer and dropped after it.
    pub(crate) fn run_query_headless(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Option<(CommandOutcome, Task<Message>)> {
        run_query_headless(self, command, args)
    }

    /// The unloaded schematic documents `command` reads: the one a
    /// `read_document`, `query_pins`, `query_net_ties` (#1277) or
    /// `find_similar_items` (#3156) names, every one for `resolve` and
    /// `find_items`.
    fn unloaded_sheets_wanted(
        &self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Vec<DocumentEntry> {
        unloaded_sheets_wanted(self, command, args)
    }

    fn install_for_query(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        keep: bool,
    ) -> Vec<PathBuf> {
        install_for_query(self, command, args, keep)
    }
}

/// Whether `command` keeps the sheet it loads: a read of one document, in a
/// headless run (#4056).
fn keeps_what_it_reads(app: &Signex, command: &AppCommandId) -> bool {
    app.headless_answers().is_some() && ONE_DOCUMENT_READS.contains(&command.as_str())
}

fn run_query_headless(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Option<(CommandOutcome, Task<Message>)> {
    if !query_command_ids().any(|query| query == command.as_str()) {
        return None;
    }
    // A check writes nothing to Messages (#2199): its report names what
    // it did not read.
    app.read_wanted_document_headers_said(!super::is_check(command));
    let keep = keeps_what_it_reads(app, command);
    let installed = app.install_for_query(command, args, keep);
    let answered = app.run_query(command, args);
    for path in installed {
        app.document_state.document_ids.end_transient(&path);
        // Not `remove_engine`: that moves `documents_epoch`, which cancels
        // a person's running Annotate, Replace All or project read.
        app.document_state.engines.remove(&path);
    }
    answered
}

fn unloaded_sheets_wanted(
    app: &Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Vec<DocumentEntry> {
    let unloaded_sheet = |entry: &DocumentEntry| {
        entry.key.is_none() && entry.kind == DocumentKind::Schematic && entry.path.is_some()
    };
    match command.as_str() {
        one if ONE_DOCUMENT_READS.contains(&one) => match args.operand("document") {
            Some(OperandValue::Document(target)) => app
                .resolve_document_target(target)
                .ok()
                .filter(unloaded_sheet)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        },
        "resolve" | "find_items" => app
            .document_entries()
            .into_iter()
            .filter(unloaded_sheet)
            .collect(),
        _ => Vec::new(),
    }
}

/// Load the unloaded sheets `command` reads. Answers the paths loaded only
/// for the answer, which the caller drops after it; a sheet the read `keep`s
/// is loaded as a tabless sheet of the run instead and not answered.
fn install_for_query(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    keep: bool,
) -> Vec<PathBuf> {
    let mut installed = Vec::new();
    for entry in app.unloaded_sheets_wanted(command, args) {
        let Some(path) = entry.path else { continue };
        // A sheet a project names outside its own folder is not read.
        let owner = entry.project.as_ref().and_then(|named| {
            app.document_state
                .projects
                .iter()
                .find(|project| project.path == named.path)
        });
        if owner.is_some_and(|project| !app.may_read_referenced(project, &path)) {
            continue;
        }
        let engine = read_sheet(&path).and_then(|sheet| {
            if keep {
                return Ok(SheetRead::Kept(Box::new(sheet)));
            }
            transient_engine(sheet, &path)
        });
        match engine {
            Ok(SheetRead::Transient(engine)) => {
                app.document_state
                    .document_ids
                    .begin_transient(path.clone());
                // Not `insert_engine`: that moves `documents_epoch` (see the drop below).
                app.document_state.engines.insert(path.clone(), *engine);
                installed.push(path);
            }
            Ok(SheetRead::Kept(sheet)) => keep_read_sheet(app, &path, &sheet),
            Err(reason) => crate::diagnostics::log_warning(format!(
                "{} could not be read for the query: {reason}",
                path.display()
            )),
        }
    }
    installed
}

/// The engine of a sheet loaded only for the answer. It never saves, so the
/// hash of the bytes read goes (#2760: no snapshot carries it).
fn transient_engine(
    mut sheet: signex_types::schematic::SchematicSheet,
    path: &Path,
) -> Result<SheetRead, String> {
    sheet.take_source_hash();
    signex_engine::Engine::new_with_path(sheet, Some(path.to_path_buf()))
        .map(crate::app::engine_ids::with_app_ids)
        .map(|engine| SheetRead::Transient(Box::new(engine)))
        .map_err(|error| error.to_string())
}

/// Load `sheet`, read from `path`, tabless for the rest of the headless run,
/// as a sheet an agent step joins is (`join_agent_step`): its save compares
/// the disk with the bytes it was read from, and it is never listed as
/// transient, so the read answers its revision (#4056).
fn keep_read_sheet(app: &mut Signex, path: &Path, sheet: &signex_types::schematic::SchematicSheet) {
    // Logs why when the engine cannot be made; the read then refuses the
    // sheet as not loaded.
    app.install_tabless_engine("read", path, Some(sheet));
}
