//! What the dialog and the command-line forms share before and after the
//! worker's reads: the request taken on the update thread, and the report
//! built from the reads once they land (the shared-sheet check needs the
//! open projects).

use std::path::{Path, PathBuf};

use signex_engine::pcb::eco::{CompareReport, Compared, compare};
use signex_i18n::{ids, t};

use super::read::{CompareRead, CompareRequest};
use crate::app::Signex;
use crate::app::back_annotate::read::BackRequest;
use crate::app::project_sheets::{plan_project_sheets_for, project_root_sheet_path};
use crate::app::state::ProjectId;
use crate::app::update_pcb::design::DesignRequest;

impl Signex {
    /// Everything the worker reads to compare the open board at `board`
    /// with the schematic of project `project`, or why it cannot.
    pub(crate) fn compare_request(
        &self,
        project: ProjectId,
        board: &Path,
    ) -> Result<CompareRequest, String> {
        compare_request(self, project, board)
    }

    /// The report of both reads for project `owner`, with the default
    /// directions and its takes, before its net rows are computed
    /// ([`CompareReport::refresh_nets`]). A take whose sheet file another
    /// open project reaches is blocked, as a value row is (#1224).
    pub(crate) fn compare_report_of(&self, owner: ProjectId, read: &CompareRead) -> CompareReport {
        compare_report_of(self, owner, read)
    }

    /// The report no longer describes `board` or the design: the board
    /// moved past the report's revision, or a sheet either read used was
    /// edited, closed or opened since.
    pub(crate) fn compare_read_stale(
        &self,
        board: &Path,
        report: &CompareReport,
        read: &CompareRead,
    ) -> bool {
        compare_read_stale(self, board, report, read)
    }
}

fn compare_request(
    app: &Signex,
    project: ProjectId,
    board: &Path,
) -> Result<CompareRequest, String> {
    let i18n = &app.ui_state.i18n;
    let Some(project) = app.document_state.project_by_id(project) else {
        return Err(t!(i18n, ids::COMPARE_BOARD_PROJECT_CLOSED).into_string());
    };
    let Some(root) = project_root_sheet_path(project) else {
        return Err(t!(i18n, ids::COMPARE_BOARD_NO_SCHEMATIC).into_string());
    };
    let project_dir = project.dir().to_path_buf();
    let Some(engine) = app.document_state.board_engine(board) else {
        return Err(app.compare_board_missing(board));
    };
    let (board, revision) = (engine.board().clone(), engine.revision());
    let libraries = app.library_rows(project);
    let open_revisions: Vec<(PathBuf, u64)> = app
        .document_state
        .engines
        .iter()
        .map(|(path, engine)| (path.clone(), engine.revision()))
        .collect();
    let naming = crate::app::saved_channel_naming::SavedChannelNaming::of(&project.data);
    // A headless run's command client reads no sheet or library outside
    // the run's folders: the design read refuses the check whole if a sheet
    // or a part's library is outside them, before Back Annotate's read.
    let folders = app.run_folders().cloned();
    let run = folders.map(|folders| (folders, app.run_outside_reasons()));
    Ok(CompareRequest {
        design: DesignRequest {
            naming: naming.clone(),
            plan: plan_project_sheets_for(&app.document_state, &root),
            project_dir: project_dir.clone(),
            board: board.clone(),
            revision,
            libraries: libraries.clone(),
            open_revisions: open_revisions.clone(),
            previous: None,
            run,
        },
        back: BackRequest {
            naming,
            plan: plan_project_sheets_for(&app.document_state, &root),
            project_dir,
            board,
            revision,
            libraries,
            open_revisions,
            previous: None,
            // The design read above refuses first.
            run: None,
        },
    })
}

fn compare_report_of(app: &Signex, owner: ProjectId, read: &CompareRead) -> CompareReport {
    let mut back = read.back.list.clone();
    app.block_values_shared_elsewhere(owner, &read.back, &mut back);
    let mut takes = read.takes.clone();
    takes.block_shared(|row| {
        read.take_files.get(&row.key).is_some_and(|files| {
            files
                .iter()
                .any(|file| app.shared_with_project_other_than(owner, file))
        })
    });
    let mut report = compare(&read.pcb.list, &back);
    report.attach_takes(takes);
    let snapshot = &read.pcb.snapshot;
    report.compared = Compared {
        parts: snapshot.parts.len(),
        nets: snapshot.netlist.nets.len(),
        footprints: snapshot.board.footprints.len(),
    };
    report
}

fn compare_read_stale(
    app: &Signex,
    board: &Path,
    report: &CompareReport,
    read: &CompareRead,
) -> bool {
    let board_moved = app
        .document_state
        .board_engine(board)
        .is_none_or(|engine| engine.revision() != report.revision());
    let edited = |revisions: &[(PathBuf, Option<u64>)]| {
        revisions.iter().any(|(path, then)| {
            let now = app.document_state.engines.get(path).map(|e| e.revision());
            now != *then
        })
    };
    board_moved
        || edited(read.pcb.snapshot.sheet_revisions.as_slice())
        || edited(read.back.sheet_revisions.as_slice())
}
