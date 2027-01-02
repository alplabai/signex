//! A wire an agent's edit list placed (#2178), kept while the list runs, so
//! its ends are judged, and its net answered, on the sheet the whole list
//! leaves (`docs/AGENT_EDITS.md`). Worked out from the step's operands and
//! the sheet before and after it: the command's plan does not say it.

use std::collections::HashSet;
use std::path::Path;

use signex_net::{RunEnd, open_wire_ends};
use signex_types::schematic::{Point, SchematicSheet};
use uuid::Uuid;

use super::super::CommandArgs;
use crate::app::Signex;
use crate::app::state::commands::wires::{corner_of, flag};
use crate::keymap::AppCommandId;

/// A wire an edit list placed.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PlacedRun {
    pub(super) start: Point,
    pub(super) end: Point,
    /// The run's segments, from `start` to `end`.
    pub(super) segments: Vec<(Point, Point)>,
    /// The ids the run's wires are on the sheet under. One the engine folded
    /// into a wire that was there is not among them.
    pub(super) wires: Vec<Uuid>,
    /// `allow_open=true`: an end left open is intended.
    pub(super) allow_open: bool,
    /// The ends that met nothing when the run landed; an end that met
    /// something and is open after the list was cut off by a later edit.
    pub(super) open_when_placed: Vec<RunEnd>,
}

/// A wire edit about to run: what its operands ask for on the sheet as it is.
pub(super) struct AskedRun {
    /// The run, its wires not placed yet.
    run: PlacedRun,
    /// The wires already on the sheet.
    before: HashSet<Uuid>,
}

impl AskedRun {
    /// The run the edit `id` asks for on the sheet at `path`. `None` when it
    /// lands no wire: another command, a dry run, or operands the command
    /// refuses too. `args` hold a `corner`.
    pub(super) fn of(
        app: &Signex,
        path: &Path,
        id: &AppCommandId,
        args: &CommandArgs,
    ) -> Option<Self> {
        let operands = &args.operands.values;
        if !matches!(id.as_str(), "place_wire" | "draw_wire") || flag(operands, "dry_run") {
            return None;
        }
        let docs = &app.document_state;
        let ends = docs.wire_ends(&app.call_context(()), path, operands);
        let (start, end) = ends.ok()?;
        let sheet = docs.engines.get(path)?.document();
        Some(Self {
            run: PlacedRun {
                start,
                end,
                segments: corner_of(operands).ok()?.legs(start, end),
                wires: Vec::new(),
                allow_open: flag(operands, "allow_open"),
                open_when_placed: open_wire_ends(sheet, start, end),
            },
            before: sheet.wires.iter().map(|wire| wire.uuid).collect(),
        })
    }

    /// The run as it landed: placing a wire adds no wire but its own.
    pub(super) fn landed_on(self, sheet: &SchematicSheet) -> PlacedRun {
        let wires = (sheet.wires.iter().map(|wire| wire.uuid))
            .filter(|id| !self.before.contains(id))
            .collect();
        PlacedRun { wires, ..self.run }
    }
}
