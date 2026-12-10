//! What the runtime and a cell's worker report, as catalog lines
//! (`notebook_cells.ftl`, "Why the runtime cannot be used" and "What a
//! worker says"): the runtime crate returns data, the app names it
//! (security review 2, minor 14). An argument is a path, a number or the
//! operating system's own error text.

use signex_cell_runtime::RuntimeProblem;
use signex_i18n::{Translatable, ids};
use signex_notebook::cell::{HelperIssue, MovedFile, OutputLimitKind, WorkerProblem};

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
        WorkerProblem::ForgedReply => Translatable::new(ids::NOTEBOOK_CELLS_WORKER_FORGED_REPLY),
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
            changed,
            gone,
        } => planted_line(removed, moved, kept)
            .arg("changed", changed.len())
            .arg("changed_paths", list(changed))
            .arg("gone", gone.len())
            .arg("gone_paths", list(gone)),
        WorkerProblem::OverQuota { mib } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_OVER_QUOTA).arg("mib", *mib)
        }
        WorkerProblem::TooManyEntries { folder, limit } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_TOO_MANY_ENTRIES)
                .arg("folder", folder.clone())
                .arg("limit", *limit)
        }
        WorkerProblem::Privileged => Translatable::new(ids::NOTEBOOK_CELLS_WORKER_PRIVILEGED),
        WorkerProblem::ThreadsLeft { count } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_THREADS_LEFT).arg("count", *count)
        }
        WorkerProblem::WeakLandlock => Translatable::new(ids::NOTEBOOK_CELLS_WORKER_WEAK_LANDLOCK),
        WorkerProblem::ReadImpliesExec => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_READ_IMPLIES_EXEC)
        }
        WorkerProblem::HiddenTasks => Translatable::new(ids::NOTEBOOK_CELLS_WORKER_HIDDEN_TASKS),
        WorkerProblem::PackedFileWritten { path } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_PACKED_FILE_WRITTEN)
                .arg("path", path.clone())
        }
        WorkerProblem::HelpersChanged => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_HELPERS_CHANGED)
        }
        WorkerProblem::FolderNotListed { path } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_FOLDER_NOT_LISTED)
                .arg("path", path.clone())
        }
        WorkerProblem::HardLinkedFile { path } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_HARD_LINKED_FILE).arg("path", path.clone())
        }
        WorkerProblem::HelperFiles { path, issue } => {
            let id = match issue {
                HelperIssue::TooMany => ids::NOTEBOOK_CELLS_WORKER_HELPERS_TOO_MANY,
                HelperIssue::TooLarge => ids::NOTEBOOK_CELLS_WORKER_HELPERS_TOO_LARGE,
                HelperIssue::Unreadable => ids::NOTEBOOK_CELLS_WORKER_HELPERS_UNREADABLE,
                HelperIssue::Link => ids::NOTEBOOK_CELLS_WORKER_HELPERS_LINK,
                HelperIssue::Bytecode => ids::NOTEBOOK_CELLS_WORKER_HELPERS_BYTECODE,
                HelperIssue::NotAFolder => ids::NOTEBOOK_CELLS_WORKER_HELPERS_NOT_A_FOLDER,
            };
            Translatable::new(id).arg("path", path.clone())
        }
        WorkerProblem::OutputLimit { what, limit } => {
            let id = match what {
                OutputLimitKind::Text => ids::NOTEBOOK_CELLS_WORKER_TEXT_CUT,
                OutputLimitKind::FigureSize => ids::NOTEBOOK_CELLS_WORKER_FIGURE_TOO_LARGE,
                OutputLimitKind::FigureCount => ids::NOTEBOOK_CELLS_WORKER_TOO_MANY_FIGURES,
            };
            Translatable::new(id).arg("limit", *limit)
        }
        WorkerProblem::MemoryCap { mib } => {
            Translatable::new(ids::NOTEBOOK_CELLS_WORKER_MEMORY_CAP).arg("mib", *mib)
        }
    }
}

/// Paths as one argument: a list of file names, the same in every
/// language.
fn list(paths: &[String]) -> String {
    paths.join(", ")
}

/// What the sweep did with what a run left, every part in one line: the
/// Signex documents moved to the quarantine (the first with its new
/// place), those that could not be moved, and the links, FIFOs and devices
/// removed.
fn planted_line(removed: &[String], moved: &[MovedFile], kept: &[String]) -> Translatable {
    let (from, to) = moved
        .first()
        .map(|file| (file.from.clone(), file.to.clone()))
        .unwrap_or_default();
    let place = Translatable::new(ids::NOTEBOOK_CELLS_WORKER_MOVED_PLACE)
        .arg("from", from)
        .arg("to", to);
    Translatable::new(ids::NOTEBOOK_CELLS_WORKER_PLANTED)
        .arg("moved", moved.len())
        .arg("place", place)
        .arg("more", moved.len().saturating_sub(1))
        .arg("kept", kept.len())
        .arg("kept_paths", list(kept))
        .arg("removed", removed.len())
        .arg("removed_paths", list(removed))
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
            planted(&["notebook/pipe"], &[], &[], &[], &[]),
            planted(
                &[],
                &[(
                    "notebook/power.snxnbk",
                    ".signex/quarantine/r/notebook/power.snxnbk",
                )],
                &[],
                &[],
                &[],
            ),
            planted(&[], &[], &["notebook/x.snxsch"], &[], &[]),
            planted(
                &[],
                &[],
                &[],
                &["notebook/power.snxnbk"],
                &["notebook/old.snxnbk"],
            ),
            WorkerProblem::OverQuota { mib: 512 },
            WorkerProblem::TooManyEntries {
                folder: "notebook/data".into(),
                limit: 200_000,
            },
            WorkerProblem::Privileged,
            WorkerProblem::ThreadsLeft { count: 2 },
            WorkerProblem::WeakLandlock,
            WorkerProblem::ReadImpliesExec,
            WorkerProblem::HiddenTasks,
            WorkerProblem::HardLinkedFile {
                path: "notebook/cell-output/planted.csv".into(),
            },
            WorkerProblem::HelperFiles {
                path: "notebook/__pycache__".into(),
                issue: HelperIssue::Bytecode,
            },
            WorkerProblem::HelperFiles {
                path: "notebook".into(),
                issue: HelperIssue::TooMany,
            },
            WorkerProblem::HelperFiles {
                path: "notebook/big.py".into(),
                issue: HelperIssue::TooLarge,
            },
            WorkerProblem::HelperFiles {
                path: "notebook/locked".into(),
                issue: HelperIssue::Unreadable,
            },
            WorkerProblem::HelperFiles {
                path: "notebook/lib".into(),
                issue: HelperIssue::Link,
            },
            WorkerProblem::HelperFiles {
                path: "notebook".into(),
                issue: HelperIssue::NotAFolder,
            },
            WorkerProblem::PackedFileWritten {
                path: "notebook/cell-output/results.zip".into(),
            },
            WorkerProblem::HelpersChanged,
            WorkerProblem::FolderNotListed {
                path: "notebook/cell-output/h".into(),
            },
            WorkerProblem::OutputLimit {
                what: OutputLimitKind::Text,
                limit: 1_000_000,
            },
            WorkerProblem::OutputLimit {
                what: OutputLimitKind::FigureSize,
                limit: 5_000_000,
            },
            WorkerProblem::OutputLimit {
                what: OutputLimitKind::FigureCount,
                limit: 20,
            },
            WorkerProblem::MemoryCap { mib: 1024 },
            // Last: the checks below index the list by position.
            WorkerProblem::ForgedReply,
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
            moved.contains(".signex/quarantine/r/notebook/power.snxnbk"),
            "{moved}"
        );
        assert!(moved.contains("not deleted"), "{moved}");
        // Review 3, minor 6: every part of a sweep shows, not only the
        // first.
        // Review 4, minor 1: changed and gone documents show with the rest.
        let all = worker_problem_line(&planted(
            &["notebook/pipe"],
            &[(
                "notebook/a.snxnbk",
                ".signex/quarantine/r/notebook/a.snxnbk",
            )],
            &["notebook/b.snxsch"],
            &["notebook/c.snxsch"],
            &["notebook/d.snxnbk"],
        ))
        .render_en_us();
        for part in [
            "notebook/a.snxnbk",
            "notebook/b.snxsch",
            "notebook/pipe",
            "notebook/c.snxsch",
            "notebook/d.snxnbk",
        ] {
            assert!(all.contains(part), "{part}: {all}");
        }
        let entries = worker_problem_line(&worker[16]).render_en_us();
        assert!(entries.contains("notebook/data"), "{entries}");
    }

    fn planted(
        removed: &[&str],
        moved: &[(&str, &str)],
        kept: &[&str],
        changed: &[&str],
        gone: &[&str],
    ) -> WorkerProblem {
        let owned = |list: &[&str]| list.iter().map(ToString::to_string).collect();
        WorkerProblem::Planted {
            removed: owned(removed),
            moved: moved
                .iter()
                .map(|(from, to)| MovedFile {
                    from: from.to_string(),
                    to: to.to_string(),
                })
                .collect(),
            kept: owned(kept),
            changed: owned(changed),
            gone: owned(gone),
        }
    }
}
