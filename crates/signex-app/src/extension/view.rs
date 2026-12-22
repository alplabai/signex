//! The view hooks an extension draws a dock panel or a Start-screen section
//! with. A GUI adapter: it stays out of `app/core/` (ADR-0006).

use std::path::Path;

use iced::{Element, Task};
use signex_i18n::{I18n, Localized, Translatable};
use signex_types::theme::ThemeTokens;

use super::agent_connections::AgentConnections;
use super::context::{EMPTY, ExtensionContext};
use super::keys::KeyPress;
use super::points::NewProjectDraft;
use super::{DocumentReader, ExtensionId, ExtensionMsg};
use crate::app::Message;
use crate::styles::TextScale;

/// What a view hook may read while it draws: the theme and the language
/// the rest of the window draws in, the active context and the open
/// documents, read-only (`documents`). Sizes come from
/// the theme and the font size, never fixed pixels; text goes through the
/// `.ftl` catalogs.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct ViewContext<'a> {
    /// The active theme's colours.
    pub tokens: &'a ThemeTokens,
    /// The language the window draws in.
    pub i18n: &'a I18n,
    /// The active project, the focused document and its selection (#3085),
    /// valid while the view is drawn.
    pub context: &'a ExtensionContext,
    /// The New Project dialog's draft while a New Project step is drawn
    /// (#3889); `None` for every other view.
    pub new_project: Option<&'a NewProjectDraft>,
    /// The open documents, read-only, by id (#3891). Reads nothing where
    /// the host hands no model in: see `docs/EXTENSION_API.md`, "Reading
    /// open documents".
    pub documents: DocumentReader<'a>,
    /// The key of the full-window surface on screen (#4039), any
    /// extension's; `None` while none is. Read in a panel, a full-window
    /// surface, a Start-screen section, a title bar item and its popover,
    /// `None` in every other view.
    pub surface: Option<&'static str>,
    /// The page the main window shows (#4039): [`Page::Home`] while the
    /// Start screen is up, on any of its pages, else [`Page::Editor`]. Read
    /// in a title bar item and its popover; every other view reads the
    /// default, [`Page::Editor`].
    pub page: Page,
    /// Whether the title bar item this view belongs to has its popover
    /// open: a control draws its own open look from it (a ring, say). Read
    /// in every hook of a title bar item (`control`, `popover`, `text`,
    /// `is_hidden`, `is_on`), `true` in the popover while it is drawn;
    /// `false` in every other view.
    pub item_open: bool,
    /// The keys of the extension panels on screen, read by
    /// [`Self::panel_shown`].
    shown_panels: &'a [&'static str],
    /// The extension the view belongs to: [`Self::panel_shown`] answers
    /// for its panels only.
    owner: Option<&'a ExtensionId>,
    /// The editor's text scale, read by [`Self::text_scale`].
    text_scale: TextScale,
    /// Agent connections as last read, by [`Self::agent_connections`].
    agent_connections: AgentConnections,
}

/// The header of a panel registered with `PanelChrome::OwnHeader`: the
/// content the extension draws in it (its title, its buttons), made only by
/// [`ViewContext::own_header`]. The host lays the header row out: the
/// content fills it and the host's controls (collapse and close, close,
/// Dock back and close) end it, so a panel with its own header cannot lose
/// them, nor the drag of a floating card or panel window.
pub struct PanelHeader<'a> {
    content: Element<'a, ExtensionMsg>,
}

impl<'a> PanelHeader<'a> {
    /// The content, for the host to lay out.
    pub(crate) fn into_content(self) -> Element<'a, ExtensionMsg> {
        self.content
    }
}

/// The page the main window shows, as a title bar item reads it in
/// [`ViewContext::page`] (#4039).
///
/// It names the main window's page under any full-window surface: a
/// surface entered from the Start screen leaves it [`Page::Home`]. An item
/// reads [`ViewContext::surface`] to know a surface covers the page. With
/// a project open and no tab it reads [`Page::Editor`]: no tab is not Home.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Page {
    /// The Start screen, on any of its pages: no project is active and no
    /// tab is open.
    Home,
    /// Anything else: a document or page tab, or the active project's
    /// hint while it has no tab open.
    #[default]
    Editor,
}

impl<'a> ViewContext<'a> {
    /// A view context with an empty active context and no documents; the
    /// host hands its own in ([`Self::with_context`],
    /// [`Self::with_documents`]) before it calls a view hook. Every site
    /// hands in agent connections as the host last read them
    /// (`ExtensionHost::agent_connections`).
    pub(crate) fn new(
        tokens: &'a ThemeTokens,
        i18n: &'a I18n,
        agent_connections: AgentConnections,
    ) -> Self {
        Self {
            tokens,
            i18n,
            context: &EMPTY,
            new_project: None,
            documents: DocumentReader::default(),
            surface: None,
            page: Page::default(),
            item_open: false,
            shown_panels: &[],
            owner: None,
            text_scale: TextScale::DEFAULT,
            agent_connections,
        }
    }

    /// `content` as the header of a panel that draws its own
    /// (`PanelChrome::OwnHeader`): what the extension puts in the row, such
    /// as a title and icon buttons from the kit. Leave a trailing icon
    /// button's edge bare: the host adds its controls after the content at
    /// the kit's icon gap, in the kit's own icon buttons, so the two read as
    /// one set. See [`ExtensionView::view_with_header`].
    pub fn own_header(&self, content: Element<'a, ExtensionMsg>) -> PanelHeader<'a> {
        PanelHeader { content }
    }

    /// The editor's text scale (#4084): the text sizes, spacing steps and
    /// chrome lengths the app's own views draw with at the Text size
    /// preference, the Preferences draft while the dialog previews one.
    /// Read it instead of `TypeScale::DEFAULT` so a view follows the
    /// preference. A view the host draws without it reads the default.
    pub fn text_scale(&self) -> TextScale {
        self.text_scale
    }

    /// The same view context, reading `text_scale` as the editor's text
    /// scale.
    pub(crate) fn with_text_scale(self, text_scale: TextScale) -> Self {
        Self { text_scale, ..self }
    }

    /// Agent connections as the host last read them (#4179): whether
    /// "Allow agent connections" is on and whether a command client can
    /// attach now. Every view the host draws or asks reads the real
    /// values: a panel, a full-window surface and its status readout, a
    /// Start-screen section, a title bar item and its popover, a New
    /// Project step, a Project Options section, and the Esc, key and file
    /// drop answers. Only [`Self::for_tests`] reads the default.
    pub fn agent_connections(&self) -> AgentConnections {
        self.agent_connections
    }

    /// Whether the panel `key`, one of this extension's own, is on screen
    /// (#4039): in a window of its own, floating, or the front tab of an
    /// expanded dock region while no full-window surface takes the docks'
    /// place. `false` for a panel docked behind another tab, in a collapsed
    /// region or not open, and for another extension's panel. Read in a
    /// panel, a full-window surface, a Start-screen section, a title bar
    /// item and its popover, `false` in every other view.
    pub fn panel_shown(&self, key: &str) -> bool {
        self.owner.is_some_and(|owner| owner.owns(key)) && self.shown_panels.contains(&key)
    }

    /// The same view context, reading what of the extensions' chrome is on
    /// screen for a view of `owner`: of the panels, only its own.
    pub(super) fn with_shown(
        self,
        shown: &'a super::shown::ShownChrome,
        owner: &'a ExtensionId,
    ) -> Self {
        Self {
            surface: shown.surface,
            shown_panels: &shown.panels,
            owner: Some(owner),
            ..self
        }
    }

    /// The same view context, reading `page` as the page on screen: a title
    /// bar item's and its popover's only.
    pub(super) fn with_page(self, page: Page) -> Self {
        Self { page, ..self }
    }

    /// The same view context, reading whether the title bar item drawn has
    /// its popover open: a title bar item's and its popover's only.
    pub(super) fn with_item_open(self, item_open: bool) -> Self {
        Self { item_open, ..self }
    }

    /// [`Self::new`] for a test outside this crate that draws a view hook
    /// itself (#3945): an empty active context, no New Project draft, no
    /// documents, and agent connections off and not listening.
    #[cfg(feature = "__internal_tests")]
    pub fn for_tests(tokens: &'a ThemeTokens, i18n: &'a I18n) -> Self {
        Self::new(tokens, i18n, AgentConnections::default())
    }

    /// The same view context, reading `context`.
    pub(crate) fn with_context(self, context: &'a ExtensionContext) -> Self {
        Self { context, ..self }
    }

    /// The same view context, with the New Project draft `draft`.
    pub(crate) fn with_new_project(self, draft: &'a NewProjectDraft) -> Self {
        Self {
            new_project: Some(draft),
            ..self
        }
    }

    /// The same view context, reading the open documents through
    /// `documents`.
    pub(crate) fn with_documents(self, documents: DocumentReader<'a>) -> Self {
        Self { documents, ..self }
    }
}

/// One surface an extension draws: a dock panel or a Start-screen section.
///
/// The object is the surface's state. It lives in the application model,
/// and after install only the update loop calls into it: [`Self::view`] is
/// pure, [`Self::update`] is its one mutation site. A message the view sends
/// is an [`ExtensionMsg`] made with [`ExtensionMsg::for_view`] and this
/// surface's key; the application hands it to this surface's `update`.
pub trait ExtensionView: Send + 'static {
    /// Draw the surface. Pure: no IO and no mutation.
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg>;

    /// Draw a dock panel registered with `PanelChrome::OwnHeader`: its
    /// header, made with [`ViewContext::own_header`], and its body. The host
    /// lays the header row out and puts its controls at the end of it, then
    /// the body under it. With `None` the host draws its normal title row
    /// instead. Pure, like [`Self::view`]. The default draws no header and
    /// the body of [`Self::view`]. The host calls it for such a panel only;
    /// every other surface, and a panel the host draws the header of, is
    /// drawn by [`Self::view`], which a panel with its own header still
    /// implements.
    fn view_with_header<'a>(
        &'a self,
        cx: ViewContext<'a>,
    ) -> (Option<PanelHeader<'a>>, Element<'a, ExtensionMsg>) {
        (None, self.view(cx))
    }

    /// Called with each message addressed to this surface. Long or blocking
    /// work goes in the returned `Task`. Does nothing by default.
    fn update(&mut self, _message: ExtensionMsg) -> Task<Message> {
        Task::none()
    }

    /// Whether a Start-screen section has nothing to show right now (#3890):
    /// a hidden section draws nothing, its heading and spacing included.
    /// Asked each time the Start screen is drawn; pure, like [`Self::view`].
    /// Not asked for a dock panel or a full-window surface. Shown by default.
    fn is_hidden(&self, _cx: ViewContext<'_>) -> bool {
        false
    }

    /// The message an Esc sends to this surface (#4039), asked once per
    /// press. Only a full-window surface and a dock panel are asked: a
    /// full-window surface on screen after the host's popovers and dialogs,
    /// instead of leaving; a dock panel the main window shows, while no
    /// full-window surface is on screen, after the host's own dialogs and
    /// menus and before the tool reset, or a panel in a window of its own
    /// for an Esc typed there. `Some` takes the Esc and is routed as a
    /// message the view sent. Pure, like [`Self::view`]. `None` by default:
    /// the Esc goes on as before.
    fn escape(&self, _cx: ViewContext<'_>) -> Option<ExtensionMsg> {
        None
    }

    /// The message a file dropped on the window sends to this surface,
    /// asked once per dropped file. Only the view in front is asked, in the
    /// order of [`Self::escape`]: the full-window surface on screen, or, with
    /// none, a shown dock panel of the main window; for a drop on a panel's
    /// own window, that panel. A drop carries no pointer position in iced
    /// 0.14, so the view cannot tell what it landed on and answers for the
    /// whole window. `Some` takes the file, routed as a message the view
    /// sent, and the Gerber Viewer does not see it; pure, like
    /// [`Self::view`]. `None` by default: the Gerber Viewer gets the file
    /// as before.
    fn file_dropped(&self, _cx: ViewContext<'_>, _path: &Path) -> Option<ExtensionMsg> {
        None
    }

    /// What the status bar shows while this full-window surface is on
    /// screen (#4109): a text at each end, and the zoom and the cursor of
    /// the view the surface draws. Only a full-window surface is asked.
    /// Pure, like [`Self::view`]. The bar shows only what is supplied, so
    /// `None`, the default, gives an empty bar, never the readouts of the
    /// editor the surface covers.
    fn status_readout(&self, _cx: ViewContext<'_>) -> Option<StatusReadout> {
        None
    }

    /// The message a key press sends to this surface while it has the
    /// keyboard (#4151), asked once per press: a full-window surface on
    /// screen, a dock panel of the main window while the pointer is over
    /// its body and no full-window surface is up, or a panel in a window of
    /// its own for a key typed there. Only keys nothing else took are
    /// asked: a focused text field keeps its keys, Esc goes to
    /// [`Self::escape`], and the host's fixed keys and open dialogs and
    /// menus come first. `Some` uses the key, routed as a message the view
    /// sent, and the keymap does not see it. Pure, like [`Self::view`].
    /// `None` by default: the key goes on to the keymap as before.
    fn key_pressed(&self, _cx: ViewContext<'_>, _press: &KeyPress) -> Option<ExtensionMsg> {
        None
    }
}

/// What a full-window surface puts on the status bar (#4109): a text at the
/// left, a text at the right, and the zoom and the cursor of the view it
/// draws. While a surface covers the window the bar shows only what it
/// supplies here; a value left unset is not on the bar. Marked
/// `#[non_exhaustive]` so it can grow; build it with [`Self::new`] and the
/// `with_` methods.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct StatusReadout {
    /// The zoom of the view, in percent.
    pub zoom_percent: Option<f64>,
    /// The cursor over the view, in mm.
    pub cursor_mm: Option<(f64, f64)>,
    /// The text at the left of the bar.
    pub left: Option<Translatable>,
    /// The text at the right of the bar, before the zoom.
    pub right: Option<Translatable>,
}

impl StatusReadout {
    /// A readout with nothing set.
    pub fn new() -> Self {
        Self::default()
    }

    /// The zoom of the view, in percent.
    #[must_use]
    pub fn with_zoom_percent(mut self, zoom_percent: f64) -> Self {
        self.zoom_percent = Some(zoom_percent);
        self
    }

    /// The cursor over the view, in mm.
    #[must_use]
    pub fn with_cursor_mm(mut self, x: f64, y: f64) -> Self {
        self.cursor_mm = Some((x, y));
        self
    }

    /// The text at the left of the bar: a catalog message, the extension's
    /// own included.
    #[must_use]
    pub fn with_left(mut self, text: impl Into<Translatable>) -> Self {
        self.left = Some(text.into());
        self
    }

    /// The text at the right of the bar, before the zoom.
    #[must_use]
    pub fn with_right(mut self, text: impl Into<Translatable>) -> Self {
        self.right = Some(text.into());
        self
    }
}

/// The title bar item an extension draws (#3072): a compact control and
/// the popover that opens below it.
///
/// The title bar owns the control's square and its press, which opens and
/// closes the popover; [`Self::control`] draws only what is inside the
/// square (an icon, a short text, a badge) and is clipped to it, so it never
/// draws over the built-in chrome. The popover is drawn below the item
/// while it is open and may hold controls of its own, whose messages reach
/// [`Self::update`] through [`ExtensionMsg::for_view`] and the item's key.
/// An item added with a `TitleBarItemShape` may also show a text after the
/// square, and a split item's body press reaches [`Self::update`] as
/// `TitleBarBodyPressed` (#4039).
pub trait TitleBarView: Send + 'static {
    /// Draw the inside of the control's square. Pure: no IO and no
    /// mutation. Its own presses are not delivered: the square's press
    /// toggles the popover.
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg>;

    /// Draw the popover. Pure: no IO and no mutation.
    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg>;

    /// Called with each message addressed to the item's key. Does nothing
    /// by default.
    fn update(&mut self, _message: ExtensionMsg) -> Task<Message> {
        Task::none()
    }

    /// The text after the control of an item sized to its content (#4039),
    /// asked each time the title bar is drawn and measured. Pure, like
    /// [`Self::control`]. `None`, the default, keeps the text the item was
    /// added with. Not asked for an item added without a text.
    fn text(&self, _cx: ViewContext<'_>) -> Option<Localized> {
        None
    }

    /// Whether the item is hidden now (#4039): a hidden item takes no
    /// width in the title bar, draws nothing and gets no press, from the
    /// mouse or from a command; its popover closes. Asked after each
    /// update; pure, like [`Self::control`]. Shown by default.
    fn is_hidden(&self, _cx: ViewContext<'_>) -> bool {
        false
    }

    /// Whether the item is drawn on (#4039): in the theme's selected fill
    /// and ink, as a selected chip or tab is, for a mode that is on. Asked
    /// each time the title bar is drawn; pure, like [`Self::control`].
    /// Off by default.
    fn is_on(&self, _cx: ViewContext<'_>) -> bool {
        false
    }

    /// The tooltip of the item's control or body now, worded at run time
    /// (a name, say). Asked each time the title bar is drawn; pure, like
    /// [`Self::control`]. The text is only shown as the tooltip. `None`,
    /// the default, shows the catalog label the item was added with. A
    /// split item's arrow keeps its menu label, and the item's catalog
    /// label still names it everywhere else (a menu row stays its own).
    fn tooltip(&self, _cx: ViewContext<'_>) -> Option<Localized> {
        None
    }
}

/// A New Project step or a Project Options section an extension draws
/// (#3073). It edits its extension's project data: the opaque value stored
/// under `extensions.<name>` in the `.snxprj` (#3074).
///
/// The value lives in the application model, not in the view: `view`
/// receives it (`None` while nothing is stored) and every message it sends
/// is the whole new value, which the application stores (in the New
/// Project draft, or in the project as one undo step).
pub trait ProjectDataView: Send + 'static {
    /// Draw the step or section for `value`. Pure: no IO and no mutation.
    fn view<'a>(
        &'a self,
        cx: ViewContext<'a>,
        value: Option<&serde_json::Value>,
    ) -> Element<'a, serde_json::Value>;
}
