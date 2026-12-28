//! The project's cell results file and the app's own record of it (Caner,
//! 2026-11-28, trust scope (a)). The app keeps, in its data folder and
//! never in the project, the hash of the results file it last wrote for a
//! project and of the helper `.py` files that run used (`record.rs`, behind
//! the `PersonalStore` port). A results file
//! that does not match (edited on disk, brought by a pull or an unzip) is
//! never printed nor reused, and the run's question asks again; one whose
//! helpers changed since is dropped and its cells run again.

use std::path::{Path, PathBuf};

use signex_cell_runtime::{is_link, linked_cell_folder, make_real_folder, notebook_helpers};
use signex_notebook::cell::{
    CELL_CACHE_PATH, CacheRecord, CellCache, PythonCell, RunInputs, WorkerProblem, cache_state,
    cells_hash, helpers_hash, trusted_cache,
};

use super::record::{RecordRead, ResultRecord};
use crate::io_ports::worker::run_job;

/// What a run, a page or an export reads of a project's cells on disk: the
/// results it may print and reuse, the inputs a run's answer covers, and
/// why no cell may run when the helper files could not be checked
/// (review of the 2026-11-28 rulings, M2 and M3: fail closed).
#[derive(Debug, Clone, Default)]
pub(crate) struct CellsOnDisk {
    pub cache: CellCache,
    pub inputs: RunInputs,
    pub problem: Option<WorkerProblem>,
}

/// Blocking: the project's cells on disk for `cells`, against this
/// computer's own record as `kept` holds it: with none, or one that could
/// not be read, no result prints. When the helpers could not be checked,
/// no result prints and `problem` says why.
pub(crate) fn read_cells_on_disk(
    project_dir: &Path,
    cells: &[PythonCell],
    kept: &RecordRead,
) -> CellsOnDisk {
    let (helpers, problem) = match notebook_helpers(project_dir) {
        Ok(files) => (helpers_hash(&files), None),
        Err(problem) => (format!("not checked: {problem}"), Some(problem)),
    };
    let bytes = cache_bytes(project_dir);
    let record = kept.record.as_ref();
    let cache = if problem.is_some() {
        CellCache::default()
    } else {
        trusted_cache(bytes.as_deref(), record, &helpers)
    };
    CellsOnDisk {
        cache,
        inputs: RunInputs {
            cells: cells_hash(cells),
            cache: cache_state(bytes.as_deref(), record),
            helpers,
        },
        problem,
    }
}

/// Write the project's cell results, then `record` of them with `helpers`,
/// the helper files' hash the run started with. The record is last: when it
/// does not land, the new results are there and are not trusted.
pub(super) async fn write_cache(
    project_dir: PathBuf,
    cache: CellCache,
    helpers: &str,
    record: &ResultRecord,
) -> Result<(), String> {
    let expect = record.expected().await;
    let bytes = run_job(move || write_results(&project_dir, &cache)).await??;
    let kept = match expect {
        Ok(expect) => record.keep(&CacheRecord::of(&bytes, helpers), expect).await,
        Err(why) => Err(why),
    };
    kept.map_err(|why| format!("this computer's record of them: {why}"))
}

/// Blocking: write the results file, atomically, never through a link a
/// received project planted (`.signex/` or the file itself): its bytes.
fn write_results(project_dir: &Path, cache: &CellCache) -> Result<Vec<u8>, String> {
    let path = project_dir.join(CELL_CACHE_PATH);
    let folder = Path::new(CELL_CACHE_PATH)
        .parent()
        .map(|folder| folder.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    make_real_folder(project_dir, &folder).map_err(|error| error.to_string())?;
    if is_link(&path) {
        return Err(format!(
            "{} is a link; the results are not written through it",
            path.display()
        ));
    }
    let bytes = cache.to_bytes().map_err(|error| error.to_string())?;
    // The opened folder decides where it lands (#3443).
    crate::app::document_ids::write_file_in(
        Some(project_dir),
        &path,
        &bytes,
        crate::app::document_ids::Landing::ReplaceInExistingFolder,
    )
    .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(bytes)
}

fn cache_bytes(project_dir: &Path) -> Option<Vec<u8>> {
    let path = project_dir.join(CELL_CACHE_PATH);
    if linked_cell_folder(project_dir).is_some() || is_link(&path) {
        return None;
    }
    // A FIFO there would hang the read, a device or a huge file exhaust
    // memory: only a regular file within the size cap is read (#3080),
    // decided on the opened handle (#3443).
    crate::app::document_ids::read_file_in(Some(project_dir), &path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_notebook::cell::{CachedCell, RunOutput};

    fn one_result() -> CellCache {
        let mut cache = CellCache::default();
        cache.insert(
            "ripple",
            CachedCell {
                source_hash: "s".into(),
                runtime: "Python 3.12.7".into(),
                inputs: Vec::new(),
                output: RunOutput {
                    stdout: "1.02 A\n".into(),
                    ..RunOutput::default()
                },
                ran_at: "2026-11-28T10:00".into(),
            },
        );
        cache
    }

    /// Caner, 2026-11-28: the results the app wrote read back; edited on
    /// disk they are dropped, not printed, and the run's inputs name the
    /// foreign file, so the run asks again; a changed helper drops them.
    #[test]
    fn a_cache_edited_on_disk_is_dropped_not_printed() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("notebook")).unwrap();
        let helpers = helpers_hash(&notebook_helpers(project.path()).unwrap());
        let bytes = write_results(project.path(), &one_result()).unwrap();
        let record = Some(CacheRecord::of(&bytes, &helpers));
        let read =
            |bytes: Option<&[u8]>, helpers: &str| trusted_cache(bytes, record.as_ref(), helpers);
        assert_eq!(
            read(Some(&bytes), &helpers).len(),
            1,
            "the app's own results"
        );
        assert_eq!(cache_state(Some(&bytes), record.as_ref()), "");
        let edited = String::from_utf8(bytes.clone())
            .unwrap()
            .replace("1.02 A", "9.99 A")
            .into_bytes();
        std::fs::write(project.path().join(CELL_CACHE_PATH), &edited).unwrap();
        let on_disk = cache_bytes(project.path());
        assert!(
            read(on_disk.as_deref(), &helpers).is_empty(),
            "dropped, not printed"
        );
        assert_ne!(
            cache_state(on_disk.as_deref(), record.as_ref()),
            "",
            "asks again"
        );
        std::fs::write(project.path().join("notebook/helpers.py"), "x = 2\n").unwrap();
        let changed = helpers_hash(&notebook_helpers(project.path()).unwrap());
        assert!(
            read(Some(&bytes), &changed).is_empty(),
            "a helper changed since"
        );
    }

    /// #3080: a results file that is no regular file (a FIFO would hang
    /// the export's read) is not read.
    #[allow(
        clippy::disallowed_methods,
        reason = "the test makes a FIFO with mkfifo"
    )]
    #[cfg(unix)]
    #[test]
    fn a_results_file_that_is_a_fifo_is_not_read() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join(".signex")).unwrap();
        let fifo = project.path().join(CELL_CACHE_PATH);
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("mkfifo runs");
        assert!(made.success());
        assert!(cache_bytes(project.path()).is_none(), "returned, not hung");
    }

    /// Review of the 2026-11-28 rulings, M2 and M3: helper files that
    /// could not be checked print no result and name why, so no run starts.
    #[test]
    fn helpers_that_cannot_be_checked_print_nothing_and_say_why() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("notebook/__pycache__")).unwrap();
        std::fs::write(project.path().join("notebook/__pycache__/h.pyc"), b"\x00").unwrap();
        let on_disk = read_cells_on_disk(project.path(), &[], &RecordRead::default());
        assert!(on_disk.cache.is_empty());
        assert!(
            matches!(
                on_disk.problem,
                Some(WorkerProblem::HelperFiles {
                    issue: signex_notebook::cell::HelperIssue::Bytecode,
                    ..
                })
            ),
            "{:?}",
            on_disk.problem
        );
    }
}
