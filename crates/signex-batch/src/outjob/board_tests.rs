//! The board outputs of `outjob` (#3646): each kind writes its files from the
//! project's saved board, the STEP model and the assembly PDF stay refused, a
//! variant is refused where parts are listed, Validate runs DRC for a run
//! that makes a board output, and a DRC rule that measures part bodies
//! measures the 3D models of the project's libraries (#3663).

use serde_json::json;
use signex_library::footprint_model::{BodyExtrusion, FootprintModel};
use signex_types::pcb::{PcbBoard, SymbolLink};
use signex_types::pcb_component::ComponentType;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::*;
use crate::outjob::board_fixture::{
    BODY_LIBRARY, bare_board, board_file, body_source, crowded_board, fab_board, part_board,
    project_declaring, project_with_board, project_with_library,
};

/// The `[[outputs]]` table of a board output named `Fab` whose files start
/// with `fab`.
fn fab(kind: &str) -> String {
    format!("[[outputs]]\nname = \"Fab\"\nkind = \"{kind}\"\nfile = \"fab\"\n")
}

/// `/work/p/p.snxprj` over `board`, with the job `text`.
fn on_board(text: &str, board: &PcbBoard) -> MemoryFiles {
    project_with_board(&board_file(board), None).with(JOB, text)
}

/// The project rules with every ERC rule off and `dsl` as the DRC rule text,
/// so the only check that can find anything is the DRC.
fn only_drc(dsl: Option<&str>) -> serde_json::Value {
    let mut rules = only_part_without_value(Severity::Off);
    if let Some(dsl) = dsl {
        rules["drc"] = json!({ "dsl": dsl });
    }
    rules
}

fn run_p(files: &MemoryFiles) -> Outcome {
    run(&args("p/p.snxprj", None), files)
}

/// The names of the files the first output of `report` wrote.
fn files_of(report: &Value) -> Vec<String> {
    report["outputs"][0]["files"]
        .as_array()
        .expect("files")
        .iter()
        .map(|file| file.as_str().expect("a file name").to_string())
        .collect()
}

#[test]
fn each_board_kind_writes_its_files_named_from_the_output() {
    for (kind, start, end) in [
        ("gerber", "fab-", ".gbr"),
        ("nc_drill", "fab-", ".drl"),
        ("test_points", "fab-netlist", ".ipc"),
        ("ipc2581", "fab-ipc2581", ".xml"),
        ("odb", "fab-odb", ".tar"),
        ("pick_and_place", "fab-centroid", ".csv"),
    ] {
        let files = on_board(&job_text("", &[&fab(kind)], None), &fab_board());

        let outcome = run_p(&files);

        let report = json(&outcome);
        let written = files_of(&report);
        assert!(
            written
                .iter()
                .any(|name| name.starts_with(start) && name.ends_with(end)),
            "{kind}: {written:?}"
        );
        for name in &written {
            let bytes = files
                .get(&format!("/work/p/out/{name}"))
                .unwrap_or_else(|| panic!("{kind}: {name} was not written"));
            assert!(!bytes.is_empty(), "{kind}: {name}");
        }
    }
}

#[test]
fn an_odb_output_as_a_folder_writes_its_tree_below_the_stem() {
    let output = format!("{}odb_folder = true\n", fab("odb"));
    let files = on_board(&job_text("", &[&output], None), &fab_board());

    let outcome = run_p(&files);

    let written = files_of(&json(&outcome));
    assert!(!written.is_empty());
    // Every fab build also writes its Gerber job file, beside the tree.
    let (tree, beside): (Vec<_>, Vec<_>) = written
        .iter()
        .partition(|name| name.starts_with("fab-odb/"));
    assert!(!tree.is_empty(), "{written:?}");
    assert_eq!(beside, ["fab-job.gbrjob"], "{written:?}");
}

#[test]
fn two_board_outputs_on_one_file_stem_are_refused_as_the_app_refuses_them() {
    let first = "[[outputs]]\nname = \"One\"\nkind = \"gerber\"\nfile = \"fab\"\n";
    let second = "[[outputs]]\nname = \"Two\"\nkind = \"nc_drill\"\nfile = \"fab\"\n";
    let files = on_board(&job_text("", &[first, second], None), &fab_board());

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(
        said.contains("two outputs write the file fab-job.gbrjob"),
        "{said}"
    );
    nothing_written(&files);
}

#[test]
fn a_gerber_output_is_written_with_the_settings_of_the_job() {
    let output = format!("{}gerber_layers = [\"copper\"]\n", fab("gerber"));
    let all = on_board(&job_text("", &[&fab("gerber")], None), &fab_board());
    let some = on_board(&job_text("", &[&output], None), &fab_board());

    let every = files_of(&json(&run_p(&all)));
    let chosen = files_of(&json(&run_p(&some)));

    assert!(!chosen.is_empty(), "{chosen:?}");
    assert!(chosen.len() < every.len(), "{chosen:?} of {every:?}");
}

#[test]
fn a_refused_kind_among_written_ones_writes_nothing() {
    let files = on_board(
        &job_text("", &[&fab("gerber"), &board("Model", "step")], None),
        &fab_board(),
    );

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Failed);
    let said = stderr(&outcome);
    assert!(said.contains("output 'Model' (step)"), "{said}");
    assert!(!said.contains("output 'Fab'"), "{said}");
    nothing_written(&files);
}

#[test]
fn a_board_output_of_a_project_with_no_board_is_refused_naming_the_output() {
    let files = flat_with(&job_text("", &[&fab("gerber")], None));

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(
        said.contains("Fab: the project flat names no board"),
        "{said}"
    );
    assert!(outcome.stdout.is_empty());
    nothing_written(&files);
}

#[test]
fn a_declared_board_that_cannot_be_read_is_a_usage_error_and_writes_nothing() {
    let files =
        project_declaring("gone.snxpcb", None).with(JOB, job_text("", &[&fab("gerber")], None));

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(said.contains("cannot read the board"), "{said}");
    assert!(said.contains(&shown("/work/p/gone.snxpcb")), "{said}");
    nothing_written(&files);
}

#[test]
fn a_board_with_no_outline_is_refused_naming_the_output() {
    let mut board = fab_board();
    board.outline.clear();
    let files = on_board(&job_text("", &[&fab("gerber")], None), &board);

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert!(stderr(&outcome).contains("Fab: "), "{}", stderr(&outcome));
    nothing_written(&files);
}

#[test]
fn a_part_listing_kind_is_refused_for_a_variant_and_the_others_are_written() {
    let variant = "variant = \"Lite\"\n";
    let listing = variant_on_board(&job_text(variant, &[&fab("pick_and_place")], None));

    let outcome = run(&args("p/variant.snxprj", None), &listing);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert!(
        stderr(&outcome).contains(
            "Fab: the board writer does not apply variants yet, so it cannot write variant Lite"
        ),
        "{}",
        stderr(&outcome)
    );
    nothing_written(&listing);

    let partless = variant_on_board(&job_text(variant, &[&fab("gerber")], None));
    let outcome = run(&args("p/variant.snxprj", None), &partless);
    assert_eq!(json(&outcome)["variant"], "Lite");
}

/// The variant fixture with `/work/p/board.snxpcb` declared as its board, and
/// the job `text`.
fn variant_on_board(text: &str) -> MemoryFiles {
    variant_with(text, &fab_board())
}

fn variant_with(text: &str, board: &PcbBoard) -> MemoryFiles {
    let files = variant_fixture();
    let bytes = files.get("/work/p/variant.snxprj").expect("the project");
    let mut project: Value = serde_json::from_slice(&bytes).expect("the project is JSON");
    project["pcb_file"] = json!("board.snxpcb");
    files
        .with(
            "/work/p/variant.snxprj",
            serde_json::to_vec(&project).expect("a project encodes"),
        )
        .with("/work/p/board.snxpcb", board_file(board))
        .with(JOB, text)
}

#[test]
fn the_bom_leaves_out_the_parts_the_boards_footprints_leave_out() {
    let text = job_text("", &[BOM], None);
    let control = variant_fixture().with(JOB, text.as_str());
    json(&run(&args("p/variant.snxprj", None), &control));
    let before = csv_of(&control);
    assert!(before.contains("R1"), "{before}");

    let mut board = fab_board();
    board.footprints[0].schematic_link = Some(SymbolLink::new(
        InstancePath::root(),
        [Uuid::from_u128(0x7a71_0000_0000_4000_8000_0000_0000_0002)],
    ));
    board.footprints[0].component.component_type = ComponentType::Mechanical;
    let files = variant_with(text.as_str(), &board);
    json(&run(&args("p/variant.snxprj", None), &files));

    let after = csv_of(&files);
    assert!(!after.contains("R1"), "{after}");
    assert!(after.contains("R2"), "{after}");
}

fn csv_of(files: &MemoryFiles) -> String {
    String::from_utf8(files.get("/work/p/out/parts.csv").expect("the BOM")).expect("utf-8")
}

#[test]
fn a_board_saved_by_a_newer_signex_is_written_from_with_a_note_on_standard_error() {
    let text = board_file(&fab_board());
    let header = text
        .lines()
        .find(|line| line.starts_with("format = "))
        .expect("a format line")
        .to_string();
    let newer = text.replacen(&header, "format = \"snxpcb/1.99\"", 1);
    let files = project_with_board(&newer, None).with(JOB, job_text("", &[&fab("gerber")], None));

    let outcome = run_p(&files);

    let report = json(&outcome);
    assert!(!files_of(&report).is_empty());
    let said = stderr(&outcome);
    assert!(said.contains("newer Signex"), "{said}");
    assert!(said.contains("snxpcb/1.99"), "{said}");
    assert!(said.contains(&shown("/work/p/board.snxpcb")), "{said}");
}

#[test]
fn validate_runs_drc_for_a_board_output_and_a_clean_board_is_counted_and_written() {
    let text = job_text(
        "",
        &[&fab("gerber")],
        Some(("\"Fab\"", "validate = true\n")),
    );
    let files =
        project_with_board(&board_file(&bare_board()), Some(only_drc(None))).with(JOB, text);

    let outcome = run_p(&files);

    let report = json(&outcome);
    assert_eq!(report["checks"]["errors"], 0, "{report}");
    assert!(!files_of(&report).is_empty());
}

#[test]
fn a_drc_error_with_on_errors_stop_stops_at_validate_and_writes_nothing() {
    let text = job_text(
        "",
        &[&fab("gerber")],
        Some(("\"Fab\"", "validate = true\non_errors = \"stop\"\n")),
    );
    let files =
        project_with_board(&board_file(&crowded_board()), Some(only_drc(None))).with(JOB, text);

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(said.contains("DRC: "), "{said}");
    assert!(said.contains("stopped at validate"), "{said}");
    assert!(said.contains("DRC found"), "{said}");
    assert!(outcome.stdout.is_empty());
    nothing_written(&files);
}

/// A Gerber run over [`bare_board`] (no nets) that stops on errors, with
/// `dsl` the only DRC rule text.
fn stop_on_errors_with(dsl: &str) -> MemoryFiles {
    let text = job_text(
        "",
        &[&fab("gerber")],
        Some(("\"Fab\"", "validate = true\non_errors = \"stop\"\n")),
    );
    project_with_board(&board_file(&bare_board()), Some(only_drc(Some(dsl)))).with(JOB, text)
}

/// #3919: a rule scoped to a net the board lacks is a remark, information
/// only, so a job that stops on errors goes on and writes its files; the
/// remark is still said on standard error.
#[test]
fn a_drc_remark_alone_passes_validate_and_the_job_writes() {
    let files = stop_on_errors_with(
        "rule usb on clearance when net == \"USB_D+\" require clearance >= 0.6mm then error",
    );

    let outcome = run_p(&files);

    let report = json(&outcome);
    assert_eq!(report["checks"]["errors"], 0, "{report}");
    assert_eq!(report["checks"]["warnings"], 0, "{report}");
    assert!(!files_of(&report).is_empty(), "{report}");
    let said = stderr(&outcome);
    assert!(
        said.contains("DRC rule 'usb': no net of this board is 'USB_D+'; the rule checks nothing"),
        "{said}"
    );
    assert!(!said.contains("stopped at validate"), "{said}");
}

/// #3919: a rule below the fab floor is a caution: counted and listed as a
/// warning, and a job that stops on errors goes on and writes its files.
#[test]
fn a_drc_caution_alone_is_a_warning_and_the_job_writes() {
    let files = stop_on_errors_with(
        "rule fab_clearance on clearance require clearance >= 0.15mm then error\n\
         rule tight_pitch on clearance require clearance >= 0.1mm then error",
    );

    let outcome = run_p(&files);

    let report = json(&outcome);
    assert_eq!(report["checks"]["errors"], 0, "{report}");
    assert_eq!(report["checks"]["warnings"], 1, "{report}");
    assert!(!files_of(&report).is_empty(), "{report}");
    let said = stderr(&outcome);
    assert!(
        said.contains(
            "DRC rule 'tight_pitch' asks min_clearance 0.1 mm, past the fab floor 'fab_clearance' of 0.15 mm"
        ),
        "{said}"
    );
}

#[test]
fn validate_does_not_run_drc_for_a_run_with_no_board_output() {
    let pdf = "[[outputs]]\nname = \"Doc\"\nkind = \"schematic_pdf\"\nfile = \"doc.pdf\"\n";
    let text = job_text("", &[pdf], Some(("\"Doc\"", "validate = true\n")));
    let files =
        project_with_board(&board_file(&crowded_board()), Some(only_drc(None))).with(JOB, text);

    let outcome = run_p(&files);

    let report = json(&outcome);
    assert_eq!(report["checks"]["errors"], 0, "{report}");
    assert!(!stderr(&outcome).contains("DRC"), "{}", stderr(&outcome));
}

/// The rule the body tests run: a part taller than 5 mm is an error.
const TALL: &str = "rule tall on component require height <= 5mm then error";

/// A 3D Body `height_mm` tall, as the library port reads one.
fn body(height_mm: f64) -> Result<FootprintModel, String> {
    Ok(FootprintModel::Body(BodyExtrusion {
        outline: None,
        height_mm,
        offset_z_mm: 0.0,
        colors: None,
    }))
}

/// A Gerber run with Validate set by `validate`, over [`part_board`] (R1
/// storing `stored_mm`) in a project that declares the body library, whose
/// R1 footprint reads as `model`, with [`TALL`] the only rule.
fn body_run(validate: bool, stored_mm: f64, model: Result<FootprintModel, String>) -> MemoryFiles {
    let profile = format!("validate = {validate}\n");
    let text = job_text("", &[&fab("gerber")], Some(("\"Fab\"", profile.as_str())));
    let board = board_file(&part_board(stored_mm));
    project_with_library(&board, Some(only_drc(Some(TALL))))
        .with_model(BODY_LIBRARY, body_source(), model)
        .with(JOB, text)
}

// #3663 lifts the refusal: this replaces
// `a_drc_rule_that_measures_part_bodies_refuses_the_run_naming_the_rule`.
#[test]
fn a_body_rule_measures_the_model_the_projects_library_holds_and_stops_on_its_error() {
    let files = body_run(true, 0.0, body(6.0));

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(
        said.contains("DRC: R1 is 6 mm tall, needs at most 5 mm"),
        "{said}"
    );
    assert!(said.contains("DRC found 1 error(s)"), "{said}");
    assert!(said.contains("stopped at validate"), "{said}");
    assert!(!said.contains("could not be read"), "{said}");
    assert_eq!(files.asked_models(), [vec![PathBuf::from(BODY_LIBRARY)]]);
    nothing_written(&files);
}

/// The model, not the stored height, is what a body rule measures: a short
/// model passes though the part stores a height over the limit.
#[test]
fn a_body_rule_finds_nothing_when_the_model_is_within_the_limit() {
    let files = body_run(true, 7.0, body(1.0));

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    let report = json(&outcome);
    assert_eq!(report["checks"]["errors"], 0, "{report}");
    assert!(!files_of(&report).is_empty());
}

/// A model that cannot be read is the app's note, one catalog message for
/// both (`footprint_model::unread_model_note`, `drc-model-unread`), and the
/// part's stored height is measured instead. Its en-US text is the one the
/// app wrote before the note had an id, with no bidi isolation marks.
#[test]
fn a_model_that_cannot_be_read_is_noted_and_the_stored_height_is_measured() {
    use signex_i18n::RenderTranslatable;

    let files = body_run(true, 7.0, Err("the file is not there".to_string()));

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    let note = signex_library::footprint_model::unread_model_note(
        &body_source().to_string(),
        "the file is not there",
    )
    .render_en_us();
    assert_eq!(
        note,
        format!(
            "DRC: the 3D model of {} could not be read (the file is not there); its stored height is used",
            body_source()
        )
    );
    assert_eq!(said.matches(&note).count(), 1, "said once: {said}");
    assert!(
        said.contains("DRC: R1 is 7 mm tall, needs at most 5 mm"),
        "{said}"
    );
    nothing_written(&files);
}

/// Without a body rule the models are never asked for.
#[test]
fn a_run_with_no_body_rule_reads_no_model() {
    let text = job_text(
        "",
        &[&fab("gerber")],
        Some(("\"Fab\"", "validate = true\n")),
    );
    let board = board_file(&part_board(7.0));
    let files = project_with_library(&board, Some(only_drc(None)))
        .with_model(BODY_LIBRARY, body_source(), body(6.0))
        .with(JOB, text);

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(files.asked_models().is_empty());
}

// #3663 lifts the refusal: this replaces
// `a_body_rule_does_not_refuse_a_run_whose_validate_is_off`.
#[test]
fn a_body_rule_with_validate_off_reads_no_model_and_still_writes() {
    let files = body_run(false, 0.0, body(6.0));

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(!files_of(&json(&outcome)).is_empty());
    assert!(files.asked_models().is_empty());
}

const FAILED_POUR: u128 = 0x4012;

/// [`bare_board`] with a pour hatched finer than the fill draws: its fill
/// fails with the reason `hatch` (#4012, #4013).
fn failed_pour_board() -> PcbBoard {
    let mut board = bare_board();
    board.zones = vec![
        serde_json::from_value(json!({
            "uuid": Uuid::from_u128(FAILED_POUR), "net": 0, "layer": "TopCopper",
            "fill_type": "pour", "fill_mode": "hatched",
            "hatch_width": 0.000_001, "hatch_gap": 0.000_001,
            "outline": [{"x": 1.0, "y": 1.0}, {"x": 9.0, "y": 1.0}, {"x": 9.0, "y": 9.0}],
        }))
        .expect("a pour"),
    ];
    board
}

/// #4012: a Gerber output of a board with a failed fill is refused, names
/// the pour and its reason, and writes nothing.
#[test]
fn a_board_with_a_failed_fill_is_refused_naming_the_pour() {
    let files = on_board(&job_text("", &[&fab("gerber")], None), &failed_pour_board());

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome).replace(['\u{2068}', '\u{2069}'], "");
    assert!(said.contains("Fab: "), "{said}");
    // The pour by id, its reason in the catalog's words (#4012 review).
    let named = format!("pour {}", Uuid::from_u128(FAILED_POUR));
    assert!(said.contains(&named), "{said}");
    assert!(
        said.contains("its hatch is finer than the board geometry can draw"),
        "{said}"
    );
    nothing_written(&files);
}

/// #4211: a board file with a good solid zone and one that has a corner
/// beyond what the geometry holds opens, and its Gerber output is refused by
/// zone and layer.
#[test]
fn a_board_file_with_an_unconvertible_solid_zone_is_refused_naming_it() {
    let solid = |id: u128, far: f64| {
        serde_json::from_value(json!({
            "uuid": Uuid::from_u128(id), "net": 0, "layer": "TopCopper", "fill_type": "solid",
            "outline": [{"x": 1.0, "y": 1.0}, {"x": 9.0, "y": 1.0}, {"x": far, "y": 9.0}],
        }))
        .expect("a zone")
    };
    let mut board = bare_board();
    board.zones = vec![solid(0x4210, 9.0), solid(0x4211, 2_000_000.0)];
    let files = on_board(&job_text("", &[&fab("gerber")], None), &board);

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome).replace(['\u{2068}', '\u{2069}'], "");
    let named = format!("zone {} on TopCopper", Uuid::from_u128(0x4211));
    assert!(said.contains(&named), "{said}");
    let good = Uuid::from_u128(0x4210).to_string();
    assert!(!said.contains(&good), "{said}");
    nothing_written(&files);
}

/// #4013: Validate's DRC over a board with a failed fill did not cover the
/// board, an error: a job that stops on errors stops and says the pour.
#[test]
fn a_failed_fill_fails_validate_and_stops_the_job() {
    let text = job_text(
        "",
        &[&fab("pick_and_place")],
        Some(("\"Fab\"", "validate = true\non_errors = \"stop\"\n")),
    );
    let board = board_file(&failed_pour_board());
    let files = project_with_board(&board, Some(only_drc(None))).with(JOB, text);

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    let named = format!("pour {} was not checked", Uuid::from_u128(FAILED_POUR));
    assert!(said.contains(&named), "{said}");
    assert!(said.contains("stopped at validate"), "{said}");
    nothing_written(&files);
}
