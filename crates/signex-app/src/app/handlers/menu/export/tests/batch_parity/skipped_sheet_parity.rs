//! #3920: Validate stops alike, for the same reason and with the same ERC
//! lines, in the app (`run_output_job`) and in `signex-batch outjob` for a
//! project whose child sheet file is not there ([`Fixture::HierMissingChild`])
//! and for one that lists a page no symbol places and that is not there
//! ([`Fixture::FlatMissingPage`]). A skipped sheet fails Validate (#3887);
//! both sides build the ERC check's lines with
//! `signex_output::context::erc_unchecked_lines`.
//!
//! The job makes the BOM only: a netlist output refuses an incomplete
//! project before Validate runs, on both sides.

use std::path::Path;

use signex_batch::ExitStatus;
use signex_i18n::RenderTranslatable;

use super::Fixture;
use super::outjob::{app_runs, batch_runs};
use crate::app::command::CommandOutcome;

/// A BOM job whose Validate stops on errors.
const BOM_STOP_JOB: &[u8] = br#"format = "snxout/1"
folder = "out"
default_profile = "Release"

[[outputs]]
name = "BOM"
kind = "bom"

[[profiles]]
name = "Release"
outputs = ["BOM"]
validate = true
on_errors = "stop"
"#;

/// The `flat` project with a second page, `power.snxsch`, that no symbol
/// places and that is not on disk.
pub(super) const DECLARED_PAGE_PROJECT: &[u8] = br#"{
  "format": "snxprj/1",
  "name": "flat",
  "dir": "",
  "schematic_root": "main.snxsch",
  "pcb_file": null,
  "sheets": [
    { "name": "main", "filename": "main.snxsch" },
    { "name": "power", "filename": "power.snxsch" }
  ],
  "variant_definitions": [],
  "active_variant": null,
  "libraries": [],
  "enable_git": false
}
"#;

#[test]
fn a_child_sheet_that_is_not_there_stops_validate_alike_in_the_app_and_the_batch() {
    stops_validate_alike(Fixture::HierMissingChild, "top.snxsch", "stage.snxsch");
}

#[test]
fn a_listed_page_that_is_not_there_stops_validate_alike_in_the_app_and_the_batch() {
    stops_validate_alike(Fixture::FlatMissingPage, "main.snxsch", "power.snxsch");
}

/// Run the BOM job on `fixture` in the app and in the batch: both stop at
/// Validate, the app's ERC check fails and says `missing` was not found, and
/// the batch says every ERC line the app's Validate says.
fn stops_validate_alike(fixture: Fixture, root_sheet: &str, missing: &str) {
    let project = tempfile::tempdir().expect("a project folder");
    let root = project.path();
    // One separator on both sides: on Windows the app keeps `\` after the
    // rewritten root and the batch writes its virtual root with `\`.
    let as_batch = |text: &str| {
        text.replace(&root.display().to_string(), Fixture::DIR)
            .replace('\\', "/")
    };
    let gone = format!(
        "ERC: sheet {} was not found",
        Path::new(Fixture::DIR).join(missing).display()
    )
    .replace('\\', "/");

    let from_app = match app_runs(fixture, BOM_STOP_JOB, root) {
        CommandOutcome::Disabled { reason } => as_batch(&reason.render_en_us()),
        other => panic!("the app did not stop the run: {other:?}"),
    };
    let (outcome, _files) = batch_runs(fixture, BOM_STOP_JOB);
    let said: Vec<String> = outcome
        .stderr
        .iter()
        .map(|l| l.replace('\\', "/"))
        .collect();

    assert_eq!(outcome.status, ExitStatus::Failed, "{said:?}");
    assert!(from_app.contains("stopped at validate"), "{from_app}");
    assert!(
        said.iter()
            .any(|line| line.contains("stopped at validate") && from_app.contains(line.as_str())),
        "a different stop: app '{from_app}', batch {said:?}"
    );
    let app = super::gui::open_at(fixture, root);
    let validate = app.validate_job(&root.join(root_sheet), None, (0, 0)).run();
    assert!(validate.failing.contains(&"erc"), "{validate:?}");
    let lines: Vec<String> = validate.lines.iter().map(|l| as_batch(l)).collect();
    assert!(
        lines.contains(&gone),
        "the app did not say '{gone}': {lines:?}"
    );
    for line in &lines {
        assert!(
            said.contains(line),
            "the batch did not say '{line}': {said:?}"
        );
    }
}
