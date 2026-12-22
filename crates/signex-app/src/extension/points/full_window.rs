//! Full-window surfaces an extension adds (#3070). A GUI adapter: it stays
//! out of `app/core/` (ADR-0006).
//!
//! A full-window surface takes the main window's whole working area (the
//! document tabs and every dock) for a focused mode, under the menu bar and
//! above the status bar. One surface is on screen at a time. Leaving it, by
//! Esc or the `leave_full_window_surface` command, puts the workspace back
//! exactly as it was through the workspace snapshot (#3069). A surface
//! shows a short notice as a shell toast (#3892).

use std::fmt;

use signex_i18n::{MessageId, Translatable};

use super::{RegisterError, claim};
use crate::app::{FullWindowMsg, Message, WindowMsg};
use crate::extension::{ExtensionId, ExtensionView};

/// What the host draws around a full-window surface (#4039).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum SurfaceChrome {
    /// A header strip above the surface: its title, the Esc hint and Leave.
    #[default]
    Header,
    /// Nothing: the surface's view takes the whole working area. It offers
    /// its own way out with [`FullWindowSurfaceKind::leave_message`]; Esc
    /// still leaves.
    None,
}

/// One full-window surface: its key, the catalog id of the title its
/// header shows and what the host draws around it. `Copy`, so it travels in
/// a message like a panel kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FullWindowSurfaceKind {
    key: &'static str,
    title: MessageId,
    chrome: SurfaceChrome,
}

impl FullWindowSurfaceKind {
    /// What the host draws around the surface (#4039).
    pub fn chrome(self) -> SurfaceChrome {
        self.chrome
    }

    /// The key (`ext.<name>.<local>`), which the surface's view messages are
    /// addressed to.
    pub fn key(self) -> &'static str {
        self.key
    }

    /// The catalog id of the title.
    pub fn title(self) -> MessageId {
        self.title
    }

    /// The message that shows the surface. Another surface on screen is
    /// replaced; the workspace kept when the first one came up is the one
    /// leaving puts back. An extension returns it from its `update` as a
    /// `Task::done`.
    pub fn enter_message(self) -> Message {
        Message::Window(WindowMsg::FullWindow(FullWindowMsg::EnterRequested(self)))
    }

    /// The message that leaves the surface on screen, as Esc does.
    pub fn leave_message() -> Message {
        Message::Window(WindowMsg::FullWindow(FullWindowMsg::LeaveRequested))
    }

    /// The message that shows `text` (a catalog message, the extension's
    /// own included) as a short notice of this surface (#3892): a shell
    /// toast with the look, the timeout and the dismissal of every other.
    /// It is posted whether or not the surface is on screen, so a notice
    /// sent with [`Self::leave_message`] still shows. An extension returns
    /// it from its `update` as a `Task::done`.
    pub fn notice_message(self, text: impl Into<Translatable>) -> Message {
        Message::Window(WindowMsg::FullWindow(FullWindowMsg::NoticeRequested {
            surface: self,
            text: text.into(),
        }))
    }
}

/// The payload of the `Message::Extension` a full-window surface's `update`
/// receives when it stops being on screen, by any leave or by another
/// surface replacing it (#4178). Only the application makes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FullWindowSurfaceLeft {
    /// The surface that is no longer on screen.
    pub surface: FullWindowSurfaceKind,
}

impl FullWindowSurfaceLeft {
    pub(crate) fn new(surface: FullWindowSurfaceKind) -> Self {
        Self { surface }
    }
}

/// One registered surface and its view hooks.
struct SurfaceEntry {
    kind: FullWindowSurfaceKind,
    view: Box<dyn ExtensionView>,
}

/// The full-window surfaces one extension adds, in the order it added them.
#[non_exhaustive]
pub struct FullWindowSurfaces {
    owner: ExtensionId,
    entries: Vec<SurfaceEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for FullWindowSurfaces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.entries.iter().map(|entry| entry.kind))
            .finish()
    }
}

impl FullWindowSurfaces {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            entries: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add the full-window surface `key` (`ext.<name>.<local>`), titled by
    /// the catalog message `title`, drawn and updated by `view`. Refused,
    /// and recorded so install refuses the set, when the key is not under
    /// the owner's prefix or was added already.
    pub fn add(
        &mut self,
        key: &'static str,
        title: MessageId,
        view: impl ExtensionView,
    ) -> Result<FullWindowSurfaceKind, RegisterError> {
        self.add_with(key, title, SurfaceChrome::Header, view)
    }

    /// [`Self::add`] with `chrome`, what the host draws around the surface
    /// (#4039). `add` gives [`SurfaceChrome::Header`].
    pub fn add_with(
        &mut self,
        key: &'static str,
        title: MessageId,
        chrome: SurfaceChrome,
        view: impl ExtensionView,
    ) -> Result<FullWindowSurfaceKind, RegisterError> {
        let taken = self.find(key).is_some();
        claim(&self.owner, key, taken, &mut self.errors)?;
        let kind = FullWindowSurfaceKind { key, title, chrome };
        self.entries.push(SurfaceEntry {
            kind,
            view: Box::new(view),
        });
        Ok(kind)
    }

    /// Were no surfaces added?
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The surfaces, in the order they were added.
    pub fn kinds(&self) -> impl Iterator<Item = FullWindowSurfaceKind> + '_ {
        self.entries.iter().map(|entry| entry.kind)
    }

    /// The surface `key`, if this extension added one.
    pub fn find(&self, key: &str) -> Option<FullWindowSurfaceKind> {
        self.kinds().find(|kind| kind.key == key)
    }

    /// The view hooks of the surface `key`.
    pub(crate) fn view(&self, key: &str) -> Option<&(dyn ExtensionView + 'static)> {
        self.entries
            .iter()
            .find(|entry| entry.kind.key == key)
            .map(|entry| &*entry.view)
    }

    /// The view hooks of the surface `key`, to update it.
    pub(crate) fn view_mut(&mut self, key: &str) -> Option<&mut (dyn ExtensionView + 'static)> {
        self.entries
            .iter_mut()
            .find(|entry| entry.kind.key == key)
            .map(|entry| &mut *entry.view)
    }
}
