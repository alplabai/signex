//! The BOM alternates edits (#2938): add an alternate part to a BOM line,
//! take one off, or move one in the line's order; and the edits of BOM
//! Studio (#2793): several alternates added at once, a line's whole list
//! moved to another line, a line's rule, the cell it is fixed on, and
//! several lines fixed at once. Each is one step on the project's General
//! history; the checks that refuse one live in `signex-types`.

use signex_types::project::{BomAlternateProblem, BomFixedCell, BomPickRule, ProjectData};

/// One edit of a BOM line's alternates or pick. `line` is the line key and
/// `row` a library row key, as `signex_types::project::bom_line_key` and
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
    /// Move line `from`'s whole entry (its list, rule, fixed cell and variant
    /// overrides) to line `to`, merging into what `to` has
    /// (`ProjectData::move_bom_list`); a `from` with nothing changes nothing.
    MoveList {
        from: String,
        to: String,
    },
    /// Set the line's pick rule; `Fixed` needs a cell the line holds.
    SetPick {
        line: String,
        pick: BomPickRule,
    },
    /// Fix the line on `cell`; the rule becomes Fixed.
    FixCell {
        line: String,
        cell: BomFixedCell,
    },
    /// Fix several lines at once: one step, all or none.
    FixCells {
        cells: Vec<(String, BomFixedCell)>,
    },
    /// BOM Studio's overage for the line, in hundredths of a percent; `None`
    /// takes it away (#3715). The same in every variant; `line` may be a
    /// `refs:` key.
    SetLineOverage {
        line: String,
        overage: Option<u32>,
    },
    /// The project's overage, in hundredths of a percent (#3715).
    SetOverage(u32),
    /// The project's Build quantity (#3715).
    SetBuildQuantity(u32),
    /// Each edit in order as one step, all or none: the list of a line that
    /// follows its MPN and its parts swapped in one undo (BOM Studio's
    /// Preferred radio).
    Steps(Vec<ProjectBomCommand>),
    /// `edit` in one variant's override of the rows and the pick instead of
    /// the line's own (Base is the line's own).
    InVariant {
        variant: String,
        edit: Box<ProjectBomCommand>,
    },
}

impl ProjectBomCommand {
    /// Apply to `data`. A refused edit changes nothing.
    pub fn apply(&self, data: &mut ProjectData) -> Result<(), BomAlternateProblem> {
        self.apply_in(data, None)
    }

    fn apply_in(
        &self,
        data: &mut ProjectData,
        variant: Option<&str>,
    ) -> Result<(), BomAlternateProblem> {
        match self {
            Self::AddAlternate { line, row } => data.add_bom_alternate_in(variant, line, row),
            Self::RemoveAlternate { line, row } => data.remove_bom_alternate_in(variant, line, row),
            Self::MoveAlternate {
                line,
                row,
                position,
            } => data.move_bom_alternate_in(variant, line, row, *position),
            Self::AddAlternates { adds } => {
                let before = data.bom_alternates.clone();
                for (line, row) in adds {
                    match data.add_bom_alternate_in(variant, line, row) {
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
            // The whole entry moves, every variant's override with it.
            Self::MoveList { from, to } => data.move_bom_list(from, to),
            Self::SetPick { line, pick } => data.set_bom_pick_in(variant, line, *pick),
            Self::FixCell { line, cell } => data.fix_bom_cell_in(variant, line, cell.clone()),
            Self::FixCells { cells } => {
                let before = data.bom_alternates.clone();
                for (line, cell) in cells {
                    if let Err(problem) = data.fix_bom_cell_in(variant, line, cell.clone()) {
                        data.bom_alternates = before;
                        return Err(problem);
                    }
                }
                Ok(())
            }
            // A line's overage is the same in every variant.
            Self::SetLineOverage { line, overage } => data.set_bom_line_overage(line, *overage),
            Self::SetOverage(overage) => data.set_bom_overage(*overage),
            Self::SetBuildQuantity(boards) => data.set_bom_build_quantity(*boards),
            Self::Steps(steps) => {
                let before = (data.bom_alternates.clone(), data.bom_settings_raw());
                for step in steps {
                    if let Err(problem) = step.apply_in(data, variant) {
                        data.bom_alternates = before.0;
                        data.restore_bom_settings_raw(before.1);
                        return Err(problem);
                    }
                }
                Ok(())
            }
            Self::InVariant { variant, edit } => edit.apply_in(data, Some(variant.as_str())),
        }
    }

    /// The BOM Studio box this edit is typed in, for edits of the same box
    /// in a row to join one undo step (#3715); `None` for every other edit.
    pub fn typed_setting(&self) -> Option<String> {
        match self {
            Self::SetBuildQuantity(_) => Some("build_quantity".to_string()),
            Self::SetOverage(_) => Some("overage".to_string()),
            Self::SetLineOverage { line, .. } => Some(format!("overage:{line}")),
            Self::InVariant { edit, .. } => edit.typed_setting(),
            Self::AddAlternate { .. }
            | Self::RemoveAlternate { .. }
            | Self::MoveAlternate { .. }
            | Self::AddAlternates { .. }
            | Self::MoveList { .. }
            | Self::SetPick { .. }
            | Self::FixCell { .. }
            | Self::FixCells { .. }
            | Self::Steps(_) => None,
        }
    }

    /// The line the edit names, as typed; the first of several.
    pub fn line(&self) -> &str {
        match self {
            Self::AddAlternate { line, .. }
            | Self::RemoveAlternate { line, .. }
            | Self::MoveAlternate { line, .. }
            | Self::SetPick { line, .. }
            | Self::FixCell { line, .. }
            | Self::SetLineOverage { line, .. } => line,
            Self::SetOverage(_) | Self::SetBuildQuantity(_) => "",
            Self::AddAlternates { adds } => adds.first().map_or("", |(line, _)| line),
            Self::MoveList { from, .. } => from,
            Self::FixCells { cells } => cells.first().map_or("", |(line, _)| line),
            Self::Steps(steps) => steps.first().map_or("", ProjectBomCommand::line),
            Self::InVariant { edit, .. } => edit.line(),
        }
    }
}
