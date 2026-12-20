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
mod localize;
mod message;
mod overlays;
pub mod points;
mod prefs;
pub mod requests;
mod shown;
mod slots;
mod surfaces;
mod task_guard;
mod title_bar_press;
mod view;

pub use context::{
    ActiveProject, ContextChanged, DocumentKind, ExtensionContext, FocusedDocument, SelectedObject,
};
pub use documents::{DocumentContent, DocumentReader, DocumentSnapshot};
pub use host::{ExtensionHost, InstallError};
pub use id::{ExtensionId, InvalidExtensionName};
pub use lease::{EditKind, EditRequest, LeaseRefused};
pub use message::ExtensionMsg;
pub use points::{
    ExtensionCommand, ExtensionPoints, NewProjectClosed, NewProjectDraft, PreferenceValues,
    RegisterError, TitleBarItemShape,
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
// The one extension id rule, the catalog row types a command is added with,
// and its handler's refusal.
pub use signex_commands::catalog::{CommandFlags, CommandMetadata};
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
}

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod context_tests;
#[cfg(test)]
mod escape_tests;
#[cfg(test)]
mod file_drop_tests;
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
