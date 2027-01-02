//! Opening a child sheet by descending through one of its sheet symbols, and
//! remembering which one (#1133): "Current page" and the print preview print
//! the designators of the placement the user came through, not a guess.

use std::path::PathBuf;

use iced::Task;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::super::super::*;
use super::sheet_open::SheetOpen;

/// What a descent does when the sheet symbol's file is not on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnMissingFile {
    /// Offer Create Sheet for it (#1275).
    OfferCreate,
    /// Log why and open nothing (#2847).
    Refuse,
}

/// Say why a sheet symbol's file cannot be opened, in the words Properties
/// and the context menu use.
pub(super) fn log_missing_sheet_refused(path: &std::path::Path) {
    let reason = signex_i18n::I18n::en_us()
        .message_plain(signex_i18n::ids::PROPERTIES_SHEET_OPEN_MISSING, &[]);
    crate::diagnostics::log_warning(format!("{reason} ({})", path.display()));
}

impl Signex {
    /// The file a sheet symbol on the sheet at `parent` resolves to. Lexical
    /// only: it reads no disk, and a refused reference has none.
    pub(crate) fn child_sheet_file(
        parent: &std::path::Path,
        filename: &str,
    ) -> Option<std::path::PathBuf> {
        child_sheet_file(parent, filename)
    }

    /// Open Sheet (double-click, context menu, Enter on a selection, the
    /// harness panel's Go to): open the file `sheet_symbol` references and
    /// record that placement. A missing file is refused with its reason;
    /// Create Sheet is its own action.
    pub(crate) fn open_sheet_through_symbol(
        &mut self,
        sheet_symbol: Uuid,
        filename: &str,
    ) -> Task<Message> {
        open_sheet_through_symbol(self, sheet_symbol, filename)
    }

    /// The Create Sheet route: open the file `sheet_symbol` references, or
    /// offer to create it when it is missing (#1275).
    pub(crate) fn descend_through_sheet_symbol(
        &mut self,
        sheet_symbol: Uuid,
        filename: &str,
    ) -> Task<Message> {
        descend_through_sheet_symbol(self, sheet_symbol, filename)
    }

    /// Whether the file of the first selected sheet symbol in `window` is one
    /// the project tree marks as missing. Reads only the probed facts, never
    /// the disk.
    pub(crate) fn selected_sheet_file_missing(&self, window: iced::window::Id) -> bool {
        selected_sheet_file_missing(self, window)
    }

    /// Show the file `sheet_symbol` references and record that placement. A
    /// sheet already open is focused at once; otherwise the file is read on a
    /// worker and the tab is installed, and the placement recorded, when it
    /// arrives. `on_missing` says what a file not on disk does. A device
    /// sheet symbol opens its library sheet, read-only, from its library
    /// (#3511), never a project file of its link's path.
    fn descend(
        &mut self,
        sheet_symbol: Uuid,
        filename: &str,
        on_missing: OnMissingFile,
    ) -> Task<Message> {
        descend(self, sheet_symbol, filename, on_missing)
    }

    /// A descent an undocked window queued, landing on the main window. The
    /// window or its sheet can have changed since the click (closed, shows
    /// another sheet, the symbol edited away or re-pointed, the sheet entered
    /// through another placement): then nothing is opened, and the Messages
    /// panel says why.
    pub(crate) fn descend_requested(
        &mut self,
        window: iced::window::Id,
        from: &std::path::Path,
        symbol: Uuid,
        path: PathBuf,
        placement: Option<InstancePath>,
    ) -> Task<Message> {
        descend_requested(self, window, from, symbol, path, placement)
    }

    /// Why a queued descent no longer applies, `None` while it still does.
    fn descent_no_longer_applies(
        &self,
        window: iced::window::Id,
        from: &std::path::Path,
        symbol: Uuid,
        path: &std::path::Path,
        placement: &Option<InstancePath>,
    ) -> Option<&'static str> {
        descent_no_longer_applies(self, window, from, symbol, path, placement)
    }

    /// The rest of a descent once the child's path and placement are known:
    /// focus the sheet if it is open, else read it on a worker.
    pub(crate) fn descend_to_child_sheet(
        &mut self,
        sheet_symbol: Uuid,
        path: PathBuf,
        placement: Option<InstancePath>,
    ) -> Task<Message> {
        descend_to_child_sheet(self, sheet_symbol, path, placement)
    }

    pub(super) fn record_descent_placement(
        &mut self,
        path: PathBuf,
        placement: Option<InstancePath>,
    ) {
        record_descent_placement(self, path, placement)
    }

    /// The focused sheet's own placement: the one recorded when it was
    /// descended into, else the root chain when the cached Navigator hierarchy
    /// starts a walk at it (the root, or a page nothing references). `None`
    /// for a referenced sheet opened directly, whose copy is unknown. Reads
    /// only state already in the Model: no file is touched.
    fn focused_sheet_placement(&self) -> Option<InstancePath> {
        focused_sheet_placement(self)
    }

    /// The placement the sheet at `active` is shown through (see
    /// [`Self::focused_sheet_placement`]).
    /// The Navigator hierarchy is read from `ctx`, the panel context of the
    /// window the sheet is shown in.
    fn shown_placement_of(
        &self,
        active: &std::path::Path,
        ctx: &crate::panels::PanelContext,
    ) -> Option<InstancePath> {
        shown_placement_of(self, active, ctx)
    }
}

fn child_sheet_file(parent: &std::path::Path, filename: &str) -> Option<std::path::PathBuf> {
    crate::app::project_sheets::resolve_child_reference_quiet(parent.parent()?, filename).ok()
}

fn open_sheet_through_symbol(
    app: &mut Signex,
    sheet_symbol: Uuid,
    filename: &str,
) -> Task<Message> {
    app.descend(sheet_symbol, filename, OnMissingFile::Refuse)
}

fn descend_through_sheet_symbol(
    app: &mut Signex,
    sheet_symbol: Uuid,
    filename: &str,
) -> Task<Message> {
    app.descend(sheet_symbol, filename, OnMissingFile::OfferCreate)
}

fn selected_sheet_file_missing(app: &Signex, window: iced::window::Id) -> bool {
    let canvas = app.interaction_state.canvas_for_window(window);
    let Some(item) = canvas
        .selected
        .iter()
        .find(|item| item.kind == signex_types::schematic::SelectedKind::ChildSheet)
    else {
        return false;
    };
    let Some(parent) = app
        .document_state
        .sheet_path_for_window(window, &app.ui_state)
    else {
        return false;
    };
    let Some(engine) = app.document_state.engines.get(parent) else {
        return false;
    };
    let projects = &app.panel_ctx_for(window).projects;
    (engine.document().child_sheets.iter())
        .find(|sheet| sheet.uuid == item.uuid)
        .and_then(|sheet| Signex::child_sheet_file(parent, &sheet.filename))
        .is_some_and(|file| crate::panels::sheet_file_missing(projects, &file))
}

fn descend(
    app: &mut Signex,
    sheet_symbol: Uuid,
    filename: &str,
    on_missing: OnMissingFile,
) -> Task<Message> {
    let link = app.document_state.active_engine().and_then(|engine| {
        let document = engine.document();
        let symbol = document
            .child_sheets
            .iter()
            .find(|s| s.uuid == sheet_symbol)?;
        symbol.library_sheet.clone()
    });
    if let Some(link) = link {
        return app.open_device_sheet(link);
    }
    let Some(path) = app.resolve_child_sheet_path(filename) else {
        return Task::none();
    };
    let placement = app
        .focused_sheet_placement()
        .map(|placement| placement.child(sheet_symbol));
    // An undocked window cannot switch sheets inside its swap. Its sheet
    // symbol and placement are resolved here, against the window's sheet;
    // the open itself is queued to run on the main window afterwards.
    if app.interaction_state.acting_window.is_some() {
        let path = app.resolve_held_spelling_now(path);
        // An open child counts even before it has a file on disk.
        let open = app.document_state.engines.contains_key(&path)
            || app.document_state.tabs.iter().any(|tab| tab.path == path);
        if !open && !path.exists() {
            match on_missing {
                OnMissingFile::Refuse => log_missing_sheet_refused(&path),
                OnMissingFile::OfferCreate => {
                    crate::diagnostics::log_warning(missing_sheet_in_window_line(&path));
                }
            }
            return Task::none();
        }
        let (Some(window), Some(from)) = (
            app.interaction_state.acting_window,
            app.sheet_in_view().map(std::path::Path::to_path_buf),
        ) else {
            debug_assert!(false, "an acting window always has an active path");
            crate::diagnostics::log_warning(
                "The descent was not done: the window has no sheet shown.",
            );
            return Task::none();
        };
        return Task::done(Message::Project(ProjectMsg::DescendRequested {
            window,
            from,
            symbol: sheet_symbol,
            path,
            placement,
        }));
    }
    match on_missing {
        OnMissingFile::OfferCreate => app.descend_to_child_sheet(sheet_symbol, path, placement),
        OnMissingFile::Refuse => {
            let mut open = SheetOpen::at(placement);
            open.refuse_missing = true;
            app.open_sheet(path, open)
        }
    }
}

fn descend_requested(
    app: &mut Signex,
    window: iced::window::Id,
    from: &std::path::Path,
    symbol: Uuid,
    path: PathBuf,
    placement: Option<InstancePath>,
) -> Task<Message> {
    if let Some(why) = app.descent_no_longer_applies(window, from, symbol, &path, &placement) {
        crate::diagnostics::log_warning(refused_descent_line(why, &path));
        return Task::none();
    }
    app.descend_to_child_sheet(symbol, path, placement)
}

fn descent_no_longer_applies(
    app: &Signex,
    window: iced::window::Id,
    from: &std::path::Path,
    symbol: Uuid,
    path: &std::path::Path,
    placement: &Option<InstancePath>,
) -> Option<&'static str> {
    use crate::app::state::WindowKind;
    if !app.is_document_window(window) {
        return Some("the window it started in has closed");
    }
    if !matches!(
        app.ui_state.windows.get(&window),
        Some(WindowKind::UndockedTab { path, .. }) if path == from
    ) {
        return Some("the window shows another sheet now");
    }
    let child = app
        .document_state
        .engines
        .get(from)?
        .document()
        .child_sheets
        .iter()
        .find(|child| child.uuid == symbol);
    let Some(child) = child else {
        return Some("the sheet symbol is gone from the sheet");
    };
    let resolved = from
        .parent()
        .and_then(|dir| crate::app::project_sheets::resolve_child_reference(dir, &child.filename))
        .map(|resolved| app.resolve_held_spelling(resolved));
    if resolved.as_deref() != Some(path) {
        return Some("the sheet symbol references another file now");
    }
    let shown = app.shown_placement_of(from, app.panel_ctx_for(window));
    if shown.map(|p| p.child(symbol)) != *placement {
        return Some("the sheet is entered through another placement now");
    }
    None
}

fn descend_to_child_sheet(
    app: &mut Signex,
    sheet_symbol: Uuid,
    path: PathBuf,
    placement: Option<InstancePath>,
) -> Task<Message> {
    let mut open = SheetOpen::at(placement);
    open.create_for = Some(sheet_symbol);
    app.open_sheet(path, open)
}

fn record_descent_placement(app: &mut Signex, path: PathBuf, placement: Option<InstancePath>) {
    let switched = app.document_view.tab_placements.get(&path) != placement.as_ref();
    app.document_view.tab_placements.record(&path, placement);
    // Jumping within the shown placement keeps an open edit's text, and so
    // does a switch of another sheet's (#4571).
    let typed = app.sheet_of_typed_text();
    if switched && typed.is_none_or(|sheet| sheet == path) {
        app.close_text_edit("the sheet is shown through another placement now");
    }
    // The canvas draws the designators of the placement just recorded.
    app.refresh_canvas_designators();
    app.refresh_canvas_not_fitted();
    // The net highlight is per placement: show it for this one.
    app.sync_net_highlight_to_canvases();
}

fn focused_sheet_placement(app: &Signex) -> Option<InstancePath> {
    // Inside a window's canvas event the sheet in view is the window's,
    // while `active_tab` is still the main window's.
    let active = app
        .sheet_in_view()
        .map(std::path::Path::to_path_buf)
        .or_else(|| app.active_tab_path())?;
    app.shown_placement_of(&active, &app.document_view.panel_ctx)
}

fn shown_placement_of(
    app: &Signex,
    active: &std::path::Path,
    ctx: &crate::panels::PanelContext,
) -> Option<InstancePath> {
    if let Some(recorded) = app.document_view.tab_placements.get(active) {
        return Some(recorded.clone());
    }
    let hierarchy = ctx.navigator.hierarchy.as_ref()?;
    hierarchy.starts_a_walk(active).then(InstancePath::root)
}

/// The Messages line for a queued descent that no longer applies. The reason
/// comes before the path because the Messages panel cuts a line at 160 bytes.
pub(crate) fn refused_descent_line(why: &str, path: &std::path::Path) -> String {
    format!(
        "The descent was not done: {why}. Repeat it in the window that shows the sheet. Sheet: {}",
        path.display()
    )
}

/// The Messages line for a missing child sheet met from an undocked window,
/// reason first for the same 160-byte cut.
pub(crate) fn missing_sheet_in_window_line(path: &std::path::Path) -> String {
    format!(
        "The sheet is missing; open its parent sheet in the main window to create it. Sheet: {}",
        path.display()
    )
}

#[cfg(test)]
mod tests {
    /// #3083: the missing-sheet line keeps its advice after compaction.
    #[test]
    fn a_missing_sheet_line_keeps_its_advice_after_compaction() {
        let path = std::path::PathBuf::from(format!("/{}/child.snxsch", "d".repeat(200)));
        let line = super::missing_sheet_in_window_line(&path);
        let out = crate::diagnostics::compact_message(&line);
        assert_ne!(out, line, "the line must need compacting");
        assert!(
            out.contains("open its parent sheet in the main window to create it"),
            "{out}"
        );
    }

    #[test]
    fn a_refused_descent_line_keeps_its_reason_after_compaction() {
        let why = "the sheet is entered through another placement now";
        let path = std::path::PathBuf::from(format!("/{}/child.snxsch", "d".repeat(200)));
        let line = super::refused_descent_line(why, &path);
        let out = crate::diagnostics::compact_message(&line);
        assert_ne!(out, line, "the line must need compacting");
        assert!(out.contains(why), "{out}");
    }
}
