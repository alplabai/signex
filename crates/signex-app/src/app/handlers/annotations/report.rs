//! The Messages lines of a scan: the files that could not be read and each
//! problem, with its file and line.

use signex_i18n::{I18n, Localized, ids, t};
use signex_notebook::{NOTEBOOK_DIR, ProblemKind};

use super::TARGET;
use crate::panels::annotations::{FileReadError, NotebookScan, ScanProblem};

/// One Messages line per file that could not be read and per problem.
pub(super) fn report_scan(scan: &NotebookScan, i18n: &I18n) {
    for why in &scan.unlisted {
        let line = t!(
            i18n, ids::ANNOTATIONS_READ_FAILED,
            "file" => NOTEBOOK_DIR, "why" => why.as_str()
        );
        log::warn!(target: TARGET, "{}", line.into_string());
    }
    for file in &scan.files {
        if let Some(why) = &file.read_error {
            let why = match why {
                FileReadError::Io(reason) => signex_i18n::Arg::from(reason.as_str()),
                FileReadError::NotUtf8 => {
                    signex_i18n::Translatable::new(ids::ANNOTATIONS_NOT_UTF8).into()
                }
            };
            let line = t!(
                i18n, ids::ANNOTATIONS_READ_FAILED,
                "file" => file.label.as_str(), "why" => why
            );
            log::warn!(target: TARGET, "{}", line.into_string());
        }
        for problem in &file.problems {
            let line = problem_text(i18n, &file.label, problem);
            log::warn!(target: TARGET, "{}", line.into_string());
        }
    }
}

/// The Messages line of one problem: the file, the line, what was skipped.
pub(crate) fn problem_text(i18n: &I18n, file: &str, problem: &ScanProblem) -> Localized {
    let line = problem.line.to_string();
    let at = |id: signex_i18n::MessageId| t!(i18n, id, "file" => file, "line" => line.as_str());
    match &problem.kind {
        ProblemKind::UnclosedFrontMatter => at(ids::ANNOTATIONS_PROBLEM_UNCLOSED_FRONT_MATTER),
        ProblemKind::MissingKind => at(ids::ANNOTATIONS_PROBLEM_MISSING_KIND),
        ProblemKind::MissingBody => at(ids::ANNOTATIONS_PROBLEM_MISSING_BODY),
        ProblemKind::UnbalancedBlock => at(ids::ANNOTATIONS_PROBLEM_UNBALANCED_BLOCK),
        ProblemKind::UnknownKind { kind } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_UNKNOWN_KIND,
            "file" => file, "line" => line.as_str(), "kind" => kind.as_str()
        ),
        ProblemKind::UnknownStatus { kind, status } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_UNKNOWN_STATUS,
            "file" => file, "line" => line.as_str(),
            "kind" => kind.token(), "status" => status.as_str()
        ),
        ProblemKind::BadDate { date } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_BAD_DATE,
            "file" => file, "line" => line.as_str(), "date" => date.as_str()
        ),
        ProblemKind::UnknownArgument { argument } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_UNKNOWN_ARGUMENT,
            "file" => file, "line" => line.as_str(), "argument" => argument.as_str()
        ),
        ProblemKind::NotText { argument } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_NOT_TEXT,
            "file" => file, "line" => line.as_str(), "argument" => argument.as_str()
        ),
        ProblemKind::Unclosed { opener } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_UNCLOSED,
            "file" => file, "line" => line.as_str(), "opener" => opener_text(*opener)
        ),
        ProblemKind::BadReference { reference } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_BAD_REFERENCE,
            "file" => file, "line" => line.as_str(), "reference" => reference.as_str()
        ),
        ProblemKind::BadId { kind, id } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_BAD_ID,
            "file" => file, "line" => line.as_str(), "id" => id.as_str(),
            "kind" => kind.function(), "prefix" => kind.id_prefix()
        ),
        ProblemKind::DuplicateId { id } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_DUPLICATE_ID,
            "file" => file, "line" => line.as_str(), "id" => id.as_str()
        ),
        ProblemKind::BadField { argument, value } => t!(
            i18n, ids::ANNOTATIONS_PROBLEM_BAD_FIELD,
            "file" => file, "line" => line.as_str(),
            "argument" => argument.as_str(), "value" => value.as_str()
        ),
    }
}

/// How an opener reads in a Messages line: a block comment as `/*`.
fn opener_text(opener: char) -> String {
    match opener {
        '/' => "/*".to_string(),
        other => other.to_string(),
    }
}
