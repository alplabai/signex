//! `outjob` over in-memory projects: what is written where, the kinds and
//! profiles it refuses (nothing written), Validate's stop, the targets it
//! will not write to, and the job file left as it was.

use std::path::PathBuf;

use serde_json::Value;
use signex_erc::Severity;

use crate::args::{Command, OutjobArgs, OutjobFormat};
use crate::exit::ExitStatus;
use crate::outcome::{Outcome, run};
use crate::testing::{
    MemoryFiles, flat_fixture, hier_fixture, one_part_project, only_part_without_value, shown,
    variant_fixture,
};

const JOB: &str = "/work/p/job.snxout";

const PDF: &str = "[[outputs]]\nname = \"Doc\"\nkind = \"schematic_pdf\"\nfile = \"doc.pdf\"\n";
const PNG: &str =
    "[[outputs]]\nname = \"Pages\"\nkind = \"schematic_png\"\nfile = \"pages.png\"\ndpi = 36\n";
const BOM: &str = "[[outputs]]\nname = \"Parts\"\nkind = \"bom\"\nfile = \"parts.csv\"\n";
pub(super) const NET: &str =
    "[[outputs]]\nname = \"Nets\"\nkind = \"netlist\"\nfile = \"flat.NET\"\n";

/// An output of `kind` named `name`, with the kind's default file.
fn board(name: &str, kind: &str) -> String {
    format!("[[outputs]]\nname = \"{name}\"\nkind = \"{kind}\"\n")
}

/// The job file: `top` (keys before the first table), the `outputs` tables,
/// and a profile `p`, the default, ticking `ticked` with `profile` lines.
pub(super) fn job_text(top: &str, outputs: &[&str], ticked: Option<(&str, &str)>) -> String {
    let mut text = format!("format = \"snxout/1\"\n{top}");
    if ticked.is_some() {
        text.push_str("default_profile = \"p\"\n");
    }
    for output in outputs {
        text.push_str(output);
    }
    if let Some((names, lines)) = ticked {
        text.push_str(&format!(
            "[[profiles]]\nname = \"p\"\noutputs = [{names}]\n{lines}"
        ));
    }
    text
}

/// The flat fixture with `text` as `/work/p/job.snxout`.
pub(super) fn flat_with(text: &str) -> MemoryFiles {
    flat_fixture().with(JOB, text)
}

fn args(project: &str, out: Option<&str>) -> Command {
    Command::Outjob(OutjobArgs {
        project: PathBuf::from(project),
        job: PathBuf::from("p/job.snxout"),
        out: out.map(PathBuf::from),
        format: OutjobFormat::Json,
    })
}

pub(super) fn run_flat(files: &MemoryFiles, out: Option<&str>) -> Outcome {
    run(&args("p/flat.snxprj", out), files)
}

pub(super) fn json(outcome: &Outcome) -> Value {
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    serde_json::from_slice(&outcome.stdout).expect("the report is JSON")
}

pub(super) fn stderr(outcome: &Outcome) -> String {
    outcome.stderr.join("\n")
}

pub(super) fn nothing_written(files: &MemoryFiles) {
    assert!(files.written().is_empty(), "{:?}", files.written());
    assert!(
        files.folders_made().is_empty(),
        "{:?}",
        files.folders_made()
    );
}

/// `/work/p/p.snxprj` whose only ERC finding is `severity`, with `text` as
/// its job.
fn one_part_with(severity: Severity, text: &str) -> MemoryFiles {
    one_part_project(Some(only_part_without_value(severity))).with(JOB, text)
}

fn run_one_part(files: &MemoryFiles) -> Outcome {
    run(&args("p/p.snxprj", None), files)
}

#[test]
fn every_schematic_output_is_written_and_reported_as_json() {
    let files = flat_with(&job_text("", &[PDF, PNG, BOM, NET], None));

    let outcome = run_flat(&files, None);

    let report = json(&outcome);
    assert_eq!(report["job"], shown(JOB));
    assert_eq!(report["folder"], shown("/work/p/out"));
    assert_eq!(report["variant"], "Base");
    let written: Vec<(String, Vec<String>)> = report["outputs"]
        .as_array()
        .expect("outputs")
        .iter()
        .map(|output| {
            let files = output["files"].as_array().expect("files");
            (
                output["name"].as_str().expect("name").to_string(),
                files
                    .iter()
                    .map(|file| file.as_str().expect("file").to_string())
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        written,
        [
            ("Doc".to_string(), vec!["doc.pdf".to_string()]),
            ("Pages".to_string(), vec!["pages-1.png".to_string()]),
            ("Parts".to_string(), vec!["parts.csv".to_string()]),
            ("Nets".to_string(), vec!["flat.NET".to_string()]),
        ]
    );
    for file in ["doc.pdf", "pages-1.png", "parts.csv", "flat.NET"] {
        let bytes = files
            .get(&format!("/work/p/out/{file}"))
            .unwrap_or_else(|| panic!("{file} was not written"));
        assert!(!bytes.is_empty(), "{file}");
    }
    assert!(
        files
            .get("/work/p/out/doc.pdf")
            .expect("pdf")
            .starts_with(b"%PDF")
    );
    assert!(report.get("checks").is_none(), "no profile, no Validate");
    assert!(report.get("zip").is_none());
}

const LOGO: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"/>";

/// The flat fixture whose sheet places `assets/images/logo.svg` as `LOGO`,
/// with the job `PDF` and `PNG`; the file is there when `there`.
fn flat_with_a_logo(there: bool) -> MemoryFiles {
    const BEFORE: &str = "[extras.sheet.lib_symbols.\"Connector:Conn_01x02#b6181923\"]";
    let image = format!(
        "[[extras.sheet.images]]\nuuid = \"e3641000-0000-4000-8000-000000000002\"\n\
         width = 20.0\nheight = 10.0\nfile = \"assets/images/logo.svg\"\nhash = \"{}\"\n\n\
         [extras.sheet.images.position]\nx = 25.4\ny = 25.4\n\n",
        signex_types::image_asset::content_hash(LOGO.as_bytes())
    );
    let sheet = include_str!("../../tests/fixtures/flat/main.snxsch");
    assert!(sheet.contains(BEFORE), "the flat sheet changed");
    let sheet = sheet.replacen(BEFORE, &format!("{image}{BEFORE}"), 1);
    let files = flat_with(&job_text("", &[PDF, PNG], None)).with("/work/p/main.snxsch", sheet);
    match there {
        true => files.with("/work/p/assets/images/logo.svg", LOGO),
        false => files,
    }
}

/// A job's PDF and PNG draw the placed images (#3650, as the Export dialog
/// does), so the file is read through the port and nothing is said.
#[test]
fn a_placed_image_file_is_read_through_the_port_for_a_job_pdf_and_png() {
    let files = flat_with_a_logo(true);

    let outcome = run_flat(&files, None);

    let report = json(&outcome);
    assert!(files.get("/work/p/out/doc.pdf").is_some());
    let read_image = files
        .asked_to_read()
        .iter()
        .any(|path| path.ends_with("logo.svg"));
    assert!(read_image, "{:?}", files.asked_to_read());
    let said = report["warnings"]
        .as_array()
        .is_none_or(|lines| lines.is_empty());
    assert!(said, "{report}");
    assert!(!stderr(&outcome).contains("image"), "{}", stderr(&outcome));
}

/// A placed image whose file is not there is said once per output in the
/// Export dialog's words, and the job still writes its files (#3650).
#[test]
fn a_missing_placed_image_is_a_job_warning_and_the_job_still_writes() {
    let files = flat_with_a_logo(false);

    let outcome = run_flat(&files, None);

    let report = json(&outcome);
    assert!(files.get("/work/p/out/doc.pdf").is_some());
    assert!(files.get("/work/p/out/pages-1.png").is_some());
    let warnings: Vec<&str> = report["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for output in ["Doc", "Pages"] {
        let line = format!(
            "{output}: PDF export: assets/images/logo.svg was not embedded (the file could \
             not be read (the file is not there)); its image prints as an empty box."
        );
        assert!(
            warnings.contains(&line.as_str()),
            "{line} not in {warnings:?}"
        );
    }
}

/// The scope's sheet numbering gives the job's pages their port cross
/// references (#3650): two pages with a Global `VIN` name each other.
#[test]
fn the_job_print_options_carry_the_port_cross_references_of_the_scope() {
    use signex_output::DocumentFacts;

    let files = hier_fixture().with(
        "/work/p/stage.snxsch",
        include_str!("../../tests/fixtures/hier/stage.snxsch").replacen(
            "41e70000-0000-4000-8000-000000000232  GND   88900000  114300000  0         hierarchical  bidirectional  1.27       left     bottom\n",
            "41e70000-0000-4000-8000-000000000232  GND   88900000  114300000  0         hierarchical  bidirectional  1.27       left     bottom\n41e70000-0000-4000-8000-000000000233  VIN   60960000  99060000   0         global        \"\"             1.27       left     bottom\n",
            1,
        ),
    );
    let scope = crate::scope::build_scope(
        &files,
        std::path::Path::new("/work/p/hier.snxprj"),
        "PDF",
        true,
        DocumentFacts::default(),
    )
    .unwrap_or_else(|_| panic!("the scope builds"));
    let mut ctx = scope.ctx.clone();

    let (options, left_out) = crate::pdf::job_print_options(
        &files,
        &mut ctx,
        &scope.project,
        &scope.issues,
        &scope.frames,
        "Base".to_string(),
    )
    .expect("pages");

    assert!(left_out.is_empty(), "{left_out:?}");
    assert!(!options.port_cross_refs.is_empty());
}

#[test]
fn the_text_summary_lists_each_output_and_its_files() {
    let files = flat_with(&job_text("", &[BOM, NET], None));
    let command = Command::Outjob(OutjobArgs {
        project: PathBuf::from("p/flat.snxprj"),
        job: PathBuf::from("p/job.snxout"),
        out: None,
        format: OutjobFormat::Text,
    });

    let outcome = run(&command, &files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    let text = String::from_utf8(outcome.stdout).expect("text");
    assert!(text.contains("wrote 2 file(s)"), "{text}");
    assert!(text.contains("Parts: parts.csv"), "{text}");
    assert!(text.contains("Nets: flat.NET"), "{text}");
}

#[test]
fn the_job_file_is_never_written_and_keeps_its_bytes() {
    let text = job_text("", &[BOM, NET], None);
    let files = flat_with(&text);

    let outcome = run_flat(&files, None);

    json(&outcome);
    assert_eq!(files.get(JOB), Some(text.into_bytes()));
    assert!(!files.written().contains(&PathBuf::from(JOB)));
}

#[test]
fn the_step_model_and_the_assembly_pdf_are_refused_by_name_and_nothing_is_written() {
    for kind in ["step", "assembly_pdf"] {
        let files = flat_with(&job_text("", &[NET, &board("Fab", kind)], None));

        let outcome = run_flat(&files, None);

        assert_eq!(outcome.status, ExitStatus::Failed, "{kind}");
        let said = stderr(&outcome);
        assert!(
            said.contains(&format!(
                "output 'Fab' ({kind}) is not written by signex-batch yet: it needs the app's 3D and print code"
            )),
            "{kind}: {said}"
        );
        assert!(!said.contains("#3646"), "{kind}: {said}");
        assert!(outcome.stdout.is_empty(), "{kind}");
        nothing_written(&files);
    }
}

#[test]
fn a_board_output_the_profile_leaves_out_does_not_refuse_the_run() {
    let text = job_text(
        "",
        &[NET, &board("Gerbers", "gerber")],
        Some(("\"Nets\"", "validate = false\n")),
    );
    let files = flat_with(&text);

    let outcome = run_flat(&files, None);

    json(&outcome);
    assert!(files.get("/work/p/out/flat.NET").is_some());
}

#[test]
fn clear_folder_is_refused_with_exit_two_and_nothing_is_deleted_or_written() {
    let text = job_text(
        "",
        &[NET],
        Some(("\"Nets\"", "validate = false\nclear_folder = true\n")),
    );
    let files = flat_with(&text).with("/work/p/out/old.txt", "old");

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(
        stderr(&outcome).contains("clear_folder needs the app's written-list"),
        "{}",
        stderr(&outcome)
    );
    nothing_written(&files);
    assert_eq!(files.get("/work/p/out/old.txt"), Some(b"old".to_vec()));
}

#[test]
fn an_existing_folder_with_files_is_refused_naming_it() {
    let files = flat_with(&job_text("", &[NET], None)).with("/work/p/out/old.txt", "old");

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Usage);
    let said = stderr(&outcome);
    assert!(said.contains(&shown("/work/p/out")), "{said}");
    assert!(said.contains("not empty"), "{said}");
    nothing_written(&files);
}

#[test]
fn an_existing_empty_folder_is_written_into() {
    let files = flat_with(&job_text("", &[NET], None)).with_folder("/work/p/out");

    let outcome = run_flat(&files, None);

    json(&outcome);
    assert!(files.get("/work/p/out/flat.NET").is_some());
}

#[test]
fn out_replaces_the_jobs_folder() {
    let files = flat_with(&job_text("", &[NET], None));

    let outcome = run_flat(&files, Some("p/drop"));

    let report = json(&outcome);
    assert_eq!(report["folder"], shown("/work/p/drop"));
    assert!(files.get("/work/p/drop/flat.NET").is_some());
    assert!(files.get("/work/p/out/flat.NET").is_none());
}

#[test]
fn a_target_outside_the_project_is_refused() {
    let files = flat_with(&job_text("", &[NET], None)).with_folder("/work/elsewhere");

    for out in ["elsewhere/out", "p/../elsewhere"] {
        let outcome = run_flat(&files, Some(out));

        assert_eq!(outcome.status, ExitStatus::Usage, "{out}");
        assert!(
            stderr(&outcome).contains("is not inside the project folder"),
            "{out}: {}",
            stderr(&outcome)
        );
    }
    nothing_written(&files);
}

#[test]
fn a_target_that_is_a_link_out_of_the_project_is_refused() {
    let files = flat_with(&job_text("", &[NET], None))
        .with_folder("/work/elsewhere")
        .linked("/work/p/out", "/work/elsewhere");

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(
        stderr(&outcome).contains("is not inside the project folder"),
        "{}",
        stderr(&outcome)
    );
    nothing_written(&files);
}

#[test]
fn the_project_file_and_a_sheet_are_never_the_target() {
    let files = flat_with(&job_text("", &[NET], None));

    // The `--out` guard answers before outjob plans anything.
    for (out, what) in [
        ("p/flat.snxprj", "the project file"),
        ("p/main.snxsch", "a sheet of the project"),
    ] {
        let outcome = run_flat(&files, Some(out));

        assert_eq!(outcome.status, ExitStatus::Usage, "{out}");
        let said = stderr(&outcome);
        let reason = format!("--out {out} is {what}; refusing to replace it");
        assert!(said.contains(&reason), "{out}: {said}");
    }
    nothing_written(&files);
}

#[test]
fn the_project_folder_is_not_empty_so_it_is_not_a_target() {
    let files = flat_with(&job_text("", &[NET], None));

    let outcome = run_flat(&files, Some("p"));

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(
        stderr(&outcome).contains("not empty"),
        "{}",
        stderr(&outcome)
    );
    nothing_written(&files);
}

#[test]
fn a_target_in_the_projects_own_folders_is_refused() {
    let files = flat_with(&job_text("", &[NET], None));

    for out in [
        "p/.git",
        "p/assets",
        "p/Notebook",
        "p/library/x",
        "p/reuse-blocks",
    ] {
        let outcome = run_flat(&files, Some(out));

        assert_eq!(outcome.status, ExitStatus::Usage, "{out}");
        assert!(
            stderr(&outcome).contains("project's own content"),
            "{out}: {}",
            stderr(&outcome)
        );
    }
    nothing_written(&files);
}

#[test]
fn a_file_name_the_app_keeps_is_refused_before_anything_is_written() {
    for file in ["main.snxsch", ".hidden.csv"] {
        let output = format!("[[outputs]]\nname = \"Parts\"\nkind = \"bom\"\nfile = \"{file}\"\n");
        let files = flat_with(&job_text("", &[&output], None));

        let outcome = run_flat(&files, None);

        assert_eq!(outcome.status, ExitStatus::Usage, "{file}");
        assert!(
            stderr(&outcome).contains("an export never writes"),
            "{file}: {}",
            stderr(&outcome)
        );
        nothing_written(&files);
    }
}

#[test]
fn a_validate_error_with_on_errors_stop_stops_at_validate() {
    let text = job_text(
        "",
        &[NET],
        Some(("\"Nets\"", "validate = true\non_errors = \"stop\"\n")),
    );
    let files = one_part_with(Severity::Error, &text);

    let outcome = run_one_part(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(said.contains("stopped at validate"), "{said}");
    assert!(said.contains("ERC found 1 error(s)"), "{said}");
    assert!(outcome.stdout.is_empty());
    nothing_written(&files);
}

#[test]
fn a_validate_that_asks_stops_because_nobody_can_answer() {
    let text = job_text(
        "",
        &[NET],
        Some(("\"Nets\"", "validate = true\non_errors = \"ask\"\n")),
    );
    let files = one_part_with(Severity::Error, &text);

    let outcome = run_one_part(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert!(stderr(&outcome).contains("stopped at validate"));
    nothing_written(&files);

    let text = job_text(
        "",
        &[NET],
        Some(("\"Nets\"", "validate = true\non_warnings = \"ask\"\n")),
    );
    let files = one_part_with(Severity::Warning, &text);

    let outcome = run_one_part(&files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert!(stderr(&outcome).contains("stopped at validate"));
    nothing_written(&files);
}

#[test]
fn a_warning_continues_by_default_and_is_counted() {
    let text = job_text("", &[NET], Some(("\"Nets\"", "validate = true\n")));
    let files = one_part_with(Severity::Warning, &text);

    let outcome = run_one_part(&files);

    let report = json(&outcome);
    assert_eq!(report["checks"]["errors"], 0);
    assert_eq!(report["checks"]["warnings"], 1);
    assert_eq!(report["profile"], "p");
    assert!(files.get("/work/p/out/flat.NET").is_some());
    assert_eq!(files.written().len(), 1);
}

#[test]
fn a_clean_validate_writes_and_reports_no_findings() {
    let text = job_text("", &[NET], Some(("\"Nets\"", "validate = true\n")));
    let files = one_part_with(Severity::Off, &text);

    let outcome = run_one_part(&files);

    let report = json(&outcome);
    assert_eq!(report["checks"]["errors"], 0);
    assert_eq!(report["checks"]["warnings"], 0);
}

/// #3767: Validate checks the sheets the outputs are made from, not a second
/// read of the files, which a sheet saved in between would make a different
/// design.
#[test]
fn validate_checks_the_sheets_the_outputs_are_made_from() {
    let text = job_text("", &[NET], Some(("\"Nets\"", "validate = true\n")));
    let files = one_part_with(Severity::Warning, &text);

    let outcome = run_one_part(&files);

    let report = json(&outcome);
    assert_eq!(report["checks"]["warnings"], 1);
    let asked = files.asked_to_read();
    let reads = asked
        .iter()
        .filter(|path| path.as_path() == std::path::Path::new("/work/p/root.snxsch"))
        .count();
    assert_eq!(reads, 1, "{asked:?}");
}

/// #3767: Package resolves the project folder once, however many files it
/// checks and writes.
#[test]
fn package_resolves_the_project_folder_once() {
    let files = flat_with(&job_text("", &[PDF, PNG, BOM, NET], None));

    let outcome = run_flat(&files, None);

    json(&outcome);
    assert!(files.written().len() >= 4, "{:?}", files.written());
    let asked = files.asked_to_resolve();
    let resolves = asked
        .iter()
        .filter(|path| path.as_path() == std::path::Path::new("/work/p"))
        .count();
    assert_eq!(resolves, 1, "{asked:?}");
}

#[test]
fn a_release_folder_is_named_with_the_date_and_takes_the_next_free_suffix() {
    let text = job_text(
        "",
        &[NET],
        Some(("\"Nets\"", "validate = false\nrelease_folder = true\n")),
    );
    let files = flat_with(&text);

    let first = json(&run_flat(&files, None));
    assert_eq!(first["folder"], shown("/work/p/out/flat-1970-01-01"));

    let taken = flat_with(&text)
        .with_folder("/work/p/out/flat-1970-01-01")
        .with_folder("/work/p/out/flat-1970-01-01-2");
    let third = json(&run_flat(&taken, None));
    assert_eq!(third["folder"], shown("/work/p/out/flat-1970-01-01-3"));
    assert!(
        taken
            .get("/work/p/out/flat-1970-01-01-3/flat.NET")
            .is_some()
    );
}

#[test]
fn an_exhausted_release_folder_is_refused() {
    let text = job_text(
        "",
        &[NET],
        Some(("\"Nets\"", "validate = false\nrelease_folder = true\n")),
    );
    let mut files = flat_with(&text).with_folder("/work/p/out/flat-1970-01-01");
    for n in 2..=99 {
        files = files.with_folder(&format!("/work/p/out/flat-1970-01-01-{n}"));
    }

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(
        stderr(&outcome).contains("are all there"),
        "{}",
        stderr(&outcome)
    );
    nothing_written(&files);
}

#[test]
fn group_folders_put_each_output_in_its_groups_folder() {
    let text = job_text(
        "",
        &[BOM, NET],
        Some((
            "\"Parts\", \"Nets\"",
            "validate = false\ngroup_folders = true\n",
        )),
    );
    let files = flat_with(&text);

    let report = json(&run_flat(&files, None));

    assert!(files.get("/work/p/out/Reports/parts.csv").is_some());
    assert!(files.get("/work/p/out/Reports/flat.NET").is_some());
    assert_eq!(report["outputs"][0]["files"][0], "Reports/parts.csv");
}

#[test]
fn a_zip_goes_beside_the_release_folder_with_the_files_of_the_run() {
    let text = job_text(
        "",
        &[BOM, NET],
        Some((
            "\"Parts\", \"Nets\"",
            "validate = false\nrelease_folder = true\nzip = true\n",
        )),
    );
    let files = flat_with(&text);

    let report = json(&run_flat(&files, None));

    assert_eq!(report["zip"], "flat-1970-01-01.zip");
    let bytes = files
        .get("/work/p/out/flat-1970-01-01.zip")
        .expect("the zip was written");
    assert!(bytes.starts_with(b"PK"));
    // An entry's name is stored as text in its header.
    for name in ["flat.NET", "parts.csv"] {
        assert!(
            bytes
                .windows(name.len())
                .any(|window| window == name.as_bytes()),
            "{name} is not in the zip"
        );
    }
}

#[test]
fn a_zip_that_is_already_there_is_refused_and_nothing_is_written() {
    let text = job_text(
        "",
        &[NET],
        Some((
            "\"Nets\"",
            "validate = false\nrelease_folder = true\nzip = true\n",
        )),
    );
    let files = flat_with(&text).with("/work/p/out/flat-1970-01-01.zip", "old");

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(
        stderr(&outcome).contains("already there"),
        "{}",
        stderr(&outcome)
    );
    nothing_written(&files);
    assert_eq!(
        files.get("/work/p/out/flat-1970-01-01.zip"),
        Some(b"old".to_vec())
    );
}

#[test]
fn the_jobs_variant_is_the_one_the_outputs_show() {
    let files = variant_fixture().with(JOB, job_text("variant = \"Lite\"\n", &[BOM], None));

    let outcome = run(&args("p/variant.snxprj", None), &files);

    let report = json(&outcome);
    assert_eq!(report["variant"], "Lite");
    let csv = String::from_utf8(files.get("/work/p/out/parts.csv").expect("csv")).expect("utf-8");
    assert!(csv.contains("47k") && !csv.contains("10k"), "{csv}");
}

#[test]
fn a_variant_the_project_does_not_define_is_refused() {
    let files = flat_with(&job_text("variant = \"Nope\"\n", &[NET], None));

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(
        stderr(&outcome).contains("\"Nope\""),
        "{}",
        stderr(&outcome)
    );
    nothing_written(&files);
}

/// #4014: an enabled output of a kind this Signex does not know is skipped,
/// the outputs it can make are written, its name and kind are said on
/// standard error and in the report, and the run exits 1 as incomplete.
#[test]
fn an_output_of_a_kind_this_signex_does_not_know_is_skipped_and_reported() {
    let hologram = board("Holo", "hologram");
    let files = flat_with(&job_text("", &[NET, &hologram], None));

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("the report is JSON");
    assert_eq!(report["skipped"], serde_json::json!(["Holo"]));
    assert_eq!(
        report["skipped_kinds"],
        serde_json::json!([{ "name": "Holo", "kind": "hologram" }])
    );
    assert!(files.get("/work/p/out/flat.NET").is_some());
    assert!(
        outcome.stderr.contains(
            &"Export Job: output 'Holo' is of kind 'hologram', which this Signex does not write; it was left out"
                .to_string()
        ),
        "{:?}",
        outcome.stderr
    );
    assert_eq!(
        outcome.stderr.last().map(String::as_str),
        Some(
            "Export Job: incomplete result, exit 1: Holo: kind 'hologram' is not written by this Signex"
        )
    );
}

#[test]
fn a_job_the_run_cannot_use_is_a_usage_error_and_writes_nothing() {
    let cases: [(&str, MemoryFiles); 3] = [
        ("p/job.snxout", flat_fixture()),
        ("p/job.snxout", flat_with("not = [valid")),
        ("p/job.snxout", flat_with("format = \"snxout/1\"\n")),
    ];
    for (job, files) in &cases {
        let command = Command::Outjob(OutjobArgs {
            project: PathBuf::from("p/flat.snxprj"),
            job: PathBuf::from(job),
            out: None,
            format: OutjobFormat::Json,
        });

        let outcome = run(&command, files);

        assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
        nothing_written(files);
    }
}

#[test]
fn a_job_that_is_not_snxout_or_not_in_the_project_folder_is_refused() {
    let files = flat_with(&job_text("", &[NET], None))
        .with("/work/p/job.txt", job_text("", &[NET], None))
        .with("/work/other/job.snxout", job_text("", &[NET], None));

    for job in ["p/job.txt", "other/job.snxout"] {
        let command = Command::Outjob(OutjobArgs {
            project: PathBuf::from("p/flat.snxprj"),
            job: PathBuf::from(job),
            out: None,
            format: OutjobFormat::Json,
        });

        let outcome = run(&command, &files);

        assert_eq!(outcome.status, ExitStatus::Usage, "{job}");
    }
    nothing_written(&files);
}

#[test]
fn a_job_file_over_the_size_an_export_job_reads_is_refused() {
    let big = vec![b' '; 1024 * 1024 + 1];
    let files = flat_fixture().with(JOB, big);

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(
        stderr(&outcome).contains("larger than"),
        "{}",
        stderr(&outcome)
    );
}

#[test]
fn a_project_that_cannot_be_read_is_a_usage_error() {
    let files = MemoryFiles::new().with(JOB, job_text("", &[NET], None));

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Usage);
    nothing_written(&files);
}

#[test]
fn a_write_the_port_refuses_is_a_usage_error() {
    let files = flat_with(&job_text("", &[NET], None)).read_only();

    let outcome = run_flat(&files, None);

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    assert!(outcome.stdout.is_empty());
}

#[path = "partial_tests.rs"]
mod partial;

#[path = "board_tests.rs"]
mod board_outputs;

#[path = "race_tests.rs"]
mod race;

#[path = "skipped_sheet_tests.rs"]
mod skipped_sheet;

#[path = "incomplete_tests.rs"]
mod incomplete;

#[path = "unknown_kind_tests.rs"]
mod unknown_kind;
