//! The cascade of a primitive save into the other open libraries (#2004).
//!
//! A row binds a primitive by `(library_id, uuid)`, so a row of library B can
//! use a footprint, symbol or SPICE model (#3271) that lives in library A. The save in A scans only
//! A's rows; this scans every other open library for rows that bind the saved
//! primitive, each under its own workflow mode: a released row of a Team
//! library stays at its old pin, exactly as in the primitive's own library.

use super::{
    AdapterCascade, CascadeOutcome, Level, SavedKind, SavedPrimitive, cascade_in_adapter, cut,
    log_lines, saves_in,
};
use crate::app::Signex;
use crate::library::writes::{CascadedElsewhere, OwnRevisions, Turn};
use signex_commands::admission::Subject;
use signex_library::{LibraryAdapter, LibraryError, PrimitiveSave, SimModel};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// An other open library as the update thread leaves it to the cascade.
pub(in crate::app::dispatch::library) struct CascadeTarget {
    /// Its `.snxlib` file.
    pub root: PathBuf,
    /// Its place in its write order, or why the subject that asked for the
    /// save may not write it.
    pub turn: Result<Turn, String>,
}

impl CascadeTarget {
    /// This library for the cascade; `wait` takes its place in its write
    /// order.
    pub fn library<'a>(&'a self, wait: &'a dyn Fn(&Turn) -> bool) -> OtherLibrary<'a> {
        let turn = self.turn.as_ref().ok();
        OtherLibrary {
            root: &self.root,
            own: turn.map(Turn::own_revisions),
            refused: self.turn.as_ref().err().map(String::as_str),
            ready: Box::new(move || turn.is_some_and(wait)),
        }
    }
}

impl Signex {
    /// Every open, writable library except those at `except`, for a cascade
    /// into their rows (#2004): each is admitted for `asked_by` on its own
    /// and claimed until the cascade is done with it.
    pub(in crate::app::dispatch::library) fn cascade_targets(
        &mut self,
        except: &[&Path],
        asked_by: &Subject,
    ) -> Vec<CascadeTarget> {
        cascade_targets(self, except, asked_by)
    }
}

fn cascade_targets(app: &mut Signex, except: &[&Path], asked_by: &Subject) -> Vec<CascadeTarget> {
    let roots: Vec<PathBuf> = (app.library.open_libraries.iter())
        .map(|lib| lib.root.clone())
        .filter(|root| !except.contains(&root.as_path()) && !app.library.is_read_only(root))
        .collect();
    let mut targets = Vec::with_capacity(roots.len());
    for root in roots {
        let turn = match app.admit_library_write(&root, asked_by.clone()) {
            Ok(permit) => Ok(app.library.writes.library_write_turn(&root, permit)),
            Err(error) => Err(format!("{error:#}")),
        };
        targets.push(CascadeTarget { root, turn });
    }
    targets
}

/// An open library other than the one the primitive was saved in.
pub(in crate::app::dispatch::library) struct OtherLibrary<'a> {
    /// Its `.snxlib` file.
    pub root: &'a Path,
    /// The ledger of this app's writes to it, when the save holds a place in
    /// its write order.
    pub own: Option<&'a OwnRevisions>,
    /// Why the library may not be written: it is left alone, and the cascade
    /// is owed when it holds a row to move.
    pub refused: Option<&'a str>,
    /// Waits for that place; `false` when it did not come in time: nothing
    /// is then written to the library and the cascade is owed. Called only
    /// when the cascade is about to write.
    pub ready: Box<dyn Fn() -> bool + 'a>,
}

/// The same cascade for a SPICE model a Component Preview's Save stored in
/// library `model_library` (#3271): the rows of `others` bound to `model`
/// move to its saved version, as after a symbol or footprint save. The
/// model's own library has moved its rows in `save_sim`. Returns the rows
/// moved, per library, for the refresh of their caches and editors, and
/// whether a library it skipped still owes its rows, as a symbol save's
/// cascade reports it (#2004).
pub(in crate::app::dispatch::library) fn cascade_saved_model(
    model_library: Uuid,
    model: &SimModel,
    others: &[OtherLibrary<'_>],
) -> CascadedElsewhere {
    let saved = [SavedPrimitive {
        uuid: model.uuid,
        name: model.name.clone(),
        version: model.version.clone(),
    }];
    let mut outcome = CascadeOutcome::default();
    let lines = cascade_into(
        model_library,
        SavedKind::Sim,
        &saved,
        others,
        (model.name.as_str(), Some(model.version.as_str())),
        &mut outcome,
    );
    log_lines(lines);
    CascadedElsewhere {
        ran: true,
        moved: outcome.bumped_elsewhere,
        owed: !outcome.owed.is_empty(),
    }
}

fn library_name(root: &Path) -> String {
    root.file_stem().map_or_else(
        || root.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Whether the library at `root`, which may not be written, holds a row the
/// cascade would move. Read only; unknown counts as yes, unless the library
/// cannot be opened for good.
fn holds_rows_to_move(root: &Path, primitive_library: Uuid, saves: &[PrimitiveSave]) -> bool {
    let holds = || -> Result<bool, LibraryError> {
        let adapter = crate::library::read_open::open_local_to_read(root)?;
        Ok(adapter.manifest().library.library_id != primitive_library
            && signex_library::cascade_would_move_rows(&adapter, saves)?)
    };
    holds().unwrap_or_else(|e| !signex_library::retry_cannot_fix(&e))
}

/// Move the rows of every `others` library that bind a saved primitive of
/// library `primitive_library`. Rows moved are added to `outcome`; a library
/// a retry can still bring up to date makes the whole cascade owed, and so
/// does one that fails to open for a reason a retry can clear. One that
/// cannot be opened for good is reported but not owed: an unrelated broken
/// mount must not keep the editor unsaved.
pub(super) fn cascade_into(
    primitive_library: Uuid,
    kind: SavedKind,
    saved: &[SavedPrimitive],
    others: &[OtherLibrary<'_>],
    (label, version): (&str, Option<&str>),
    outcome: &mut CascadeOutcome,
) -> Vec<(Level, String)> {
    let mut lines = Vec::new();
    let saves = saves_in(kind, primitive_library, saved);
    for other in others {
        let name = library_name(other.root);
        if let Some(reason) = other.refused {
            if holds_rows_to_move(other.root, primitive_library, &saves) {
                outcome.owed = saved.iter().map(|p| p.uuid).collect();
                lines.push((
                    Level::Warn,
                    cut(format!(
                        "Save again once library {name} can be written; its rows that use {label} were not updated ({reason})"
                    )),
                ));
            }
            continue;
        }
        if !(other.ready)() {
            outcome.owed = saved.iter().map(|p| p.uuid).collect();
            lines.push((
                Level::Warn,
                cut(format!(
                    "Save again once library {name} is idle; rows of it that use {label} were not updated"
                )),
            ));
            continue;
        }
        let adapter = match crate::library::read_open::open_local(other.root) {
            Ok(adapter) => adapter,
            Err(e) => {
                // The same decision the saved library's own open makes: a
                // failure a retry can clear is owed, a permanent one dropped.
                let text = if signex_library::retry_cannot_fix(&e) {
                    format!(
                        "Library {name} could not be opened ({e}); its rows that use {label} were not checked"
                    )
                } else {
                    outcome.owed = saved.iter().map(|p| p.uuid).collect();
                    format!(
                        "Library {name} could not be opened ({e}); save again to update its rows that use {label}"
                    )
                };
                lines.push((Level::Warn, cut(text)));
                continue;
            }
        };
        if adapter.manifest().library.library_id == primitive_library {
            continue;
        }
        let AdapterCascade {
            bumped,
            owed,
            lines: step,
        } = cascade_in_adapter(
            &adapter,
            &saves,
            other.own,
            &format!("{label} in {name}"),
            version,
        );
        crate::library::held_back::report_held_back(&name, &adapter as &dyn LibraryAdapter);
        if !bumped.is_empty() {
            outcome
                .bumped_elsewhere
                .push((other.root.to_path_buf(), bumped));
        }
        if owed {
            outcome.owed = saved.iter().map(|p| p.uuid).collect();
        }
        lines.extend(step);
    }
    lines
}
