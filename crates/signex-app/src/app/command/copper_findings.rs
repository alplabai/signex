//! What an edit's own copper broke (docs/DECISIONS.md, 2026-12-20): DRC of
//! the board after the edit, in the shape `check_drc` reports
//! (`hermetic::check_report_in_memory`), and the findings that name the
//! items the edit added or moved (`signex_drc::edit_findings`). The board
//! before the edit is checked too only when the edit moved copper the board
//! already had, so the findings that copper had before are not listed.
//! Every route command lists them in its answer; `set_footprint_position`
//! warns of the shorts of the copper it dragged. The rules are the ones Run
//! DRC uses, compiled once; no library is read, so a part's 3D body is its
//! stored height. See `docs/CLI.md`, "Routing a board".

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};
use signex_drc::DrcRules;
use signex_types::check::{CheckReport, Finding};
use signex_types::pcb::PcbBoard;

/// The check of `board` as the board at `path` is reported.
fn report_of(path: &Path, rules: &DrcRules, board: &PcbBoard) -> Result<CheckReport, String> {
    let name = path.display().to_string();
    let en_us = signex_i18n::I18n::en_us_ref();
    signex_drc_dsl::hermetic::check_report_in_memory(board, rules, &name, en_us)
}

/// The findings of the board `after` (the board at `path` after an edit)
/// that name one of `copper`; with `before`, the board before an edit that
/// moved existing copper, only those it did not have.
pub(super) fn findings_on(
    path: &Path,
    rules: &DrcRules,
    before: Option<&PcbBoard>,
    after: &PcbBoard,
    copper: &BTreeSet<String>,
) -> Result<Vec<Finding>, String> {
    let after = report_of(path, rules, after)?;
    let before = before
        .map(|board| report_of(path, rules, board))
        .transpose()?;
    Ok(signex_drc::edit_findings::added_on(
        before.as_ref(),
        &after,
        copper,
    ))
}

/// The board a command's DRC checks: `board`, the board after it, or for a
/// dry run its `preview`, the board it would leave (or why not).
pub(super) fn checked_board<'a>(
    board: &'a PcbBoard,
    preview: Option<&'a Result<PcbBoard, String>>,
) -> Result<&'a PcbBoard, String> {
    match preview {
        Some(preview) => preview.as_ref().map_err(String::clone),
        None => Ok(board),
    }
}

/// A route command's answer gains `drc`, the findings its copper made as
/// `check_drc` lists them, and `drc_summary`, one line that says how many
/// (or that there are none). A check that could not run is `"drc": null`
/// with the reason in `drc_summary`.
pub(super) fn answer_drc(answer: &mut Value, found: Result<Vec<Finding>, String>) {
    match found {
        Ok(findings) => {
            answer["drc_summary"] = json!(summary(findings.len()));
            answer["drc"] = json!(findings);
        }
        Err(why) => {
            answer["drc"] = Value::Null;
            answer["drc_summary"] = json!(format!("DRC was not run on the new copper: {why}"));
        }
    }
}

fn summary(count: usize) -> String {
    match count {
        0 => "DRC: no new finding on the new copper".to_string(),
        1 => "DRC: 1 new finding on the new copper, listed in `drc`".to_string(),
        n => format!("DRC: {n} new findings on the new copper, listed in `drc`"),
    }
}
