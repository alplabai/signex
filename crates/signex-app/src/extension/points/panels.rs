//! Dock panels an extension adds. A GUI adapter: it stays out of `app/core/`
//! (ADR-0006).
//!
//! A panel has a stable layout key under its owner's `ext.<name>.` prefix. A
//! saved layout that names a key no installed extension registered keeps
//! that key (`docs/DECISIONS.md`, 2026-11-25).

use std::fmt;

use signex_i18n::MessageId;

use super::{RegisterError, claim};
use crate::app::{Message, OverlayMsg};
use crate::dock::PanelPosition;
use crate::extension::{ExtensionId, ExtensionView};
use crate::panels::PanelKind;

/// How the host mounts an extension panel's body (#4039).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum PanelBodyMode {
    /// The host scrolls the body: it gets an unbounded height, so rows below
    /// the fold are reachable.
    #[default]
    Scrolled,
    /// The body gets the panel's height, clipped to it, so it can pin rows
    /// to the bottom. It scrolls by itself where it needs to.
    Fill,
}

/// Who draws an extension panel's header row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum PanelChrome {
    /// The host draws the title bar: the panel's name, its actions and the
    /// controls of the place it is in.
    #[default]
    Host,
    /// The panel gives its header content (`ExtensionView::view_with_header`)
    /// and the host draws one row with it in the dock, a floating card or a
    /// panel window: the content, then the host's controls, with the row as
    /// the handle that moves a floating card or panel window. There is no
    /// title bar and no second row. A panel that gives no header gets the
    /// title bar. A collapsed panel is a tab on the rail, which has no title
    /// bar either.
    OwnHeader,
}

/// When the dock draws the tab strip under an extension panel's region
/// (#4151).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum PanelTabStrip {
    /// The strip is drawn whatever the region holds, as for every built-in
    /// panel.
    #[default]
    Always,
    /// The strip is hidden while this panel is the only panel docked in
    /// its region, and drawn again as soon as a second panel joins it.
    HiddenWhenAlone,
}

/// One extension panel, as the dock holds it: its layout key, the catalog
/// id of its tab title, the dock region it opens into, how its body is
/// mounted and who draws its header. `Copy`, so it travels in [`PanelKind::Extension`] like a
/// built-in kind. Two kinds are the same panel when their key, title and
/// home are; the body mode is the registration's, which the dock reads back
/// from the host.
#[derive(Debug, Clone, Copy)]
pub struct ExtensionPanelKind {
    key: &'static str,
    title: MessageId,
    home: PanelPosition,
    body: PanelBodyMode,
    chrome: PanelChrome,
    tab_strip: PanelTabStrip,
    preferred_width_em: Option<f32>,
}

impl PartialEq for ExtensionPanelKind {
    fn eq(&self, other: &Self) -> bool {
        (self.key, self.title, self.home) == (other.key, other.title, other.home)
    }
}

impl Eq for ExtensionPanelKind {}

impl std::hash::Hash for ExtensionPanelKind {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self.key, self.title, self.home).hash(state);
    }
}

impl ExtensionPanelKind {
    /// This panel with its body mounted as `mode` (#4039). Register the
    /// result with [`Panels::set`]; [`PanelBodyMode::Scrolled`] is the
    /// default.
    #[must_use]
    pub const fn with_body(self, mode: PanelBodyMode) -> Self {
        Self { body: mode, ..self }
    }

    /// How the host mounts the body.
    pub fn body(self) -> PanelBodyMode {
        self.body
    }

    /// This panel with its header drawn by `chrome`. Register the result
    /// with [`Panels::set`]; [`PanelChrome::Host`] is the default.
    #[must_use]
    pub const fn with_chrome(self, chrome: PanelChrome) -> Self {
        Self { chrome, ..self }
    }

    /// Who draws the panel's header row.
    pub fn chrome(self) -> PanelChrome {
        self.chrome
    }

    /// This panel with its region's tab strip drawn as `tab_strip`
    /// (#4151). Register the result with [`Panels::set`];
    /// [`PanelTabStrip::Always`] is the default.
    #[must_use]
    pub const fn with_tab_strip(self, tab_strip: PanelTabStrip) -> Self {
        Self { tab_strip, ..self }
    }

    /// When the dock draws the tab strip under the panel's region.
    pub fn tab_strip(self) -> PanelTabStrip {
        self.tab_strip
    }

    /// This panel asking its side dock to open `em` body text sizes wide
    /// (#4152): at the default 12 px text size, `40.0` is 480 px, and the
    /// width follows the Text size preference. The dock opens at it only
    /// while the side has no width of the person's own. Register the result
    /// with [`Panels::set`]; by default a panel asks no width.
    #[must_use]
    pub const fn with_preferred_width_em(self, em: f32) -> Self {
        Self {
            preferred_width_em: Some(em),
            ..self
        }
    }

    /// The width, in body text sizes, the panel asks its side dock to open
    /// at, if any.
    pub fn preferred_width_em(self) -> Option<f32> {
        self.preferred_width_em
    }

    /// The stable layout key (`ext.<name>.<local>`), saved in the dock
    /// layout.
    pub fn key(self) -> &'static str {
        self.key
    }

    /// The catalog id of the tab title.
    pub fn title(self) -> MessageId {
        self.title
    }

    /// The dock region the panel opens into when it is not open yet.
    pub fn home(self) -> PanelPosition {
        self.home
    }

    /// The message that opens the panel: docked in its home region when it
    /// is not open, else brought to the front, as the panel list does for a
    /// built-in panel. An extension returns it from its `update` as a
    /// `Task::done`.
    pub fn open_message(self) -> Message {
        Message::Overlay(OverlayMsg::OpenPanel(PanelKind::Extension(self)))
    }

    /// The message that hides the panel wherever it is (#4039): closed in
    /// the dock, in front or behind another tab, docked or floating; nothing
    /// when it is not open. A panel in a window of its own has that window
    /// closed and is not docked again: it is hidden there too. An extension
    /// returns it from its `update` as a `Task::done`.
    pub fn close_message(self) -> Message {
        Message::Overlay(OverlayMsg::PanelCloseRequested(PanelKind::Extension(self)))
    }

    /// The message that toggles the panel (#4039), as a panel shortcut
    /// does: opens it when it is not open, closes it when it is open and in
    /// front, and brings it to the front when it is open behind another
    /// tab. An extension returns it from its `update` as a `Task::done`,
    /// for its own panels only: the host drops a toggle of another
    /// extension's panel.
    pub fn toggle_message(self) -> Message {
        Message::Overlay(OverlayMsg::PanelToggled(PanelKind::Extension(self)))
    }
}

/// One registered panel and its view hooks.
struct PanelEntry {
    kind: ExtensionPanelKind,
    view: Box<dyn ExtensionView>,
}

/// The dock panels one extension adds, in the order it added them.
#[non_exhaustive]
pub struct Panels {
    owner: ExtensionId,
    entries: Vec<PanelEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for Panels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.entries.iter().map(|entry| entry.kind))
            .finish()
    }
}

impl Panels {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            entries: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// An empty set for `owner`, for tests outside the extension module.
    #[cfg(test)]
    pub(crate) fn for_tests(owner: ExtensionId) -> Self {
        Self::new(owner)
    }

    /// Whether a refusal was recorded, so install would refuse the set.
    #[cfg(test)]
    pub(crate) fn has_errors(&self) -> bool {
        !self.errors.is_empty()
    }

    /// Add the dock panel `key` (`ext.<name>.<local>`), titled by the
    /// catalog message `title`, opening into `home`, drawn and updated by
    /// `view`. Refused, and recorded so install refuses the set, when the
    /// key is not under the owner's prefix or was added already.
    pub fn add(
        &mut self,
        key: &'static str,
        title: MessageId,
        home: PanelPosition,
        view: impl ExtensionView,
    ) -> Result<ExtensionPanelKind, RegisterError> {
        let taken = self.find(key).is_some();
        claim(&self.owner, key, taken, &mut self.errors)?;
        let kind = ExtensionPanelKind {
            key,
            title,
            home,
            body: PanelBodyMode::Scrolled,
            chrome: PanelChrome::Host,
            tab_strip: PanelTabStrip::Always,
            preferred_width_em: None,
        };
        self.entries.push(PanelEntry {
            kind,
            view: Box::new(view),
        });
        Ok(kind)
    }

    /// Register the options of `kind`, which its builders set, on the panel
    /// added under its key (#4039):
    /// `panels.set(panels.add(..)?.with_body(PanelBodyMode::Fill))`. Only
    /// the options change: a key not under the owner's prefix, a key never
    /// added, or a title or home other than the added ones is refused,
    /// naming the key, and recorded so install refuses the set. Like `add`
    /// it is reached only through the points `Extension::register` gets.
    pub fn set(&mut self, kind: ExtensionPanelKind) -> Result<(), RegisterError> {
        let refused = if !self.owner.owns(kind.key) {
            RegisterError::NotOwned(kind.key.to_owned())
        } else if let Some(entry) = self.entries.iter_mut().find(|entry| entry.kind == kind) {
            entry.kind = kind;
            return Ok(());
        } else {
            RegisterError::NotRegistered(kind.key.to_owned())
        };
        self.errors.push(refused.clone());
        Err(refused)
    }

    /// Were no panels added?
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The panels, in the order they were added.
    pub fn kinds(&self) -> impl Iterator<Item = ExtensionPanelKind> + '_ {
        self.entries.iter().map(|entry| entry.kind)
    }

    /// The panel saved under `key`, if this extension added one.
    pub fn find(&self, key: &str) -> Option<ExtensionPanelKind> {
        self.kinds().find(|kind| kind.key == key)
    }

    /// The view hooks of the panel `key`.
    pub(crate) fn view(&self, key: &str) -> Option<&(dyn ExtensionView + 'static)> {
        self.entries
            .iter()
            .find(|entry| entry.kind.key == key)
            .map(|entry| &*entry.view)
    }

    /// The view hooks of the panel `key`, to update it.
    pub(crate) fn view_mut(&mut self, key: &str) -> Option<&mut (dyn ExtensionView + 'static)> {
        self.entries
            .iter_mut()
            .find(|entry| entry.kind.key == key)
            .map(|entry| &mut *entry.view)
    }
}
