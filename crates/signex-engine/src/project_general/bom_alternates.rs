//! The BOM alternates edits (#2938): add an alternate part to a BOM line,
//! take one off, or move one in the line's order. Each is one step on the
//! project's General history; the checks that refuse one live in
//! `signex-types`.

use signex_types::project::{BomAlternateProblem, ProjectData, bom_line_key};

/// One edit of a BOM line's alternates. `line` is the line key and `row` a
/// library row key, as `signex_types::project::bom_line_key` and
/// `bom_row_key` read them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectBomCommand {
    /// Add `row` after the line's other alternates.
    AddAlternate {
        line: String,
        row: String,
    },
    RemoveAlternate {
        line: String,
        row: String,
    },
    /// Move `row` to `position`, 1 being the most preferred.
    MoveAlternate {
        line: String,
        row: String,
        position: usize,
    },
    /// Add each `(line, row)` after its line's other alternates, in order, as
    /// one step. A row the line already lists, or its own part, is skipped;
    /// any other refusal changes nothing.
    AddAlternates {
        adds: Vec<(String, String)>,
    },
    /// Move the whole approved list of line `from` to line `to`. A `to` that
    /// has a list keeps it and gets the rows it lacks after it, in order; a
    /// `from` with no list changes nothing.
    MoveList {
        from: String,
        to: String,
    },
}

impl ProjectBomCommand {
    /// Apply to `data`. A refused edit changes nothing.
    pub fn apply(&self, data: &mut ProjectData) -> Result<(), BomAlternateProblem> {
        match self {
            Self::AddAlternate { line, row } => data.add_bom_alternate(line, row),
            Self::RemoveAlternate { line, row } => data.remove_bom_alternate(line, row),
            Self::MoveAlternate {
                line,
                row,
                position,
            } => data.move_bom_alternate(line, row, *position),
            Self::AddAlternates { adds } => {
                let before = data.bom_alternates.clone();
                for (line, row) in adds {
                    match data.add_bom_alternate(line, row) {
                        Ok(())
                        | Err(
                            BomAlternateProblem::AlreadyListed { .. }
                            | BomAlternateProblem::OwnPart { .. },
                        ) => {}
                        Err(problem) => {
                            data.bom_alternates = before;
                            return Err(problem);
                        }
                    }
                }
                Ok(())
            }
            Self::MoveList { from, to } => {
                if data.has_unreadable_bom_alternates() {
                    return Err(BomAlternateProblem::Unreadable);
                }
                let (from, to) = (bom_line_key(from)?, bom_line_key(to)?);
                let Some(at) = data.bom_alternates.iter().position(|e| e.line == from) else {
                    return Ok(());
                };
                if from == to {
                    return Ok(());
                }
                match data.bom_alternates.iter().position(|e| e.line == to) {
                    None => {
                        let entry = &mut data.bom_alternates[at];
                        entry.line = to.clone();
                        entry.rows.retain(|row| *row != to);
                        if entry.rows.is_empty() {
                            data.bom_alternates.remove(at);
                        }
                    }
                    Some(target) => {
                        let moved = data.bom_alternates.remove(at).rows;
                        let target = if target > at { target - 1 } else { target };
                        let kept = &mut data.bom_alternates[target].rows;
                        for row in moved {
                            if row != to && !kept.contains(&row) {
                                kept.push(row);
                            }
                        }
                    }
                }
                Ok(())
            }
        }
    }

    /// The line the edit names, as typed; the first one of a batch.
    pub fn line(&self) -> &str {
        match self {
            Self::AddAlternate { line, .. }
            | Self::RemoveAlternate { line, .. }
            | Self::MoveAlternate { line, .. } => line,
            Self::AddAlternates { adds } => adds.first().map_or("", |(line, _)| line),
            Self::MoveList { from, .. } => from,
        }
    }
}
