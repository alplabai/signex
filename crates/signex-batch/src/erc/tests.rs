//! `erc` over an in-memory project: the exit status for each kind of finding,
//! the report writers' output, and where the report goes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_erc::{ErcConfig, RuleKind, Severity};
use signex_output::{
    ErcReportExporter, ErcReportFormat, ErcReportOptions, ErcReportRuleSet, Exporter,
};
use signex_types::image_asset::content_hash;
use signex_types::schematic::{ChildSheet, FillType, Point, SchDrawing, SchImage, SchematicSheet};
use uuid::Uuid;

use super::{no_context, run_erc};
use crate::args::{ErcArgs, ErcFormat, FailOn};
use crate::exit::ExitStatus;
use crate::outcome::Outcome;
use crate::testing::{
    MemoryFiles, one_part_project, only_part_without_value, project_file, project_file_rooted,
    reread, sheet_file, shown, valueless_part,
};

fn args(format: ErcFormat, fail_on: FailOn, out: Option<&str>) -> ErcArgs {
    ErcArgs {
        project: PathBuf::from("p/p.snxprj"),
        format,
        out: out.map(PathBuf::from),
        fail_on,
    }
}

fn text(files: &MemoryFiles, fail_on: FailOn) -> Outcome {
    run_erc(&args(ErcFormat::Text, fail_on, None), files)
}

fn stdout(outcome: &Outcome) -> String {
    String::from_utf8(outcome.stdout.clone()).expect("a report is UTF-8")
}

fn clean_project() -> MemoryFiles {
    MemoryFiles::new()
        .with("/work/p/p.snxprj", project_file(&["root.snxsch"], None))
        .with(
            "/work/p/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        )
}

#[test]
fn a_clean_project_exits_zero_and_reports_no_violation() {
    let outcome = text(&clean_project(), FailOn::Error);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(stdout(&outcome).starts_with("ERC report: 0 violation(s)"));
}

#[test]
fn an_unwaived_error_exits_one_and_the_text_report_names_it() {
    let files = one_part_project(Some(only_part_without_value(Severity::Error)));

    let outcome = text(&files, FailOn::Error);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let report = stdout(&outcome);
    assert!(report.starts_with("ERC report: 1 violation(s)"), "{report}");
    assert!(report.contains("root.snxsch [Error]"), "{report}");
}

#[test]
fn a_warning_exits_zero_by_default_and_one_with_fail_on_warning() {
    let files = one_part_project(Some(only_part_without_value(Severity::Warning)));

    let by_default = text(&files, FailOn::Error);
    let tightened = text(&files, FailOn::Warning);

    assert_eq!(
        by_default.status,
        ExitStatus::Clean,
        "{:?}",
        by_default.stderr
    );
    assert_eq!(
        tightened.status,
        ExitStatus::Failed,
        "{:?}",
        tightened.stderr
    );
    assert!(stdout(&by_default).contains("[Warning]"));
}

/// The waiver of the one finding `valueless_part` has, as the project file
/// stores it.
fn waiver_of_the_finding() -> Value {
    let sheet = reread(&valueless_part());
    let finding = signex_erc::run_with_config(&sheet, &ErcConfig::default())
        .into_iter()
        .find(|v| v.rule == RuleKind::PartWithoutValue)
        .expect("the part has no value");
    let key = signex_erc::waivers::violation::waiver_key(&finding, &sheet)
        .expect("the finding names an object");
    let waiver =
        signex_erc::waivers::violation::new_waiver(&key, &finding.message, "fitted later", "", "")
            .expect("a waivable finding");
    serde_json::to_value(waiver).expect("a waiver encodes")
}

#[test]
fn a_waived_error_exits_zero_and_the_report_lists_the_waiver() {
    let mut rules = only_part_without_value(Severity::Error);
    rules["erc_waivers"] = json!([waiver_of_the_finding()]);
    let files = one_part_project(Some(rules));

    let outcome = run_erc(&args(ErcFormat::Json, FailOn::Warning, None), &files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("JSON");
    assert_eq!(report["summary"]["errors"], 0, "{report}");
    assert_eq!(report["summary"]["waived"], 1, "{report}");
    assert_eq!(report["waivers"][0]["status"], "active", "{report}");
    assert_eq!(report["waivers"][0]["reason"], "fitted later", "{report}");
}

fn rule_source_of(files: &MemoryFiles) -> Value {
    let outcome = run_erc(&args(ErcFormat::Json, FailOn::Error, None), files);
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("JSON");
    report["rule_set"]["rule_source"].clone()
}

#[test]
fn the_json_names_where_the_rules_came_from() {
    let stored = one_part_project(Some(only_part_without_value(Severity::Error)));
    assert_eq!(rule_source_of(&stored), "project");
    assert_eq!(rule_source_of(&clean_project()), "built_in_defaults");
}

#[test]
fn a_missing_project_exits_two_and_names_the_file() {
    let outcome = text(&MemoryFiles::new(), FailOn::Error);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(outcome.stdout.is_empty());
    let message = outcome.stderr.join("\n");
    assert!(message.contains(&shown("/work/p/p.snxprj")), "{message}");
    assert!(message.contains("not found"), "{message}");
}

#[test]
fn a_sheet_that_cannot_be_parsed_exits_two_instead_of_passing() {
    let files = clean_project().with("/work/p/root.snxsch", b"garbage".to_vec());

    let outcome = text(&files, FailOn::Error);

    assert_eq!(outcome.status, ExitStatus::Usage);
    let message = outcome.stderr.join("\n");
    assert!(message.contains("root.snxsch"), "{message}");
    assert!(message.contains("could not be parsed"), "{message}");
}

#[test]
fn a_missing_root_sheet_exits_two() {
    let files = MemoryFiles::new().with("/work/p/p.snxprj", project_file(&["root.snxsch"], None));

    let outcome = text(&files, FailOn::Error);

    assert_eq!(outcome.status, ExitStatus::Usage);
    assert!(outcome.stderr.join("\n").contains("root sheet"));
}

/// The report the writer gives for these rows and this rule set, in JSON.
fn writer_json(rows: Vec<signex_output::ErcReportRow>, rule_set: ErcReportRuleSet) -> Vec<u8> {
    let options = ErcReportOptions {
        format: ErcReportFormat::Json,
        violations: Some(rows),
        rule_set: Some(rule_set),
        ..ErcReportOptions::default()
    };
    ErcReportExporter
        .export(&no_context(), &options)
        .expect("the writer formats")
        .bytes
}

#[test]
fn the_json_of_a_clean_project_is_what_the_report_writer_gives() {
    let outcome = run_erc(
        &args(ErcFormat::Json, FailOn::Error, None),
        &clean_project(),
    );

    let defaults = signex_erc::project_rules::seed_from_overrides(&HashMap::new(), &HashMap::new());
    let expected = writer_json(
        Vec::new(),
        ErcReportRuleSet {
            profile_name: None,
            sha256: defaults.sha256_hex(),
            rule_source: Some("built_in_defaults"),
        },
    );
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert_eq!(
        stdout(&outcome),
        String::from_utf8(expected).expect("UTF-8")
    );
}

#[test]
fn the_json_of_a_finding_is_filed_under_its_severity_and_sheet() {
    let files = one_part_project(Some(only_part_without_value(Severity::Error)));

    let outcome = run_erc(&args(ErcFormat::Json, FailOn::Error, None), &files);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("JSON");
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["summary"]["errors"], 1, "{report}");
    assert_eq!(report["groups"][0]["severity"], "Error", "{report}");
    let sheet = &report["groups"][0]["sheets"][0];
    assert_eq!(sheet["sheet_path"], "root.snxsch", "{report}");
    assert_eq!(sheet["violations"].as_array().map(Vec::len), Some(1));
}

#[test]
fn out_writes_the_report_through_the_port_and_leaves_standard_output_empty() {
    let files = one_part_project(Some(only_part_without_value(Severity::Error)));

    let outcome = run_erc(
        &args(ErcFormat::Json, FailOn::Error, Some("out/erc.json")),
        &files,
    );

    assert_eq!(
        outcome.status,
        ExitStatus::Failed,
        "the exit status is the finding's"
    );
    assert!(outcome.stdout.is_empty());
    assert_eq!(files.written(), [PathBuf::from("/work/out/erc.json")]);
    let written = files.get("/work/out/erc.json").expect("the report landed");
    let report: Value = serde_json::from_slice(&written).expect("JSON");
    assert_eq!(report["summary"]["errors"], 1);
}

#[test]
fn a_child_reference_that_escapes_the_project_folder_is_said_on_standard_error() {
    let escaping = ChildSheet {
        uuid: Uuid::from_u128(0x1304_5010),
        name: "outside".to_string(),
        filename: "../outside.snxsch".to_string(),
        position: Point::new(0.0, 0.0),
        size: (10.0, 10.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
    };
    let root = SchematicSheet {
        child_sheets: vec![escaping],
        ..Default::default()
    };
    let files = clean_project().with("/work/p/root.snxsch", sheet_file(&root));

    let outcome = text(&files, FailOn::Error);

    assert_ne!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    let notes = outcome.stderr.join("\n");
    assert!(notes.contains("'../outside.snxsch'"), "{notes}");
    assert!(
        notes.contains(&format!("escapes {}", shown("/work/p"))),
        "{notes}"
    );
    assert_eq!(
        outcome
            .stderr
            .iter()
            .filter(|l| l.contains("outside.snxsch"))
            .count(),
        1,
        "said once"
    );
}

const IMAGE_FILE: &str = "assets/images/logo.svg";
const IMAGE_SVG: &[u8] =
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>"#;

/// `/work/p/p.snxprj` over one sheet that places `IMAGE_FILE` as the content
/// `hash` names, and nothing else.
fn image_project(hash: &str) -> MemoryFiles {
    let image = SchImage::new(
        Uuid::from_u128(0x3641_0001),
        Point::new(25.4, 25.4),
        (20.0, 10.0),
        IMAGE_FILE.to_string(),
        hash.to_string(),
    );
    let sheet = SchematicSheet {
        drawings: vec![SchDrawing::Image(image)],
        ..Default::default()
    };
    MemoryFiles::new()
        .with("/work/p/p.snxprj", project_file(&["root.snxsch"], None))
        .with("/work/p/root.snxsch", sheet_file(&sheet))
}

fn image_findings(outcome: &Outcome) -> usize {
    // A row reads `<sheet> [<severity>] <rule title>: <message>`.
    stdout(outcome)
        .lines()
        .filter(|row| {
            row.contains("[Warning]") && row.contains("Image file missing: assets/images/logo.svg")
        })
        .count()
}

/// #3641: Run ERC names a placed image whose file is gone; so does `erc`,
/// and its exit status follows `--fail-on` for that Warning.
#[test]
fn a_missing_placed_image_is_reported_and_the_exit_follows_fail_on() {
    let files = image_project(&content_hash(IMAGE_SVG));

    let by_default = text(&files, FailOn::Error);
    let tightened = text(&files, FailOn::Warning);

    assert_eq!(
        by_default.status,
        ExitStatus::Clean,
        "{:?}",
        by_default.stderr
    );
    assert_eq!(image_findings(&by_default), 1, "{}", stdout(&by_default));
    assert!(stdout(&by_default).contains("[Warning]"));
    assert!(stdout(&by_default).contains(IMAGE_FILE));
    assert_eq!(
        tightened.status,
        ExitStatus::Failed,
        "{:?}",
        tightened.stderr
    );
}

#[test]
fn a_placed_image_whose_file_is_there_is_not_reported() {
    let files =
        image_project(&content_hash(IMAGE_SVG)).with("/work/p/assets/images/logo.svg", IMAGE_SVG);

    let outcome = text(&files, FailOn::Warning);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert_eq!(image_findings(&outcome), 0, "{}", stdout(&outcome));
}

/// The file holds other content than the image placed: the same finding as
/// a gone file (`SCHEMATIC_IMAGES.md`, "Missing files").
#[test]
fn a_placed_image_whose_file_changed_is_reported() {
    let files = image_project("stale").with("/work/p/assets/images/logo.svg", IMAGE_SVG);

    let outcome = text(&files, FailOn::Warning);

    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert_eq!(image_findings(&outcome), 1, "{}", stdout(&outcome));
}

/// The GUI refuses an image reached through a link out of the project.
#[test]
fn a_placed_image_reached_through_a_link_out_of_the_project_is_reported() {
    let files = image_project(&content_hash(IMAGE_SVG))
        .with("/work/p/assets/images/logo.svg", IMAGE_SVG)
        .escaping("/work/p/assets");

    let outcome = text(&files, FailOn::Warning);

    assert_eq!(image_findings(&outcome), 1, "{}", stdout(&outcome));
}

#[test]
fn a_relative_out_path_and_the_project_path_are_both_resolved_through_the_port() {
    let files = clean_project();
    let mut run = args(ErcFormat::Text, FailOn::Error, Some("report.txt"));
    run.project = Path::new("p/p.snxprj").to_path_buf();

    let outcome = run_erc(&run, &files);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(files.get("/work/report.txt").is_some());
}

#[test]
fn a_refused_root_exits_two_and_a_refused_page_is_a_note() {
    let rooted_out = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file_rooted("../other/root.snxsch", &[], None),
        )
        .with(
            "/work/other/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        );
    let outcome = text(&rooted_out, FailOn::Error);
    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    assert!(
        outcome
            .stderr
            .iter()
            .any(|l| l.contains("../other/root.snxsch")),
        "{:?}",
        outcome.stderr
    );

    let page_out = MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(&["root.snxsch", "../other/page.snxsch"], None),
        )
        .with(
            "/work/p/root.snxsch",
            sheet_file(&SchematicSheet::default()),
        )
        .with("/work/other/page.snxsch", sheet_file(&valueless_part()));
    let outcome = text(&page_out, FailOn::Error);
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert!(
        outcome
            .stderr
            .iter()
            .any(|l| l.contains("../other/page.snxsch")),
        "{:?}",
        outcome.stderr
    );
    assert!(
        !page_out
            .asked_to_read()
            .contains(&PathBuf::from("/work/other/page.snxsch"))
    );
}
