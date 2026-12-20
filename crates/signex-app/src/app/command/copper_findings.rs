//! What an edit's own copper broke (docs/DECISIONS.md, 2026-12-20, P5 and
//! P6): DRC of the board before the edit and after it, in the shape
//! `check_drc` reports, and the findings the second run has that the first
//! did not about the items the edit added or moved
//! (`signex_drc::edit_findings`). Every route command lists them in its
//! answer; `set_footprint_position` warns of the shorts of the tracks it
//! dragged. The board in memory is checked with the rules Run DRC uses;
//! no library is read here, so a part's 3D body is its stored height. See
//! `docs/CLI.md`, "Routing a board".

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Map, Value, json};
use signex_drc::BodyModels;
use signex_types::check::{CheckReport, Finding};
use signex_types::pcb::PcbBoard;

use crate::app::Signex;

/// The DRC of `board`, checked as the board at `path` is checked, as a
/// check report; why not, when its rules are not usable.
pub(super) fn board_findings(
    app: &Signex,
    path: &Path,
    board: &PcbBoard,
) -> Result<CheckReport, String> {
    let (rules, _) = app.board_design_rules(path, board)?;
    let (report, names) =
        signex_drc_dsl::hermetic::run_compiled(board, &rules, &BodyModels::new())?;
    let name = path.display().to_string();
    let en_us = signex_i18n::I18n::en_us_ref();
    Ok(signex_drc::findings::check_report(
        &report,
        board,
        &names,
        &name,
        Vec::new(),
        Map::new(),
        en_us,
    ))
}

/// The findings `after` has on `items` that `before` (the report of the
/// board before the edit) did not have.
pub(super) fn added_findings(
    app: &Signex,
    path: &Path,
    before: &CheckReport,
    after: &PcbBoard,
    items: &BTreeSet<String>,
) -> Result<Vec<Finding>, String> {
    let after = board_findings(app, path, after)?;
    Ok(signex_drc::edit_findings::added_on(before, &after, items))
}

/// The findings a route command's copper `items` made on the board at
/// `path`: `before` is the report of the board before the command, `after`
/// the board after it (for a dry run, as it would be; `None` when that
/// could not be worked out).
pub(super) fn route_findings(
    app: &Signex,
    path: &Path,
    before: Result<CheckReport, String>,
    after: Option<&PcbBoard>,
    items: &BTreeSet<String>,
) -> Result<Vec<Finding>, String> {
    let before = before?;
    let after = after.ok_or("the board after the command could not be worked out")?;
    added_findings(app, path, &before, after, items)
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
