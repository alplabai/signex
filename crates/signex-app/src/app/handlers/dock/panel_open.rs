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
        show_panel(self, kind)
    }

    /// Whether `kind` is open anywhere: docked, floating, or detached.
    /// The one answer both the toggle shortcuts and the status-bar
    /// panel list's check marks read, so they cannot disagree.
    /// An alias row counts as open while the Library panel is open in its
    /// kind.
    pub(crate) fn is_panel_open(&self, kind: PanelKind) -> bool {
        is_panel_open(self, kind)
    }

    /// Whether `kind` is on screen: a detached window, a floating panel or
    /// the front tab of an expanded dock region. A panel docked behind
    /// another tab, or in a collapsed region, is open but not shown.
    pub(crate) fn is_panel_shown(&self, kind: PanelKind) -> bool {
        is_panel_shown(self, kind)
    }

    /// [`Self::is_panel_shown`], less a docked panel while a full-window
    /// surface takes the docks' place (#4039): what the person sees now.
    pub(crate) fn is_panel_on_screen(&self, kind: PanelKind) -> bool {
        is_panel_on_screen(self, kind)
    }

    /// Every panel kind that is open somewhere, in `ALL_PANELS` order.
    pub(crate) fn open_panels(&self) -> Vec<PanelKind> {
        open_panels(self)
    }

    /// The panel shortcuts' behaviour (#103): open the panel when it is
    /// closed, close it when it is open and in front, and bring it to
    /// the front when it is open but hidden behind another tab or a
    /// collapsed region. A detached panel is a window of its own and is
    /// only ever raised: this has no way to know whether it has focus.
    /// An alias row toggles the Library panel while it shows the alias's
    /// kind, and switches it to that kind otherwise.
    pub(crate) fn toggle_panel(&mut self, kind: PanelKind) -> Task<Message> {
        toggle_panel(self, kind)
    }

    /// Hide `kind` wherever it is (#4039): closed in the dock, docked (in
    /// front or not) or floating. A detached panel's window is closed, as
    /// the person's close of that window does, which docks the panel again.
    pub(crate) fn close_panel_anywhere(&mut self, kind: PanelKind) -> Task<Message> {
        close_panel_anywhere(self, kind)
    }

    /// The kind the Library panel shows for the main window's active tab.
    pub(crate) fn library_panel_kind(&self) -> crate::library::state::LibraryPanelKind {
        library_panel_kind(self)
    }

    /// Show `kind` in the Library panel while the active tab stays active
    /// (a kind chip, or an alias row of the panel list).
    pub(crate) fn pick_library_panel_kind(
        &mut self,
        kind: crate::library::state::LibraryPanelKind,
    ) {
        pick_library_panel_kind(self, kind)
    }

    /// The OS window hosting `kind` as a detached panel, if any.
    fn detached_panel_window(&self, kind: PanelKind) -> Option<iced::window::Id> {
        detached_panel_window(self, kind)
    }
}

fn show_panel(app: &mut Signex, kind: PanelKind) -> Task<Message> {
    if let Some(alias_kind) = kind.library_alias() {
        app.pick_library_panel_kind(alias_kind);
        return app.show_panel(PanelKind::Library);
    }
    // Layer Stack is a document tab (DECISIONS 2026-11-18, mockup row
    // 105): its panel-list row and command open the tab.
    if kind == PanelKind::LayerStack {
        app.open_layer_stack_tab();
        return Task::none();
    }
    // Export Jobs is a document tab too (mockup row 114): its row opens
    // the project's `.snxout`, or focuses it.
    if kind == PanelKind::OutputJobs {
        return app.open_project_output_job();
    }
    // BOM Studio is a document tab too (#2793, DECISIONS 2026-12-06):
    // its row opens the project's tab, or focuses it.
    if kind == PanelKind::BomStudio {
        return app.open_bom_studio_for_active_project();
    }
    // On a board, Net Classes is a mode of the PCB panel (mockup row 106).
    if kind == PanelKind::NetClasses && app.has_active_pcb() {
        app.document_view.panel_ctx.pcb_panel.mode = crate::panels::PcbPanelMode::NetClasses;
        return app.show_panel(PanelKind::PcbNets);
    }
    if let Some(window_id) = app.detached_panel_window(kind) {
        // The panel is a window of its own. Docking a second copy
        // would render the same panel twice on two screens.
        return iced::window::gain_focus(window_id);
    }
    app.document_view.dock.show_panel(kind);
    // Opening from the View menu used to skip this while opening
    // from the panel list persisted — so which entry point you
    // used decided whether the layout survived a restart.
    app.persist_dock_layout_soon()
}

fn is_panel_open(app: &Signex, kind: PanelKind) -> bool {
    if let Some(alias_kind) = kind.library_alias() {
        return app.is_panel_open(PanelKind::Library) && app.library_panel_kind() == alias_kind;
    }
    app.document_view.dock.locate(kind).is_some() || app.detached_panel_window(kind).is_some()
}

fn is_panel_shown(app: &Signex, kind: PanelKind) -> bool {
    app.detached_panel_window(kind).is_some() || app.document_view.dock.is_frontmost(kind)
}

fn is_panel_on_screen(app: &Signex, kind: PanelKind) -> bool {
    if app.detached_panel_window(kind).is_some() {
        return true;
    }
    match app.document_view.dock.locate(kind) {
        // Floating panels paint over a surface too.
        Some(crate::dock::PanelSite::Floating(_)) => true,
        Some(crate::dock::PanelSite::Docked(..)) => {
            app.full_window_surface().is_none() && app.document_view.dock.is_frontmost(kind)
        }
        None => false,
    }
}

fn open_panels(app: &Signex) -> Vec<PanelKind> {
    crate::panels::ALL_PANELS
        .iter()
        .copied()
        .filter(|&kind| app.is_panel_open(kind))
        .collect()
}

fn toggle_panel(app: &mut Signex, kind: PanelKind) -> Task<Message> {
    if let Some(alias_kind) = kind.library_alias() {
        if app.library_panel_kind() != alias_kind {
            return app.show_panel(kind);
        }
        return app.toggle_panel(PanelKind::Library);
    }
    let in_front =
        app.detached_panel_window(kind).is_none() && app.document_view.dock.is_frontmost(kind);
    if !in_front {
        return app.show_panel(kind);
    }
    app.document_view.dock.close_panel(kind);
    app.persist_dock_layout_soon()
}

fn close_panel_anywhere(app: &mut Signex, kind: PanelKind) -> Task<Message> {
    if let Some(window_id) = app.detached_panel_window(kind) {
        // The window's close would dock the panel again: it is closed in
        // the dock once this window is gone (`SecondaryWindowClosed`).
        let closing = &mut app.extensions.panel_windows_closing;
        if !closing.contains(&window_id) {
            closing.push(window_id);
        }
        return iced::window::close(window_id);
    }
    if !app.document_view.dock.close_panel(kind) {
        return Task::none();
    }
    app.persist_dock_layout_soon()
}

fn library_panel_kind(app: &Signex) -> crate::library::state::LibraryPanelKind {
    crate::library::panel::shown_kind(&app.library, &app.document_view.panel_ctx)
}

fn pick_library_panel_kind(app: &mut Signex, kind: crate::library::state::LibraryPanelKind) {
    let tab = crate::library::panel::panel_tab(&app.document_view.panel_ctx);
    app.library.library_panel.pick(kind, tab);
}

fn detached_panel_window(app: &Signex, kind: PanelKind) -> Option<iced::window::Id> {
    app.ui_state
        .windows
        .iter()
        .find(|(_, w)| matches!(w, crate::app::state::WindowKind::DetachedPanel(k) if *k == kind))
        .map(|(id, _)| *id)
}

#[cfg(test)]
#[path = "panel_open_tests.rs"]
mod tests;
