//! Update PCB's half of the classes the schematic's Net Blanket and Net
//! Parameters directives give (exit criterion 3): Execute puts each class,
//! its nets and its rules into the board's net classes, the project's
//! net-class table, as one step of that table's history. Which classes and
//! how they merge is domain logic in
//! `signex_engine::net_class_table::schematic_class_edit`;
//! `docs/SCHEMATIC_DIRECTIVES.md`, "Update PCB classes".

use std::path::Path;

use signex_engine::{NetClassCommand, schematic_class_edit};

use super::DesignSnapshot;

impl crate::app::Signex {
    /// The edit Execute makes to `board`'s net classes for `snapshot`;
    /// `None` when they already say it all or the board is in no project.
    pub(crate) fn update_pcb_class_edit(
        &self,
        board: &Path,
        snapshot: &DesignSnapshot,
    ) -> Option<NetClassCommand> {
        update_pcb_class_edit(self, board, snapshot)
    }

    /// Execute's class half: that edit as one step of the table's history.
    /// Nothing to change writes nothing.
    pub(crate) fn apply_update_pcb_classes(
        &mut self,
        board: &Path,
        snapshot: &DesignSnapshot,
    ) -> Result<(), String> {
        apply_update_pcb_classes(self, board, snapshot)
    }

    /// Would the class half land? The edit is run on a copy of the table,
    /// so a refusal is known before anything else is stored (#3749).
    pub(crate) fn check_update_pcb_classes(
        &self,
        board: &Path,
        snapshot: &DesignSnapshot,
    ) -> Result<(), String> {
        check_update_pcb_classes(self, board, snapshot)
    }

    /// How many net classes Execute adds or changes for the open dialog;
    /// zero before the list is read.
    pub(crate) fn update_pcb_class_count(&self, state: &super::UpdatePcbCore) -> usize {
        update_pcb_class_count(self, state)
    }

    /// The net classes Execute adds or changes for the open dialog, in
    /// edit order: the `net_classes` of a run from operands' answer.
    pub(crate) fn update_pcb_class_names(&self, state: &super::UpdatePcbCore) -> Vec<String> {
        update_pcb_class_names(self, state)
    }
}

fn update_pcb_class_edit(
    app: &crate::app::Signex,
    board: &Path,
    snapshot: &DesignSnapshot,
) -> Option<NetClassCommand> {
    let project = app.document_state.board_project(board, None)?;
    schematic_class_edit(
        &project.data.net_classes,
        &snapshot.schematic_classes,
        &project.data.schematic_design.diff_pair_classes,
    )
}

fn apply_update_pcb_classes(
    app: &mut crate::app::Signex,
    board: &Path,
    snapshot: &DesignSnapshot,
) -> Result<(), String> {
    match app.update_pcb_class_edit(board, snapshot) {
        Some(edit) => app.edit_board_net_classes(board, edit).map(|_| ()),
        None => Ok(()),
    }
}

fn check_update_pcb_classes(
    app: &crate::app::Signex,
    board: &Path,
    snapshot: &DesignSnapshot,
) -> Result<(), String> {
    let Some(edit) = app.update_pcb_class_edit(board, snapshot) else {
        return Ok(());
    };
    let project = app
        .document_state
        .board_project(board, None)
        .ok_or("the board's project is not open")?;
    let mut table = project.data.net_classes.clone();
    signex_engine::apply_net_class_command(&mut table, edit).map_err(|e| e.to_string())
}

fn update_pcb_class_count(app: &crate::app::Signex, state: &super::UpdatePcbCore) -> usize {
    app.update_pcb_class_names(state).len()
}

fn update_pcb_class_names(app: &crate::app::Signex, state: &super::UpdatePcbCore) -> Vec<String> {
    let (Some(snapshot), Some(board)) = (state.snapshot.as_deref(), state.board.as_deref()) else {
        return Vec::new();
    };
    app.update_pcb_class_edit(board, snapshot)
        .map_or_else(Vec::new, |edit| classes_in(&edit))
}

/// The classes `edit` adds or changes, each once, in edit order: the count
/// the dialog's summary line and its Execute count show.
pub(crate) fn classes_in(edit: &NetClassCommand) -> Vec<String> {
    fn walk<'c>(command: &'c NetClassCommand, names: &mut Vec<&'c str>) {
        let name = match command {
            NetClassCommand::Batch { commands } => {
                for command in commands {
                    walk(command, names);
                }
                return;
            }
            NetClassCommand::Add { class } => class.name.as_str(),
            NetClassCommand::AssignNet {
                class: Some(name), ..
            }
            | NetClassCommand::SetBoardRules { name, .. } => name.as_str(),
            _ => return,
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let mut names: Vec<&str> = Vec::new();
    walk(edit, &mut names);
    names.into_iter().map(str::to_string).collect()
}
