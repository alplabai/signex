//! The ERC report: the file Tools > Reports > ERC Report writes after Run ERC
//! and the one `signex-batch erc` prints are the same: text byte for byte,
//! JSON as the same value once the CLI's `rule_set.rule_source` and
//! `rule_source_note` are dropped,
//! on the project with a waived finding, the one with an error, the one
//! with a placed image whose file is missing (#3641) and the one with a
//! finding of each layout rule on a project and a built-in frame (#3665),
//! and the one with a finding of each layout policy rule (#3666).
//! Both sides build rows, waivers and the rule-set header with
//! `signex_output::erc::run_facts`.

use signex_batch::{Command, ErcArgs, ErcFormat, ExitStatus, FailOn, run};

use super::cli::MemFiles;
use super::{Fixture, gui};
use crate::app::handlers::menu::export::settle;

/// The report Run ERC then the export handler write to `erc-report.<extension>`.
fn from_gui(fixture: Fixture, extension: &str) -> Vec<u8> {
    let mut app = gui::open(fixture);
    app.run_erc_blocking();
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join(format!("erc-report.{extension}"));
    let task =
        app.handle_erc_report_path_chosen(Ok(crate::io_ports::SavePick::for_test(out.clone())));
    settle(&mut app, task);
    std::fs::read(&out).expect("the ERC report was written")
}

/// `erc --format <format>`, which prints the report: its exit status and bytes.
fn from_cli(fixture: Fixture, format: ErcFormat) -> (ExitStatus, Vec<u8>) {
    from_cli_failing_on(fixture, format, FailOn::Error)
}

/// `erc --format <format> --fail-on <fail_on>`.
fn from_cli_failing_on(
    fixture: Fixture,
    format: ErcFormat,
    fail_on: FailOn,
) -> (ExitStatus, Vec<u8>) {
    let command = Command::Erc(ErcArgs {
        project: fixture.project_path(),
        format,
        out: None,
        fail_on,
    });
    let outcome = run(&command, &MemFiles::of(fixture));
    assert_ne!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    (outcome.status, outcome.stdout)
}

/// The JSON as a value, minus `rule_set.rule_source` and
/// `rule_set.rule_source_note`: the command line names where its rules came
/// from and why, and the app's export does not (docs/BATCH_CLI.md, "Parity
/// tests"; #3633, #3648).
fn json_without_rule_source(bytes: &[u8]) -> serde_json::Value {
    let mut report: serde_json::Value = serde_json::from_slice(bytes).expect("the report is JSON");
    let set = report["rule_set"].as_object_mut().expect("a rule_set");
    let source = set.remove("rule_source");
    assert!(source.is_some(), "the CLI names a source");
    let note = set.remove("rule_source_note");
    // The note says why the built-in defaults ran, and only then.
    assert_eq!(
        note.is_some(),
        source.as_ref().is_some_and(|s| s == "built_in_defaults"),
        "the note goes with the built-in defaults"
    );
    report
}

#[test]
fn the_erc_report_is_the_same_file_as_json_and_text() {
    let formats = [("json", ErcFormat::Json), ("txt", ErcFormat::Text)];
    let fixtures = [
        Fixture::ErcWaived,
        Fixture::ErcError,
        Fixture::ErcImage,
        Fixture::ErcLayout,
        Fixture::ErcPolicy,
    ];
    for fixture in fixtures {
        for (extension, format) in formats {
            let what = format!("{fixture:?} as {extension}");
            let gui = from_gui(fixture, extension);
            let (_, cli) = from_cli(fixture, format);
            assert!(!gui.is_empty(), "{what}: the GUI wrote nothing");
            if extension == "json" {
                let gui_json: serde_json::Value =
                    serde_json::from_slice(&gui).expect("the GUI report is JSON");
                // Decided 2026-12-07 (#3648): the app's export keeps no rule
                // source; the command line's keys are dropped below.
                for key in ["rule_source", "rule_source_note"] {
                    assert!(
                        gui_json["rule_set"].get(key).is_none(),
                        "{what}: the app's export records no {key}"
                    );
                }
                assert_eq!(gui_json, json_without_rule_source(&cli), "{what}");
                continue;
            }
            assert_eq!(
                String::from_utf8_lossy(&gui),
                String::from_utf8_lossy(&cli),
                "{what}"
            );
        }
    }
}

/// #3641: a placed image whose file is not there is a finding in Run ERC and
/// in `erc`, the same one (the report parity above), and the CLI's exit
/// follows `--fail-on` for its Warning severity.
#[test]
fn a_missing_placed_image_is_the_same_finding_and_exit_follows_fail_on() {
    let gui = String::from_utf8(from_gui(Fixture::ErcImage, "txt")).expect("a text report");
    assert!(gui.contains("Image file missing"), "{gui}");
    assert!(gui.contains("assets/images/logo.svg"), "{gui}");

    let (on_error, _) = from_cli_failing_on(Fixture::ErcImage, ErcFormat::Text, FailOn::Error);
    let (on_warning, report) =
        from_cli_failing_on(Fixture::ErcImage, ErcFormat::Text, FailOn::Warning);
    assert_eq!(on_error, ExitStatus::Clean);
    assert_eq!(on_warning, ExitStatus::Failed);
    assert_eq!(gui, String::from_utf8_lossy(&report));
}

/// #3665: the layout findings are the same in Run ERC and in `erc`, on the
/// sheet drawn with the project's frame template and on the one drawn with a
/// built-in, so both read the same border and title block; they warn, so the
/// CLI exits clean until `--fail-on warning`.
#[test]
fn the_layout_findings_are_the_same_on_a_project_and_a_built_in_frame() {
    let gui = String::from_utf8(from_gui(Fixture::ErcLayout, "txt")).expect("a text report");
    let wanted = [
        "Parts 'U1' and 'U2' overlap",
        "Label 'SDA' overlaps the body of 'U3'",
        "Part 'U4' extends outside the sheet border",
        "Part 'U5' overlaps the title block",
        "Net label at (127.000, 127.000) mm has blank text",
        "Wire from (5.080, 50.800) to (30.480, 50.800) mm extends outside the sheet border",
        "Wire from (200.660, 165.100) to (200.660, 180.340) mm overlaps the title block",
    ];
    for message in wanted {
        assert!(gui.contains(message), "{message}: {gui}");
    }

    let (on_error, _) = from_cli_failing_on(Fixture::ErcLayout, ErcFormat::Text, FailOn::Error);
    let (on_warning, report) =
        from_cli_failing_on(Fixture::ErcLayout, ErcFormat::Text, FailOn::Warning);
    assert_eq!(on_error, ExitStatus::Clean);
    assert_eq!(on_warning, ExitStatus::Failed);
    assert_eq!(gui, String::from_utf8_lossy(&report));
}

/// #3666: the layout policy findings (the four net drawing policies, the
/// sheet rule's spacing and keepout) are the same in Run ERC and in `erc`,
/// on the top sheet and on the child it places; they warn, so the CLI exits
/// clean until `--fail-on warning`.
#[test]
fn the_layout_policy_findings_are_the_same_in_run_erc_and_the_cli() {
    let gui = String::from_utf8(from_gui(Fixture::ErcPolicy, "txt")).expect("a text report");
    let wanted = [
        "Net SDA is drawn as 2 separate wire trees on sheet top.snxsch; its policy is Direct",
        "Pin U21.1 on net LBL has no LBL label; its policy is Label",
        "Net VCC reaches U41.1 by a wire, not a power port; its policy is Power",
        "Net XS crosses to sheet child.snxsch without a sheet port; its policy is Port",
        "Parts 'U10' and 'U11' are 2.54 mm apart; the sheet rule asks 5.08 mm",
        "Part 'U1' lies in keepout 'Legend'",
    ];
    for message in wanted {
        assert_eq!(gui.matches(message).count(), 1, "{message}: {gui}");
    }

    let (on_error, _) = from_cli_failing_on(Fixture::ErcPolicy, ErcFormat::Text, FailOn::Error);
    let (on_warning, report) =
        from_cli_failing_on(Fixture::ErcPolicy, ErcFormat::Text, FailOn::Warning);
    assert_eq!(on_error, ExitStatus::Clean);
    assert_eq!(on_warning, ExitStatus::Failed);
    assert_eq!(gui, String::from_utf8_lossy(&report));
}

#[test]
fn the_two_erc_fixtures_differ_on_both_sides() {
    let (waived_status, waived) = from_cli(Fixture::ErcWaived, ErcFormat::Json);
    let (error_status, error) = from_cli(Fixture::ErcError, ErcFormat::Json);
    assert_eq!(waived_status, ExitStatus::Clean);
    assert_eq!(error_status, ExitStatus::Failed);
    assert_ne!(waived, error, "the parity above proves nothing otherwise");
    assert!(
        String::from_utf8_lossy(&waived).contains("net SIG"),
        "the waived fixture's report lists its net waiver"
    );
    assert_ne!(
        from_gui(Fixture::ErcWaived, "json"),
        from_gui(Fixture::ErcError, "json")
    );
}
