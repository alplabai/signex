//! The board outputs of `outjob` (#3646): each kind writes its files from the
//! project's saved board, the STEP model and the assembly PDF stay refused, a
//! variant is refused where parts are listed, Validate runs DRC for a run
//! that makes a board output, and a DRC rule that measures part bodies
//! refuses the run.

use serde_json::json;
use signex_types::pcb::{PcbBoard, SymbolLink};
use signex_types::pcb_component::ComponentType;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::*;
use crate::outjob::board_fixture::{
    bare_board, board_file, crowded_board, fab_board, project_declaring, project_with_board,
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

#[test]
fn a_drc_rule_that_measures_part_bodies_refuses_the_run_naming_the_rule() {
    let rule = "rule tall on component require height <= 5mm then error";
    let text = job_text(
        "",
        &[&fab("gerber")],
        Some(("\"Fab\"", "validate = true\n")),
    );
    let files =
        project_with_board(&board_file(&fab_board()), Some(only_drc(Some(rule)))).with(JOB, text);

    let outcome = run_p(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(
        said.contains(
            "DRC rule 'tall' measures part bodies; signex-batch does not read 3D models yet"
        ),
        "{said}"
    );
    assert!(said.contains("nothing was written"), "{said}");
    assert!(outcome.stdout.is_empty());
    nothing_written(&files);
}

#[test]
fn a_body_rule_does_not_refuse_a_run_whose_validate_is_off() {
    let rule = "rule tall on component require height <= 5mm then error";
    let text = job_text(
        "",
        &[&fab("gerber")],
        Some(("\"Fab\"", "validate = false\n")),
    );
    let files =
        project_with_board(&board_file(&fab_board()), Some(only_drc(Some(rule)))).with(JOB, text);

    let outcome = run_p(&files);

    assert!(!files_of(&json(&outcome)).is_empty());
}
