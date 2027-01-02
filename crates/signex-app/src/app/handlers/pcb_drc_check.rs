//! The DRC run behind `check_drc` (#2199, decisions
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6817821301 and
//! https://github.com/alplabai/signex/issues/2199#issuecomment-6818011610):
//! Run DRC's checks and rule-layer choice (`pcb_drc::run_check_with`,
//! `DocumentState::drc_setup`) over one board, with the net classes and
//! rules of the board's own project (else this machine's layer and a
//! loose-board warning; Run DRC takes the same project, #2332). An open
//! board is read from memory, in the GUI process, in headless runs and over
//! the agent channel (#2331). A closed board is read off the UI thread. The job
//! changes no DRC state and says nothing in Messages; what it found comes
//! back as a `signex_types::check` report, the board's own waivers applied
//! (#2307). A check of an open board lands as that board's last DRC run
//! (#4093, [`Signex::land_drc_check_run`]). See `docs/CLI.md`, "Checks on
//! demand".

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value, json};
use signex_types::check::CheckReport;
use signex_types::output_job::{CheckedDrc, DrcCounts, DrcStatus};
use signex_types::pcb::PcbBoard;
use signex_types::project::ProjectRules;

use super::pcb_drc::{land_drc, run_check_with};
use super::pcb_drc_bodies::DrcLibraries;
use crate::app::Signex;
use crate::app::command::queries::CheckFinished;
use crate::app::document_ids::{NotReadable, readable_in};
use crate::app::state::reads::BoardUnread;
use crate::app::state::{DrcSetup, LoadedProject};
use crate::app::unread_sheets::UnreadReason;

/// The DRC run behind a check: its report and the board's net names, what
/// the board's last run keeps (#4093).
pub(crate) type DrcRunOutput = (signex_drc::DrcReport, BTreeMap<u32, String>);

/// The id a report names its check by.
pub(crate) const DRC_CHECK: &str = signex_drc::findings::DRC_CHECK;

/// What a report of a board in no project says.
pub(crate) const LOOSE_BOARD_WARNING: &str = "The board is in no open project: it was checked with its own setup rules and this machine's DRC rules, without net classes";

impl Signex {
    /// The check of `board`, in `project` (`None`: a loose board), ready to
    /// run off the UI thread. Captured here from memory: no file is read. A
    /// closed board is read by the job; a headless run or an agent reads only
    /// what a headless query may (`document_ids::confined_read`) of the
    /// project's folder, or of a loose board's own folder (#3886), and each
    /// library's files only inside its own folder.
    pub(crate) fn drc_check_job(
        &self,
        board: &Path,
        project: Option<&LoadedProject>,
    ) -> impl FnOnce() -> Result<CheckReport, String> + Send + 'static {
        drc_check_job(self, board, project)
    }

    /// [`Self::drc_check_job`] reading the parts' 3D bodies from `libraries`
    /// rather than the session's open ones: the job's result then depends on
    /// the board, its project and the machine's rules, not on what is open.
    pub(crate) fn drc_check_job_with(
        &self,
        board: &Path,
        project: Option<&LoadedProject>,
        libraries: DrcLibraries,
    ) -> impl FnOnce() -> Result<CheckReport, String> + Send + 'static {
        drc_check_job_with(self, board, project, libraries)
    }

    /// [`Self::drc_check_job_with`] on the `setup` the run began with, handing
    /// back the run itself too, so a check of an open board can keep it as
    /// the board's last run (#4093).
    pub(crate) fn drc_check_run_job_with(
        &self,
        board: &Path,
        project: Option<&LoadedProject>,
        setup: DrcSetup,
        libraries: DrcLibraries,
    ) -> impl FnOnce() -> Result<(CheckReport, DrcRunOutput), String> + Send + 'static {
        drc_check_run_job_with(self, board, project, (setup, libraries))
    }

    /// A check that began the board's DRC run `finished.request.drc_run`
    /// landed: its run is kept as the board's last one, unless a newer run
    /// began since; a check that failed lets the run go and keeps the last
    /// report. As Run DRC lands, without its Messages lines (#4093).
    pub(crate) fn land_drc_check_run(&mut self, finished: &CheckFinished) {
        land_drc_check_run(self, finished)
    }

    /// Where the rule layers came from: the project's stored rules or this
    /// machine's, its profile (as the ERC report names it) and the hash of
    /// the `drc` section used. `stored` is `project`'s stored rule set.
    fn drc_rule_set(
        &self,
        project: Option<&LoadedProject>,
        stored: Option<&ProjectRules>,
    ) -> Map<String, Value> {
        drc_rule_set(self, project, stored)
    }
}

fn drc_check_job(
    app: &Signex,
    board: &Path,
    project: Option<&LoadedProject>,
) -> impl FnOnce() -> Result<CheckReport, String> + Send + 'static {
    // On the agent channel only the project's own libraries are read
    // (#3571); a person's run reads every open library.
    let libraries = match app.project_library_ids(project) {
        Some(ids) => app.session_library_roots_of(&ids),
        None => app.session_library_roots(),
    };
    app.drc_check_job_with(board, project, libraries)
}

fn drc_check_job_with(
    app: &Signex,
    board: &Path,
    project: Option<&LoadedProject>,
    libraries: DrcLibraries,
) -> impl FnOnce() -> Result<CheckReport, String> + Send + 'static {
    let setup = app.document_state.drc_setup(project);
    let job = drc_check_run_job_with(app, board, project, (setup, libraries));
    move || job().map(|(report, _)| report)
}

fn land_drc_check_run(app: &mut Signex, finished: &CheckFinished) {
    let Some(generation) = finished.request.drc_run else {
        return;
    };
    // Kept or superseded, a check says nothing in Messages.
    land_drc(app, generation, finished.drc_run.as_deref().cloned());
    app.refresh_panel_ctx();
}

fn drc_check_run_job_with(
    app: &Signex,
    board: &Path,
    project: Option<&LoadedProject>,
    (setup, libraries): (DrcSetup, DrcLibraries),
) -> impl FnOnce() -> Result<(CheckReport, DrcRunOutput), String> + Send + 'static {
    let open = app.document_state.pcb_board(board).cloned();
    let stored = project.and_then(|p| p.data.rules.as_ref());
    let confine = app.document_read_confinement(project.map(LoadedProject::dir), board);
    let confined = confine.is_some();
    let mut rule_set = app.drc_rule_set(project, stored);
    let warnings = drc_leading_warnings(app, project, &mut rule_set);
    let path = board.to_path_buf();
    let faces = app.document_state.disk_board_faces(project);
    move || {
        let read = open.is_none();
        let mut board = match open {
            Some(board) => board,
            None => read_board(&path, confine.as_deref())?,
        };
        if read {
            faces.fill(&mut board);
        }
        // A confined run reads each library's files only inside its
        // own folder, as `check_drc` does (`drc_library_roots`).
        let libraries = if confined {
            libraries.kept_to_their_folders()
        } else {
            libraries
        };
        let (report, names) =
            run_check_with(&board, &setup.net_classes, &setup.layers, &libraries)?;
        let name = path.display().to_string();
        // An agent's answer: the run's notes in en-US, as Messages says them.
        let en_us = signex_i18n::I18n::en_us();
        let checked = signex_drc::findings::check_report(
            &report, &board, &names, &name, warnings, rule_set, &*en_us,
        );
        Ok((checked, (report, names)))
    }
}

/// What a check of a board in `project` (`None`: a loose board) says
/// before the run's notes: the board is in no open project, the project
/// stores rules this build cannot read, so this machine's rules ran
/// instead (the note the ERC gives, as `signex-batch` warns), and the
/// machine's rule profile could not be read when the project stores no
/// rules (`insert_rule_source`, which names every rule source in
/// `rule_set`). Each makes the check incomplete; `check_drc`, `fix_drc`
/// and the fabrication files' status all read this (#4313, #4259).
pub(super) fn drc_leading_warnings(
    app: &Signex,
    project: Option<&LoadedProject>,
    rule_set: &mut Map<String, Value>,
) -> Vec<String> {
    let stored = project.and_then(|p| p.data.rules.as_ref());
    let mut warnings: Vec<String> = project
        .is_none()
        .then(|| LOOSE_BOARD_WARNING.to_string())
        .into_iter()
        .collect();
    let unreadable = stored.is_none() && project.is_some_and(|p| p.data.has_unreadable_rules());
    warnings.extend(unreadable.then(|| app.unreadable_rules_note()));
    warnings.extend(app.insert_rule_source(stored.is_some(), rule_set));
    warnings
}

/// The design rule check status the fabrication files of the open board at
/// `path` state (#4259): its last check when that is of the board as it is
/// now ([`DocumentState::is_drc_stale`]), counted from the report
/// `check_drc` would give for it; else not checked. Generate runs no check
/// of its own.
///
/// [`DocumentState::is_drc_stale`]: crate::app::state::DocumentState::is_drc_stale
pub(crate) fn last_drc_status(app: &Signex, path: &Path) -> DrcStatus {
    let docs = &app.document_state;
    let (Some(done), Some(board)) = (docs.pcb_drc.done_for(path), docs.pcb_board(path)) else {
        return DrcStatus::NotChecked;
    };
    if docs.is_drc_stale(done) {
        return DrcStatus::NotChecked;
    }
    let project = docs.board_project(path, None);
    let stored = project.and_then(|p| p.data.rules.as_ref());
    let mut rule_set = drc_rule_set(app, project, stored);
    let warnings = drc_leading_warnings(app, project, &mut rule_set);
    let name = path.display().to_string();
    let en_us = signex_i18n::I18n::en_us();
    let report = signex_drc::findings::check_report(
        &done.report,
        board,
        &done.net_names,
        &name,
        warnings,
        rule_set,
        &*en_us,
    );
    DrcStatus::Checked(CheckedDrc {
        counts: DrcCounts::of(&report),
        rules: docs.checked_drc_rules_of(project),
    })
}

fn drc_rule_set(
    app: &Signex,
    project: Option<&LoadedProject>,
    stored: Option<&ProjectRules>,
) -> Map<String, Value> {
    let (source, section) = match stored {
        Some(rules) => ("project", &rules.drc),
        None => ("machine", &app.document_state.machine_rules.drc),
    };
    let mut out = Map::new();
    out.insert("source".into(), json!(source));
    out.insert(
        "profile".into(),
        json!(app.rule_set_identity_of(project).profile_name),
    );
    out.insert("sha256".into(), json!(section.sha256_hex()));
    out
}

/// The board file at `path`, read and parsed; refused when it lies outside
/// the folder `confine` (its project's, or its own for a loose board), is
/// no file a headless run reads or has no board's name. A caller draws its
/// TrueType strings from the project's faces after the read
/// (`DiskBoardFaces::fill`, #4383).
pub(super) fn read_board(path: &Path, confine: Option<&Path>) -> Result<PcbBoard, BoardUnread> {
    let told = |why: String| format!("{} could not be read: {why}", path.display());
    if let Some(dir) = confine {
        match readable_in(dir, path) {
            // The read below says what is wrong with such a place.
            Ok(()) | Err(NotReadable::NotThere(_) | NotReadable::Unresolved(_)) => {}
            Err(why) => {
                return Err(BoardUnread {
                    reason: UnreadReason::of_refusal(&why),
                    told: why.to_string(),
                });
            }
        }
    }
    signex_types::listed_files::may_read_as_board(path).map_err(|why| BoardUnread {
        reason: if crate::io_ports::is_nothing_at(path) {
            UnreadReason::Missing
        } else {
            UnreadReason::NotABoard
        },
        told: format!("{} {why}", path.display()),
    })?;
    let text = std::fs::read_to_string(path)
        .map_err(|error| failed_read(&error, told(error.to_string())))?;
    match signex_types::format::SnxPcb::parse(&text) {
        Ok(parsed) => Ok(parsed.board),
        Err(error) => {
            let unread = BoardUnread::not_parsed(&error);
            Err(BoardUnread {
                reason: unread.reason,
                told: told(unread.told),
            })
        }
    }
}

/// Why the read of a board ended in `error`, `told` to a person.
fn failed_read(error: &std::io::Error, told: String) -> BoardUnread {
    let reason = match error.kind() {
        std::io::ErrorKind::NotFound => UnreadReason::Missing,
        _ => UnreadReason::ReadFailed,
    };
    BoardUnread { reason, told }
}
