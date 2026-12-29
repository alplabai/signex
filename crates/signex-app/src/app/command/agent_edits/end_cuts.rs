//! Which later edit of a list cut off a wire end that met something, when
//! its wire landed or since, so the refusal can name it. After each edit only
//! the sheets it changed are read, once each, and only the ends of earlier
//! wires there are judged.
//!
//! The judging here is the quick one only (`end_left_open_quick`): it never
//! builds a netlist on the UI thread. An end it cannot settle (one on a bus
//! entry) counts as cut, which can only change which edit a refusal names,
//! and only for an end the full check at the list's end refuses anyway.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_net::RunEnd;
use signex_types::schematic::SchematicSheet;

use super::apply::Prepared;
use super::final_state::{Anchors, ListedRun, edit_name, end_left_open_quick, run_ends};
use super::placed_run::PlacedRun;
use crate::app::Signex;
use crate::app::state::commands::wires::end_text;

/// The edit that left each cut-off end open, kept while the list runs. Ends
/// are keyed by the run's place among the list's runs and the end (0 start,
/// 1 end).
#[derive(Default)]
pub(super) struct Cuts {
    /// The edit that cut each end off; dropped when a later edit joins it.
    by_end: HashMap<(usize, usize), usize>,
    /// Ends open when their wire landed that a later edit joined: from then
    /// on, an edit that leaves them open cut them off.
    joined: HashSet<(usize, usize)>,
    /// The revision each sheet with listed wires was at after the last edit.
    seen: HashMap<PathBuf, u64>,
}

fn slot(end: RunEnd) -> usize {
    match end {
        RunEnd::Start => 0,
        RunEnd::End => 1,
    }
}

impl Cuts {
    /// After edit `index` ran: on each sheet it changed, judge the ends of
    /// the wires earlier edits placed there.
    pub(super) fn note(&mut self, app: &Signex, runs: &[ListedRun], index: usize) {
        let paths: HashSet<&Path> = (runs.iter())
            .filter(|listed| listed.index <= index)
            .map(|listed| listed.path.as_path())
            .collect();
        for path in paths {
            let Some(engine) = app.document_state.engines.get(path) else {
                continue;
            };
            let now = engine.revision();
            let before = self.seen.insert(path.to_path_buf(), now);
            if before.is_none_or(|seen| seen == now) {
                continue;
            }
            self.judge(engine.document(), runs, path, index);
        }
    }

    fn judge(&mut self, sheet: &SchematicSheet, runs: &[ListedRun], path: &Path, index: usize) {
        let mut anchors: Option<Anchors> = None;
        let earlier = (runs.iter().enumerate()).filter(|(_, listed)| {
            listed.index < index && listed.path.as_path() == path && !listed.run.allow_open
        });
        for (position, listed) in earlier {
            let run = &listed.run;
            for (end, p, other) in run_ends(run) {
                let at = anchors.get_or_insert_with(|| Anchors::of(sheet));
                let key = (position, slot(end));
                if !end_left_open_quick(sheet, at, run, p, other) {
                    self.by_end.remove(&key);
                    self.joined.insert(key);
                } else if !run.open_when_placed.contains(&end) || self.joined.contains(&key) {
                    self.by_end.entry(key).or_insert(index);
                }
            }
        }
    }

    /// The edit that cut off `end` of the run at `position`, if one did.
    pub(super) fn cutter(&self, position: usize, end: RunEnd) -> Option<usize> {
        self.by_end.get(&(position, slot(end))).copied()
    }
}

/// The refusal for an end of `run` (at `position` among the list's runs)
/// that met something and was cut off by a later edit, naming that edit;
/// "a later edit" when no edit's change of its sheet was seen.
pub(super) fn cut_refusal(
    edits: &[Prepared],
    cuts: &Cuts,
    position: usize,
    run: &PlacedRun,
    end: RunEnd,
) -> String {
    let by = cuts.cutter(position, end).map_or_else(
        || "a later edit".to_string(),
        |index| edit_name(edits, index),
    );
    format!(
        "{} has nothing to connect to: {by} cut it off from what it ended on; pass allow_open=true to leave it open",
        end_text(end, run.start, run.end)
    )
}
