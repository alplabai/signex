//! `erc` over an in-memory project: the exit status for each kind of finding,
//! the report writers' output, and where the report goes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_erc::{ErcConfig, RuleKind, Severity};
use signex_i18n::I18n;
use signex_output::{
    ErcReportExporter, ErcReportFormat, ErcReportOptions, ErcReportRuleSet, Exporter,
};
use signex_types::image_asset::content_hash;
use signex_types::schematic::{ChildSheet, FillType, Point, SchDrawing, SchImage, SchematicSheet};
use uuid::Uuid;

use super::no_context;
use crate::args::{ErcArgs, ErcFormat, FailOn};
use crate::exit::ExitStatus;
use crate::outcome::Outcome;
use crate::project::read_project;
use crate::testing::{
    MemoryFiles, missing_child_project, one_part_project, only_part_without_value, project_file,
    project_file_rooted, reread, sheet_file, shown, valueless_part,
};

/// `erc` over the project read as `run` reads it.
fn run_erc(args: &ErcArgs, files: &MemoryFiles) -> Outcome {
    super::run_erc(args, files, read_project(files, &args.project))
}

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

fn rule_set_of(files: &MemoryFiles) -> (Value, Vec<String>) {
    let outcome = run_erc(&args(ErcFormat::Json, FailOn::Error, None), files);
    let report: Value = serde_json::from_slice(&outcome.stdout).expect("JSON");
    (report["rule_set"].clone(), outcome.stderr)
}

/// #3648: the built-in defaults carry the note `signex-cli` gives a run that
/// named no profile; stored rules carry none.
#[test]
fn the_json_says_why_the_built_in_defaults_ran() {
    let (set, _) = rule_set_of(&clean_project());
    assert_eq!(
        set["rule_source_note"],
        "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used",
        "{set}"
    );
    assert!(
        set["rule_source_note"]
            .as_str()
            .is_some_and(|note| note.contains("no rule profile was named")),
        "{set}"
    );

    let stored = one_part_project(Some(only_part_without_value(Severity::Error)));
    let (set, _) = rule_set_of(&stored);
    assert!(set.get("rule_source_note").is_none(), "{set}");
}

/// #3648: a stored rule set this build cannot read is said with the shared
/// text, and the report says the built-in defaults ran.
#[test]
fn an_unreadable_stored_rule_set_is_said_with_the_shared_text() {
    let files = clean_project().with(
        "/work/p/p.snxprj",
        project_file(&["root.snxsch"], Some(json!({"schema": 99, "erc": {}}))),
    );

    let (set, stderr) = rule_set_of(&files);

    assert_eq!(
        stderr,
        [
            "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and the built-in defaults are used (no rule profile was named with --rules).",
            INCOMPLETE,
        ]
    );
    assert_eq!(set["rule_source"], "built_in_defaults", "{set}");
    assert_eq!(
        set["rule_source_note"],
        "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used",
        "{set}"
    );
}

/// #3689: `erc` and the hermetic DRC (the batch Validate's) say the same
/// rule-source catalog lines in en-US, word for word.
#[test]
fn the_erc_and_drc_runs_say_the_same_rule_source_notes() {
    let files = clean_project().with(
        "/work/p/p.snxprj",
        project_file(&["root.snxsch"], Some(json!({"schema": 99, "erc": {}}))),
    );
    let (erc_set, erc_notes) = rule_set_of(&files);
    let drc = signex_drc_dsl::hermetic::hermetic_rule_set(None, true, &*I18n::en_us());

    assert_eq!(
        erc_set["rule_source_note"],
        drc.rule_set["rule_source_note"]
    );
    // The ERC run's own last line (#4014) is not a rule-source note.
    let (last, rest) = erc_notes.split_last().expect("the run says its notes");
    assert_eq!(rest, &drc.warnings[..]);
    assert_eq!(last, INCOMPLETE);
    assert_eq!(
        drc.rule_set["rule_source_note"],
        "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used"
    );
    assert_eq!(
        drc.warnings,
        [
            "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and the built-in defaults are used (no rule profile was named with --rules)."
        ]
    );
}

const DSL_RULE: &str = "rule pins on pin when pin.connected == false then warning \"pin\"";

/// The last line of a run that did not check the whole design (#4014).
const INCOMPLETE: &str = "ERC: incomplete result, exit 1: the ERC did not check the whole design; the lines above say what it left out";

/// #4014: the run wrote its report, said `INCOMPLETE` last and exits 1.
fn assert_incomplete(outcome: &Outcome) {
    assert_eq!(outcome.status, ExitStatus::Failed, "{:?}", outcome.stderr);
    assert_eq!(outcome.stderr.last().map(String::as_str), Some(INCOMPLETE));
    assert!(!outcome.stdout.is_empty(), "the report is still written");
}

/// #3649: a rule file next to the project that is a link out of it is not
/// read, and the run uses the built-in rules; #4014: so it exits 1.
#[test]
fn an_erc_dsl_link_leading_out_of_the_project_is_not_read() {
    let files = clean_project()
        .with("/work/p/erc.dsl", DSL_RULE)
        .with("/work/outside/erc.dsl", DSL_RULE)
        .escaping("/work/p/erc.dsl");

    let outcome = text(&files, FailOn::Error);

    assert_incomplete(&outcome);
    let asked = files.asked_to_read();
    assert!(
        !asked.contains(&PathBuf::from("/work/p/erc.dsl")),
        "{asked:?}"
    );
    assert!(!asked.contains(&PathBuf::from("/work/outside/erc.dsl")));
    assert_eq!(
        outcome.stderr,
        [
            format!(
                "ERC DSL: {} leads out of the project; not read",
                shown("/work/p/erc.dsl")
            ),
            INCOMPLETE.to_string(),
        ]
    );
}

/// #4014: an `erc.dsl` that is not UTF-8 text does not run, so the run
/// exits 1 with no finding.
#[test]
fn an_erc_dsl_that_is_not_utf8_exits_one() {
    let files = clean_project().with("/work/p/erc.dsl", vec![0xff, 0xfe, 0x00]);

    let outcome = text(&files, FailOn::Error);

    assert_incomplete(&outcome);
    assert!(stdout(&outcome).starts_with("ERC report: 0 violation(s)"));
    assert!(
        outcome.stderr[0].ends_with("is not UTF-8 text"),
        "{:?}",
        outcome.stderr
    );
}

/// #4014: an `erc.dsl` that does not compile does not run, so the run exits
/// 1 with no finding.
#[test]
fn an_erc_dsl_that_does_not_compile_exits_one() {
    let files = clean_project().with("/work/p/erc.dsl", "rule this is not a rule");

    let outcome = text(&files, FailOn::Error);

    assert_incomplete(&outcome);
    assert!(stdout(&outcome).starts_with("ERC report: 0 violation(s)"));
    assert!(outcome.stderr.len() > 1, "{:?}", outcome.stderr);
}

/// #3649: a rule file inside the project is still read.
#[test]
fn an_erc_dsl_inside_the_project_is_still_read() {
    let files = clean_project().with("/work/p/erc.dsl", DSL_RULE);

    let outcome = text(&files, FailOn::Error);

    assert!(
        files
            .asked_to_read()
            .contains(&PathBuf::from("/work/p/erc.dsl")),
        "{:?}",
        files.asked_to_read()
    );
    assert!(
        !outcome.stderr.iter().any(|note| note.contains("ERC DSL")),
        "{:?}",
        outcome.stderr
    );
    // #4014: rules that ran are no gap.
    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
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

/// A page whose text is a sheet and whose name is no sheet's is not checked,
/// so the run does not pass.
#[test]
fn a_page_without_a_sheets_name_exits_two_with_the_reason() {
    let files = clean_project()
        .with(
            "/work/p/p.snxprj",
            project_file(&["root.snxsch", "page.txt"], None),
        )
        .with("/work/p/page.txt", sheet_file(&SchematicSheet::default()));

    let outcome = text(&files, FailOn::Error);

    assert_eq!(outcome.status, ExitStatus::Usage);
    let message = outcome.stderr.join("\n");
    let said = format!(
        "sheet {} is not read: its extension is .txt",
        shown("/work/p/page.txt")
    );
    assert!(message.contains(&said), "{message}");
    assert!(files.written().is_empty());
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
            rule_source_note: Some(
                "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used".to_string(),
            ),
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
        name_font: Default::default(),
        filename_font: Default::default(),
    };
    let root = SchematicSheet {
        child_sheets: vec![escaping],
        ..Default::default()
    };
    let files = clean_project().with("/work/p/root.snxsch", sheet_file(&root));

    let outcome = text(&files, FailOn::Error);

    // #4014: the child is not checked, so the run exits 1.
    assert_incomplete(&outcome);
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
    // #4014: the refused page is not checked, so the run exits 1.
    assert_incomplete(&outcome);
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

/// `missing_child_project` with every rule off, so a gap is the only thing
/// that can fail the run.
fn missing_child_no_rules() -> MemoryFiles {
    missing_child_project().with(
        "/work/p/p.snxprj",
        project_file(
            &["root.snxsch"],
            Some(only_part_without_value(Severity::Off)),
        ),
    )
}

/// #4014: a child sheet that is not there is not checked, so a run with no
/// finding exits 1 and names the child.
#[test]
fn a_missing_child_sheet_exits_one_with_no_finding() {
    let outcome = text(&missing_child_no_rules(), FailOn::Error);

    assert_incomplete(&outcome);
    assert!(stdout(&outcome).starts_with("ERC report: 0 violation(s)"));
    let said = outcome.stderr.join("\n");
    assert!(said.contains("gone.snxsch was not found"), "{said}");
}

/// #4014: a stored rule entry this build does not know is a rule that did
/// not run, so the run exits 1 (as Validate counts it, DECISIONS 2026-12-12).
#[test]
fn a_stored_rule_this_build_does_not_know_exits_one() {
    let rules = json!({ "erc": { "severity": { "rule_from_a_newer_build": "error" } } });
    let files = clean_project().with(
        "/work/p/p.snxprj",
        project_file(&["root.snxsch"], Some(rules)),
    );

    let outcome = text(&files, FailOn::Error);

    assert_incomplete(&outcome);
    assert!(
        outcome.stderr[0].contains("rule_from_a_newer_build"),
        "{:?}",
        outcome.stderr
    );
}

/// A project whose root repeats `ch.snxsch` as channels, every rule off;
/// with `naming` as its saved `schematic_design` section when given.
fn channel_project(naming: Option<Value>) -> MemoryFiles {
    let repeated = ChildSheet {
        uuid: Uuid::from_u128(0x4014_0020),
        name: "Repeat(CH, 1, 2)".to_string(),
        filename: "ch.snxsch".to_string(),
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
        name_font: Default::default(),
        filename_font: Default::default(),
    };
    let root = SchematicSheet {
        child_sheets: vec![repeated],
        ..Default::default()
    };
    let mut project: Value = serde_json::from_slice(&project_file(
        &["root.snxsch"],
        Some(only_part_without_value(Severity::Off)),
    ))
    .expect("a fixture project is JSON");
    if let Some(naming) = naming {
        project["schematic_design"] = naming;
    }
    MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            serde_json::to_vec(&project).expect("a project encodes"),
        )
        .with("/work/p/root.snxsch", sheet_file(&root))
        .with("/work/p/ch.snxsch", sheet_file(&SchematicSheet::default()))
}

/// #4014: unreadable channel naming leaves the project-wide net-name checks
/// out, so the run exits 1; the same project with its naming readable
/// exits 0.
#[test]
fn unreadable_channel_naming_exits_one() {
    let unreadable = text(
        &channel_project(Some(json!("not a section this build reads"))),
        FailOn::Error,
    );
    let readable = text(&channel_project(None), FailOn::Error);

    assert_incomplete(&unreadable);
    assert!(
        unreadable
            .stderr
            .iter()
            .any(|l| l.contains("channel naming cannot be read")),
        "{:?}",
        unreadable.stderr
    );
    assert_eq!(readable.status, ExitStatus::Clean, "{:?}", readable.stderr);
}

/// #4014: two sheet files the project cannot tell apart (an issue of the
/// stitch) are said in Validate's words and make the run exit 1, as they
/// fail Validate's ERC (#3920).
#[test]
fn a_stitch_issue_is_said_and_exits_one() {
    let files = one_part_project(Some(only_part_without_value(Severity::Off)));
    let read = read_project(&files, Path::new("p/p.snxprj")).map(|(mut project, mut set)| {
        project.fold = signex_types::path_key::CaseFold::FOLD;
        let root = set.assembled.sheets[&PathBuf::from("/work/p/root.snxsch")].clone();
        set.assembled
            .sheets
            .insert(PathBuf::from("/work/p/ROOT.snxsch"), root);
        (project, set)
    });

    let outcome = super::run_erc(&args(ErcFormat::Text, FailOn::Error, None), &files, read);

    assert_incomplete(&outcome);
    assert!(
        outcome
            .stderr
            .iter()
            .any(|l| l.contains("are indistinguishable to this project")),
        "{:?}",
        outcome.stderr
    );
}

/// #4014: a sheet that waits for symbol bodies was read, so it is said and
/// is not a gap (as in Validate, DECISIONS 2026-12-12).
#[test]
fn a_sheet_waiting_for_symbol_bodies_keeps_exit_zero() {
    let files = clean_project();
    let read = read_project(&files, Path::new("p/p.snxprj")).map(|(project, mut set)| {
        set.bodies_pending
            .push(PathBuf::from("/work/p/root.snxsch"));
        (project, set)
    });

    let outcome = super::run_erc(&args(ErcFormat::Text, FailOn::Error, None), &files, read);

    assert_eq!(outcome.status, ExitStatus::Clean, "{:?}", outcome.stderr);
    assert_eq!(outcome.stderr.len(), 1, "{:?}", outcome.stderr);
    assert!(outcome.stderr[0].contains("waits for symbol bodies"));
}

/// #4014: a partial report that cannot be written exits 2, not 1: nothing
/// usable was produced, so the write failure wins over the gap.
#[test]
fn a_partial_report_that_cannot_be_written_exits_two() {
    let files = missing_child_no_rules().read_only();

    let outcome = run_erc(
        &args(ErcFormat::Text, FailOn::Error, Some("out/erc.txt")),
        &files,
    );

    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    assert!(outcome.stdout.is_empty());
    assert!(files.written().is_empty());
    assert!(
        outcome.stderr.iter().any(|line| line == INCOMPLETE),
        "the gap is still said: {:?}",
        outcome.stderr
    );
    let last = outcome.stderr.last().map_or("", String::as_str);
    assert!(
        last.starts_with("cannot write ") && last.ends_with("the target is read-only"),
        "{:?}",
        outcome.stderr
    );
}

/// #4014: no `--fail-on` threshold, the least strict included, turns an
/// incomplete run into exit 0.
#[test]
fn no_fail_on_threshold_passes_an_incomplete_run() {
    for fail_on in [FailOn::Error, FailOn::Warning] {
        let outcome = text(&missing_child_no_rules(), fail_on);

        assert_incomplete(&outcome);
    }
}

/// `erc` in JSON over a project whose one finding is waived, its root sheet
/// `root`, with `add` applied to its files.
fn waived_run(root: &SchematicSheet, add: impl FnOnce(MemoryFiles) -> MemoryFiles) -> Outcome {
    let mut rules = only_part_without_value(Severity::Error);
    rules["erc_waivers"] = json!([waiver_of_the_finding()]);
    let files = add(MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            project_file(&["root.snxsch"], Some(rules)),
        )
        .with("/work/p/root.snxsch", sheet_file(root)));
    run_erc(&args(ErcFormat::Json, FailOn::Error, None), &files)
}

/// #4014: waivers cannot pass a run that left a check out: every finding
/// waived, and an `erc.dsl` that did not run or a frame template batch
/// cannot find still exits 1.
#[test]
fn waivers_do_not_pass_an_incomplete_run() {
    let unframed = SchematicSheet {
        page_template: Some("acme_missing".to_string()),
        ..valueless_part()
    };

    let complete = waived_run(&valueless_part(), |files| files);
    let no_dsl = waived_run(&valueless_part(), |files| {
        files.with("/work/p/erc.dsl", vec![0xff, 0xfe, 0x00])
    });
    let no_frame = waived_run(&unframed, |files| files);

    assert_eq!(complete.status, ExitStatus::Clean, "{:?}", complete.stderr);
    for outcome in [no_dsl, no_frame] {
        assert_incomplete(&outcome);
        let report: Value = serde_json::from_slice(&outcome.stdout).expect("JSON");
        assert_eq!(report["summary"]["errors"], 0, "{report}");
        assert_eq!(report["summary"]["waived"], 1, "{report}");
    }
}
