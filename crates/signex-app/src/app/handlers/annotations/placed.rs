//! Notes placed on the design's sheets and boards (#2679): read with the
//! notebook scan, kept current from the open documents, and the go-to of a
//! row (open the sheet or board, select the note, centre it).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_notebook::{DesignNote, DesignNoteKind, board_notes, sheet_notes};
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::TARGET;
use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::project_sheets::ProjectSheetSet;
use crate::app::{Message, Signex};
use crate::panels::PanelKind;
use crate::panels::annotations::{PlacedDocument, PlacedKey, PlacedRead};

/// The project's board, captured in `update`: its notes when it is open
/// (unsaved edits included), else read from the file on the worker.
pub(crate) struct BoardInput {
    pub(super) path: PathBuf,
    pub(super) open: Option<Vec<DesignNote>>,
}

/// Read the notes of the sheets in `set` and of `boards`. Blocking: runs on
/// a worker. With `confine` (a headless or agent run) a board file is read
/// only inside that project folder (#3080).
pub(super) fn read_placed(
    set: Option<&ProjectSheetSet>,
    boards: &[BoardInput],
    confine: Option<&crate::app::document_ids::ConfineRoots>,
) -> PlacedRead {
    let mut read = PlacedRead::default();
    if let Some(set) = set {
        let mut paths: Vec<&PathBuf> = set.sheets.keys().collect();
        paths.sort();
        for path in paths {
            let notes = sheet_notes(&set.sheets[path]);
            read.documents
                .push(document(path, DesignNoteKind::Sheet, notes));
        }
    }
    for board in boards {
        let notes = match &board.open {
            Some(notes) => Ok(Some(notes.clone())),
            None => read_board_notes(&board.path, confine),
        };
        match notes {
            Ok(Some(notes)) => {
                read.documents
                    .push(document(&board.path, DesignNoteKind::Board, notes))
            }
            // A board the project names but nobody drew yet.
            Ok(None) => {}
            Err(why) => read.unread.push((file_name(&board.path), why)),
        }
    }
    read
}

/// The notes of the board file at `path`; `None` when there is no file.
fn read_board_notes(
    path: &Path,
    confine: Option<&crate::app::document_ids::ConfineRoots>,
) -> Result<Option<Vec<DesignNote>>, String> {
    // Confined, the opened handle decides (#3443).
    let bytes = match crate::app::document_ids::read_file_in(confine, path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    signex_types::format::SnxPcb::parse(&text)
        .map(|pcb| Some(board_notes(&pcb.board)))
        .map_err(|e| e.to_string())
}

fn document(path: &Path, kind: DesignNoteKind, notes: Vec<DesignNote>) -> PlacedDocument {
    PlacedDocument {
        path: path.to_path_buf(),
        label: file_name(path),
        kind,
        notes,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl Signex {
    /// The project's board as the scan reads it: the open board's notes, or
    /// its file.
    pub(super) fn capture_board_input(&self, board: Option<PathBuf>) -> Vec<BoardInput> {
        let ds = &self.document_state;
        board
            .map(|path| BoardInput {
                open: ds.pcb_board(&path).map(board_notes),
                path,
            })
            .into_iter()
            .collect()
    }

    /// Keep a read of the placed notes and say in Messages which board
    /// could not be read.
    pub(super) fn apply_placed_read(&mut self, read: Arc<PlacedRead>) {
        let read = Arc::try_unwrap(read).unwrap_or_else(|shared| (*shared).clone());
        for (file, why) in &read.unread {
            let line = t!(
                self.ui_state.i18n, ids::ANNOTATIONS_READ_FAILED,
                "file" => file.as_str(), "why" => why.as_str()
            );
            log::warn!(target: TARGET, "{}", line.into_string());
        }
        let state = &mut self.ui_state.annotations;
        state.placed = Arc::new(read.documents);
        // Taken from the open documents again at the next look.
        state.placed_revisions.clear();
        self.take_open_placed_notes();
    }

    /// The revision of `document`'s sheet or board, `None` when it is not
    /// open.
    fn placed_revision(&self, document: &PlacedDocument) -> Option<u64> {
        let ds = &self.document_state;
        match document.kind {
            DesignNoteKind::Sheet => ds.engines.get(&document.path).map(|e| e.revision()),
            DesignNoteKind::Board => ds
                .pcb_board(&document.path)
                .map(|_| ds.pcb_revisions.get(&document.path).copied().unwrap_or(0)),
        }
    }

    /// Take the notes of the open sheets and boards as they are now, when
    /// one changed since the last look. Whether the notes were taken.
    pub(super) fn take_open_placed_notes(&mut self) -> bool {
        let state = &self.ui_state.annotations;
        let now = state
            .placed
            .iter()
            .filter_map(|doc| self.placed_revision(doc).map(|rev| (&doc.path, rev)));
        if now.eq(state
            .placed_revisions
            .iter()
            .map(|(path, rev)| (path, *rev)))
        {
            return false;
        }
        let ds = &self.document_state;
        let mut revisions = Vec::new();
        let documents: Vec<PlacedDocument> = state
            .placed
            .iter()
            .map(|doc| {
                let notes = match doc.kind {
                    DesignNoteKind::Sheet => {
                        ds.engines.get(&doc.path).map(|e| sheet_notes(e.document()))
                    }
                    DesignNoteKind::Board => ds.pcb_board(&doc.path).map(board_notes),
                };
                if let Some(rev) = self.placed_revision(doc) {
                    revisions.push((doc.path.clone(), rev));
                }
                PlacedDocument {
                    notes: notes.unwrap_or_else(|| doc.notes.clone()),
                    ..doc.clone()
                }
            })
            .collect();
        let state = &mut self.ui_state.annotations;
        state.placed = Arc::new(documents);
        state.placed_revisions = revisions;
        true
    }

    /// Runs after every message with the panel's scan current: the open
    /// documents' notes when the panel is shown, and a board note waiting
    /// for its board. Whether the rows must be built again.
    pub(super) fn sync_placed_notes(&mut self) -> bool {
        self.show_pending_board_note();
        let shown = self.is_panel_open(PanelKind::Annotations);
        shown && !self.ui_state.annotations.placed.is_empty() && self.take_open_placed_notes()
    }

    /// Go to a placed note: open its sheet or board, select it and centre
    /// the view on it.
    pub(super) fn go_to_placed_note(&mut self, key: PlacedKey) -> Task<Message> {
        match key.kind {
            DesignNoteKind::Sheet => {
                let item = SelectedItem::new(key.object, SelectedKind::TextNote);
                let open = SheetOpen::plain().then(AfterOpen::Reveal { item: Some(item) });
                self.open_sheet(key.document, open)
            }
            DesignNoteKind::Board => self.go_to_board_note(key),
        }
    }

    /// A board note: shown now on an open board, else once the board opened.
    fn go_to_board_note(&mut self, key: PlacedKey) -> Task<Message> {
        if self.document_state.has_pcb_tab(&key.document) {
            self.activate_tab_for_path(&key.document);
            self.show_board_note(&key);
            return Task::none();
        }
        let task = match self.open_path_reported(key.document.clone()) {
            Ok(task) => task,
            // The open said why in Messages.
            Err(_) => return Task::none(),
        };
        self.ui_state.annotations.pending_board_note = Some(key);
        task
    }

    /// The waiting board note, once its board is the one in view; dropped
    /// when its board is no longer being opened (the open failed).
    fn show_pending_board_note(&mut self) {
        let Some(key) = self.ui_state.annotations.pending_board_note.clone() else {
            return;
        };
        let in_view = self.active_tab_path().as_deref() == Some(key.document.as_path())
            && self.active_pcb().is_some();
        if in_view {
            self.ui_state.annotations.pending_board_note = None;
            self.show_board_note(&key);
        } else if !self.document_state.pending_opens.contains(&key.document) {
            self.ui_state.annotations.pending_board_note = None;
        }
    }

    /// Select the note `key` on the board in view and centre the view on it;
    /// a note no longer on the board, or on a hidden layer, is said in
    /// Messages.
    fn show_board_note(&mut self, key: &PlacedKey) {
        let i18n = Arc::clone(&self.ui_state.i18n);
        let file = file_name(&key.document);
        let at = self
            .active_pcb()
            .and_then(|board| board.texts.iter().find(|text| text.uuid == key.object))
            .map(|text| text.position);
        let Some(at) = at else {
            let line = t!(i18n, ids::ANNOTATIONS_PLACED_GONE, "file" => file.as_str());
            crate::diagnostics::log_info(line.into_string());
            return;
        };
        let items = [pcb_geom::ItemRef::Text(key.object)];
        let done =
            self.with_pcb_selection(|selection, board| selection.select_items(board, &items));
        if let Some(done) = done {
            if done.hidden > 0 {
                let line = t!(i18n, ids::ANNOTATIONS_PLACED_HIDDEN, "file" => file.as_str());
                crate::diagnostics::log_info(line.into_string());
            }
            if done.changed {
                self.refresh_pcb_highlight();
            }
        }
        let canvas = &mut self.interaction_state.pcb_canvas;
        // A queued fit would land afterwards and undo the centring.
        canvas.pending_fit.set(None);
        canvas.center_on_world(at.x as f32, at.y as f32);
        canvas.clear_bg_cache();
        canvas.clear_content_cache();
    }
}
