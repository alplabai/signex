//! The single "open panel X" entry point.

use iced::Task;

use crate::panels::PanelKind;

use super::super::super::*;

impl Signex {
    /// Open `kind`, or reveal it if it is already on screen.
    ///
    /// A panel kind exists at most once across the whole app (#641).
    /// It can live in one of three places, and this checks all of
    /// them before placing anything:
    ///
    /// - a detached OS window — raise that window,
    /// - somewhere in the dock — reveal it there (`DockArea::show_panel`
    ///   handles both docked tabs and floating panels),
    /// - nowhere — dock it at `PanelPosition::default_for(kind)`.
    ///
    /// Every open gesture routes through here: the View menu, the
    /// status-bar panel list, an ERC run surfacing its results, TAB
    /// during placement surfacing Properties.
    ///
    /// The SCH Library and Footprint Library rows are aliases (kept by
    /// Caner, 2026-11-20): they open the Library panel in their kind (mockup
    /// rows 120 and 121).
    pub(crate) fn show_panel(&mut self, kind: PanelKind) -> Task<Message> {
        if let Some(alias_kind) = kind.library_alias() {
            self.pick_library_panel_kind(alias_kind);
            return self.show_panel(PanelKind::Library);
        }
        // Layer Stack is a document tab (DECISIONS 2026-11-18, mockup row
        // 105): its panel-list row and command open the tab.
        if kind == PanelKind::LayerStack {
            self.open_layer_stack_tab();
            return Task::none();
        }
        // Export Jobs is a document tab too (mockup row 114): its row opens
        // the project's `.snxout`, or focuses it.
        if kind == PanelKind::OutputJobs {
            return self.open_project_output_job();
        }
        // BOM Studio is a document tab too (#2793, DECISIONS 2026-12-06):
        // its row opens the project's tab, or focuses it.
        if kind == PanelKind::BomStudio {
            return self.open_bom_studio_for_active_project();
        }
        // On a board, Net Classes is a mode of the PCB panel (mockup row 106).
        if kind == PanelKind::NetClasses && self.has_active_pcb() {
            self.document_view.panel_ctx.pcb_panel.mode = crate::panels::PcbPanelMode::NetClasses;
            return self.show_panel(PanelKind::PcbNets);
        }
        if let Some(window_id) = self.detached_panel_window(kind) {
            // The panel is a window of its own. Docking a second copy
            // would render the same panel twice on two screens.
            return iced::window::gain_focus(window_id);
        }
        self.document_view.dock.show_panel(kind);
        // Opening from the View menu used to skip this while opening
        // from the panel list persisted — so which entry point you
        // used decided whether the layout survived a restart.
        self.persist_dock_layout_soon()
    }

    /// Whether `kind` is open anywhere: docked, floating, or detached.
    /// The one answer both the toggle shortcuts and the status-bar
    /// panel list's check marks read, so they cannot disagree.
    /// An alias row counts as open while the Library panel is open in its
    /// kind.
    pub(crate) fn is_panel_open(&self, kind: PanelKind) -> bool {
        if let Some(alias_kind) = kind.library_alias() {
            return self.is_panel_open(PanelKind::Library)
                && self.library_panel_kind() == alias_kind;
        }
        self.document_view.dock.locate(kind).is_some() || self.detached_panel_window(kind).is_some()
    }

    /// Whether `kind` is on screen: a detached window, a floating panel or
    /// the front tab of an expanded dock region. A panel docked behind
    /// another tab, or in a collapsed region, is open but not shown.
    pub(crate) fn is_panel_shown(&self, kind: PanelKind) -> bool {
        self.detached_panel_window(kind).is_some() || self.document_view.dock.is_frontmost(kind)
    }

    /// Every panel kind that is open somewhere, in `ALL_PANELS` order.
    pub(crate) fn open_panels(&self) -> Vec<PanelKind> {
        crate::panels::ALL_PANELS
            .iter()
            .copied()
            .filter(|&kind| self.is_panel_open(kind))
            .collect()
    }

    /// The panel shortcuts' behaviour (#103): open the panel when it is
    /// closed, close it when it is open and in front, and bring it to
    /// the front when it is open but hidden behind another tab or a
    /// collapsed region. A detached panel is a window of its own and is
    /// only ever raised: this has no way to know whether it has focus.
    /// An alias row toggles the Library panel while it shows the alias's
    /// kind, and switches it to that kind otherwise.
    pub(crate) fn toggle_panel(&mut self, kind: PanelKind) -> Task<Message> {
        if let Some(alias_kind) = kind.library_alias() {
            if self.library_panel_kind() != alias_kind {
                return self.show_panel(kind);
            }
            return self.toggle_panel(PanelKind::Library);
        }
        let in_front = self.detached_panel_window(kind).is_none()
            && self.document_view.dock.is_frontmost(kind);
        if !in_front {
            return self.show_panel(kind);
        }
        self.document_view.dock.close_panel(kind);
        self.persist_dock_layout_soon()
    }

    /// The kind the Library panel shows for the main window's active tab.
    pub(crate) fn library_panel_kind(&self) -> crate::library::state::LibraryPanelKind {
        crate::library::panel::shown_kind(&self.library, &self.document_view.panel_ctx)
    }

    /// Show `kind` in the Library panel while the active tab stays active
    /// (a kind chip, or an alias row of the panel list).
    pub(crate) fn pick_library_panel_kind(
        &mut self,
        kind: crate::library::state::LibraryPanelKind,
    ) {
        let tab = crate::library::panel::panel_tab(&self.document_view.panel_ctx);
        self.library.library_panel.pick(kind, tab);
    }

    /// The OS window hosting `kind` as a detached panel, if any.
    fn detached_panel_window(&self, kind: PanelKind) -> Option<iced::window::Id> {
        self.ui_state
            .windows
            .iter()
            .find(
                |(_, w)| matches!(w, crate::app::state::WindowKind::DetachedPanel(k) if *k == kind),
            )
            .map(|(id, _)| *id)
    }
}

#[cfg(test)]
#[path = "panel_open_tests.rs"]
mod tests;
