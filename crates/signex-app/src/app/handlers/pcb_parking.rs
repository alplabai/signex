//! A dirty PCB tab that closes parks its board engine, history included;
//! reopening the file restores it (#2149). The board store is `state/pcb_board.rs`.

use std::path::PathBuf;

use crate::app::Signex;

impl Signex {
    /// The PCB tab at `idx` is closing. A close the user asked for keeps a
    /// dirty board parked, so quit, Close Project and Save All still see it;
    /// a discard, a clean board or one a failed History restore dropped
    /// leaves nothing to keep, and its marker goes with the tab.
    pub(crate) fn park_or_drop_closing_pcb(&mut self, idx: usize, park_dirty: bool) {
        park_or_drop_closing_pcb(self, idx, park_dirty)
    }

    /// Reopen `path` from the board parked when its dirty tab closed. The
    /// tab keeps the dirty mark and the board revision, so a save of the
    /// parked board still in flight completes against it. `false` when no
    /// board is parked for `path`.
    pub(crate) fn attach_parked_pcb_tab(&mut self, path: PathBuf, title: String) -> bool {
        attach_parked_pcb_tab(self, path, title)
    }

    /// [`Self::attach_parked_pcb_tab`] behind the person's tab, for an open
    /// started behind it (#3044): the tab is added, the active one stays.
    pub(crate) fn attach_parked_pcb_tab_behind(&mut self, path: PathBuf, title: String) -> bool {
        attach_parked_pcb_tab_behind(self, path, title)
    }

    fn attach_parked_pcb(&mut self, path: PathBuf, title: String, front: bool) -> bool {
        attach_parked_pcb(self, path, title, front)
    }
}

fn park_or_drop_closing_pcb(app: &mut Signex, idx: usize, park_dirty: bool) {
    let Some(tab) = app.document_state.tabs.get(idx) else {
        return;
    };
    let path = tab.path.clone();
    // Its sketch mode ends with the tab (#2234). A close the user asked
    // for applied the sketch already (`close_tab`); a discard drops it.
    app.end_board_sketch_of(&path);
    app.end_board_3d_of(&path);
    app.end_only_unrouted_of(&path);
    let keep = park_dirty && app.document_state.is_document_dirty(&path);
    // The board leaves the store with its tab: parked, or dropped here.
    let engine = app.document_state.take_tab_board_engine(idx);
    if keep && let Some(engine) = engine {
        app.document_state.park_pcb_board(path, engine);
        return;
    }
    app.document_state.mark_document_clean(&path);
}

fn attach_parked_pcb_tab(app: &mut Signex, path: PathBuf, title: String) -> bool {
    app.attach_parked_pcb(path, title, true)
}

fn attach_parked_pcb_tab_behind(app: &mut Signex, path: PathBuf, title: String) -> bool {
    app.attach_parked_pcb(path, title, false)
}

fn attach_parked_pcb(app: &mut Signex, path: PathBuf, title: String, front: bool) -> bool {
    let Some(engine) = app.document_state.take_parked_pcb_board(&path) else {
        return false;
    };
    if front {
        app.park_active_schematic_session();
    }
    let project_id = app.document_state.project_for_path(&path).map(|p| p.id);
    let pushed = app
        .document_state
        .push_pcb_tab(title, path.clone(), project_id, engine);
    let tab = match pushed {
        Ok(()) => app.document_state.tabs.len() - 1,
        // A board is already open at `path` (no path reaches it, #2971):
        // the parked board, which may hold unsaved edits, stays parked
        // and the open tab is shown instead of a second one aliasing it.
        Err(engine) => {
            app.document_state.park_pcb_board(path.clone(), *engine);
            let open =
                app.document_state.tabs.iter().position(|tab| {
                    matches!(tab.kind, crate::app::TabKind::Pcb) && tab.path == path
                });
            let Some(open) = open else {
                return true;
            };
            open
        }
    };
    if front {
        app.document_state.active_tab = tab;
        app.follow_active_tab_project();
        app.apply_loaded_pcb_document(true, true);
    }
    true
}
