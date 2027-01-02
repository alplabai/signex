//! A run on a copy of one sheet, for an edit preview (`preview_edits`): a
//! [`CopyRun`] exists only while the copy stands in the sheet's place among
//! the engines, and holds the real one until `finish_copy_run` puts it back;
//! a run that panics does not. See `docs/AGENT_EDITS.md`, "Previews".

use std::path::{Path, PathBuf};

use signex_engine::Engine;

use super::DocumentState;
use super::commands::CommandPlan;

/// Why an edit that would change more than the copy is refused, as the list
/// says it of an edit that brought a sheet in.
pub(crate) const WRITES_ANOTHER_SHEET: &str = "an edit writes a sheet the call did not name";

/// The sheet whose engine is a copy now, and its real engine. It is no right
/// to change a document: what runs on it is thrown away.
#[must_use = "`finish_copy_run` puts the real sheet back"]
pub(crate) struct CopyRun {
    sheet: PathBuf,
    real: Engine,
}

impl CopyRun {
    /// Whether `plan` may run on the copy: an edit of its own sheet. A plan
    /// for another sheet, a board or a project would change the real one.
    pub(crate) fn takes(&self, plan: &CommandPlan) -> bool {
        match plan {
            CommandPlan::Sheet(plan) | CommandPlan::SheetSaidAs { plan, .. } => {
                plan.sheet == self.sheet
            }
            _ => false,
        }
    }
}

impl DocumentState {
    /// Put a copy of the sheet at `sheet`, without its history, in its place.
    pub(crate) fn start_copy_run(&mut self, sheet: &Path) -> Result<CopyRun, String> {
        let Some(engine) = self.engines.get_mut(sheet) else {
            return Err(format!("{} is not loaded", sheet.display()));
        };
        let copy = Engine::new_with_path(
            engine.document().clone(),
            engine.path().map(Path::to_path_buf),
        )
        .map_err(|error| error.to_string())?;
        let real = std::mem::replace(engine, copy);
        Ok(CopyRun {
            sheet: sheet.to_path_buf(),
            real,
        })
    }

    /// Put the real sheet of `run` back; the copy as the run left it, or
    /// `None` when the run lost it.
    pub(crate) fn finish_copy_run(&mut self, run: CopyRun) -> Option<Engine> {
        self.engines.insert(run.sheet, run.real)
    }
}

#[cfg(test)]
#[path = "copy_run_tests.rs"]
mod tests;
