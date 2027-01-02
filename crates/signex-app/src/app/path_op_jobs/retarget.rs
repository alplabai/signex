//! The blocking half of a sheet, board or library rename, of a library
//! rename's undo and of a Save As's re-point: read what names the file, work
//! out the new bytes, and hand the store one `RetargetEntry`
//! (write-ledger.md, B3 and E2). The store checks every
//! version, moves and rewrites, and undoes the move when the project file
//! cannot follow.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Instant;

use signex_io::{
    Destination, DiskState, EndReason, Failure, MoveIntent, NotDone, OperationOutcome,
    RetargetEntry, Rewrite, StoreKey,
};
use signex_types::project::{LibraryRetarget, retarget_library_entries};

use crate::app::handlers::document_files::store_create::{StoreFiles, key_of, words};
use crate::app::handlers::document_files::version_of;
use crate::app::parent_reference_disk::{ParentDisk, ParentDiskOutcomes, Renamed, repoint_parent};
use crate::app::path_ops::{ParentSheets, ReferenceRewrite, RenameIoError};
use crate::app::project_entry_disk::{EntryPatch, patch_entry, repoint_entries};
use crate::app::state::path_op_ends::{ParentEnd, is_changed_outside, parent_end};
use crate::app::state::scope::{CaseFold, path_key_with};
use crate::persist::ContentHash;

/// Which entries of the project name the file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListedAs {
    /// A sheet, the board or the root sheet.
    Document,
    /// The project's own library.
    Library,
}

/// What the project's files must follow: `from` is now named as `to`, in
/// the same folder.
pub(crate) struct RetargetJob {
    pub from: PathBuf,
    pub to: PathBuf,
    pub listed_as: ListedAs,
    /// Move the file too. A Save As already wrote `to` and keeps `from`.
    pub is_move: bool,
    pub project_file: PathBuf,
    pub fold: CaseFold,
    /// The planned parent references, and the saved parents to scan for
    /// more: a saved reference may exist only on disk (#1849).
    pub rewrites: Vec<ReferenceRewrite>,
    pub parent_candidates: Vec<PathBuf>,
    /// The parents the completion needs that no engine holds open, read
    /// here so it never reads a file inside `update`.
    pub parents_to_read: Vec<PathBuf>,
    /// What each open document's file held when it was read or last saved:
    /// one that holds something else stops the operation (C6).
    pub known: HashMap<PathBuf, ContentHash>,
    pub deadline: Instant,
}

/// How a [`RetargetJob`] ended: what the project file took, the parents read
/// for the in-memory fallback, and what the saved parents took.
pub(crate) struct Retargeted {
    pub result: Result<EntryPatch, RenameIoError>,
    pub parents: ParentSheets,
    pub parent_disk: ParentDiskOutcomes,
}

impl From<RenameIoError> for Retargeted {
    fn from(error: RenameIoError) -> Self {
        Self {
            result: Err(error),
            parents: ParentSheets::new(),
            parent_disk: ParentDiskOutcomes::new(),
        }
    }
}

impl RetargetJob {
    /// The move of the project's own library `from` to `to`: nothing but the
    /// project names it.
    pub(crate) fn of_library(
        [from, to]: [PathBuf; 2],
        project_file: PathBuf,
        known: HashMap<PathBuf, ContentHash>,
        deadline: Instant,
    ) -> Self {
        Self {
            from,
            to,
            listed_as: ListedAs::Library,
            is_move: true,
            project_file,
            fold: CaseFold::default(),
            rewrites: Vec::new(),
            parent_candidates: Vec::new(),
            parents_to_read: Vec::new(),
            known,
            deadline,
        }
    }

    pub(crate) fn run(self, files: &StoreFiles) -> Retargeted {
        let parents = self.read_parents(files);
        let (result, parent_disk) = match self.retarget(files) {
            Ok((patch, parent_disk)) => (Ok(patch), parent_disk),
            Err(error) => (Err(error), ParentDiskOutcomes::new()),
        };
        Retargeted {
            result,
            parents,
            parent_disk,
        }
    }

    fn retarget(
        &self,
        files: &StoreFiles,
    ) -> Result<(EntryPatch, ParentDiskOutcomes), RenameIoError> {
        let moving = self.moving(files)?;
        let patch = self.patched_entry(files)?;
        let is_patched = matches!(patch, EntryPatch::Patched(..));
        // Without a move, the parents follow only a project that now lists
        // the new file, so the pair stays consistent on disk.
        let parent_disk = if self.is_move || is_patched {
            self.repointed_parents(files)?
        } else {
            ParentDiskOutcomes::new()
        };
        let plan = RetargetEntry {
            moving,
            entry: self.entry_rewrite(&patch)?,
            parents: parent_rewrites(&parent_disk)?,
            deadline: self.deadline,
        };
        if plan.keys().is_empty() {
            return Ok((patch, parent_disk));
        }
        let outcome = files.retarget(plan).map_err(RenameIoError::Os)?;
        self.settle(&outcome, patch, parent_disk)
    }

    /// The move of the file as it is now; `None` when only names follow.
    fn moving(&self, files: &StoreFiles) -> Result<Option<MoveIntent>, RenameIoError> {
        if !self.is_move {
            return Ok(None);
        }
        let read = files.read(&self.from).map_err(|why| {
            RenameIoError::Os(match self.listed_as {
                ListedAs::Document => why,
                // A library that is a folder is refused here.
                ListedAs::Library => {
                    format!("only a library that is one file can be renamed ({why})")
                }
            })
        })?;
        let bytes =
            read.ok_or_else(|| RenameIoError::Os("the file is not there any more".into()))?;
        let held = ContentHash::of(&bytes);
        self.expect_known(&self.from, held)?;
        Ok(Some(MoveIntent {
            from: key(&self.from)?,
            to: key(&self.to)?,
            version: version_of(held),
            destination: destination(&self.from, &self.to, held)?,
        }))
    }

    /// The project file with its entry for `from` naming `to`, not written.
    fn patched_entry(&self, files: &StoreFiles) -> Result<EntryPatch, RenameIoError> {
        let bytes = match files.read(&self.project_file) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Ok(EntryPatch::NoProjectFile),
            Err(why) => return Ok(EntryPatch::Unreadable(why)),
        };
        let folder = self.project_file.parent().unwrap_or(Path::new(""));
        let is_there = |name: &str| (files.read(&folder.join(name))).is_ok_and(|f| f.is_some());
        let new_name = file_name(&self.to);
        let mut library = LibraryRetarget::NotListed;
        let mut refusal = Ok(());
        let patch = patch_entry(&self.project_file, &bytes, is_there, |data, dir| {
            if self.listed_as == ListedAs::Document {
                return repoint_entries(data, dir, &self.from, &new_name, self.fold);
            }
            library = retarget_library_entries(data, &self.from, OsStr::new(&new_name));
            refusal = data.refuse_save();
            library == LibraryRetarget::Patched
        })
        .map_err(|error| RenameIoError::Os(error.to_string()))?;
        if library == LibraryRetarget::ListedAsDifferentKind {
            return Ok(EntryPatch::ListedAsShared);
        }
        if let EntryPatch::Patched(_, read) = &patch {
            refusal.map_err(|newer| RenameIoError::Os(newer.to_string()))?;
            self.expect_known(&self.project_file, *read)?;
        }
        Ok(patch)
    }

    /// Every candidate parent with its references following, not written.
    fn repointed_parents(&self, files: &StoreFiles) -> Result<ParentDiskOutcomes, RenameIoError> {
        let new_name = file_name(&self.to);
        let renamed = Renamed {
            old: &self.from,
            new_name: &new_name,
            fold: self.fold,
        };
        let mut outcomes = ParentDiskOutcomes::new();
        for parent in &self.parent_candidates {
            let mut outcome = match read_text(files, parent) {
                Ok(text) => {
                    let planned: Vec<_> =
                        (self.rewrites.iter().filter(|r| r.parent == *parent)).collect();
                    repoint_parent(parent, &text, &planned, &renamed)
                }
                Err(why) => ParentDisk::Unchecked(why),
            };
            if let ParentDisk::Written(_, read) = &outcome {
                match parent_end(self.known.get(parent), *read, self.is_move) {
                    ParentEnd::Follows => {}
                    ParentEnd::Stops => return Err(RenameIoError::ChangedOutside(parent.clone())),
                    ParentEnd::LeftOut => {
                        outcome = ParentDisk::Skipped("was changed by another program".into());
                    }
                }
            }
            outcomes.insert(parent.clone(), outcome);
        }
        Ok(outcomes)
    }

    fn entry_rewrite(&self, patch: &EntryPatch) -> Result<Option<Rewrite>, RenameIoError> {
        let EntryPatch::Patched(bytes, read) = patch else {
            return Ok(None);
        };
        Ok(Some(Rewrite {
            key: key(&self.project_file)?,
            version: version_of(*read),
            bytes: bytes.to_vec(),
        }))
    }

    fn expect_known(&self, path: &Path, held: ContentHash) -> Result<(), RenameIoError> {
        if is_changed_outside(self.known.get(path), held) {
            return Err(RenameIoError::ChangedOutside(path.to_path_buf()));
        }
        Ok(())
    }

    /// What the store's `outcome` made of the planned `patch` and parents.
    fn settle(
        &self,
        outcome: &OperationOutcome,
        patch: EntryPatch,
        mut parents: ParentDiskOutcomes,
    ) -> Result<(EntryPatch, ParentDiskOutcomes), RenameIoError> {
        warn_unflushed(outcome);
        let (stopped, why) = match &outcome.ended {
            EndReason::Done => {
                for (kept, why) in &outcome.kept {
                    let left = ParentDisk::Skipped(format!("could not be written: {}", said(why)));
                    let parent = parents
                        .keys()
                        .find(|path| key_of(path).as_ref() == Ok(kept));
                    if let Some(parent) = parent.cloned() {
                        parents.insert(parent, left);
                    }
                }
                return Ok((patch, parents));
            }
            EndReason::Stopped { key, why } => (key, why),
            EndReason::Unsupported => return Err(cannot_move()),
        };
        if *stopped != key(&self.project_file)? {
            return Err(not_moved(outcome, stopped, why, &self.to));
        }
        match outcome.state(stopped) {
            // The entry may name the new file, so the move stays and the
            // in-memory project keeps the change until it is saved.
            DiskState::Unknown => Ok((
                EntryPatch::Unreadable("it could not be read back after it was written".into()),
                ParentDiskOutcomes::new(),
            )),
            _ => Err(RenameIoError::ProjectNotPatched {
                reason: format!("the project file could not be written ({})", said(why)),
                moved_back: moved_back(outcome),
            }),
        }
    }

    fn read_parents(&self, files: &StoreFiles) -> ParentSheets {
        (self.parents_to_read.iter())
            .map(|path| {
                let sheet = read_text(files, path).and_then(|text| parse_sheet(path, &text));
                (path.clone(), sheet.map(Box::new))
            })
            .collect()
    }
}

/// Move the project file `from` to `to`, a name nothing holds; the bytes it
/// holds. Nothing names a project file, so nothing is rewritten.
pub(crate) fn rename_project_file(
    files: &StoreFiles,
    [from, to]: [&Path; 2],
    deadline: Instant,
) -> Result<Vec<u8>, RenameIoError> {
    let read = files.read(from).map_err(RenameIoError::Os)?;
    let bytes = read.ok_or_else(|| RenameIoError::Os("the file is not there any more".into()))?;
    let held = ContentHash::of(&bytes);
    let outcome = files.retarget(RetargetEntry {
        moving: Some(MoveIntent {
            from: key(from)?,
            to: key(to)?,
            version: version_of(held),
            destination: destination(from, to, held)?,
        }),
        entry: None,
        parents: Vec::new(),
        deadline,
    });
    let outcome = outcome.map_err(RenameIoError::Os)?;
    warn_unflushed(&outcome);
    match &outcome.ended {
        EndReason::Done => Ok(bytes),
        EndReason::Stopped { key, why } => Err(not_moved(&outcome, key, why, to)),
        EndReason::Unsupported => Err(cannot_move()),
    }
}

fn cannot_move() -> RenameIoError {
    RenameIoError::Os("the store cannot move files".into())
}

/// A rename that changes only the letter case may find the file itself at
/// its destination (#1832). It then goes through a name made from what the
/// file holds, never onto a file already there.
fn destination(from: &Path, to: &Path, held: ContentHash) -> Result<Destination, RenameIoError> {
    let fold = CaseFold::from_probe(true);
    if path_key_with(from, fold) != path_key_with(to, fold) {
        return Ok(Destination::Absent);
    }
    let name = file_name(from);
    let raw = held.to_raw();
    let mark: String = (raw.iter().take(16)).map(|b| format!("{b:02x}")).collect();
    let temp = key(&from.with_file_name(format!(".{name}.rename-{mark}")))?;
    Ok(Destination::AbsentOrSource { temp })
}

/// The move to `to` stopped before the project file was rewritten.
fn not_moved(
    outcome: &OperationOutcome,
    stopped: &StoreKey,
    why: &NotDone,
    to: &Path,
) -> RenameIoError {
    match why {
        // A file that is left somewhere else is named below.
        NotDone::Taken if outcome.kept.is_empty() => {
            if key_of(to).as_ref() == Ok(stopped) {
                return RenameIoError::TargetExists;
            }
            // Only the temporary name of a case-only rename is another one.
            RenameIoError::Os(format!(
                "{stopped}, left by an earlier rename, is in the way; move it away, then try again"
            ))
        }
        NotDone::Changed { observed: Some(_) } => {
            RenameIoError::ChangedOutside(PathBuf::from(stopped.to_string()))
        }
        NotDone::Failed(Failure::LinkAtName) => RenameIoError::Linked,
        _ => {
            let left = outcome.kept.first().map_or_else(String::new, |(at, back)| {
                format!("; it is left at {at} ({})", said(back))
            });
            RenameIoError::Os(format!("{}{left}", said(why)))
        }
    }
}

/// The rewrites of the parents that have one.
fn parent_rewrites(parents: &ParentDiskOutcomes) -> Result<Vec<Rewrite>, RenameIoError> {
    let written = parents.iter().filter_map(|(path, outcome)| match outcome {
        ParentDisk::Written(bytes, read) => Some((path, bytes, *read)),
        _ => None,
    });
    written
        .map(|(path, bytes, read)| {
            Ok(Rewrite {
                key: key(path)?,
                version: version_of(read),
                bytes: bytes.to_vec(),
            })
        })
        .collect()
}

/// Whether the move was undone after the project file refused its entry.
fn moved_back(outcome: &OperationOutcome) -> Result<(), String> {
    match outcome.kept.first() {
        Some((_, why)) => Err(said(why)),
        None => Ok(()),
    }
}

/// Say which files landed without being flushed to disk.
pub(super) fn warn_unflushed(outcome: &OperationOutcome) {
    for flushed in &outcome.durability {
        crate::diagnostics::log_warning(format!(
            "{flushed} was updated, but flushing it to disk reported an error; the change is kept."
        ));
    }
}

/// Why a step was not done, as a Messages line says it.
pub(super) fn said(why: &NotDone) -> String {
    match why {
        NotDone::Changed { observed: None } => "it is not there any more".into(),
        NotDone::Changed { .. } => "another program changed it".into(),
        NotDone::Taken => "something else has that name".into(),
        NotDone::NotEmpty => "the folder holds something".into(),
        NotDone::Failed(failure) => words(failure),
    }
}

fn key(path: &Path) -> Result<StoreKey, RenameIoError> {
    key_of(path).map_err(RenameIoError::Os)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(OsStr::new(""))
        .to_string_lossy()
        .into_owned()
}

/// The text of the sheet file `path`. One without a sheet's name is not read,
/// so it is not rewritten either.
fn read_text(files: &StoreFiles, path: &Path) -> Result<String, String> {
    if !files.covers(path) {
        return Err("lies outside the project folder".into());
    }
    signex_types::listed_files::may_read_as_sheet(path)?;
    let bytes = files
        .read(path)
        .and_then(|bytes| bytes.ok_or_else(|| "it is not there".to_string()))
        .map_err(|why| format!("could not be read: {why}"))?;
    String::from_utf8(bytes).map_err(|error| format!("could not be read: {error}"))
}

fn parse_sheet(path: &Path, text: &str) -> Result<signex_types::schematic::SchematicSheet, String> {
    let mut sheet = signex_types::format::SnxSchematic::parse(text)
        .map(|parsed| parsed.sheet)
        .map_err(|e| format!("could not be parsed: {e}"))?;
    // A parent left unsaved compares its save with these bytes (#2760).
    sheet.unknown.source_hash = Some(Box::new(ContentHash::of(text.as_bytes()).to_raw()));
    crate::app::project_bodies::hydrate_from_disk(&mut sheet, path);
    Ok(sheet)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The new name is taken, or a file left at the temporary name is in the
    /// way: the message names the right one. A file that could not go back
    /// from the temporary name is named where it is.
    #[test]
    fn a_taken_name_is_told_apart_from_a_leftover_temporary_file() {
        let to = &std::env::temp_dir().join("Power.snxsch");
        let temp = to.with_file_name(".power.snxsch.rename-00");
        let (at_to, at_temp) = (key_of(to).unwrap(), key_of(&temp).unwrap());
        let mut outcome = OperationOutcome::unsupported();
        let told = |outcome: &OperationOutcome, stopped| {
            not_moved(outcome, stopped, &NotDone::Taken, to).to_string()
        };

        let taken = RenameIoError::TargetExists.to_string();
        assert_eq!(told(&outcome, &at_to), taken);
        let in_the_way = told(&outcome, &at_temp);
        assert!(in_the_way.contains(&at_temp.to_string()), "{in_the_way}");
        assert_ne!(in_the_way, taken);

        outcome.kept = vec![(at_temp.clone(), NotDone::Taken)];
        let left = told(&outcome, &at_to);
        assert!(left.contains(&format!("left at {at_temp}")), "{left}");
    }
}
