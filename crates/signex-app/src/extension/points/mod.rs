//! The extension points: what one extension adds to the application.
//!
//! [`Extension::register`](super::Extension::register) fills an
//! [`ExtensionPoints`] once, when the extension is installed. Each point has a
//! file of its own with its entry type and its `add` method, and is listed in
//! `docs/EXTENSION_API.md`, "Extension points". Every point refuses with one
//! type, [`RegisterError`].
//!
//! Boundaries (ADR-0006): [`CatalogCommands`] is what the application core
//! sees, so it names no iced type. The other points are GUI adapters.

mod canvas_legend;
mod canvas_marks;
mod canvas_overlays;
mod commands;
mod error;
mod full_window;
mod menu_rows;
mod messages;
mod new_project;
mod panels;
mod preferences;
mod project_options;
mod queries;
mod start_screen;
mod title_bar;

pub(crate) use canvas_legend::LegendChanged;
pub use canvas_legend::{CanvasLegend, CanvasLegendSlot, CanvasLegends, LegendIcon};
pub use canvas_marks::{CanvasMark, CanvasMarkLayer, CanvasMarks, MarkAnchor, MarkStyle, MarkTone};
pub(crate) use canvas_marks::{DocumentKey, MarksChanged};
pub(crate) use canvas_overlays::OverlaysChanged;
pub use canvas_overlays::{
    CanvasOverlay, CanvasOverlayLayer, CanvasOverlays, OverlayPoint, OverlayShape, OverlayStroke,
};
pub use commands::{CatalogCommands, ExtensionCommand};
pub use error::RegisterError;
pub use full_window::{FullWindowSurfaceKind, FullWindowSurfaces, SurfaceChrome};
pub use menu_rows::{ActiveBarRow, MenuRoot, MenuRow, MenuRows, PcbBarGroup};
pub use messages::Messages;
pub use new_project::{NewProjectClosed, NewProjectDraft, NewProjectSteps};
pub use panels::PanelTabStrip;
pub use panels::{ExtensionPanelKind, PanelBodyMode, PanelChrome, Panels};
pub use preferences::{PreferenceTexts, PreferenceValues, Preferences};
pub use project_options::ProjectOptionsSections;
pub use queries::{ExtensionQuery, QueryInput};
pub use start_screen::{StartScreenSections, StartScreenSlot};
pub use title_bar::{TitleBarItemShape, TitleBarItems};

use super::{ExtensionId, ExtensionView};

/// Everything one extension registers, kept apart from every other
/// extension's.
#[derive(Debug)]
#[non_exhaustive]
pub struct ExtensionPoints {
    owner: ExtensionId,
    /// Catalog commands and queries, each with an id under the owner's
    /// `ext.<name>.` prefix.
    pub commands: CatalogCommands,
    /// Dock panels.
    pub panels: Panels,
    /// Rows in the menu bar and the Active Bar.
    pub menu_rows: MenuRows,
    /// Sections in the Start screen's extension slot.
    pub start_screen: StartScreenSections,
    /// Preferences.
    pub preferences: Preferences,
    /// The extension's own `.ftl` message files.
    pub messages: Messages,
    /// Mark layers drawn on sheet and board canvases (#3068).
    pub canvas_marks: CanvasMarks,
    /// Overlay layers of free geometry drawn on sheet and board canvases.
    pub canvas_overlays: CanvasOverlays,
    /// The one legend slot in a canvas's bottom-left corner (#4150).
    pub canvas_legend: CanvasLegends,
    /// Full-window surfaces (#3070).
    pub full_window: FullWindowSurfaces,
    /// Its title bar items, before the window controls (#3072, #3892).
    pub title_bar: TitleBarItems,
    /// Steps in the New Project dialog (#3073).
    pub new_project: NewProjectSteps,
    /// Sections in Project Options (#3073).
    pub project_options: ProjectOptionsSections,
}

/// Claim `id` for `owner`: refused when it is not under the owner's prefix,
/// is not an extension id (`ext.<name>.<snake_case>`, the one rule,
/// [`signex_commands::is_extension_id`]) or is `taken`. A refusal is also
/// pushed to `errors`, which install reads.
fn claim(
    owner: &ExtensionId,
    id: &str,
    taken: bool,
    errors: &mut Vec<RegisterError>,
) -> Result<(), RegisterError> {
    let refused = if !owner.owns(id) {
        RegisterError::NotOwned(id.to_owned())
    } else if !signex_commands::is_extension_id(id) {
        RegisterError::InvalidId(id.to_owned())
    } else if taken {
        RegisterError::Duplicate(id.to_owned())
    } else {
        return Ok(());
    };
    errors.push(refused.clone());
    Err(refused)
}

impl ExtensionPoints {
    pub(crate) fn new(owner: ExtensionId) -> Self {
        Self {
            commands: CatalogCommands::new(owner.clone()),
            panels: Panels::new(owner.clone()),
            menu_rows: MenuRows::new(owner.clone()),
            start_screen: StartScreenSections::new(owner.clone()),
            preferences: Preferences::new(owner.clone()),
            messages: Messages::new(owner.clone()),
            canvas_marks: CanvasMarks::new(owner.clone()),
            canvas_overlays: CanvasOverlays::new(owner.clone()),
            canvas_legend: CanvasLegends::new(owner.clone()),
            full_window: FullWindowSurfaces::new(owner.clone()),
            title_bar: TitleBarItems::new(owner.clone()),
            new_project: NewProjectSteps::new(owner.clone()),
            project_options: ProjectOptionsSections::new(owner.clone()),
            owner,
        }
    }

    /// The extension these registrations belong to. An extension keeps a
    /// copy to address its own [`ExtensionMsg`](super::ExtensionMsg)s.
    pub fn owner(&self) -> &ExtensionId {
        &self.owner
    }

    /// Did the extension register nothing at all?
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
            && self.panels.is_empty()
            && self.menu_rows.is_empty()
            && self.start_screen.is_empty()
            && self.preferences.is_empty()
            && self.messages.is_empty()
            && self.canvas_marks.is_empty()
            && self.canvas_overlays.is_empty()
            && self.canvas_legend.is_empty()
            && self.full_window.is_empty()
            && self.title_bar.is_empty()
            && self.new_project.is_empty()
            && self.project_options.is_empty()
    }

    /// The first addition a point refused, if any. Two checks need the
    /// whole registration and are made here: a panel, a Start-screen
    /// section, a title bar item, a mark layer and a full-window surface
    /// share one key space, since a message addressed to a key must reach
    /// one of them, so a key another one already uses is refused; and a menu
    /// or Active Bar row must run a command the extension added, in any
    /// order within `register`.
    pub(crate) fn first_error(&self) -> Option<RegisterError> {
        let recorded = self
            .commands
            .errors
            .iter()
            .chain(&self.panels.errors)
            .chain(&self.menu_rows.errors)
            .chain(&self.start_screen.errors)
            .chain(&self.preferences.errors)
            .chain(&self.messages.errors)
            .chain(&self.canvas_marks.errors)
            .chain(&self.canvas_overlays.errors)
            .chain(&self.canvas_legend.errors)
            .chain(&self.full_window.errors)
            .chain(&self.title_bar.errors)
            .chain(&self.new_project.errors)
            .chain(&self.project_options.errors)
            .next()
            .cloned();
        let is_panel = |key: &str| self.panels.find(key).is_some();
        let shared_key = || {
            let items = || self.title_bar.keys();
            let section = |key: &str| self.start_screen.keys().any(|taken| taken == key);
            let item = |key: &str| items().any(|taken| taken == key);
            let in_use = |key: &str| is_panel(key) || section(key) || item(key);
            let mark_layer = |key: &str| self.canvas_marks.keys().any(|taken| taken == key);
            let overlay_layer = |key: &str| self.canvas_overlays.keys().any(|taken| taken == key);
            self.start_screen
                .keys()
                .chain(items())
                .find(|key| is_panel(key))
                .or_else(|| items().find(|key| section(key)))
                .or_else(|| self.canvas_marks.keys().find(|key| in_use(key)))
                .or_else(|| {
                    self.canvas_overlays
                        .keys()
                        .find(|key| in_use(key) || mark_layer(key))
                })
                .or_else(|| {
                    self.full_window
                        .kinds()
                        .map(|k| k.key())
                        .find(|key| in_use(key) || mark_layer(key) || overlay_layer(key))
                })
                .or_else(|| {
                    let surface = |key: &str| self.full_window.kinds().any(|k| k.key() == key);
                    self.canvas_legend.keys().find(|key| {
                        in_use(key) || mark_layer(key) || overlay_layer(key) || surface(key)
                    })
                })
                .map(|key| RegisterError::Duplicate(key.to_owned()))
        };
        let unregistered_row = || {
            self.menu_rows
                .commands()
                .find(|command| self.commands.get(command.as_str()).is_none())
                .map(|command| RegisterError::NotRegistered(command.as_str().to_owned()))
        };
        recorded.or_else(shared_key).or_else(unregistered_row)
    }

    /// The panel, section or full-window surface `key`'s view hooks, to
    /// update it.
    pub(crate) fn view_mut(&mut self, key: &str) -> Option<&mut (dyn ExtensionView + 'static)> {
        if self.panels.find(key).is_some() {
            return self.panels.view_mut(key);
        }
        if self.full_window.find(key).is_some() {
            return self.full_window.view_mut(key);
        }
        self.start_screen.view_mut(key)
    }
}
