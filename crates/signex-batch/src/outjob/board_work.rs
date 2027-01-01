//! The board outputs of a run: Gerber, NC drill, test points, IPC-2581, ODB++
//! and pick and place, made by `signex_output::fab::build_files`, the writer
//! the app's Export Job calls, from the project's saved board (#3646).
//!
//! What the app decides about a board output is decided the same way: an
//! output that lists parts is refused for a variant other than the base one
//! (`variant_refusal`), the designator standard is the project's, and a board
//! with a panel is written whole. The STEP model and the assembly PDF are not
//! here; `plan::refuse_unsupported` refuses them.

use signex_drc::EdgeGaps;
use signex_i18n::I18n;
use signex_output::fab::{
    BuildRequest, FabMessage, GaplessPours, build_files, kinds_of, note_message, pour_edge_gaps,
    variant_refusal,
};
use signex_types::designator::DesignatorStandard;
use signex_types::output_job::{DrcStatus, GerberSettings, OutputKind, PlannedOutput};
use signex_types::pcb::PcbBoard;
use signex_types::project::FabOutputKinds;

use super::plan::Job;
use super::work::Made;
use crate::board::{LoadedBoard, load_board};
use crate::files::ProjectFiles;
use crate::outcome::Outcome;
use crate::project::Project;

/// One board output, ready to be made after Validate: the board as saved and
/// what to write from it.
pub(super) struct BoardWork {
    output: String,
    name: String,
    board: PcbBoard,
    kinds: FabOutputKinds,
    whole_panel: bool,
    designator_standard: Option<DesignatorStandard>,
    gerber: GerberSettings,
    /// The board-edge clearance each pour keeps (#4299): that of the rules
    /// Validate's DRC applies.
    edge_gaps: EdgeGaps,
    /// The line that says the pours keep less gap than the rule text asks:
    /// the rules do not compile, so the pours are written with none, or
    /// apply only in part (#4389). Said with the output's warnings.
    gaps_refused: Option<String>,
}

/// Whether the run needs the project's board: a board output, or a BOM,
/// which leaves out the parts the board's footprints leave out.
pub(super) fn needs_board(job: &Job) -> bool {
    job.run
        .plan
        .outputs
        .iter()
        .any(|output| output.kind.is_board() || output.kind == OutputKind::Bom)
}

/// Whether Validate runs DRC: the run makes a board output, as the app's.
pub(super) fn runs_drc(job: &Job) -> bool {
    job.run
        .plan
        .outputs
        .iter()
        .any(|output| output.kind.is_board())
}

/// The project's board when the run needs it. A board the project declares
/// and cannot hand over is a run that cannot be done (exit 2); a board saved
/// by a newer Signex is read as it is and `notes` say so.
pub(super) fn load(
    files: &dyn ProjectFiles,
    project: &Project,
    job: &Job,
    notes: &mut Vec<String>,
) -> Result<Option<LoadedBoard>, Outcome> {
    if !needs_board(job) {
        return Ok(None);
    }
    match load_board(files, project) {
        Ok(mut loaded) => {
            if let Some(note) = loaded.as_ref().and_then(|board| board.note.as_ref()) {
                notes.push(format!("signex-batch: {note}"));
            }
            // Its strings in a project font get their glyphs first (#4383).
            if let Some(loaded) = loaded.as_mut() {
                crate::fonts::fill_board_glyphs(files, project, &mut loaded.board, notes);
            }
            Ok(loaded)
        }
        Err(error) => {
            let mut lines = notes.clone();
            lines.push(format!("signex-batch: cannot read the board: {error}"));
            Err(Outcome::usage_with(lines))
        }
    }
}

/// The work of the board output `output` in `variant` over the project's
/// `board`. `Err` is the refusal, as the app words it.
pub(super) fn plan(
    project: &Project,
    board: Option<&LoadedBoard>,
    output: &PlannedOutput,
    variant: &str,
) -> Result<BoardWork, String> {
    if let Some(refusal) = variant_refusal(output.kind, &output.name, variant) {
        return Err(refusal);
    }
    let loaded = board.ok_or_else(|| {
        format!(
            "{}: the project {} names no board",
            output.name, project.data.name
        )
    })?;
    // Rules that do not compile fail Validate's DRC, so no file is made
    // when it runs; without it the files say they keep no gap.
    let compiled = super::validate::drc_rules(project, &loaded.board);
    let (edge_gaps, gaps_refused) = pour_edge_gaps(
        &loaded.board,
        compiled.as_ref().map_err(String::as_str),
        GaplessPours::Written,
    );
    Ok(BoardWork {
        output: output.name.clone(),
        name: output.file.clone(),
        whole_panel: loaded.board.options.panel.is_some(),
        board: loaded.board.clone(),
        kinds: kinds_of(output.kind, output.odb_folder),
        designator_standard: project.data.designator_standard(),
        gerber: output.gerber.clone(),
        edge_gaps,
        gaps_refused,
    })
}

/// Make the files of `work`: what `build_files` writes, and its notes as the
/// output's warnings. The job file states the design rule check status
/// `drc` (#4259). `Err` is the reason nothing could be made.
pub(super) fn make(work: BoardWork, drc: &DrcStatus) -> Result<(Vec<Made>, Vec<String>), String> {
    let BoardWork {
        output,
        name,
        board,
        kinds,
        whole_panel,
        designator_standard,
        gerber,
        edge_gaps,
        gaps_refused,
    } = work;
    let request = BuildRequest {
        kinds: &kinds,
        name: &name,
        whole_panel,
        designator_standard,
        gerber: &gerber,
        edge_gaps: &edge_gaps,
        drc,
    };
    let built = build_files(board, &request)
        .map_err(|problem| format!("{output}: {}", said(&problem.message())))?;
    let mut warnings: Vec<String> = built
        .notes
        .iter()
        .map(|note| format!("{output}: {}", said(&note_message(note))))
        .collect();
    if let Some(line) = gaps_refused {
        warnings.push(format!("{output}: {line}"));
    }
    let made = built
        .files
        .into_iter()
        .map(|file| Made {
            output: output.clone(),
            file: file.name,
            bytes: file.bytes,
        })
        .collect();
    Ok((made, warnings))
}

/// A catalog message in en-US, worded as the app words it on the screen:
/// `I18n::message` keeps Fluent's bidi isolation marks (U+2068, U+2069)
/// around the arguments, and the app's job report carries them, so the report
/// of this run is the same bytes (docs/BATCH_CLI.md, "outjob").
fn said(message: &FabMessage) -> String {
    I18n::en_us()
        .message(message.id(), &message.args())
        .into_string()
}

#[cfg(test)]
mod tests {
    use signex_i18n::ids;

    use super::*;

    /// The app's job report holds `I18n::message` text, with the isolation
    /// marks around the arguments; so does this run's.
    #[test]
    fn a_note_keeps_the_isolation_marks_the_apps_report_carries() {
        let message = FabMessage::new(ids::FAB_OUTPUTS_NOTE_ZONES).arg("count", 3_usize);

        let text = said(&message);

        assert!(text.contains("\u{2068}3\u{2069}"), "{text:?}");
        assert!(!text.replace(['\u{2068}', '\u{2069}'], "").is_empty());
    }
}
