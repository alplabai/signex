//! The copper `set_footprint_position` dragged (docs/DECISIONS.md,
//! 2026-12-20). The move takes the track and copper arc ends on the moved
//! pads along as a drag does; its answer lists each (`copper_check` of
//! `state/commands/board_then_check.rs`). Dragged copper that now touches
//! copper of another net (a new DRC short on it, `copper_findings`) is said
//! as a WARN line in Messages. See `docs/CLI.md`, "Placing footprints on a
//! board".

use std::collections::BTreeSet;

use signex_drc::ViolationKind;
use signex_types::check::Finding;

use super::copper_findings::CheckResult;
use super::drc_coverage;

/// What the landed check of the `dragged` copper says in Messages: a WARN
/// line per new short on it, one more when the check did not cover the
/// whole board (#4141), or that the copper was not checked. The shorts of
/// an incomplete check are what it found on the part it covered.
pub(super) fn warn_of(found: &CheckResult, dragged: &BTreeSet<String>) {
    match found {
        Ok(checked) => {
            let findings = checked.complete().unwrap_or_else(|| checked.partial());
            warn_shorts(findings, dragged, checked.coverage().is_novelty_certain());
            if let Some(gaps) = drc_coverage::gaps_said(checked.coverage()) {
                crate::diagnostics::log_worded_warning(format!(
                    "The check of the copper the footprint move dragged is incomplete: {gaps}"
                ));
            }
        }
        Err(failure) => crate::diagnostics::log_worded_warning(format!(
            "The copper the footprint move dragged was not checked: {}",
            failure.why
        )),
    }
}

/// One WARN line per piece of dragged copper in each short; a short is
/// said to be new only when the check before the move covered the board
/// (`is_new`), since otherwise the board may have had it already (#4141).
fn warn_shorts(findings: &[Finding], moved: &BTreeSet<String>, is_new: bool) {
    let shorts = (findings.iter()).filter(|f| f.rule == ViolationKind::Short.rule_id());
    for short in shorts {
        for track in short.items.iter().filter(|item| moved.contains(*item)) {
            let message = &short.message;
            // Worded, so Messages keeps the uncertainty and the short whole.
            crate::diagnostics::log_worded_warning(if is_new {
                format!(
                    "Track {track}, dragged by the move, now touches another net's copper ({message})"
                )
            } else {
                format!(
                    "Track {track}, dragged by the move, touches another net's copper; whether \
                     the move made this short is uncertain, the check before it was incomplete \
                     ({message})"
                )
            });
        }
    }
}
