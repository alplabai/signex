//! The extension API: how a binary built on `signex-app` adds to the
//! application (#2495).
//!
//! Extensions are trusted Rust code linked at build time. A binary hands its
//! extensions to [`crate::launch::run`] instead of running the Community
//! `main`; the Community binary hands none. Each one registers its additions
//! once, through [`ExtensionPoints`], and then receives only the
//! `Message::Extension` messages addressed to it. The whole contract,
//! versioning included, is in `docs/EXTENSION_API.md`.

mod context;
mod context_read;
mod dispatch;
mod documents;
mod escape;
mod file_drop;
pub(crate) use file_drop::extension_file_drop;
mod graphite;
mod host;
mod id;
mod lease;
mod legends;
mod localize;
mod message;
mod overlays;
pub mod points;
mod prefs;
mod requester;
pub mod requests;
mod reveal;
mod shown;
mod slots;
mod surfaces;
mod task_guard;
mod title_bar_press;
mod view;
mod writes;
// Opening Project Options at an extension's section, and telling it a save
// wrote its project data (#3902, #3901).
mod project_data_saved;
mod project_options_open;
pub use project_data_saved::ProjectDataSaved;
pub use project_options_open::project_options_request;

pub use context::{
    ActiveProject, ContextChanged, DocumentKind, ExtensionContext, FocusedDocument, SelectedObject,
};
pub use documents::{DocumentContent, DocumentReader, DocumentSnapshot};
pub use host::{ExtensionHost, InstallError};
pub use id::{ExtensionId, InvalidExtensionName};
pub use lease::{EditKind, EditRequest, LeaseRefused};
pub use message::ExtensionMsg;
pub use points::{
    ExtensionCommand, ExtensionPoints, ExtensionQuery, NewProjectClosed, NewProjectDraft,
    PreferenceValues, QueryInput, RegisterError, TitleBarItemShape,
};
pub use prefs::PreferenceSaved;
pub use requests::agent_connections_request;
pub use signex_i18n::{ExtensionMessages, Localized, MessageId};
pub(crate) use slots::TitleBarItem;
pub use surfaces::PreferencePage;
pub use title_bar_press::{TitleBarBodyPressed, TitleBarItemInvoked, TitleBarItemPart};
pub use view::{
    ExtensionView, Page, PanelHeader, ProjectDataView, StatusReadout, TitleBarView, ViewContext,
};
// Who started a request, and what an extension writes (#4043, #4045).
#[cfg(test)]
pub(crate) use requester::stamped;
pub use requester::{PermissionClass, Requester};
pub use writes::{
    BoardCommandsApplied, BoardCommandsRequest, DocumentContentReplaced, DocumentOpened,
    DocumentSaved, LibraryContent, WriteRefused, open_document_from_content,
    replace_document_content, save_document, submit_board_commands,
};
// A new part in one library write (#4126).
pub use writes::{LibraryPartAdded, NewPart, NewPartRequest, PartCommit, add_library_part};
// Moving the view to objects an extension names (#3896).
pub use reveal::{ObjectsRevealed, RevealRefused, reveal_objects};
// The close and quit hook (#3897).
pub(crate) mod close_check;
pub use close_check::{CloseReviewRequested, Closing, UnreviewedWork, UnreviewedWorkReply};
// What Close anyway tells an extension, and the quit's wait for it (#4206).
pub(crate) mod close_anyway;
pub use close_anyway::{CloseAnywayChosen, CloseAnywayReply, ClosedAnyway};
// The one extension id rule, the catalog row types a command or a query is
// added with, what its handler is given, and its refusal.
pub use crate::app::command::{CommandArgs, OperandValue};
pub use signex_commands::catalog::{CommandFlags, CommandMetadata, Operand, OperandKind};
pub use signex_commands::is_extension_id;
pub use signex_i18n_ids::Translatable;

/// The `iced` this API is built on: the trait signatures name its `Task` and
/// `Element`, so an extension crate names these through this re-export and
/// cannot drift to another iced (`docs/EXTENSION_API.md`, "Depending on
/// `signex-app`").
pub use iced;
use iced::Task;

/// The application's message: an extension's `update` returns a `Task` of
/// it, and `Message::Extension` carries the extension's own messages (#3086).
pub use crate::app::Message;
/// The dock region a panel is docked in, for `Panels::add` (#3086).
pub use crate::dock::PanelPosition;
/// How an extension runs a catalog command, its own or a built-in one:
/// `update` returns `Message::Menu(MenuMessage::Command(id))`, the message a
/// menu row sends (#3513).
pub use crate::keymap::AppCommandId;
pub use crate::menu_bar::MenuMessage;
/// What a [`SelectedObject`] holds: a sheet object's id and kind, and a
/// board item's (#3085).
pub use pcb_geom::ItemRef;
pub use signex_types::schematic::{SelectedItem, SelectedKind};

/// The Graphite kit pieces an extension draws with (#3903).
pub use graphite::{kit, project_thumbnail, styles};

/// The version of this API. It goes up by one in the release that changes
/// the API in a way an extension written for the previous version might not
/// compile against or might behave differently with; each version has a
/// section in `docs/EXTENSION_API.md`, "Changes by version".
pub const API_VERSION: u32 = 1;

/// One extension, installed when the application boots.
///
/// The extension object is its state: it lives in the application model, and
/// only the update loop calls into it after install, so [`Extension::update`]
/// is its one mutation site. Long or blocking work goes in the returned
/// `Task`, never inline.
pub trait Extension: Send + 'static {
    /// The extension's name, which every id it adds starts from
    /// (`ext.<name>.`). A lowercase ASCII letter, then lowercase ASCII
    /// letters, digits and `_`; unique among the installed extensions.
    fn name(&self) -> &str;

    /// Called once at install: add commands, panels, rows, sections and
    /// preferences to `points`. Adds nothing by default.
    fn register(&mut self, _points: &mut ExtensionPoints) {}

    /// Called with each `Message::Extension` addressed to this extension,
    /// and with no other message, among them a [`ContextChanged`] when the
    /// active project, document or selection changed. The returned `Task`
    /// may send any root [`Message`]; only `Message::Extension` is part of
    /// the versioned API. Does nothing by default.
    fn update(&mut self, _message: ExtensionMsg) -> Task<Message> {
        Task::none()
    }

    /// Called once at launch, after install and before the first window,
    /// with the value of each preference the extension added (the stored
    /// one, else its default). Not called for an extension that added no
    /// preference. Does nothing by default.
    fn preferences_loaded(&mut self, _values: &PreferenceValues) {}

    /// The document lease hook: asked before a document is edited, undone
    /// or redone, on every surface (a window, the command line, the agent
    /// socket). `Err` refuses the edit: nothing changes and the editor shows
    /// the reason. Saving is never asked about. Called inside the update
    /// loop with `&self`, so it answers from the extension's own state and
    /// never blocks. Grants everything by default.
    fn document_lease(&self, _request: &EditRequest<'_>) -> Result<(), LeaseRefused> {
        Ok(())
    }

    /// The synchronous close and quit hook (#3897), asked through the
    /// default [`Extension::unreviewed_work_later`]. `Some` says the
    /// extension holds work the person has not reviewed. Unbounded: the
    /// host cannot stop a call that never returns, and the application
    /// waits with it. Holds nothing by default.
    #[deprecated(
        note = "implement `unreviewed_work_later`, whose answer the host waits for at most 200 ms (#4149)"
    )]
    fn unreviewed_work(&self, _closing: &Closing<'_>) -> Option<UnreviewedWork> {
        None
    }

    /// The close and quit hook (#3897, #4149): asked when a project closes
    /// or the application quits. Answer through `reply`, now or later:
    /// `Some` says the extension holds work the person has not reviewed,
    /// and the application then shows one prompt listing every such
    /// reason, with Review, Close anyway and Cancel. It never blocks the
    /// close by itself, and Close anyway always closes. The host waits at
    /// most 200 ms from the ask; a panic, an answer after that, or a reply
    /// dropped unanswered counts as no work, and the close goes on. Called
    /// inside the update loop with `&self`: never block here; keep `reply`
    /// and send it when the answer is known. By default answers what
    /// [`Extension::unreviewed_work`] returns, which holds nothing.
    fn unreviewed_work_later(&self, closing: &Closing<'_>, reply: UnreviewedWorkReply) {
        #[allow(
            deprecated,
            reason = "the default asks the synchronous hook, so an extension written before #4149 keeps working"
        )]
        let work = self.unreviewed_work(closing);
        reply.send(work);
    }
}

#[cfg(test)]
mod close_anyway_tests;
#[cfg(test)]
pub(crate) mod close_check_tests;
#[cfg(test)]
pub(crate) mod close_deferred_tests;
#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod context_tests;
#[cfg(test)]
mod escape_tests;
#[cfg(test)]
mod file_drop_tests;
#[cfg(test)]
mod legends_tests;
#[cfg(test)]
mod listing_tests;
#[cfg(test)]
mod marks_tests;
#[cfg(test)]
mod overlays_tests;
#[cfg(test)]
mod page_tests;
#[cfg(test)]
pub(crate) mod panel_body_tests;
#[cfg(test)]
pub(crate) mod panel_chrome_tests;
#[cfg(test)]
mod panel_toggle_tests;
#[cfg(test)]
mod registry_refusal_tests;
#[cfg(test)]
pub(crate) mod registry_tests;
#[cfg(test)]
mod root_message_tests;
#[cfg(test)]
mod shown_owner_tests;
#[cfg(test)]
mod shown_tests;
#[cfg(test)]
mod slot_tests;
#[cfg(test)]
mod status_readout_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
pub(crate) mod test_extension;
#[cfg(test)]
pub(crate) mod test_project_data;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod title_bar_press_tests;

// Keys for the extension view that has the keyboard, and the dock tab
// strip of a lone panel (#4151).
mod keys;
pub use keys::KeyPress;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
mod panel_pointer_tests;
#[cfg(test)]
mod tab_strip_tests;

// The width an extension panel asks its side dock to open at (#4152).
mod dock_width;
#[cfg(test)]
mod dock_width_tests;
