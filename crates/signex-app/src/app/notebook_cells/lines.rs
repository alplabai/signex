//! What the runtime and a cell's worker report, as catalog lines
//! (`notebook_cells.ftl`, "Why the runtime cannot be used" and "What a
//! worker says"): the runtime crate returns data, the app names it
//! (security review 2, minor 14). An argument is a path, a number or the
//! operating system's own error text.

use signex_cell_runtime::RuntimeProblem;
use signex_i18n::{Translatable, ids};
use signex_notebook::cell::{MovedFile, WorkerProblem};

/// Why the installed runtime cannot be used.
pub(crate) fn runtime_problem_line(problem: &RuntimeProblem) -> Translatable {
    match problem {
        RuntimeProblem::NotInstalled => Translatable::new(ids::NOTEBOOK_CELLS_NOT_INSTALLED),
        RuntimeProblem::Unreadable { reason } => {
            Translatable::new(ids::NOTEBOOK_CELLS_PROBLEM_UNREADABLE).arg("why", reason.clone())
        }
        RuntimeProblem::OtherFormat { found } => {
            Translatable::new(ids::NOTEBOOK_CELLS_PROBLEM_OTHER_FORMAT).arg("found", found.clone())
        }
        RuntimeProblem::OtherPlatform { found } => {
            Translatable::new(ids::NOTEBOOK_CELLS_PROBLEM_OTHER_PLATFORM)
                .arg("found", found.clone())
        }
        RuntimeProblem::Changed { file } => {
            Translatable::new(ids::NOTEBOOK_CELLS_PROBLEM_CHANGED).arg("file", file.clone())
        }
        RuntimeProblem::NoConfinement => Translatable::new(ids::NOTEBOOK_CELLS_NO_CONFINEMENT),
    }
}

/// Why a cell's worker failed.
pub(crate) fn worker_problem_line(problem: &WorkerProblem) -> Translatable {
    let why = |id, why: &str| Translatable::new(id).arg("why", why.to_string());
    match problem {
        WorkerProblem::NoConfinement => Translatable::new(ids::NOTEBOOK_CELLS_NO_CONFINEMENT),
        WorkerProblem::LinkedFolder { path } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_LINKED_FOLDER).arg("path", path.clone())
        }
        WorkerProblem::ScratchFolder { why: text } => {
            why(ids::NOTEBOOK_CELLS_WORKER_SCRATCH_FOLDER, text)
        }
        WorkerProblem::DidNotStart { why: text } => {
            why(ids::NOTEBOOK_CELLS_WORKER_DID_NOT_START, text)
        }
        WorkerProblem::NotConfined { why: text } => {
            why(ids::NOTEBOOK_CELLS_WORKER_NOT_CONFINED, text)
        }
        WorkerProblem::HandOff { why: text } => why(ids::NOTEBOOK_CELLS_WORKER_HAND_OFF, text),
        WorkerProblem::NotWatched { why: text } => {
            why(ids::NOTEBOOK_CELLS_WORKER_NOT_WATCHED, text)
        }
        WorkerProblem::InsideWorker { why: text } => why(ids::NOTEBOOK_CELLS_WORKER_INSIDE, text),
        WorkerProblem::OtherProtocol { found, expected } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_OTHER_PROTOCOL)
                .arg("found", *found)
                .arg("expected", *expected)
        }
        WorkerProblem::Ended { status, last } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_ENDED)
                .arg("status", status.clone())
                .arg("last", last.clone())
        }
        WorkerProblem::Crashed { signal } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_CRASHED).arg("signal", *signal)
        }
        WorkerProblem::Planted {
            removed,
            moved,
            kept,
        } => planted_line(removed, moved, kept),
        WorkerProblem::DocumentChanged { paths } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_DOCUMENT_CHANGED)
                .arg("paths", paths.join(", "))
        }
        WorkerProblem::OverQuota { mib } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_OVER_QUOTA).arg("mib", *mib)
        }
    }
}

/// What the sweep did with what a run left, the person's files first: a
/// Signex document moved to the quarantine (with its new place), one that
/// could not be moved, then the links, FIFOs and devices removed.
fn planted_line(removed: &[String], moved: &[MovedFile], kept: &[String]) -> Translatable {
    if !moved.is_empty() {
        let places: Vec<String> = moved
            .iter()
            .map(|file| format!("{} → {}", file.from, file.to))
            .collect();
        return Translatable::new(ids::NOTEBOOK_CELLS_WORKER_MOVED)
            .arg("count", moved.len())
            .arg("places", places.join(", "));
    }
    if !kept.is_empty() {
        return Translatable::new(ids::NOTEBOOK_CELLS_WORKER_NOT_MOVED)
            .arg("count", kept.len())
            .arg("paths", kept.join(", "));
    }
    Translatable::new(ids::NOTEBOOK_CELLS_WORKER_REMOVED)
        .arg("count", removed.len())
        .arg("paths", removed.join(", "))
}

#[cfg(test)]
mod tests {
    use signex_i18n::RenderTranslatable as _;

    use super::*;

    /// Minor 14: every problem has its own catalog line, and each renders.
    #[test]
    fn every_runtime_and_worker_problem_reads_from_the_catalog() {
        let runtime = [
            RuntimeProblem::NotInstalled,
            RuntimeProblem::Unreadable { reason: "r".into() },
            RuntimeProblem::OtherFormat { found: "f".into() },
            RuntimeProblem::OtherPlatform { found: "p".into() },
            RuntimeProblem::Changed {
                file: "lib/x.py".into(),
            },
            RuntimeProblem::NoConfinement,
        ];
        let worker = [
            WorkerProblem::NoConfinement,
            WorkerProblem::LinkedFolder { path: "n".into() },
            WorkerProblem::ScratchFolder { why: "w".into() },
            WorkerProblem::DidNotStart { why: "w".into() },
            WorkerProblem::NotConfined { why: "w".into() },
            WorkerProblem::HandOff { why: "w".into() },
            WorkerProblem::NotWatched { why: "w".into() },
            WorkerProblem::InsideWorker { why: "w".into() },
            WorkerProblem::OtherProtocol {
                found: 2,
                expected: 1,
            },
            WorkerProblem::Ended {
                status: "exit 1".into(),
                last: "x".into(),
            },
            WorkerProblem::Crashed { signal: 11 },
            WorkerProblem::Planted {
                removed: vec!["notebook/pipe".into()],
                moved: Vec::new(),
                kept: Vec::new(),
            },
            WorkerProblem::Planted {
                removed: Vec::new(),
                moved: vec![MovedFile {
                    from: "notebook/power.snxnbk".into(),
                    to: ".signex/cells/quarantine/r/notebook/power.snxnbk".into(),
                }],
                kept: Vec::new(),
            },
            WorkerProblem::Planted {
                removed: Vec::new(),
                moved: Vec::new(),
                kept: vec!["notebook/x.snxsch".into()],
            },
            WorkerProblem::DocumentChanged {
                paths: vec!["notebook/design.snxnbk".into()],
            },
            WorkerProblem::OverQuota { mib: 512 },
        ];
        let lines: Vec<Translatable> = runtime
            .iter()
            .map(runtime_problem_line)
            .chain(worker.iter().map(worker_problem_line))
            .collect();
        for line in &lines {
            let text = line.render_en_us();
            assert!(
                !text.is_empty() && !text.contains("notebook-cells-"),
                "{text}"
            );
        }
        let changed = runtime_problem_line(&RuntimeProblem::Changed {
            file: "lib/x.py".into(),
        });
        assert!(changed.render_en_us().contains("lib/x.py"));
        // A moved file is named with its new place, and as moved, not
        // removed.
        let moved = worker_problem_line(&worker[12]).render_en_us();
        assert!(
            moved.contains(".signex/cells/quarantine/r/notebook/power.snxnbk"),
            "{moved}"
        );
        assert!(moved.contains("not deleted"), "{moved}");
    }
}
