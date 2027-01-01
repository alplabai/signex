//! The words of a finished Generate: what was written, why nothing was,
//! and what the files leave out.

use signex_i18n::{I18n, Localized, Translatable, ids, t};
use signex_output::fab::{
    FabMessage, FabNote, note_message, panel_refused_message, refused_message,
};
use signex_types::output_job::{CheckedDrc, DrcStatus};

use super::{FabProblem, FabWritten};

/// A message of `signex_output::fab`, rendered on the screen: with the
/// bidi isolation marks of `I18n::message`, as every `t!` line. The
/// arguments and ids come from the one mapping `signex-batch` renders too.
fn localized(message: &FabMessage, i18n: &I18n) -> Localized {
    i18n.message(message.id(), &message.args())
}

/// What the assembly drawings or the STEP model leave out (#2489).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardNote {
    /// Holes left out of the STEP board body, each meeting a hole cut
    /// before it, as in the 3D view.
    HolesLeftOut(usize),
    /// Pockets the STEP board body does not cut (#2595): no depth, or one
    /// not inside the board's thickness.
    PocketsLeftOut(usize),
    /// A part's model could not be read; the STEP model holds its plain
    /// body. The model's source as text, and why.
    ModelUnread { source: String, why: String },
    /// Characters of the assembly PDF that no bundled font covers.
    CharsNotCovered(String),
}

/// The line that says what Generate wrote and where.
pub(crate) fn written_text(written: &FabWritten, i18n: &I18n) -> Localized {
    let folder = written.folder.display().to_string();
    t!(
        i18n,
        ids::FAB_OUTPUTS_WRITTEN,
        "count" => written.files.len(),
        "folder" => folder.as_str()
    )
}

/// The bold lead of the written banner: "14 files written to".
pub(crate) fn written_lead(written: &FabWritten, i18n: &I18n) -> Localized {
    t!(
        i18n,
        ids::FAB_OUTPUTS_WRITTEN_TO,
        "count" => written.files.len()
    )
}

/// The catalog message of why Generate wrote nothing, and its `why`. What
/// the shared builder refuses is worded in `signex_output::fab`.
fn problem_message(problem: &FabProblem) -> FabMessage {
    let with_why = |id, why: &String| FabMessage::new(id).arg("why", why.as_str());
    match problem {
        FabProblem::Refused(error) => refused_message(error),
        FabProblem::PanelRefused(why) => panel_refused_message(why),
        FabProblem::BoardGone => FabMessage::new(ids::FAB_OUTPUTS_BOARD_GONE),
        FabProblem::NotOneState(why) => with_why(ids::FAB_OUTPUTS_NOT_ONE_STATE, why),
        FabProblem::WriteFailed(why) => with_why(ids::FAB_OUTPUTS_WRITE_FAILED, why),
        FabProblem::AssemblyRefused(why) => with_why(ids::FAB_OUTPUTS_ASSEMBLY_REFUSED, why),
        FabProblem::StepRefused(why) => with_why(ids::FAB_OUTPUTS_STEP_REFUSED, why),
        FabProblem::Stopped => FabMessage::new(ids::FAB_OUTPUTS_STOPPED),
    }
}

/// Why Generate wrote nothing.
pub(crate) fn problem_text(problem: &FabProblem, i18n: &I18n) -> Localized {
    localized(&problem_message(problem), i18n)
}

/// [`problem_text`] as a command's refusal (`fabrication_outputs`, #2470).
pub(crate) fn problem_reason(problem: &FabProblem) -> Translatable {
    problem_message(problem).to_translatable()
}

/// What the written fabrication files leave out.
pub(crate) fn note_text(note: FabNote, i18n: &I18n) -> Localized {
    localized(&note_message(&note), i18n)
}

/// What the written drawings or model leave out.
pub(crate) fn board_note_text(note: &BoardNote, i18n: &I18n) -> Localized {
    match note {
        BoardNote::HolesLeftOut(count) => {
            t!(i18n, ids::FAB_OUTPUTS_NOTE_HOLES, "count" => *count)
        }
        BoardNote::PocketsLeftOut(count) => {
            t!(i18n, ids::FAB_OUTPUTS_NOTE_POCKETS, "count" => *count)
        }
        BoardNote::ModelUnread { source, why } => t!(
            i18n,
            ids::FAB_OUTPUTS_NOTE_MODEL_UNREAD,
            "source" => source.as_str(),
            "why" => why.as_str()
        ),
        BoardNote::CharsNotCovered(chars) => {
            t!(i18n, ids::FAB_OUTPUTS_NOTE_CHARS, "chars" => chars.as_str())
        }
    }
}

/// The older files of the same stem left in the folder; `None` when there
/// are none.
pub(crate) fn stale_text(written: &FabWritten, i18n: &I18n) -> Option<Localized> {
    if written.stale.is_empty() {
        return None;
    }
    let files = written.stale.join(", ");
    Some(t!(
        i18n,
        ids::FAB_OUTPUTS_STALE,
        "count" => written.stale.len(),
        "files" => files.as_str()
    ))
}

/// What the files state of the board's own design rule check (#4259):
/// passed, failed with its counts, or not checked. The board's check also
/// for a set made from its panel. `None` when no job file was written (a
/// set of assembly documents only): no file states the check then.
pub(crate) fn drc_text(written: &FabWritten, i18n: &I18n) -> Option<Localized> {
    Some(match written.stated_drc()? {
        DrcStatus::NotChecked => t!(i18n, ids::FAB_OUTPUTS_DRC_NOT_CHECKED),
        DrcStatus::Checked(CheckedDrc { counts, rules }) if counts.is_clean() => t!(
            i18n,
            ids::FAB_OUTPUTS_DRC_CLEAN,
            "rules" => rules.source.as_str(),
            "warnings" => counts.warnings,
            "waived" => counts.waived
        ),
        DrcStatus::Checked(CheckedDrc { counts, rules }) => t!(
            i18n,
            ids::FAB_OUTPUTS_DRC_FAILING,
            "rules" => rules.source.as_str(),
            "errors" => counts.errors,
            "warnings" => counts.warnings,
            "unchecked" => counts.not_checked,
            "waived" => counts.waived
        ),
    })
}

/// Whether the written files state a design rule check that failed or did
/// not run (#4259): a warning. A set with no job file states none.
pub(crate) fn drc_warns(written: &FabWritten) -> bool {
    written.stated_drc().is_some_and(|drc| !drc.is_clean())
}

/// How much a note of a finished Generate matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteSeverity {
    /// The set leaves something out: a zone not filled, a part with no
    /// designator, a model unread.
    Warning,
    /// Older files beside the set: sent with it they can break a fab order.
    Error,
}

/// Every note of `written`, in the order the dialog lists them, each with
/// its severity: what the files and the documents leave out, a design rule
/// check that failed or did not run (#4259), then the stale files. A check
/// that passed is said in the banner, not as a note.
pub(crate) fn outcome_notes(written: &FabWritten, i18n: &I18n) -> Vec<(NoteSeverity, Localized)> {
    let mut notes: Vec<(NoteSeverity, Localized)> = written
        .notes
        .iter()
        .map(|n| (NoteSeverity::Warning, note_text(n.clone(), i18n)))
        .collect();
    notes.extend(
        written
            .board_notes
            .iter()
            .map(|n| (NoteSeverity::Warning, board_note_text(n, i18n))),
    );
    if drc_warns(written) {
        notes.extend(drc_text(written, i18n).map(|line| (NoteSeverity::Warning, line)));
    }
    notes.extend(stale_text(written, i18n).map(|line| (NoteSeverity::Error, line)));
    notes
}

/// The Messages line of a finished Generate: what was written, then every
/// note, the design rule check status (#4259) and the stale files. It is a
/// warning when the set is incomplete, the board's check failed or did not
/// run, or the folder holds older files, so it is not read as a clean set.
pub(crate) fn written_message(written: &FabWritten, i18n: &I18n) -> (String, bool) {
    let is_warning = !written.notes.is_empty()
        || !written.board_notes.is_empty()
        || drc_warns(written)
        || !written.stale.is_empty();
    let mut parts = vec![written_text(written, i18n).into_string()];
    parts.extend(
        written
            .notes
            .iter()
            .map(|n| note_text(n.clone(), i18n).into_string()),
    );
    parts.extend(
        written
            .board_notes
            .iter()
            .map(|n| board_note_text(n, i18n).into_string()),
    );
    parts.extend(drc_text(written, i18n).map(Localized::into_string));
    parts.extend(stale_text(written, i18n).map(Localized::into_string));
    (parts.join(" "), is_warning)
}
