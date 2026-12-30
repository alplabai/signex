//! What a recovery sidecar left by an earlier run means for a document
//! that is being opened now (#1164).
//!
//! A sidecar is only worth offering when it holds edits the file lacks. The
//! recovery store therefore removes one that is byte-identical to the file
//! (the copy is of a clean document) and answers the rest. Timestamps never
//! decide whether to delete: a checkout or a cloud sync makes the file look
//! newer without making a differing copy worthless, and offering it is safe.
//! They only word the prompt: a copy older than the file is offered with a
//! warning that Restore replaces newer saved work.
//!
//! The sidecar name encodes a hash of the document path and the sidecar
//! holds only the document's bytes, so a sidecar cannot be traced back to
//! its document without opening that document. The check at open is therefore
//! the sweep for stale copies; the startup sweep removes the temp files that
//! cannot be reached that way.

use std::path::Path;
use std::time::{Duration, SystemTime};

use serde::Serialize;
use signex_io::DifferingCopy;

use super::RestoredDocument;
#[cfg(test)]
use super::sidecar;
#[cfg(any(test, feature = "__internal_tests"))]
pub use support::{
    load_document, reconcile, reconcile_snapshot, reconcile_with, sweep_stranded_temp_files,
};

/// Timestamps closer than this count as the same moment (coarse filesystem
/// clocks, a save right after the autosave). A copy that may be older than
/// the file is warned about: a false warning costs a glance, a missing one
/// can cost saved work.
const SAME_TIME_MARGIN: Duration = Duration::from_secs(2);

/// A temp file this young may belong to a write that is still running
/// (here or in another instance), so the startup sweep leaves it.
pub const STRANDED_TEMP_MIN_AGE: Duration = Duration::from_secs(60 * 60);

/// A recovery copy with edits the document's file lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recoverable {
    /// How long ago the copy was written, in seconds.
    pub age_secs: u64,
    /// The copy was last written before the saved file was: restoring it
    /// replaces newer saved work.
    pub older_than_file: bool,
    /// How long ago the saved file was written, in seconds; `None` when it
    /// has no readable time, or no file at all (a Component Preview row).
    pub saved_age_secs: Option<u64>,
    /// The instant both ages are measured from.
    pub checked_at: SystemTime,
}

/// Seconds from `then` to `now`; 0 for a time in the future.
fn age_at(now: SystemTime, then: SystemTime) -> u64 {
    now.duration_since(then).map_or(0, |age| age.as_secs())
}

impl Recoverable {
    /// What `copy`, which differs from its document's file, is offered as.
    pub(crate) fn beside_a_file(copy: &DifferingCopy, now: SystemTime) -> Self {
        Self {
            age_secs: age_at(now, copy.written),
            older_than_file: copy.document_written.is_some_and(|saved| {
                saved
                    .checked_add(SAME_TIME_MARGIN)
                    .is_none_or(|limit| copy.written <= limit)
            }),
            saved_age_secs: copy.document_written.map(|saved| age_at(now, saved)),
            checked_at: now,
        }
    }

    /// The same for a document that is not a file: a Component Preview row,
    /// whose copy differs from `baseline`, the row as stored. A stored row of
    /// another `server_revision` than the copy's was saved after the copy.
    pub(crate) fn beside_a_row(copy: &DifferingCopy, baseline: &[u8], now: SystemTime) -> Self {
        let taken_at = copy.bytes.as_deref().and_then(snapshot_revision);
        Self {
            age_secs: age_at(now, copy.written),
            older_than_file: taken_at != snapshot_revision(baseline),
            saved_age_secs: None,
            checked_at: now,
        }
    }
}

/// The `server_revision` a row snapshot was taken at; `None` when the
/// snapshot has none or does not parse.
fn snapshot_revision(bytes: &[u8]) -> Option<u64> {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()?
        .get("server_revision")?
        .as_u64()
}

/// Why a Restore could not load the copy. The kinds need different
/// handling: a copy that cannot be parsed protects nothing, one that could
/// not even be read may be intact and must not be replaced, and one that is
/// gone leaves nothing to protect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum LoadError {
    /// The file could not be read (permissions, a lock, a sharing violation).
    Unreadable(String),
    /// There is no copy any more (removed meanwhile).
    Missing(String),
    /// The bytes were read but are not valid text or not a valid document.
    Invalid(String),
}

impl LoadError {
    pub fn reason(&self) -> &str {
        match self {
            Self::Unreadable(reason) | Self::Missing(reason) | Self::Invalid(reason) => reason,
        }
    }
}

/// Parse the copy of `document` for a Restore; `copy` is where it was read,
/// for the reason. The document's extension says what the copy holds.
pub(crate) fn parse_copy(
    document: &Path,
    bytes: Vec<u8>,
    copy: &Path,
) -> Result<RestoredDocument, LoadError> {
    let unreadable = |kind: &str, e: &dyn std::fmt::Display| {
        LoadError::Invalid(format!(
            "{e}: recovery copy is not a readable {kind}, so autosave resumes: {}",
            copy.display()
        ))
    };
    if crate::library::state::EditorAddress::is_synthetic_tab_path(document) {
        return serde_json::from_slice::<signex_library::ComponentRow>(&bytes)
            .map(|row| RestoredDocument::Row(Box::new(row)))
            .map_err(|e| unreadable("component row", &e));
    }
    let extension = document
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("snxsym") => signex_library::SymbolFile::from_bytes(&bytes)
            .map(|file| RestoredDocument::Symbol(Box::new(file)))
            .map_err(|e| unreadable("symbol", &e)),
        Some("snxfpt") => {
            let text = String::from_utf8(bytes).map_err(|e| unreadable("footprint", &e))?;
            signex_library::FootprintFile::from_toml_str(&text)
                .map(|file| RestoredDocument::Footprint(Box::new(file)))
                .map_err(|e| unreadable("footprint", &e))
        }
        Some("snxprj") => signex_types::project::parse_project_bytes(
            document,
            &bytes,
            signex_types::project::files_on_disk(document),
        )
        .map(|data| RestoredDocument::Project(Box::new(data)))
        .map_err(|e| unreadable("project", &e)),
        Some("snxpcb" | "standard_pcb") => {
            let text = String::from_utf8(bytes).map_err(|e| unreadable("PCB", &e))?;
            signex_types::format::SnxPcb::parse(&text)
                .map(|pcb| RestoredDocument::Pcb(Box::new(pcb.board)))
                .map_err(|e| unreadable("PCB", &format!("{e:#}")))
        }
        _ => {
            let text = String::from_utf8(bytes).map_err(|e| unreadable("schematic", &e))?;
            // A copy of a 1.6 sheet takes its bodies from the project file
            // its document names (#2212).
            crate::app::project_bodies::parse_sheet(&text, document)
                .map(|schematic| RestoredDocument::Schematic(Box::new(schematic.sheet)))
                .map_err(|e| unreadable("schematic", &format!("{e:#}")))
        }
    }
}

/// What the startup sweep did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SweepReport {
    /// Temp files removed.
    pub removed: usize,
    /// Folder entries that could not be read and temp files that could not
    /// be removed.
    pub failed: usize,
    /// The first failure, reason first, for the Messages panel.
    pub first_failure: Option<String>,
}

/// The checks, reads and sweep as tests ask for them: through the recovery
/// store over a test's own folder.
#[cfg(any(test, feature = "__internal_tests"))]
mod support {
    use super::*;
    use crate::app::recovery_copies::RecoveryJob;

    /// Decide what the sidecar of `document` means, as the check at open does.
    pub fn reconcile(
        recovery_dir: &Path,
        document: &Path,
        now: SystemTime,
    ) -> Result<Option<Recoverable>, String> {
        reconcile_with(recovery_dir, document, now, true)
    }

    /// [`reconcile`], with `finish_owed` saying whether recorded moves into
    /// `document` may be finished here.
    pub fn reconcile_with(
        recovery_dir: &Path,
        document: &Path,
        now: SystemTime,
        finish_owed: bool,
    ) -> Result<Option<Recoverable>, String> {
        RecoveryJob::in_folder(recovery_dir, &[document]).check(document, finish_owed, now)
    }

    /// [`reconcile`] for a Component Preview row, stored as `baseline`.
    pub fn reconcile_snapshot(
        recovery_dir: &Path,
        document: &Path,
        baseline: &[u8],
        now: SystemTime,
    ) -> Result<Option<Recoverable>, String> {
        let job = RecoveryJob::in_folder(recovery_dir, &[document]);
        job.check_row(document, baseline.to_vec(), now)
    }

    /// Read and parse the sidecar of `document`, as a Restore does.
    pub fn load_document(
        recovery_dir: &Path,
        document: &Path,
    ) -> Result<RestoredDocument, LoadError> {
        RecoveryJob::in_folder(recovery_dir, &[document]).load(document)
    }

    /// The startup sweep. The store reads the clock itself.
    pub fn sweep_stranded_temp_files(
        recovery_dir: &Path,
        _now: SystemTime,
        min_age: Duration,
    ) -> Result<SweepReport, String> {
        RecoveryJob::in_folder(recovery_dir, &[recovery_dir]).sweep(min_age)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        _tmp: tempfile::TempDir,
        doc: std::path::PathBuf,
        rec: std::path::PathBuf,
    }

    fn fixture(file: &[u8], copy: &[u8]) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let doc = tmp.path().join("main.snxsch");
        let rec = tmp.path().join("recovery");
        std::fs::write(&doc, file).unwrap();
        sidecar::write(&rec, &doc, copy).unwrap();
        Fixture {
            _tmp: tmp,
            doc,
            rec,
        }
    }

    fn set_age(path: &Path, secs_ago: u64) {
        let when = SystemTime::now() - Duration::from_secs(secs_ago);
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(when)
            .unwrap();
    }

    #[test]
    fn a_newer_differing_copy_is_offered_and_kept() {
        let f = fixture(b"saved", b"unsaved edits");
        set_age(&f.doc, 600);
        set_age(&sidecar::sidecar_path(&f.rec, &f.doc), 60);
        let now = SystemTime::now();
        let offer = reconcile(&f.rec, &f.doc, now).unwrap();
        assert!(
            offer
                .as_ref()
                .is_some_and(|o| (59..=70).contains(&o.age_secs) && !o.older_than_file)
        );
        // The prompt shows both versions' times, measured from the check.
        assert!(
            offer.as_ref().is_some_and(|o| o
                .saved_age_secs
                .is_some_and(|age| (599..=610).contains(&age))
                && o.checked_at == now),
            "{offer:?}"
        );
        assert!(sidecar::sidecar_path(&f.rec, &f.doc).exists());
    }

    /// A Component Preview row has no file: its offer carries no saved time.
    #[test]
    fn a_row_copy_is_offered_without_a_saved_file_time() {
        let tmp = tempfile::tempdir().unwrap();
        let rec = tmp.path().join("recovery");
        let row = tmp.path().join("row");
        sidecar::write(&rec, &row, br#"{"server_revision":1,"edited":true}"#).unwrap();
        let now = SystemTime::now();
        let offer = reconcile_snapshot(&rec, &row, br#"{"server_revision":1}"#, now).unwrap();
        assert!(
            offer
                .as_ref()
                .is_some_and(|o| o.saved_age_secs.is_none() && !o.older_than_file),
            "{offer:?}"
        );
    }

    #[test]
    fn a_differing_copy_is_offered_even_when_the_file_looks_newer() {
        let f = fixture(b"saved later", b"older edits");
        set_age(&f.doc, 60);
        set_age(&sidecar::sidecar_path(&f.rec, &f.doc), 600);
        let offer = reconcile(&f.rec, &f.doc, SystemTime::now()).unwrap();
        assert!(
            offer.as_ref().is_some_and(|o| o.older_than_file),
            "a touched mtime must not delete a copy, and the offer says the file is newer"
        );
        assert!(
            offer.is_some_and(|o| o.saved_age_secs.is_some_and(|age| age < o.age_secs)),
            "the saved file's time is the newer one"
        );
        assert!(sidecar::sidecar_path(&f.rec, &f.doc).exists());
    }

    #[test]
    fn a_copy_and_a_file_with_the_same_mtime_are_offered_with_the_warning() {
        let f = fixture(b"saved", b"unsaved edits");
        let when = SystemTime::now() - Duration::from_secs(300);
        for path in [&f.doc, &sidecar::sidecar_path(&f.rec, &f.doc)] {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(when)
                .unwrap();
        }
        let offer = reconcile(&f.rec, &f.doc, SystemTime::now()).unwrap();
        assert!(
            offer.is_some_and(|o| o.older_than_file),
            "equal timestamps cannot rule out newer saved work"
        );
    }

    #[test]
    fn a_copy_that_is_not_a_schematic_or_not_text_is_invalid_and_a_missing_one_missing() {
        let f = fixture(b"saved", b"not a schematic");
        let Err(LoadError::Invalid(reason)) = load_document(&f.rec, &f.doc) else {
            panic!("garbage text is an invalid copy");
        };
        assert!(reason.contains("recovery copy is not a readable schematic"));
        sidecar::write(&f.rec, &f.doc, &[0xff, 0xfe, 0x00]).unwrap();
        assert!(matches!(
            load_document(&f.rec, &f.doc),
            Err(LoadError::Invalid(_))
        ));
        sidecar::remove(&f.rec, &f.doc).unwrap();
        assert!(matches!(
            load_document(&f.rec, &f.doc),
            Err(LoadError::Missing(_))
        ));
    }

    #[test]
    fn a_copy_identical_to_the_file_is_removed_not_offered() {
        let f = fixture(b"same bytes", b"same bytes");
        set_age(&f.doc, 600);
        set_age(&sidecar::sidecar_path(&f.rec, &f.doc), 60);
        assert_eq!(reconcile(&f.rec, &f.doc, SystemTime::now()).unwrap(), None);
        assert!(!sidecar::sidecar_path(&f.rec, &f.doc).exists());
    }

    #[test]
    fn no_sidecar_means_nothing_to_offer() {
        let tmp = tempfile::tempdir().unwrap();
        let doc = tmp.path().join("main.snxsch");
        std::fs::write(&doc, b"x").unwrap();
        let rec = tmp.path().join("recovery");
        assert_eq!(reconcile(&rec, &doc, SystemTime::now()).unwrap(), None);
    }

    #[test]
    fn an_unreadable_document_keeps_its_copy_and_is_an_error() {
        let f = fixture(b"saved", b"unsaved edits");
        std::fs::remove_file(&f.doc).unwrap();
        assert!(reconcile(&f.rec, &f.doc, SystemTime::now()).is_err());
        assert!(sidecar::sidecar_path(&f.rec, &f.doc).exists());
    }

    #[test]
    fn the_startup_sweep_removes_old_temp_files_only() {
        let tmp = tempfile::tempdir().unwrap();
        let rec = tmp.path();
        let stale_tmp = rec.join("main.snxsch-00.recovery.123-0.tmp");
        let fresh_tmp = rec.join("main.snxsch-00.recovery.123-1.tmp");
        let copy = rec.join("main.snxsch-00.recovery");
        for file in [&stale_tmp, &fresh_tmp, &copy] {
            std::fs::write(file, b"x").unwrap();
        }
        set_age(&stale_tmp, 2 * 3600);
        set_age(&copy, 2 * 3600);
        let report =
            sweep_stranded_temp_files(rec, SystemTime::now(), STRANDED_TEMP_MIN_AGE).unwrap();
        assert_eq!(report.removed, 1);
        assert_eq!(report.failed, 0);
        assert!(!stale_tmp.exists());
        assert!(
            fresh_tmp.exists(),
            "a young temp may belong to a live write"
        );
        assert!(copy.exists(), "a recovery copy is never swept by age");
    }

    #[test]
    fn sweeping_a_missing_folder_is_fine() {
        let tmp = tempfile::tempdir().unwrap();
        let report = sweep_stranded_temp_files(
            &tmp.path().join("nope"),
            SystemTime::now(),
            STRANDED_TEMP_MIN_AGE,
        )
        .unwrap();
        assert_eq!(report, SweepReport::default());
    }

    /// A stale temp the sweep cannot remove (here a directory with the temp
    /// extension) is counted and named, not dropped.
    #[cfg(unix)]
    #[test]
    fn the_startup_sweep_counts_a_temp_it_cannot_remove() {
        let tmp = tempfile::tempdir().unwrap();
        let stuck = tmp.path().join("stuck.recovery.1-0.tmp");
        std::fs::create_dir(&stuck).unwrap();
        std::fs::File::open(&stuck)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(2 * 3600))
            .unwrap();
        let report =
            sweep_stranded_temp_files(tmp.path(), SystemTime::now(), STRANDED_TEMP_MIN_AGE)
                .unwrap();
        assert_eq!(report.removed, 0);
        assert_eq!(report.failed, 1);
        let reason = report.first_failure.expect("a reason");
        assert!(
            reason.ends_with(&stuck.display().to_string()),
            "path last: {reason}"
        );
    }
}
