//! The Snippets panel in the app (#3141, mockup row 212): the snippets
//! `list_snippets` lists (the project in view's and the user library's),
//! each read off the update thread for its card's counts and thumbnail, the
//! search, and a card dragged onto a sheet (or double-clicked onto the
//! cursor) placed as `place_snippet` places it. The view is
//! `panels/snippets/`; rules: `docs/SNIPPETS_AND_TEMPLATES.md`, "The
//! Snippets panel". The Active Bar's Reuse Block picker (#3512) reads the
//! same listing (`reuse_block.rs`).

mod drag;
mod listing;
mod reuse_block;
mod view_model;

#[cfg(test)]
mod reuse_block_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_types::reuse::ReuseScope;

pub(crate) use listing::read_listing;
pub use listing::{ListedSnippet, SnippetListing};
pub use reuse_block::{ReuseBlockMsg, ReuseBlockPicker};
pub use view_model::{SnippetCard, SnippetGroup, SnippetsStatus, SnippetsView};

use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::panels::{PanelKind, PanelMsg};

/// What happened in the Snippets panel, or to its listing.
#[derive(Debug, Clone)]
pub enum SnippetsMsg {
    /// The snippet folders were read; `generation` names the request.
    Listed {
        generation: u64,
        listing: Arc<SnippetListing>,
    },
    QueryChanged(String),
    /// A group heading was pressed: it folds, or unfolds.
    GroupToggled(ReuseScope),
    /// The title bar's Collapse all was pressed: every group folds.
    AllGroupsCollapsed,
    /// The pointer went down on a card: a drag onto a sheet is armed.
    CardPressed(PathBuf),
    /// A card was double-clicked: its snippet goes onto the cursor.
    CardDoubleClicked(PathBuf),
    CardEntered(PathBuf),
    CardExited(PathBuf),
}

/// A pressed card: it becomes a drag once the pointer moves past the
/// threshold from `start`.
#[derive(Debug, Clone, PartialEq)]
pub struct SnippetDrag {
    pub file: PathBuf,
    pub start: (f32, f32),
    pub started: bool,
    /// The undocked window the press happened in (`None`: the main window).
    /// A drag places only in the main window.
    pub window: Option<iced::window::Id>,
    /// The pointer reached the sheet and the snippet's read started; its
    /// ghost follows the cursor once read.
    pub armed: bool,
}

/// The panel's state in the Model.
#[derive(Debug, Clone, Default)]
pub struct SnippetsPanelState {
    /// Whether the panel was shown at the last sync.
    pub shown: bool,
    /// The folders the last listing read, with their scopes.
    pub roots: Vec<(ReuseScope, PathBuf)>,
    pub generation: u64,
    /// The last listing; `None` while the first one is read.
    pub listing: Option<Arc<SnippetListing>>,
    pub query: String,
    pub folded: BTreeSet<ReuseScope>,
    pub hovered: Option<PathBuf>,
    pub drag: Option<SnippetDrag>,
    /// A card dropped on the sheet before its read landed: the placement
    /// epoch of that read and the world point (mm) to place at.
    pub pending_drop: Option<(u64, (f64, f64))>,
    /// The Active Bar's Reuse Block picker, while it is open (#3512).
    pub picker: Option<ReuseBlockPicker>,
    /// The placement epoch of the reuse block read in flight: when it lands
    /// on the cursor, its session numbers Keep unless taken.
    pub reuse_block_read: Option<u64>,
}

fn msg(msg: SnippetsMsg) -> Message {
    Message::Dock(DockMessage::Panel(PanelMsg::Snippets(msg)))
}

impl Signex {
    /// Keep the listing current: read when the panel or the Reuse Block
    /// picker is shown and when the folders in view change (another project
    /// in view). Runs after every message.
    pub(crate) fn sync_snippets_panel(&mut self) -> Task<Message> {
        self.close_reuse_block_picker_off_its_sheet();
        let picking = self.ui_state.snippets.picker.is_some();
        if !picking && !self.is_panel_open(PanelKind::Snippets) {
            self.ui_state.snippets.shown = false;
            return Task::none();
        }
        let newly_shown = !std::mem::replace(&mut self.ui_state.snippets.shown, true);
        let roots = self.reuse_roots_in_view();
        if newly_shown || roots != self.ui_state.snippets.roots {
            return self.start_snippets_listing(roots);
        }
        Task::none()
    }

    /// A snippet was saved: the shown panel lists it.
    pub(crate) fn relist_snippets_after_save(&mut self) -> Task<Message> {
        if !self.ui_state.snippets.shown {
            return Task::none();
        }
        let roots = self.reuse_roots_in_view();
        self.start_snippets_listing(roots)
    }

    /// Read `roots` on a worker. The last list stays shown meanwhile unless
    /// the folders changed.
    fn start_snippets_listing(&mut self, roots: Vec<(ReuseScope, PathBuf)>) -> Task<Message> {
        let state = &mut self.ui_state.snippets;
        if state.roots != roots {
            state.listing = None;
        }
        state.roots = roots.clone();
        state.generation += 1;
        let generation = state.generation;
        self.refresh_snippets_view();
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || read_listing(&roots))
                    .await
                    .unwrap_or_else(|error| SnippetListing {
                        unreadable: vec![format!("the listing did not finish: {error}")],
                        ..SnippetListing::default()
                    })
            },
            move |listing| {
                msg(SnippetsMsg::Listed {
                    generation,
                    listing: Arc::new(listing),
                })
            },
        )
    }

    /// A Snippets panel event.
    pub(crate) fn handle_snippets_message(&mut self, message: SnippetsMsg) -> Task<Message> {
        let state = &mut self.ui_state.snippets;
        let task = match message {
            SnippetsMsg::Listed {
                generation,
                listing,
            } => {
                if generation != state.generation {
                    return Task::none();
                }
                for why in &listing.unreadable {
                    crate::diagnostics::log_warning(format!("Snippets: {why}"));
                }
                state.listing = Some(listing);
                Task::none()
            }
            SnippetsMsg::QueryChanged(query) => {
                state.query = query;
                Task::none()
            }
            SnippetsMsg::GroupToggled(scope) => {
                if !state.folded.remove(&scope) {
                    state.folded.insert(scope);
                }
                Task::none()
            }
            SnippetsMsg::AllGroupsCollapsed => {
                state
                    .folded
                    .extend([ReuseScope::Project, ReuseScope::Library]);
                Task::none()
            }
            SnippetsMsg::CardEntered(file) => {
                state.hovered = Some(file);
                Task::none()
            }
            SnippetsMsg::CardExited(file) => {
                if state.hovered.as_ref() == Some(&file) {
                    state.hovered = None;
                }
                Task::none()
            }
            SnippetsMsg::CardPressed(file) => {
                self.snippet_card_pressed(file);
                Task::none()
            }
            SnippetsMsg::CardDoubleClicked(file) => self.snippet_card_double_clicked(file),
        };
        self.refresh_snippets_view();
        task
    }

    /// Rebuild the views the panel and the Reuse Block picker draw from the
    /// state.
    pub(crate) fn refresh_snippets_view(&mut self) {
        let state = &self.ui_state.snippets;
        let view = view_model::build(state);
        let picker_view = (state.picker.as_ref())
            .map(|picker| Arc::new(view_model::build_for_picker(state, &picker.query)));
        self.document_view.panel_ctx.snippets = Arc::new(view);
        if let (Some(picker), Some(view)) = (self.ui_state.snippets.picker.as_mut(), picker_view) {
            picker.view = view;
        }
    }
}
