//! What the shell does for the schematic layout commands (#3666), which the
//! core plans (`state/commands/modules.rs`, `state/commands/layout_rules.rs`)
//! and reads (`state/queries/project_reads.rs`): it stores a module edit
//! (`modules`), runs the edits of the GUI surfaces on the same plans
//! (`ui_edits`) and hands over the names of the net index it holds (`names`).
//! Shapes: `docs/CLI.md`, "Schematic layout rules and modules".

mod modules;
mod names;
mod ui_edits;

pub(crate) use names::indexed_names;
