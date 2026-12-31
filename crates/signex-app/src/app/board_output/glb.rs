//! The board as binary glTF (`export_board_glb`): the 3D view's scene of the
//! board, every layer shown and each part as its library model or 3D Body,
//! made off the update thread and written through the export write path
//! under the command's `WriteRule`. The parts the project's active variant
//! leaves out are decided on the same worker, the project's closed sheets
//! read there, whatever the cross-out preference; a sheet it cannot take
//! refuses the export. The parts' models are read from the open libraries;
//! a confined run reads each library's files only inside its own folder.
//! One glTF export runs at a time. Rules: `docs/BOARD_OUTPUT.md`, "GLB
//! export".

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use pcb_geom::Unfilled;
use serde_json::json;
use signex_i18n::{I18n, Translatable, ids, t};
use signex_library::footprint_model::board_model_sources;
use signex_renderer::board3d::{
    Board3dInput, BoardGlbInput, BoardScene3d, CopperLeftOut, GlbLimits, MissingCopper, board_glb,
    build_board_scene, part_name,
};
use signex_renderer::pcb::PcbLayerView;
use signex_types::pcb::PcbBoard;

use super::BoardOutputMsg;
use crate::app::handlers::board_3d::component_models;
use crate::app::handlers::menu::export::command_file::{MadeFile, OwedExport};
use crate::app::handlers::menu::export::write::CommandTarget;
use crate::app::handlers::pcb_drc_bodies::DrcLibraries;
use crate::app::notebook_project::because;
use crate::app::project_tab::{WholeReadError, read_failed};
use crate::app::runtime::footprint_fit::{BoardFitCapture, board_fit_capture};
use crate::app::state::LoadedProject;
use crate::app::{Message, Signex};
use crate::panels::pcb_primitive_properties::unfilled_reason;
use crate::pcb_canvas::layer_style::{board_3d_colors, numbered_copper_name};

/// A made glTF file: its bytes, how many parts it holds, and what it warns
/// of.
#[derive(Debug, PartialEq)]
pub struct BoardGlbBuilt {
    pub bytes: Vec<u8>,
    pub parts: usize,
    /// Holes left out of the board body (`BoardScene3d::dropped_holes`).
    pub dropped_holes: usize,
    /// Board sketch pockets not cut.
    pub pockets_left_out: usize,
    /// The parts' models that could not be read, each drawn as its plain
    /// body: the source as text, and why. Either may hold a local path, so
    /// only the answer words them.
    pub unread_models: Vec<(String, String)>,
    /// The parts of each of `unread_models`, in the same order, by
    /// designator: what the file names them by.
    pub unread_model_parts: Vec<String>,
    /// The footprints with no part in the file (their placement could not
    /// be read, or their model holds no triangles), by name.
    pub left_out: Vec<String>,
    /// The copper zones the file holds no copper of
    /// (`BoardScene3d::missing_copper`).
    pub missing_copper: Vec<MissingCopper>,
    /// Whether the board body is the box round the copper, the board having
    /// no outline.
    pub outline_from_copper: bool,
    /// The footprints still on an old mirrored stock land (#4244), as the
    /// fabrication outputs note them (`fab::stale_stock_land_notes`, #4272).
    pub stale_stock_lands: Vec<signex_output::fab::FabNote>,
    /// What the command's answer warns of, the full reasons given. The
    /// file's `asset.extras` holds its own wording of the same warnings
    /// (`glb_file_warnings`), which never holds a local path.
    pub warnings: Vec<String>,
}

/// Why a glTF file was not made.
#[derive(Debug, Clone, PartialEq)]
pub enum GlbFailure {
    /// A sheet of the project could not be taken, so which parts are fitted
    /// is unknown.
    SheetsUnread(WholeReadError),
    /// The scene could not be written, or the worker stopped.
    Build(String),
}

/// A glTF export in flight: where the file goes, how it lands there, decided
/// at the export's start, and the answer owed once it is written.
pub struct GlbRun {
    pub(super) path: PathBuf,
    pub(super) target: CommandTarget,
    pub(super) owed: OwedExport,
}

/// What the file is made from, taken in `update` and moved to the worker.
struct GlbJob {
    board: PcbBoard,
    /// The board's file stem, which names the file's root node.
    name: String,
    /// What the parts' fits are decided from; `None` for a board in no
    /// project, whose parts are all fitted.
    fits: Option<BoardFitCapture>,
    /// The open libraries the parts' models are read from.
    libraries: DrcLibraries,
    /// Whether the run is confined: each library's files are then read only
    /// inside its own folder, and a file that leads out is not read.
    confined: bool,
    include_vias: bool,
    /// The board-edge clearance each pour keeps (#4382), as the
    /// fabrication files keep it.
    edge_gaps: pcb_geom::EdgeGaps,
    /// What the warnings are worded in.
    i18n: Arc<I18n>,
}

impl Signex {
    /// Make the glTF file of the open board at `board`, as it is now, off
    /// the update thread; it comes back as `GlbBuilt` for `run`. The via
    /// drills are cut when `include_vias`.
    pub(super) fn build_board_glb(
        &mut self,
        board: &Path,
        run: GlbRun,
        include_vias: bool,
    ) -> Task<Message> {
        build_board_glb(self, board, run, include_vias)
    }

    /// Write a made glTF file to `path` as its export in flight says and
    /// answer the command once it is written, or refuse the command with why
    /// it could not be made. The export ends here.
    pub(super) fn write_board_glb(
        &mut self,
        board: &Path,
        path: &Path,
        built: Result<Arc<BoardGlbBuilt>, GlbFailure>,
    ) -> Task<Message> {
        write_board_glb(self, board, path, built)
    }
}

fn build_board_glb(
    app: &mut Signex,
    board: &Path,
    run: GlbRun,
    include_vias: bool,
) -> Task<Message> {
    let Some(job) = board_glb_job(app, board, include_vias) else {
        app.refuse_board_gone(board);
        let reason =
            Translatable::new(ids::BOARD_OUTPUT_BOARD_GONE).arg("board", super::file_title(board));
        return app.refuse_owed_export(run.owed, reason);
    };
    let path = run.path.clone();
    app.ui_state.board_output.glb_export = Some(Box::new(run));
    let board = board.to_path_buf();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || make_board_glb(job))
                .await
                .unwrap_or_else(|e| Err(GlbFailure::Build(format!("the glTF build stopped: {e}"))))
        },
        move |built| {
            Message::from(BoardOutputMsg::GlbBuilt {
                board,
                path,
                built: built.map(Arc::new),
            })
        },
    )
}

/// The inputs of the glTF file of the open board at `board`; `None` when it
/// is not open.
fn board_glb_job(app: &Signex, board: &Path, include_vias: bool) -> Option<GlbJob> {
    let pcb = app.document_state.pcb_board(board)?;
    let project = app.document_state.document_project(board);
    let libraries = app.session_library_roots();
    let confined = app
        .document_read_confinement(project.map(LoadedProject::dir), board)
        .is_some();
    Some(GlbJob {
        board: pcb.clone(),
        name: super::file_title(board),
        fits: board_fit_capture(app, board),
        libraries,
        confined,
        include_vias,
        // A rule set that does not compile is said in Messages, and the
        // pours are written with no gap (#4299's output rule).
        edge_gaps: app.output_pour_edge_gaps(board, pcb),
        i18n: app.ui_state.i18n.clone(),
    })
}

fn write_board_glb(
    app: &mut Signex,
    board: &Path,
    path: &Path,
    built: Result<Arc<BoardGlbBuilt>, GlbFailure>,
) -> Task<Message> {
    let in_flight = &mut app.ui_state.board_output.glb_export;
    let Some(run) = in_flight.take_if(|run| run.path == path) else {
        return Task::none();
    };
    // Its closed sheets were read off the update thread: a file of two states
    // of the project is not written (#4445).
    if let Some(goes_on) = app.read_again_if_changed(run.owed.waiting().ticket) {
        return goes_on;
    }
    let built = match built {
        Ok(built) => built,
        Err(failure) => {
            let reason = glb_failure_text(app, failure);
            app.report_export_failure(reason.clone());
            return app.refuse_owed_export(run.owed, reason);
        }
    };
    // The rename may have started while the file was made.
    if let Err(why) = app.refuse_while_project_moves(path, "export to") {
        return app.refuse_owed_export(run.owed, because(why.to_string()));
    }
    // So may the mode have changed (#3703).
    if let Some(turned_away) = app.turn_away_owed_change(run.owed.waiting(), board) {
        return turned_away;
    }
    let warnings = built.warnings.clone();
    let owed = (run.owed)
        .answering("parts", json!(built.parts))
        .answering("warnings", json!(warnings));
    let success_log = format!(
        "Wrote {} (glTF model of {}, {} part(s), {} bytes)",
        path.display(),
        super::file_title(board),
        built.parts,
        built.bytes.len()
    );
    let bytes = Arc::try_unwrap(built)
        .map(|built| built.bytes)
        .unwrap_or_else(|shared| shared.bytes.clone());
    let made = MadeFile {
        what: "glTF",
        bytes,
        success_log,
        warnings,
    };
    app.write_owed_to(owed, run.target, made)
}

/// The warning of a board body made up from the copper extent.
const NO_OUTLINE: &str =
    "glTF export: the board has no outline, so its body is a box 1 mm round the copper";

/// What the command's answer warns of: a board body made up from the
/// copper extent, holes and pockets left out, copper zones with no copper,
/// models not read (their source and why), footprints with no part. Worded
/// in `i18n`.
pub(super) fn glb_warnings(i18n: &I18n, built: &BoardGlbBuilt) -> Vec<String> {
    let mut unread = Vec::new();
    for (source, why) in &built.unread_models {
        unread.push(format!(
            "glTF export: the model of {source} could not be read ({why}); its plain body is used"
        ));
    }
    worded_warnings(i18n, built, unread)
}

/// The same warnings as the file records them in `asset.extras`: a model
/// not read is named by its parts' designators alone, as its source and
/// reason may hold a local path. Never a local path.
pub(super) fn glb_file_warnings(i18n: &I18n, built: &BoardGlbBuilt) -> Vec<String> {
    let mut unread = Vec::new();
    for parts in &built.unread_model_parts {
        unread.push(format!(
            "glTF export: the model of {parts} could not be read; its plain body is used"
        ));
    }
    worded_warnings(i18n, built, unread)
}

/// The warnings of `built`, with `unread` as the lines of the models not
/// read.
fn worded_warnings(i18n: &I18n, built: &BoardGlbBuilt, unread: Vec<String>) -> Vec<String> {
    let mut warnings = Vec::new();
    if built.outline_from_copper {
        warnings.push(NO_OUTLINE.to_owned());
    }
    let dropped = built.dropped_holes;
    if dropped > 0 {
        warnings.push(format!(
            "glTF export: {dropped} hole(s) left out of the board body, each meets a hole cut before it or is a cutout crossing the board outline"
        ));
    }
    let pockets = built.pockets_left_out;
    if pockets > 0 {
        let line = t!(i18n, ids::FAB_OUTPUTS_NOTE_POCKETS, "count" => pockets);
        warnings.push(line.into_string());
    }
    for missing in &built.missing_copper {
        warnings.push(missing_copper_warning(i18n, missing));
    }
    // In the fabrication outputs' own words (#4272): the same pads are drawn.
    for note in &built.stale_stock_lands {
        let note = signex_output::fab::note_message(note).to_translatable();
        warnings.push(note.render(i18n));
    }
    warnings.extend(unread);
    for name in &built.left_out {
        warnings.push(format!(
            "glTF export: {name} is left out, as its placement could not be read or its model holds no triangles"
        ));
    }
    warnings
}

/// The warning of a copper zone the file holds no copper of, naming the
/// zone by id and its layer by stack name, as the fabrication outputs do.
fn missing_copper_warning(i18n: &I18n, missing: &MissingCopper) -> String {
    let zone = missing.zone;
    let layer = numbered_copper_name(i18n, missing.copper, missing.number);
    match missing.why {
        CopperLeftOut::FillFailed(why) => {
            let why = t!(i18n, unfilled_reason(why));
            format!(
                "glTF export: the fill of pour {zone} on {layer} could not be computed ({why}); its copper is left out"
            )
        }
        CopperLeftOut::NotFilled => {
            let why = t!(i18n, unfilled_reason(Unfilled::UntilRepour));
            format!(
                "glTF export: pour {zone} on {layer} is not filled ({why}); its copper is left out"
            )
        }
        CopperLeftOut::OutlineNotHeld => format!(
            "glTF export: solid zone {zone} on {layer} is left out: its outline has a corner more than 1 km from the board file's zero point"
        ),
        CopperLeftOut::NoArea => format!(
            "glTF export: solid zone {zone} on {layer} is left out: its outline encloses no area"
        ),
    }
}

/// The notice of `failure`: a sheet the read could not take names that
/// sheet; a failed read names that read's own reason.
fn glb_failure_text(app: &Signex, failure: GlbFailure) -> Translatable {
    match failure {
        GlbFailure::SheetsUnread(why) => {
            let why = sheets_unread_text(app, &why);
            Translatable::new(ids::BOARD_GLB_SHEETS_UNREAD).arg("why", why)
        }
        GlbFailure::Build(why) => Translatable::new(ids::BOARD_GLB_FAILED).arg("why", why),
    }
}

/// The sentence of a sheets read that failed.
fn sheets_unread_text(app: &Signex, why: &WholeReadError) -> String {
    let i18n = &app.ui_state.i18n;
    match why {
        WholeReadError::Parts(why) => read_failed(i18n, why).to_string(),
        WholeReadError::SheetUnreadable { path, why } => t!(
            i18n,
            ids::BOARD_GLB_SHEET_UNREADABLE,
            "path" => path.display().to_string(),
            "why" => why.as_str()
        )
        .to_string(),
        WholeReadError::SheetMissing(path) => t!(
            i18n,
            ids::BOARD_GLB_SHEET_MISSING,
            "path" => path.display().to_string()
        )
        .to_string(),
        WholeReadError::ReferenceRefused { parent, reference } => t!(
            i18n,
            ids::BOARD_GLB_SHEET_REFUSED,
            "parent" => parent.display().to_string(),
            "reference" => reference.as_str()
        )
        .to_string(),
    }
}

/// Decide which parts are fitted (reading the project's closed sheets),
/// read the parts' models, build the board's scene as the 3D view does,
/// every layer shown, and write it as binary glTF, its limits and warnings
/// recorded in it. Blocking: reads sheets and library models.
fn make_board_glb(job: GlbJob) -> Result<BoardGlbBuilt, GlbFailure> {
    let variant = job.fits.as_ref().map(|fits| fits.variant().to_owned());
    let not_fitted = match job.fits {
        Some(fits) => fits
            .not_fitted(&job.board)
            .map_err(GlbFailure::SheetsUnread)?,
        None => BTreeSet::new(),
    };
    let libraries = if job.confined {
        job.libraries.kept_to_their_folders()
    } else {
        job.libraries
    };
    let read = component_models(libraries.read(&board_model_sources(&job.board)));
    let models: HashMap<_, _> = read.models.into_iter().collect();
    let view = PcbLayerView::default();
    let scene = build_board_scene(&Board3dInput {
        board: &job.board,
        view: &view,
        models: &models,
        colors: board_3d_colors(),
        include_vias: job.include_vias,
        edge_gaps: &job.edge_gaps,
    });
    let mut built = BoardGlbBuilt {
        bytes: Vec::new(),
        parts: scene.parts.len(),
        dropped_holes: scene.dropped_holes,
        pockets_left_out: scene.pockets_left_out,
        unread_model_parts: unread_model_parts(&job.board, &read.failures),
        unread_models: read.failures,
        left_out: left_out_parts(&job.board, &scene),
        missing_copper: scene.missing_copper.clone(),
        outline_from_copper: scene.outline_from_copper,
        stale_stock_lands: signex_output::fab::stale_stock_land_notes(&job.board),
        warnings: Vec::new(),
    };
    built.warnings = glb_warnings(&job.i18n, &built);
    let file_warnings = glb_file_warnings(&job.i18n, &built);
    let glb = board_glb(&BoardGlbInput {
        scene: &scene,
        name: &job.name,
        not_fitted: &not_fitted,
        limits: GlbLimits {
            variant: variant.as_deref(),
            vias: job.include_vias,
            warnings: &file_warnings,
        },
    })
    .map_err(|e| GlbFailure::Build(e.to_string()))?;
    built.bytes = glb.bytes;
    built.parts = glb.parts;
    Ok(built)
}

/// The footprints of `board` with no part in `scene`, named as the file
/// names a part.
fn left_out_parts(board: &PcbBoard, scene: &BoardScene3d) -> Vec<String> {
    board
        .footprints
        .iter()
        .enumerate()
        .filter(|(_, footprint)| scene.part(footprint.uuid).is_none())
        .map(|(n, footprint)| part_name(footprint, n))
        .collect()
}

/// The parts of `board` whose model is each of `failures`, by designator
/// as the file names its parts, joined by commas. Only the source is
/// matched; neither it nor the reason reaches the result.
fn unread_model_parts(board: &PcbBoard, failures: &[(String, String)]) -> Vec<String> {
    failures
        .iter()
        .map(|(source, _)| {
            let parts: Vec<String> = (board.footprints.iter().enumerate())
                .filter(|(_, footprint)| {
                    let from = footprint.library_ref.as_ref().map(ToString::to_string);
                    from.as_deref() == Some(source.as_str())
                })
                .map(|(n, footprint)| part_name(footprint, n))
                .collect();
            if parts.is_empty() {
                "a library footprint".to_owned()
            } else {
                parts.join(", ")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::board_output::tests::{app_with_pcb, board};
    use signex_types::project::ProjectRules;

    /// #4382: the glTF job fills the pours keeping the board-edge gap the
    /// project's edge rule gives them, as the fabrication files do; with no
    /// edge rule it keeps none.
    #[test]
    fn the_glb_job_takes_the_pours_edge_gap_from_the_rules() {
        let dir = tempfile::tempdir().unwrap();
        let mut pcb = board();
        pcb.zones.push(
            serde_json::from_value(json!({
                "uuid": uuid::Uuid::from_u128(40), "net": 2, "net_name": "GND",
                "layer": "TopCopper", "fill_type": "pour",
                "outline": [{"x": -5.0, "y": -5.0}, {"x": 55.0, "y": -5.0},
                            {"x": 55.0, "y": 35.0}, {"x": -5.0, "y": 35.0}],
            }))
            .expect("a pour"),
        );
        let (mut app, path) = app_with_pcb(dir.path(), pcb);
        let plain = board_glb_job(&app, &path, false).expect("the board is open");
        assert!(plain.edge_gaps.is_empty(), "no edge rule: no gap");
        let mut rules = ProjectRules::default();
        rules.drc.dsl = Some("rule edge_gap on edge require clearance >= 1mm then error".into());
        app.document_state.projects[0].data.rules = Some(rules);
        let job = board_glb_job(&app, &path, false).expect("the board is open");
        assert!(!job.edge_gaps.is_empty(), "the pour keeps the rule's gap");
    }

    /// A net-2 pour drawn past the fixture board's 50 x 30 mm outline.
    fn poured() -> PcbBoard {
        let mut pcb = board();
        pcb.zones.push(
            serde_json::from_value(json!({
                "uuid": uuid::Uuid::from_u128(40), "net": 2, "net_name": "GND",
                "layer": "TopCopper", "fill_type": "pour",
                "outline": [{"x": -5.0, "y": -5.0}, {"x": 55.0, "y": -5.0},
                            {"x": 55.0, "y": 35.0}, {"x": -5.0, "y": 35.0}],
            }))
            .expect("a pour"),
        );
        pcb
    }

    /// The gaps an output takes under the rule text `dsl`, and the log lines
    /// about missing edge clearance it left.
    fn output_gaps_under(dsl: &str) -> (bool, usize) {
        let _ = crate::diagnostics::init_logging();
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_with_pcb(dir.path(), poured());
        let mut rules = ProjectRules::default();
        rules.drc.dsl = Some(dsl.into());
        app.document_state.projects[0].data.rules = Some(rules);
        let mark = crate::diagnostics::newest_entry_id();
        let gaps = app.output_pour_edge_gaps(&path, &poured());
        let said = (crate::diagnostics::entries_since(mark).entries.iter())
            .filter(|e| e.message.contains("edge clearance"))
            .count();
        (gaps.is_empty(), said)
    }

    /// Review of #4389, control: a rule text that compiles gives the gap
    /// and no line.
    #[test]
    fn a_good_edge_rule_gives_an_output_its_gap() {
        let good = "rule edge_gap on edge require clearance >= 1mm then error";
        assert_eq!(output_gaps_under(good), (false, 0));
    }

    /// Review of #4389: rule text that does not parse leaves the output
    /// without its gap, so the output says so.
    #[test]
    fn an_output_without_its_edge_gap_says_so_when_the_rule_text_does_not_parse() {
        let broken = "rule edge_gap on edge require clearance >= 1mm then error\nrule broken on";
        let (gapless, said) = output_gaps_under(broken);
        assert!(!gapless || said > 0, "gapless {gapless}, lines {said}");
    }

    /// Top copper in the 3D view's scene at board point (`x`, `y`).
    fn scene_copper_at(app: &Signex, x: f32, y: f32) -> bool {
        let built = app.board_3d_scene().expect("the 3D view is shown");
        let scene = &built.scene;
        let origin = [x, -y, scene.thickness_mm + 1.0];
        (scene.layer_ranges.iter())
            .filter(|(name, _)| name.as_str() == "Top/Copper")
            .any(|(_, range)| {
                (scene.scene)
                    .ray_hit(range.clone(), origin, [0.0, 0.0, -1.0])
                    .is_some()
            })
    }

    /// #4382: the 3D view, opened through `update`, fills the pour with
    /// the gap of the project's edge rule; set after the view opened, the
    /// rule reaches the scene at the next message, worked out in `update`.
    #[test]
    fn the_3d_view_keeps_the_pours_edge_gap_from_the_rules() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _path) = app_with_pcb(dir.path(), poured());
        crate::app::board_output::tests::run(&mut app, "view_board_3d");
        assert!(
            scene_copper_at(&app, 49.5, 15.0),
            "no rule: copper to the edge"
        );
        let mut rules = ProjectRules::default();
        rules.drc.dsl = Some("rule edge_gap on edge require clearance >= 1mm then error".into());
        app.document_state.projects[0].data.rules = Some(rules);
        let _ = app.update(Message::Ui(crate::app::UiMsg::Noop));
        assert!(
            !scene_copper_at(&app, 49.5, 15.0),
            "0.5 mm from the edge: bare"
        );
        assert!(
            scene_copper_at(&app, 48.0, 15.0),
            "past the 1 mm gap: copper"
        );
    }
}
