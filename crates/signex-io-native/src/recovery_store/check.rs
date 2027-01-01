//! What a copy left by an earlier run means for its document (#1164), and the
//! sweep of temp files. The bytes decide whether a copy goes, never the
//! times: a checkout or a cloud sync makes a document look newer without
//! making a copy that differs worthless.

use std::time::{Duration, SystemTime};

use signex_io::{
    CompareWith, CopyState, DifferingCopy, RECOVERY_EXTENSION, RecoveryNames, RecoveryNote,
    RecoveryRefusal, SweptTempFiles, TempFileKept,
};

use super::Work;
use super::case_rule::{document_path, merged};
use super::folder::{Listed, Why};

/// The extension of the temp file an unfinished write leaves.
const TEMP_EXTENSION: &str = "tmp";

/// The bytes a copy is held against, and when they were written.
struct Baseline {
    /// `None`: the document was there and could not be read a moment later,
    /// so nothing equals it.
    bytes: Option<Vec<u8>>,
    written: Option<SystemTime>,
    hands_out_copy: bool,
}

impl Work<'_> {
    pub(super) fn check(
        &mut self,
        names: &RecoveryNames,
        with: CompareWith,
        tidies: bool,
    ) -> Result<CopyState, RecoveryRefusal> {
        if tidies && with == CompareWith::Document {
            self.adopt(names)?;
            self.note_unmatched(names);
        }
        let copy = self.case.current(names);
        let unreadable = |why: Why| RecoveryRefusal::CopyUnreadable {
            copy: copy.clone(),
            why: why.text,
        };
        let metadata = match self.folder.metadata(&copy) {
            Ok(metadata) => metadata,
            Err(why) if why.is_missing() => return Ok(CopyState::NoCopy),
            Err(why) => return Err(unreadable(why)),
        };
        let written = (metadata.modified()).map_err(|error| RecoveryRefusal::AgeUnreadable {
            copy: copy.clone(),
            why: error.to_string(),
        })?;
        let baseline = baseline(names, with)?;
        let bytes = self.folder.read(&copy).map_err(unreadable)?;
        if baseline.bytes.as_ref() == Some(&bytes) {
            if !tidies {
                return Ok(CopyState::KeptIdentical);
            }
            if self.remove_identical(&copy, &bytes)? {
                return Ok(CopyState::RemovedIdentical);
            }
        }
        Ok(CopyState::Differs(DifferingCopy {
            written,
            document_written: baseline.written,
            bytes: baseline.hands_out_copy.then_some(bytes),
        }))
    }

    /// Remove the copy while it still holds `bytes`; one written since stays.
    fn remove_identical(&mut self, copy: &str, bytes: &[u8]) -> Result<bool, RecoveryRefusal> {
        let gone =
            self.folder
                .remove_same(copy, bytes)
                .map_err(|why| RecoveryRefusal::NotRemoved {
                    copy: copy.to_string(),
                    why: why.text,
                })?;
        if gone {
            // No copy is left to move.
            self.forget(copy);
        }
        Ok(gone)
    }

    /// Note each copy named like the document up to case that no name of it
    /// matches, so one stranded by an unknown spelling can be found by hand.
    fn note_unmatched(&mut self, names: &RecoveryNames) {
        let document = document_path(names.document());
        let Some(wanted) = document.file_name().map(merged) else {
            return;
        };
        let Ok(there) = self.folder.listed() else {
            return;
        };
        let suffix = format!(".{RECOVERY_EXTENSION}");
        for copy in there.names {
            let folded = merged(copy.as_ref());
            let stem = (folded.strip_suffix(&suffix))
                .and_then(|name| name.rsplit_once('-'))
                .map(|(stem, _)| stem);
            let is_known = names.forms().iter().any(|form| form.name == copy);
            if stem == Some(wanted.as_str()) && !is_known {
                self.notes.push(RecoveryNote::UnmatchedName {
                    document: names.document().clone(),
                    copy,
                });
            }
        }
    }

    /// Remove the temp files at least `min_age` old at `now`, the caller's
    /// time. A younger one may belong to a write that is still running, here
    /// or in another process.
    pub(super) fn sweep(
        &self,
        min_age: Duration,
        now: SystemTime,
    ) -> Result<SweptTempFiles, RecoveryRefusal> {
        match self.folder.listed() {
            Ok(listed) => Ok(self.sweep_listed(listed.with(TEMP_EXTENSION), min_age, now)),
            Err(why) if why.is_missing() => Ok(SweptTempFiles::default()),
            Err(why) => Err(RecoveryRefusal::FolderUnusable { why: why.text }),
        }
    }

    /// An entry that could not be read is counted as one that stays.
    pub(super) fn sweep_listed(
        &self,
        listed: Listed,
        min_age: Duration,
        now: SystemTime,
    ) -> SweptTempFiles {
        let mut swept = SweptTempFiles {
            removed: 0,
            failed: listed.unread.len(),
            first_failure: listed.unread.into_iter().next().map(|why| TempFileKept {
                name: None,
                why: why.text,
            }),
        };
        for name in listed.names {
            let age = (self.folder.written(&name).ok())
                .and_then(|written| now.duration_since(written).ok());
            if age.is_none_or(|age| age < min_age) {
                continue;
            }
            match self.folder.remove(&name) {
                Ok(()) => swept.removed += 1,
                Err(why) => {
                    swept.failed += 1;
                    swept.first_failure.get_or_insert(TempFileKept {
                        name: Some(name),
                        why: why.text,
                    });
                }
            }
        }
        swept
    }
}

/// What `names`' document holds now. One that cannot be looked at judges
/// nothing: its copy stays.
fn baseline(names: &RecoveryNames, with: CompareWith) -> Result<Baseline, RecoveryRefusal> {
    if let CompareWith::Bytes(bytes) = with {
        return Ok(Baseline {
            bytes: Some(bytes),
            written: None,
            hands_out_copy: true,
        });
    }
    let path = document_path(names.document());
    let meta = std::fs::metadata(&path).map_err(|error| RecoveryRefusal::DocumentUnreadable {
        document: names.document().clone(),
        why: error.to_string(),
    })?;
    Ok(Baseline {
        bytes: std::fs::read(&path).ok(),
        written: meta.modified().ok(),
        hands_out_copy: false,
    })
}
