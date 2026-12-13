//! The core writes of an older step taken back (#3895) and of a document put
//! back to a revision (#3894): each lands as one new undo step, so the person
//! can undo it. The rules are in `docs/AGENT_EDITS.md`, "Reverting an older
//! step" and "Restoring revisions".

use std::path::PathBuf;

use signex_engine::{Command, UndoGroupId};
use signex_types::schematic::SchematicSheet;

use super::DocumentState;
use crate::app::core::origin::Origin;

/// `path`'s file name, as a refusal names a sheet.
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

impl DocumentState {
    /// Open a transaction on each sheet and install its replacement in it,
    /// for the caller to commit under one group. All or none: a sheet that
    /// is not loaded, read-only or refuses the sheet rolls back every one
    /// begun before it.
    pub(crate) fn stage_sheet_replacements(
        &mut self,
        sheets: Vec<(PathBuf, SchematicSheet)>,
    ) -> Result<(), String> {
        let mut begun: Vec<PathBuf> = Vec::new();
        let mut failure: Option<String> = None;
        for (path, sheet) in sheets {
            let Some(engine) = self.engines.get_mut(&path) else {
                failure = Some(format!("{} is not loaded", file_name(&path)));
                break;
            };
            if let Err(error) = engine.begin_transaction() {
                failure = Some(format!("{}: {error}", file_name(&path)));
                break;
            }
            begun.push(path.clone());
            let document = Box::new(sheet);
            if let Err(error) = engine.execute(Command::ReplaceDocument { document }) {
                failure = Some(format!("{}: {error}", file_name(&path)));
                break;
            }
        }
        let Some(why) = failure else {
            return Ok(());
        };
        for path in &begun {
            if let Some(engine) = self.engines.get_mut(path) {
                engine.rollback_transaction();
            }
        }
        Err(why)
    }

    /// Record `group` as an agent's step labelled `label`, made under
    /// `origin`: `revert` can take it back, and Messages names it.
    pub(crate) fn record_agent_step(&mut self, group: UndoGroupId, label: String, origin: &Origin) {
        self.agent_edits.record_step(group, label, origin);
    }
}
