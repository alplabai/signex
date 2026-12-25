//! #4014: an Export Job output that leaves part of the design out is still
//! written and fails the run (exit 1), however many other outputs are whole.
//! The gap is the one the direct command of the kind computes (`gaps.rs`).

use super::*;
use crate::outjob::board_fixture::{board_file, fab_board};
use crate::testing::{hier_fixture, hier_without_stage};

/// The `[[outputs]]` table of a Gerber output named `Fab`.
const GERBER: &str = "[[outputs]]\nname = \"Fab\"\nkind = \"gerber\"\nfile = \"fab\"\n";

/// The last stderr line of a run whose PDF named `Doc` is short of a sheet.
const DOC_SHORT: &str =
    "Export Job: incomplete result, exit 1: Doc: a sheet of the project was not read";

/// `output`, its name and the gaps its last line names, for each schematic
/// kind, over a project short of a child sheet.
fn partial_kinds() -> [(&'static str, &'static str, &'static str); 3] {
    [
        (PDF, "Doc", "Doc: a sheet of the project was not read"),
        (PNG, "Pages", "Pages: a sheet of the project was not read"),
        (
            BOM,
            "Parts",
            "Parts: a sheet of the project was not read; \
             Parts: the netlist the BOM is built from is incomplete",
        ),
    ]
}

fn run_hier(files: &MemoryFiles) -> Outcome {
    run(&args("p/hier.snxprj", None), files)
}

/// With Validate off, a partial PDF, PNG or BOM is written, its report is on
/// standard output, and the run exits 1 naming the output; the whole project
/// exits 0 for the same job.
#[test]
fn a_partial_output_is_written_and_exits_one_with_validate_off() {
    for (output, name, gaps) in partial_kinds() {
        let quoted = format!("\"{name}\"");
        let text = job_text("", &[output], Some((&quoted, "validate = false\n")));
        let files = hier_without_stage().with(JOB, text.clone());
        let whole = hier_fixture().with(JOB, text);

        let outcome = run_hier(&files);
        let control = run_hier(&whole);

        assert_eq!(
            outcome.status,
            ExitStatus::Failed,
            "{name}: {:?}",
            outcome.stderr
        );
        assert_eq!(
            outcome.stderr.last().cloned(),
            Some(format!("Export Job: incomplete result, exit 1: {gaps}")),
            "{name}"
        );
        let report: Value = serde_json::from_slice(&outcome.stdout).expect("the report is JSON");
        assert_eq!(report["outputs"][0]["name"], name, "{report}");
        assert!(!files.written().is_empty(), "{name}: the output is written");
        assert_eq!(
            control.status,
            ExitStatus::Clean,
            "{name}: {:?}",
            control.stderr
        );
    }
}

/// With Validate on, the missing sheet fails Validate's ERC as an error
/// (#3887), so `stop` and `ask` (nobody to answer) both stop the run before
/// anything is written: exit 1, as before.
#[test]
fn a_partial_output_with_validate_on_stops_at_validate() {
    for policy in ["stop", "ask"] {
        for (output, name, _) in partial_kinds() {
            let lines = format!("validate = true\non_errors = \"{policy}\"\n");
            let quoted = format!("\"{name}\"");
            let text = job_text("", &[output], Some((quoted.as_str(), lines.as_str())));
            let files = hier_without_stage().with(JOB, text);

            let outcome = run_hier(&files);

            assert_eq!(
                outcome.status,
                ExitStatus::Failed,
                "{name}: {:?}",
                outcome.stderr
            );
            assert!(stderr(&outcome).contains("stopped at validate"), "{name}");
            nothing_written(&files);
        }
    }
}

/// `hier_without_stage` declaring a whole board, with `text` as its job: its
/// sheets are short of a child and its board is whole.
fn partial_sheets_whole_board(text: &str) -> MemoryFiles {
    let short = hier_without_stage();
    let mut project: Value = serde_json::from_slice(
        &short
            .get("/work/p/hier.snxprj")
            .expect("the fixture's project"),
    )
    .expect("a fixture project is JSON");
    project["pcb_file"] = Value::from("board.snxpcb");
    short
        .with(
            "/work/p/hier.snxprj",
            serde_json::to_vec(&project).expect("a project encodes"),
        )
        .with("/work/p/board.snxpcb", board_file(&fab_board()))
        .with(JOB, text)
}

/// A whole board output does not mask a partial PDF in the same job: both
/// are written, the run exits 1 and names the PDF alone.
#[test]
fn a_whole_output_does_not_mask_a_partial_one() {
    let text = job_text(
        "",
        &[GERBER, PDF],
        Some(("\"Fab\", \"Doc\"", "validate = false\n")),
    );
    let files = partial_sheets_whole_board(&text);

    let outcome = run_hier(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert_eq!(outcome.stderr.last().map(String::as_str), Some(DOC_SHORT));
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("the report is JSON");
    assert_eq!(report["outputs"][0]["name"], "Fab", "{report}");
    assert_eq!(report["outputs"][1]["name"], "Doc", "{report}");
    assert!(files.get("/work/p/out/doc.pdf").is_some());
}

/// The same with the partial PDF first and the whole output last: a later
/// whole output does not clear an earlier gap.
#[test]
fn a_whole_output_after_a_partial_one_does_not_mask_it() {
    let text = job_text(
        "",
        &[PDF, GERBER],
        Some(("\"Doc\", \"Fab\"", "validate = false\n")),
    );
    let files = partial_sheets_whole_board(&text);

    let outcome = run_hier(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert_eq!(outcome.stderr.last().map(String::as_str), Some(DOC_SHORT));
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("the report is JSON");
    assert_eq!(report["outputs"][0]["name"], "Doc", "{report}");
    assert_eq!(report["outputs"][1]["name"], "Fab", "{report}");
}

/// Two partial outputs are both named on the last line, in the job's order.
#[test]
fn two_partial_outputs_are_both_named() {
    let text = job_text(
        "",
        &[PDF, BOM],
        Some(("\"Doc\", \"Parts\"", "validate = false\n")),
    );
    let files = hier_without_stage().with(JOB, text);

    let outcome = run_hier(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert_eq!(
        outcome.stderr.last().map(String::as_str),
        Some(
            "Export Job: incomplete result, exit 1: Doc: a sheet of the project was not read; \
             Parts: a sheet of the project was not read; \
             Parts: the netlist the BOM is built from is incomplete"
        )
    );
}

/// A partial job whose second write fails part way exits 2: the write
/// failure wins over the gap, which is still said.
#[test]
fn a_partial_job_whose_second_write_fails_exits_two() {
    let text = job_text(
        "",
        &[PDF, BOM],
        Some(("\"Doc\", \"Parts\"", "validate = false\n")),
    );
    let files = hier_without_stage().with(JOB, text).failing_write_after(1);

    let outcome = run_hier(&files);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    assert_eq!(files.written().len(), 1, "{:?}", files.written());
    let said = stderr(&outcome);
    assert!(said.contains("left partly written"), "{said}");
    assert!(
        said.contains("Export Job: incomplete result, exit 1: Doc:"),
        "{said}"
    );
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("the report is JSON");
    assert_eq!(report["stopped"]["at"], "package", "{report}");
}

/// With Validate on and `stop`, a job mixing a whole board output and a
/// partial PDF stops at Validate on the unread sheet and writes nothing.
#[test]
fn a_mixed_partial_job_with_validate_on_stops_at_validate() {
    let text = job_text(
        "",
        &[GERBER, PDF],
        Some((
            "\"Fab\", \"Doc\"",
            "validate = true\non_errors = \"stop\"\n",
        )),
    );
    let files = partial_sheets_whole_board(&text);

    let outcome = run_hier(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert!(stderr(&outcome).contains("stopped at validate"));
    nothing_written(&files);
}

/// The netlist of a project short of a sheet has a hole, so it is refused
/// as before: exit 1, nothing written.
#[test]
fn a_netlist_of_a_partial_project_is_refused() {
    let text = job_text("", &[NET], None);
    let files = hier_without_stage().with(JOB, text);

    let outcome = run_hier(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert!(outcome.stdout.is_empty());
    nothing_written(&files);
}

/// An output the profile does not tick is not asked for, so its gap is not
/// the run's: the same project with the PDF left out exits 0.
#[test]
fn an_output_left_out_of_the_profile_is_no_gap() {
    let text = job_text("", &[GERBER, PDF], Some(("\"Fab\"", "validate = false\n")));
    let files = partial_sheets_whole_board(&text);

    let outcome = run_hier(&files);

    let report = json(&outcome);
    assert_eq!(
        report["outputs"].as_array().map(Vec::len),
        Some(1),
        "{report}"
    );
    assert!(files.get("/work/p/out/doc.pdf").is_none());
}

/// A disabled output is not planned, so its gap is not the run's.
#[test]
fn a_disabled_output_is_no_gap() {
    let disabled = format!("{PDF}enabled = false\n");
    let text = job_text("", &[GERBER, &disabled], None);
    let files = partial_sheets_whole_board(&text);

    let outcome = run_hier(&files);

    let report = json(&outcome);
    assert_eq!(
        report["outputs"].as_array().map(Vec::len),
        Some(1),
        "{report}"
    );
}

/// The whole hierarchical project exits 0 with every schematic kind and a
/// board output in one job (its netlist is refused for the child placed
/// twice; the flat project's netlist is in
/// `every_schematic_output_is_written_and_reported_as_json`).
#[test]
fn a_whole_project_exits_zero_for_every_kind() {
    let text = job_text("", &[PDF, PNG, BOM, GERBER], None);
    let short = partial_sheets_whole_board(&text);
    let files = short.with(
        "/work/p/stage.snxsch",
        hier_fixture()
            .get("/work/p/stage.snxsch")
            .expect("the fixture's child"),
    );

    let outcome = run_hier(&files);

    let report = json(&outcome);
    assert_eq!(
        report["outputs"].as_array().map(Vec::len),
        Some(4),
        "{report}"
    );
}

/// A write that fails on a partial PDF exits 2: the write failure wins.
#[test]
fn a_partial_output_that_cannot_be_written_exits_two() {
    let text = job_text("", &[PDF], Some(("\"Doc\"", "validate = false\n")));
    let files = hier_without_stage().with(JOB, text).read_only();

    let outcome = run_hier(&files);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    assert!(
        outcome.stderr.iter().any(|line| line == DOC_SHORT),
        "{:?}",
        outcome.stderr
    );
    assert_ne!(outcome.stderr.last().map(String::as_str), Some(DOC_SHORT));
}
