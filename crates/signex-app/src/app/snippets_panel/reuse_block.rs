//! The Active Bar's Reuse Block tool (#3512, mockup row 229). A reuse block
//! is a snippet (Caner, 2026-12-03): one storage, the snippets folders, and
//! no block format. Arming the tool opens a picker over the Snippets panel's
//! listing; the picked snippet goes onto the cursor as a Snippets card's
//! double click puts it there (`read_snippet_for_cursor`), numbered Keep
//! unless taken whatever the paste preference (Caner, 2026-12-04) against
//! the designators of every project sheet (#3552), and a click places it as
//! one undo step. Its net labels keep
//! their names, so they join the sheet's nets of the same name. Rules:
//! `docs/SNIPPETS_AND_TEMPLATES.md`, "The Reuse Block tool".

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};

use super::SnippetsView;
use crate::app::{EditMsg, Message, PlacementExtrasMsg, Signex};
use crate::paste_prefs::PasteDesignators;

/// The name the Messages panel gives the tool when it refuses a sheet.
const WHAT: &str = "Reuse Block";

/// The picker the tool opens, while it is open.
#[derive(Debug, Clone, Default)]
pub struct ReuseBlockPicker {
    /// The sheet the block goes onto: the active sheet when the tool was
    /// armed. The picker closes when another sheet becomes active.
    pub target: PathBuf,
    pub query: String,
    /// The card picked with a click; Place puts its snippet on the cursor.
    pub selected: Option<PathBuf>,
    /// What the picker draws, built in `update` from the listing.
    pub view: Arc<SnippetsView>,
}

/// What happened in the Reuse Block picker.
#[derive(Debug, Clone)]
pub enum ReuseBlockMsg {
    QueryChanged(String),
    /// A card was clicked: it is the one Place places.
    CardPicked(PathBuf),
    /// A card was double-clicked: its snippet goes onto the cursor.
    CardDoubleClicked(PathBuf),
    PlacePressed,
    /// Cancel, Close, the close button, Esc or a click outside.
    Cancelled,
}

impl From<ReuseBlockMsg> for Message {
    fn from(msg: ReuseBlockMsg) -> Self {
        Message::Edit(EditMsg::Extras(PlacementExtrasMsg::ReuseBlock(msg)))
    }
}

impl Signex {
    /// The tool was armed: open the picker for the active sheet and read the
    /// snippet folders when they are not read yet. A sheet that takes no
    /// edit, or an undocked window, opens nothing and says why.
    pub(crate) fn open_reuse_block_picker(&mut self) -> Task<Message> {
        if self.interaction_state.acting_window.is_some() {
            let line = t!(self.ui_state.i18n, ids::PANELS_REUSE_BLOCK_MAIN_WINDOW_ONLY);
            crate::diagnostics::log_info(line.into_string());
            return Task::none();
        }
        let Some(target) = self.fragment_target(WHAT) else {
            return Task::none();
        };
        // A session already on the cursor (a part, a paste) is not this tool's.
        self.cancel_placement_session();
        self.ui_state.snippets.picker = Some(ReuseBlockPicker {
            target,
            ..ReuseBlockPicker::default()
        });
        self.refresh_snippets_view();
        self.sync_snippets_panel()
    }

    /// A picker event.
    pub(crate) fn handle_reuse_block_message(&mut self, message: ReuseBlockMsg) -> Task<Message> {
        let Some(picker) = self.ui_state.snippets.picker.as_mut() else {
            return Task::none();
        };
        let task = match message {
            ReuseBlockMsg::QueryChanged(query) => {
                picker.query = query;
                Task::none()
            }
            ReuseBlockMsg::CardPicked(file) => {
                picker.selected = Some(file);
                Task::none()
            }
            ReuseBlockMsg::CardDoubleClicked(file) => self.place_snippet_block(file),
            ReuseBlockMsg::PlacePressed => match picker.selected.clone() {
                Some(file) => self.place_snippet_block(file),
                None => Task::none(),
            },
            ReuseBlockMsg::Cancelled => {
                self.ui_state.snippets.picker = None;
                Task::none()
            }
        };
        self.refresh_snippets_view();
        task
    }

    /// The picker closes and the snippet at `file` is read onto the cursor
    /// of the sheet in view: the Snippets panel's own path, so the next
    /// click places it as one undo step and Esc drops it.
    fn place_snippet_block(&mut self, file: PathBuf) -> Task<Message> {
        self.ui_state.snippets.picker = None;
        // Marked before the read starts, so it also reads the designators
        // of every project sheet for Keep unless taken (#3552).
        self.ui_state.snippets.reuse_block_read = Some(self.interaction_state.placement_epoch);
        let Some((epoch, task)) = self.read_snippet_for_cursor(file) else {
            self.ui_state.snippets.reuse_block_read = None;
            return Task::none();
        };
        // A read refused at once is over and took its mark back.
        if self.ui_state.snippets.reuse_block_read.is_some() {
            self.ui_state.snippets.reuse_block_read = Some(epoch);
        }
        task
    }

    /// A design block read for `epoch` landed; `armed` when it was put on
    /// the cursor. When it is the reuse block's read, its session numbers
    /// Keep unless taken whatever the Designators on paste preference says
    /// (Caner, 2026-12-04), so placing it again never repeats a designator.
    /// A plain paste or a Snippets card keeps the preference, also one
    /// armed while a reuse block read that then went stale was running.
    pub(crate) fn number_reuse_block(&mut self, epoch: u64, armed: bool) {
        if self.ui_state.snippets.reuse_block_read != Some(epoch) {
            return;
        }
        self.ui_state.snippets.reuse_block_read = None;
        if !armed || self.interaction_state.placement_epoch != epoch + 1 {
            return;
        }
        let Some(session) = self.interaction_state.placement.as_mut() else {
            return;
        };
        session.designators = Some(PasteDesignators::KeepIfFree);
        self.refresh_paste_ghost();
    }

    /// The picker goes with its sheet: a tab switch or a closed sheet closes it.
    pub(super) fn close_reuse_block_picker_off_its_sheet(&mut self) {
        let active = self.sheet_in_view();
        let off = (self.ui_state.snippets.picker.as_ref())
            .is_some_and(|picker| active != Some(picker.target.as_path()));
        if off {
            self.ui_state.snippets.picker = None;
        }
    }
}
