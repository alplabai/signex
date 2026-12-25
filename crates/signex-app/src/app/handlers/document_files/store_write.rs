//! The worker half of a save through the document store (`save_port.rs`;
//! write-ledger.md, Stage C and B4): what the write expects to find, the
//! write under its file's order slot, and what the store's answer comes to.
//! Runs off the update thread; the deadline is the caller's timer.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use signex_io::{DocumentWrite, Expect, Failure, StoreKey, VersionToken, WriteOutcome};
use signex_vcs::{VersionFailure, VersionRead};

use super::page_save::is_page_path;
use crate::app::core::ports::admission::Admitted;
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts};
use crate::app::images::reencode::ReencodedWrite;
use crate::app::root_binding::{NoEffectAnswer, perform_here};
use crate::persist::{ContentHash, DiskDrift, Landing, SaveOutcome, SharedBytes};

/// The store refused a reference outside the folder it bound at open: the
/// project folder was replaced at its path, or a link leads out of it.
const OUT_OF_OPENED_FOLDER: &str = " was not saved: it no longer lies inside the project folder \
     that was opened (the folder was replaced at its path, or a link leads out of it). Nothing \
     was written and your edits are kept. If the folder was replaced, open the project again, \
     then save; if the sheet is a link out of the folder, use Save As to a file inside it";

/// What a save expects to find at its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveExpect {
    /// The version the document was loaded or last saved as; nothing, when
    /// none was ever recorded, so a file found there is never replaced
    /// unasked.
    Recorded,
    /// [`Self::Recorded`], or a file that is gone (a Save As onto the
    /// sheet's own file).
    RecordedOrAbsent,
    /// Exactly what the person was shown and chose to replace (the card's
    /// Overwrite, and Re-create for `None`): a later change asks again.
    Seen(Option<ContentHash>),
    /// What a read right before the write finds: a Save As to another file,
    /// whose replacement the dialog asked about.
    Found,
}

/// An admitted write, handed to the worker.
pub(super) struct StoreWrite {
    pub ports: Arc<InstalledPorts>,
    pub admitted: Admitted,
    pub key: StoreKey,
    pub path: PathBuf,
    pub expect: SaveExpect,
    pub deadline: Instant,
}

/// How a store write ended, with what its document's records need.
pub(super) struct StoreWriteEnd {
    pub result: Result<SaveOutcome, String>,
    /// The bytes written: encoded again when a picture copy was renamed.
    pub bytes: SharedBytes,
    /// The hash of the bytes a write carried whose answer was lost.
    pub lost: Option<ContentHash>,
    /// What the store found instead of the expected version (`None` inside:
    /// nothing was there).
    pub seen: Option<Option<ContentHash>>,
}

/// The store's token for a file that holds `hash`: the native store's token
/// is the content hash of the file's bytes (write-ledger.md, B4).
pub(crate) fn version_of(hash: ContentHash) -> VersionToken {
    VersionToken::new(hash.to_raw())
}

/// The content hash `token` is; `None` for a store whose tokens are not.
fn hash_of(token: &VersionToken) -> Option<ContentHash> {
    token.as_bytes().try_into().ok().map(ContentHash::from_raw)
}

impl StoreWrite {
    /// Write `job`, blocking: chosen under the file's order slot, so a write
    /// of this process that landed first is no change.
    pub(super) fn run(self, job: ReencodedWrite) -> StoreWriteEnd {
        let job = match job.prepared() {
            Ok(job) => job,
            Err((reason, bytes)) => {
                return StoreWriteEnd {
                    result: Err(reason),
                    bytes,
                    lost: None,
                    seen: None,
                };
            }
        };
        let bytes = job.bytes();
        let (mut lost, mut seen) = (None, None);
        let result = job.run_through(|recorded| {
            let answer = match self.expectation(recorded) {
                Ok(expect) => self.write(&bytes, expect),
                Err(why) => return Landing::Failed(why),
            };
            let answer = match answer {
                Ok(answer) => answer,
                Err(why) => return Landing::Failed(why),
            };
            match &answer {
                Err(_) => lost = Some(ContentHash::of(&bytes)),
                Ok(EffectResult::WriteDocument(WriteOutcome::ExpectationFailed { observed })) => {
                    seen = Some(observed.as_ref().and_then(hash_of));
                }
                Ok(_) => {}
            }
            self.landing(answer)
        });
        StoreWriteEnd {
            result,
            bytes,
            lost,
            seen,
        }
    }

    /// Issue and perform the write of `bytes`; `Err` when it was not issued.
    fn write(
        &self,
        bytes: &SharedBytes,
        expect: Expect,
    ) -> Result<Result<EffectResult, NoEffectAnswer>, String> {
        let write = DocumentWrite {
            key: self.key.clone(),
            bytes: bytes.to_vec(),
            expect,
            deadline: self.deadline,
        };
        Effect::WriteDocument(write)
            .issue(&self.admitted)
            .map(|issued| perform_here(&self.ports, issued))
            .map_err(|refused| self.failed(&format!("it was not issued: {refused:?}")))
    }

    /// The store's expectation, from the version this process knows the file
    /// to hold.
    fn expectation(&self, recorded: Option<ContentHash>) -> Result<Expect, String> {
        let version = |hash| Expect::Version(version_of(hash));
        Ok(match self.expect {
            SaveExpect::Recorded => recorded.map_or(Expect::Absent, version),
            SaveExpect::RecordedOrAbsent => recorded.map_or(Expect::Absent, |hash| {
                Expect::VersionOrAbsent(version_of(hash))
            }),
            SaveExpect::Seen(seen) => seen.map_or(Expect::Absent, version),
            SaveExpect::Found => self.found()?.map_or(Expect::Absent, version),
        })
    }

    /// Whether the file is not what the write expects any more, and what it
    /// holds instead: asked before work the write must follow.
    pub(super) fn drift_now(
        &self,
        recorded: Option<ContentHash>,
    ) -> Result<Option<(DiskDrift, Option<ContentHash>)>, String> {
        let expected = match self.expect {
            SaveExpect::Seen(seen) => seen,
            SaveExpect::Recorded => recorded,
            // These take what they find, or its absence.
            SaveExpect::RecordedOrAbsent | SaveExpect::Found => return Ok(None),
        };
        let found = self.found()?;
        let drift = found.map_or(DiskDrift::Missing, |_| DiskDrift::Changed);
        Ok((found != expected).then_some((drift, found)))
    }

    /// The hash of what the file holds now.
    fn found(&self) -> Result<Option<ContentHash>, String> {
        Ok(self.read_now()?.map(|bytes| ContentHash::of(&bytes)))
    }

    /// What the file holds now, read through the store; `None` when nothing
    /// is there.
    pub(super) fn read_now(&self) -> Result<Option<Vec<u8>>, String> {
        let issued = Effect::ReadDocument(self.key.clone())
            .issue(&self.admitted)
            .map_err(|refused| self.failed(&format!("it was not read: {refused:?}")))?;
        match perform_here(&self.ports, issued) {
            Ok(EffectResult::ReadDocument(Ok(bytes))) => Ok(Some(bytes)),
            Ok(EffectResult::ReadDocument(Err(Failure::NotFound))) => Ok(None),
            Ok(EffectResult::ReadDocument(Err(failure))) => Err(self.failure(&failure)),
            Ok(_) => Err(self.failed("the store answered something else")),
            Err(no_answer) => Err(self.failed(&format!("it could not be read first: {no_answer}"))),
        }
    }

    /// The file's bytes at `revision` of its project's history, read under
    /// the write's own admission; else why not.
    pub(super) fn version_at(&self, revision: &str) -> Result<Vec<u8>, String> {
        let read = VersionRead {
            document: self.key.clone(),
            revision: revision.to_owned(),
            deadline: self.deadline,
        };
        let issued = (Effect::ReadVersion(read).issue(&self.admitted))
            .map_err(|refused| format!("it was not read: {refused}"))?;
        match perform_here(&self.ports, issued) {
            Ok(EffectResult::VersionRead(Ok(bytes))) => Ok(bytes),
            Ok(EffectResult::VersionRead(Err(failure))) => Err(no_version(&failure)),
            Ok(EffectResult::Unsupported(_)) => Err("no version history is installed".into()),
            Ok(_) => Err("the version history answered something else".into()),
            Err(no_answer) => Err(no_answer.to_string()),
        }
    }

    /// What the store's `answer` comes to.
    fn landing(&self, answer: Result<EffectResult, NoEffectAnswer>) -> Landing {
        let outcome = match answer {
            Ok(EffectResult::WriteDocument(outcome)) => outcome,
            Ok(EffectResult::Unsupported(_)) => {
                return Landing::Failed(self.failed("no document store is installed"));
            }
            Ok(_) => return Landing::Failed(self.failed("the store answered something else")),
            Err(no_answer) => {
                return Landing::Failed(self.failed(&format!(
                    "{no_answer}, so it is not known whether the save landed; the next save of \
                     this file reads it first"
                )));
            }
        };
        let changed = |drift| {
            if self.expect == SaveExpect::Found {
                // Another document's file: no card may name this sheet as
                // the changed one. No file was picked for a page.
                let way_on = if is_page_path(&self.path) {
                    "save again"
                } else {
                    "pick it again"
                };
                return Landing::Failed(self.failed(&format!(
                    "the file {} while it was being saved; nothing was written, {way_on}",
                    drift_words(drift)
                )));
            }
            Landing::Changed(drift)
        };
        match outcome {
            WriteOutcome::Written { .. } => Landing::Written,
            WriteOutcome::ExpectationFailed { observed: None } => changed(DiskDrift::Missing),
            WriteOutcome::ExpectationFailed { .. } => changed(DiskDrift::Changed),
            // A save cannot re-create the folder (#1828): the card offers no
            // Re-create.
            WriteOutcome::Failed(Failure::MissingParentDir) if self.expect != SaveExpect::Found => {
                Landing::Changed(DiskDrift::FolderMissing)
            }
            WriteOutcome::Failed(failure) => Landing::Failed(self.failure(&failure)),
            _ => Landing::Failed(self.failed("the store answered something else")),
        }
    }

    pub(super) fn failure(&self, failure: &Failure) -> String {
        let path = self.path.display();
        match failure {
            Failure::RefusedReference => return format!("{path}{OUT_OF_OPENED_FOLDER}"),
            Failure::ReadOnly(cause) => {
                return format!("{path} is read-only; it was not replaced ({cause})");
            }
            _ => {}
        }
        self.failed(&crate::app::store_failure::failure_text(
            failure,
            "the project folder",
            "the store could not write it",
        ))
    }

    pub(super) fn failed(&self, why: &str) -> String {
        write_failed(&self.path, why)
    }
}

/// Why a version could not be read.
pub(super) fn no_version(failure: &VersionFailure) -> String {
    match failure {
        VersionFailure::NoHistory(why) => {
            format!("the project folder has no version history that opens ({why})")
        }
        VersionFailure::UnknownRevision(why) => format!("there is no such version ({why})"),
        VersionFailure::NotInRevision => "the file is not in that version".into(),
        VersionFailure::Store(failure) => {
            let unnamed = "the version could not be read";
            crate::app::store_failure::failure_text(failure, "the project folder", unnamed)
        }
        _ => "the version could not be read".into(),
    }
}

fn write_failed(path: &Path, why: &str) -> String {
    format!("write {}: {why}", path.display())
}

fn drift_words(drift: DiskDrift) -> &'static str {
    match drift {
        DiskDrift::Changed => "changed",
        DiskDrift::Missing | DiskDrift::FolderMissing => "went away",
    }
}
