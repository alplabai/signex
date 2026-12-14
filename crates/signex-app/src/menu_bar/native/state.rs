//! The native menu's state in the Model: whether the system menu bar could
//! be built, and the last menu built with the inputs it was built from.
//!
//! The iced runtime asks for the menu after every `update` batch (every
//! canvas mouse move too), so `NativeMenuState::menu` rebuilds it only when
//! an input the menu reads changed.

#[cfg(test)]
use std::cell::Cell;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use crate::app::Message;
use crate::app::command::CommandContext;
use crate::diagnostics::log_warning;
use crate::keymap::CompiledKeymap;
use crate::panels::PanelKind;

/// Everything the menu is built from: the enablement facts of the focused
/// window, the recent projects, whether a confirm dialog locks the model
/// rows, the open panels, the keymap the shortcut text comes from, and the
/// locale the titles render in. The keymap and the locale are replaced,
/// never edited, so pointer identity says whether they changed.
#[derive(Debug, Clone)]
pub(crate) struct MenuInputs {
    commands: CommandContext,
    recent: Vec<PathBuf>,
    locked: bool,
    open_panels: Vec<PanelKind>,
    keymap: Option<Arc<CompiledKeymap>>,
    i18n: Arc<signex_i18n::I18n>,
    /// Cross Select Mode is on: its Tools row shows a check mark (#1312).
    cross_select: bool,
    /// The Notebook badges are shown: their View row shows a check mark
    /// (mockup row 197).
    notebook_badges: bool,
    /// The sheet keepouts are drawn: their View row shows a check mark
    /// (#3666).
    sheet_keepouts: bool,
    /// What Design ▸ Update PCB Document names (#1312).
    pcb_sync: Option<crate::app::update_pcb::PcbSyncLabel>,
    /// What View ▸ Window ▸ Layouts lists (mockup row 166).
    layouts: crate::workspace_layouts::LayoutsMenu,
    /// The rows the installed extensions add (#2495).
    extension_rows: Vec<crate::extension::points::MenuRow>,
    /// The installed extensions' panels, under View ▸ Extensions (#2495).
    extension_panels: Vec<crate::extension::points::ExtensionPanelKind>,
    /// The names of Tools ▸ External Tools.
    external_tools: Vec<String>,
}

impl PartialEq for MenuInputs {
    fn eq(&self, other: &Self) -> bool {
        self.commands == other.commands
            && self.recent == other.recent
            && self.locked == other.locked
            && self.open_panels == other.open_panels
            && self.cross_select == other.cross_select
            && self.notebook_badges == other.notebook_badges
            && self.sheet_keepouts == other.sheet_keepouts
            && self.pcb_sync == other.pcb_sync
            && self.layouts == other.layouts
            && self.extension_rows == other.extension_rows
            && self.extension_panels == other.extension_panels
            && self.external_tools == other.external_tools
            && match (&self.keymap, &other.keymap) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
            && Arc::ptr_eq(&self.i18n, &other.i18n)
    }
}

impl Eq for MenuInputs {}

impl MenuInputs {
    pub(crate) fn new(
        commands: CommandContext,
        recent: &[PathBuf],
        locked: bool,
        open_panels: Vec<PanelKind>,
        i18n: Arc<signex_i18n::I18n>,
    ) -> Self {
        Self {
            commands,
            recent: recent.to_vec(),
            locked,
            open_panels,
            keymap: None,
            i18n,
            cross_select: true,
            notebook_badges: true,
            sheet_keepouts: false,
            pcb_sync: None,
            layouts: Default::default(),
            extension_rows: Vec::new(),
            extension_panels: Vec::new(),
            external_tools: Vec::new(),
        }
    }

    pub(crate) fn with_notebook_badges(mut self, shown: bool) -> Self {
        self.notebook_badges = shown;
        self
    }

    pub(crate) fn notebook_badges(&self) -> bool {
        self.notebook_badges
    }

    pub(crate) fn with_sheet_keepouts(mut self, shown: bool) -> Self {
        self.sheet_keepouts = shown;
        self
    }

    pub(crate) fn sheet_keepouts(&self) -> bool {
        self.sheet_keepouts
    }

    pub(crate) fn with_layouts(mut self, layouts: crate::workspace_layouts::LayoutsMenu) -> Self {
        self.layouts = layouts;
        self
    }

    pub(crate) fn with_extension_rows(
        mut self,
        rows: Vec<crate::extension::points::MenuRow>,
    ) -> Self {
        self.extension_rows = rows;
        self
    }

    pub(super) fn extension_rows(&self) -> &[crate::extension::points::MenuRow] {
        &self.extension_rows
    }

    pub(crate) fn with_extension_panels(
        mut self,
        panels: Vec<crate::extension::points::ExtensionPanelKind>,
    ) -> Self {
        self.extension_panels = panels;
        self
    }

    pub(super) fn extension_panels(&self) -> &[crate::extension::points::ExtensionPanelKind] {
        &self.extension_panels
    }

    pub(crate) fn with_external_tools(mut self, names: Vec<String>) -> Self {
        self.external_tools = names;
        self
    }

    pub(super) fn external_tools(&self) -> &[String] {
        &self.external_tools
    }

    pub(super) fn layouts(&self) -> &crate::workspace_layouts::LayoutsMenu {
        &self.layouts
    }

    pub(crate) fn with_pcb_sync(
        mut self,
        label: Option<crate::app::update_pcb::PcbSyncLabel>,
    ) -> Self {
        self.pcb_sync = label;
        self
    }

    pub(crate) fn pcb_sync(&self) -> Option<crate::app::update_pcb::PcbSyncLabel> {
        self.pcb_sync.clone()
    }

    pub(crate) fn with_cross_select(mut self, on: bool) -> Self {
        self.cross_select = on;
        self
    }

    pub(crate) fn cross_select(&self) -> bool {
        self.cross_select
    }

    pub(crate) fn with_keymap(mut self, keymap: Arc<CompiledKeymap>) -> Self {
        self.keymap = Some(keymap);
        self
    }

    pub(super) fn keymap(&self) -> Option<Arc<CompiledKeymap>> {
        self.keymap.clone()
    }

    pub(super) fn i18n(&self) -> Arc<signex_i18n::I18n> {
        Arc::clone(&self.i18n)
    }

    pub(super) fn locked(&self) -> bool {
        self.locked
    }

    pub(super) fn commands(&self) -> CommandContext {
        self.commands
    }

    pub(super) fn open_panels(&self) -> &[PanelKind] {
        &self.open_panels
    }

    pub(super) fn recent(&self) -> &[PathBuf] {
        &self.recent
    }
}

#[derive(Debug, Default)]
pub(crate) struct NativeMenuState {
    /// The system menu bar could not be built; the in-window row stays.
    /// Sticky: a later successful menu does not bring the system bar back
    /// mid-session.
    failed: bool,
    /// The last menu built and the inputs it came from. A view-style cache
    /// behind `&self`: the runtime asks for the menu through `&Signex`.
    built: RefCell<Option<(MenuInputs, iced::menu::Menu<Message>)>>,
    #[cfg(test)]
    builds: Cell<usize>,
}

impl NativeMenuState {
    /// The menu for `inputs`: the last one built when `inputs` are the same,
    /// else a new one.
    pub(crate) fn menu(&self, inputs: MenuInputs) -> iced::menu::Menu<Message> {
        let mut built = self.built.borrow_mut();
        if let Some((seen, menu)) = built.as_ref()
            && *seen == inputs
        {
            return menu.clone();
        }
        let menu = super::build_for(&inputs);
        #[cfg(test)]
        self.builds.set(self.builds.get() + 1);
        *built = Some((inputs, menu.clone()));
        menu
    }

    /// How many times the menu was built, not served from the cache (tests).
    #[cfg(test)]
    pub(crate) fn builds(&self) -> usize {
        self.builds.get()
    }

    /// The iced runtime reported that the system menu bar cannot be built:
    /// let the in-window row come back, and say why in the Messages panel.
    pub(crate) fn fall_back(&mut self, reason: &str) {
        self.failed = true;
        log_warning(format!(
            "Main menu: could not build the system menu bar ({reason}); using the in-window menu"
        ));
    }

    /// Whether the in-window menu row is left out: on macOS the system menu
    /// bar carries the menus from the first frame on (the row would flash
    /// until the first install), unless building it failed.
    pub(crate) fn hides_in_window_menu(&self) -> bool {
        cfg!(target_os = "macos") && !self.failed
    }

    /// Whether building the system menu bar was reported as failed (tests).
    #[cfg(test)]
    pub(crate) fn has_failed(&self) -> bool {
        self.failed
    }
}
