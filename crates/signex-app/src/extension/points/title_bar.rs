//! The title bar's trailing items an extension adds (#3072, #3892). A GUI
//! adapter: it stays out of `app/core/` (ADR-0006).
//!
//! The slot is on the right of the title bar, after the theme toggle and
//! before the window controls. Each item is one compact control, drawn in a
//! fixed square the title bar owns, and a popover that opens below it when
//! the control is pressed. `add` adds an extension's first item; `add_next`
//! adds a further one after it, drawn in the order they were added. With no
//! item added the title bar is the built-in one. `add_shaped` and
//! `add_next_shaped` add an item of another [`TitleBarItemShape`]: sized to
//! its control and a text, split into a body and a menu arrow, or both
//! (#4039).

use std::fmt;

use signex_i18n::MessageId;

use super::{RegisterError, claim};
use crate::extension::{ExtensionId, TitleBarView};

/// How the title bar draws an item (#4039). [`Self::SQUARE`], what `add`
/// and `add_next` give, is the fixed square holding the control alone.
///
/// [`Self::with_text`] sizes the item to its content: the control in the
/// square, then a text. In a narrow window the title bar drops the text
/// first, so the item falls back to its square, before it shrinks the
/// search field. [`Self::split`] adds a menu arrow right of the body: a
/// press on the body sends [`TitleBarBodyPressed`](crate::extension::TitleBarBodyPressed)
/// to the item's `update`, a press on the arrow opens and closes the
/// popover. [`Self::press_only`] makes the whole item one press that goes
/// to its `update`, as a split item's body press does, with no arrow and no
/// popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TitleBarItemShape {
    text: Option<MessageId>,
    split: bool,
    press_only: bool,
    menu_label: Option<MessageId>,
    min_text: Option<MessageId>,
    control_width: Option<u16>,
    round: bool,
    popover: PopoverFrame,
}

/// How the popover card frames its content: padded, bare and clipped, or
/// padded for a list of menu rows (#4171).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PopoverFrame {
    #[default]
    Padded,
    Bare,
    Menu,
}

impl TitleBarItemShape {
    /// The narrowest control [`Self::with_control_width`] gives, in logical
    /// pixels.
    pub const MIN_CONTROL_WIDTH: u16 = 16;
    /// The widest control [`Self::with_control_width`] gives, in logical
    /// pixels: the 38 px title bar less room for a 2 px ring above and
    /// below a control as high as it is wide.
    pub const MAX_CONTROL_WIDTH: u16 = 34;

    /// The fixed square: the control alone, its press toggling the popover.
    pub const SQUARE: Self = Self {
        text: None,
        split: false,
        press_only: false,
        menu_label: None,
        min_text: None,
        control_width: None,
        round: false,
        popover: PopoverFrame::Padded,
    };

    /// This shape with a popover card that adds no padding of its own: the
    /// popover's content sits against the card's edge and gives its own
    /// padding (a full-width strip, say). The card clips the content to its
    /// bounds. Without it the card pads its content as before. Replaces
    /// [`Self::with_menu_popover`].
    #[must_use]
    pub const fn without_popover_padding(self) -> Self {
        Self {
            popover: PopoverFrame::Bare,
            ..self
        }
    }

    /// Whether the popover card pads its content: true but for
    /// [`Self::without_popover_padding`].
    pub fn has_popover_padding(self) -> bool {
        !matches!(self.popover, PopoverFrame::Bare)
    }

    /// This shape with a popover that is a list of menu rows (#4171): the
    /// card pads its content by 4 px on every side, the inset of a menu's
    /// rows, instead of the padding the card gives other content. The card
    /// does not clip. Replaces [`Self::without_popover_padding`].
    #[must_use]
    pub const fn with_menu_popover(self) -> Self {
        Self {
            popover: PopoverFrame::Menu,
            ..self
        }
    }

    /// Whether the popover is a list of menu rows.
    pub fn is_menu_popover(self) -> bool {
        matches!(self.popover, PopoverFrame::Menu)
    }

    /// This shape drawn round: a bare control's hover and open fill is a
    /// circle as wide as the control, and while its popover is open the
    /// title bar draws a 2 px ring in the theme's selected colour just
    /// outside that circle. The ring takes no width: the item and its
    /// neighbours keep their places. Only a bare control, drawn alone
    /// (also one dropped back from its text), is round; a framed or split
    /// item keeps its frame.
    #[must_use]
    pub const fn round(self) -> Self {
        Self {
            round: true,
            ..self
        }
    }

    /// Whether a bare control is drawn round.
    pub fn is_round(self) -> bool {
        self.round
    }

    /// This shape with the control `width` logical pixels wide. A bare
    /// control, drawn alone, stays as high as it is wide; the control of
    /// an item framed with its text, or split, keeps the frame's height.
    /// `width` is clamped to [`Self::MIN_CONTROL_WIDTH`] ..=
    /// [`Self::MAX_CONTROL_WIDTH`]. Without it the control is the theme
    /// toggle's 28 px wide at the text-field height, as before.
    #[must_use]
    pub const fn with_control_width(self, width: u16) -> Self {
        let width = if width < Self::MIN_CONTROL_WIDTH {
            Self::MIN_CONTROL_WIDTH
        } else if width > Self::MAX_CONTROL_WIDTH {
            Self::MAX_CONTROL_WIDTH
        } else {
            width
        };
        Self {
            control_width: Some(width),
            ..self
        }
    }

    /// The control's width, clamped, if one was given.
    pub fn control_width(self) -> Option<u16> {
        self.control_width
    }

    /// This shape with `label` (a catalog message) as the tooltip and the
    /// name of a split item's menu arrow (#4039). Without one the arrow
    /// takes the item's own label. Only a split item draws an arrow.
    #[must_use]
    pub const fn with_menu_label(self, label: MessageId) -> Self {
        Self {
            menu_label: Some(label),
            ..self
        }
    }

    /// The menu arrow's own label, if one was given.
    pub fn menu_label(self) -> Option<MessageId> {
        self.menu_label
    }

    /// This shape with `text` (a catalog message) after the control, the
    /// item sized to both.
    #[must_use]
    pub const fn with_text(self, text: MessageId) -> Self {
        Self {
            text: Some(text),
            ..self
        }
    }

    /// This shape split into a body and a menu arrow; no longer press-only.
    #[must_use]
    pub const fn split(self) -> Self {
        Self {
            split: true,
            press_only: false,
            ..self
        }
    }

    /// This shape as one press (#4039): a press anywhere on the item sends
    /// [`TitleBarBodyPressed`](crate::extension::TitleBarBodyPressed) to
    /// its `update`; no arrow, and its popover never opens. No longer
    /// split.
    #[must_use]
    pub const fn press_only(self) -> Self {
        Self {
            split: false,
            press_only: true,
            ..self
        }
    }

    /// The text after the control, if the item is sized to its content.
    pub fn text(self) -> Option<MessageId> {
        self.text
    }

    /// This shape with `text` (a catalog message without arguments,
    /// measured with none) as the text whose width sets the item's minimum
    /// width (#4039): while it shows its text, the item is as wide as the
    /// wider of the text it shows now and `text`, so a text that changes
    /// does not move its neighbours. An item without a text
    /// ([`Self::with_text`]) ignores it, and so does an item dropped back
    /// to its square in a narrow window.
    #[must_use]
    pub const fn with_min_text(self, text: MessageId) -> Self {
        Self {
            min_text: Some(text),
            ..self
        }
    }

    /// The text whose width sets the item's minimum width, if one was
    /// given.
    pub fn min_text(self) -> Option<MessageId> {
        self.min_text
    }

    /// Whether the item is split into a body and a menu arrow.
    pub fn is_split(self) -> bool {
        self.split
    }

    /// Whether the item is one press to its `update`, with no popover.
    pub fn is_press_only(self) -> bool {
        self.press_only
    }

    /// Whether a press on the item's body goes to its `update`: a split
    /// or a press-only item.
    pub(crate) fn presses_update(self) -> bool {
        self.split || self.press_only
    }
}

/// One item an extension adds: its key, its label, its shape and its view
/// hooks.
struct ItemEntry {
    key: &'static str,
    label: MessageId,
    shape: TitleBarItemShape,
    view: Box<dyn TitleBarView>,
}

/// The title bar items of one extension, in the order it added them.
#[non_exhaustive]
pub struct TitleBarItems {
    owner: ExtensionId,
    entries: Vec<ItemEntry>,
    pub(super) errors: Vec<RegisterError>,
}

impl fmt::Debug for TitleBarItems {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.keys()).finish()
    }
}

impl TitleBarItems {
    pub(super) fn new(owner: ExtensionId) -> Self {
        Self {
            owner,
            entries: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// Add the item `key` (`ext.<name>.<local>`), named `label` (a catalog
    /// message: the control's tooltip), drawn and updated by `view`.
    /// Refused, and recorded so install refuses the set, when the key is not
    /// under the owner's prefix, or when the extension already added an item
    /// (`RegisterError::SlotTaken`): `add` adds the first item, and
    /// [`Self::add_next`] each further one.
    pub fn add(
        &mut self,
        key: &'static str,
        label: MessageId,
        view: impl TitleBarView,
    ) -> Result<(), RegisterError> {
        self.add_shaped(key, label, TitleBarItemShape::SQUARE, view)
    }

    /// [`Self::add`] with the item drawn in `shape` (#4039).
    pub fn add_shaped(
        &mut self,
        key: &'static str,
        label: MessageId,
        shape: TitleBarItemShape,
        view: impl TitleBarView,
    ) -> Result<(), RegisterError> {
        let taken = self.has(key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        if let Some(first) = self.entries.first() {
            let error = RegisterError::SlotTaken(first.key.to_owned());
            self.errors.push(error.clone());
            return Err(error);
        }
        self.push(key, label, shape, view);
        Ok(())
    }

    /// Add the item `key` after the items already added, as [`Self::add`]
    /// adds the first; the items are drawn left to right in the order they
    /// were added. Refused, and recorded, when the key is not under the
    /// owner's prefix or was added already.
    pub fn add_next(
        &mut self,
        key: &'static str,
        label: MessageId,
        view: impl TitleBarView,
    ) -> Result<(), RegisterError> {
        self.add_next_shaped(key, label, TitleBarItemShape::SQUARE, view)
    }

    /// [`Self::add_next`] with the item drawn in `shape` (#4039).
    pub fn add_next_shaped(
        &mut self,
        key: &'static str,
        label: MessageId,
        shape: TitleBarItemShape,
        view: impl TitleBarView,
    ) -> Result<(), RegisterError> {
        let taken = self.has(key);
        claim(&self.owner, key, taken, &mut self.errors)?;
        self.push(key, label, shape, view);
        Ok(())
    }

    fn has(&self, key: &str) -> bool {
        self.keys().any(|taken| taken == key)
    }

    fn push(
        &mut self,
        key: &'static str,
        label: MessageId,
        shape: TitleBarItemShape,
        view: impl TitleBarView,
    ) {
        self.entries.push(ItemEntry {
            key,
            label,
            shape,
            view: Box::new(view),
        });
    }

    /// The shape of the item `key`, `None` when it was not added.
    pub fn shape(&self, key: &str) -> Option<TitleBarItemShape> {
        self.entries
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| entry.shape)
    }

    /// Was no item added?
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The first item's key, if one was added.
    pub fn key(&self) -> Option<&'static str> {
        self.keys().next()
    }

    /// Every item's key, in the order they were added.
    pub fn keys(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.entries.iter().map(|entry| entry.key)
    }

    /// The items as (key, label, shape, view hooks), in the order they were
    /// added.
    pub(crate) fn items(
        &self,
    ) -> impl Iterator<
        Item = (
            &'static str,
            MessageId,
            TitleBarItemShape,
            &(dyn TitleBarView + 'static),
        ),
    > + '_ {
        self.entries
            .iter()
            .map(|entry| (entry.key, entry.label, entry.shape, &*entry.view))
    }

    /// The view hooks of the item `key`, to update it.
    pub(crate) fn view_mut(&mut self, key: &str) -> Option<&mut (dyn TitleBarView + 'static)> {
        self.entries
            .iter_mut()
            .find(|entry| entry.key == key)
            .map(|entry| &mut *entry.view)
    }
}
