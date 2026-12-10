//! The status bar of a Library Browser or component editor tab (#2262,
//! Caner, 2026-12-10): the table's state (rows shown of all, the selection,
//! whether a filter is on), or the part the editor shows, its lifecycle and
//! the counts of the editor's checks. The bar draws it in place of the
//! cursor, grid, tool and zoom, which such a tab has none of.

use signex_i18n::{I18n, Localized, ids, t};
use signex_library::RowId;

use super::super::super::*;
use crate::library::editor::CheckCounts;
use crate::library::state::EditorAddress;

impl Signex {
    /// The summary for `window_id`, `None` on any other tab.
    pub(crate) fn library_status(&self, window_id: iced::window::Id) -> Option<Localized> {
        let tab = self
            .document_state
            .tab_shown_in_window(window_id, &self.ui_state)?;
        let i18n = &self.ui_state.i18n;
        if let Some(path) = tab.kind.as_library_browser() {
            let lib = self.library.library_at(path)?;
            let browser = self.library.library_browsers.get(path)?;
            let status = crate::library::browser::browser_status(&self.library, lib, browser, i18n);
            let mut text = t!(
                i18n,
                ids::LIBRARY_STATUS_SUMMARY,
                "table" => status.table.as_str(),
                "shown" => status.shown,
                "total" => status.total
            );
            if browser.selected_row.is_some() {
                text = t!(
                    i18n,
                    ids::LIBRARY_STATUS_SELECTED,
                    "summary" => text.to_string(),
                    "selected" => 1usize
                );
            }
            if status.filtered {
                text = t!(i18n, ids::LIBRARY_STATUS_FILTERED, "summary" => text.to_string());
            }
            return Some(text);
        }
        let editor = tab.kind.as_component_editor()?;
        let address = EditorAddress::new(
            editor.library_path.clone(),
            editor.table.clone(),
            editor.row_id,
        );
        // The open editor's draft, which the header shows; else the saved
        // row, before the editor has loaded.
        let (pn, state, checks) = match self.row_editor(&address) {
            Some(open) => (
                open.draft.row.internal_pn.as_str().to_owned(),
                open.draft.row.state,
                crate::library::editor::check_counts(open, &self.library, &editor.library_path),
            ),
            None => {
                let row = self
                    .library
                    .library_at(&editor.library_path)?
                    .tables
                    .get(&editor.table)?
                    .iter()
                    .find(|row| RowId::from_uuid(row.row_id) == editor.row_id)?;
                (
                    row.internal_pn.as_str().to_owned(),
                    row.state,
                    CheckCounts::default(),
                )
            }
        };
        let lifecycle = crate::library::editor::kit::lifecycle_text(i18n, state);
        Some(component_summary(i18n, &pn, &lifecycle.to_string(), checks))
    }
}

/// A component editor tab's summary: the part and its lifecycle, then the
/// counts of the checks that ran, none when none ran.
fn component_summary(i18n: &I18n, pn: &str, lifecycle: &str, checks: CheckCounts) -> Localized {
    let summary = t!(i18n, ids::LIBRARY_STATUS_COMPONENT, "pn" => pn, "lifecycle" => lifecycle);
    match (checks.errors, checks.warnings) {
        (None, None) => summary,
        (Some(errors), None) => t!(
            i18n,
            ids::LIBRARY_STATUS_ERRORS,
            "summary" => summary.to_string(),
            "errors" => errors
        ),
        (None, Some(warnings)) => t!(
            i18n,
            ids::LIBRARY_STATUS_WARNINGS,
            "summary" => summary.to_string(),
            "warnings" => warnings
        ),
        (Some(errors), Some(warnings)) => t!(
            i18n,
            ids::LIBRARY_STATUS_CHECKS,
            "summary" => summary.to_string(),
            "errors" => errors,
            "warnings" => warnings
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::LibraryMessage;
    use crate::library::state::{LibraryBrowserState, OpenLibrary};

    const TABLE: &str = "R";

    /// An app whose main window shows a Library Browser tab on a one-row
    /// library, nothing selected.
    fn app_with_browser() -> (Signex, iced::window::Id, std::path::PathBuf, RowId) {
        let (mut app, _task) = Signex::new();
        let window = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(window);
        let root = std::path::PathBuf::from("status-lib.snxlib");
        let row = crate::library::component_preview::test_row();
        let row_id = RowId::from_uuid(row.row_id);
        app.library.open_libraries.clear();
        app.library.open_libraries.push(OpenLibrary {
            root: root.clone(),
            display_name: "Status".into(),
            library_id: uuid::Uuid::now_v7(),
            tables: std::collections::HashMap::from([(TABLE.to_string(), vec![row])]),
            cached_components: Vec::new(),
            cached_symbols: Vec::new(),
            cached_footprints: Vec::new(),
            cached_sims: Vec::new(),
            cached_classes: Vec::new(),
            observed_stamp: None,
            dangling: Default::default(),
            own_edit_stamp: None,
            display: Default::default(),
            pricing: Default::default(),
            alternate_supply: Default::default(),
            provenance: Default::default(),
        });
        let mut browser = LibraryBrowserState::new(root.clone());
        browser.active_table = Some(TABLE.to_string());
        app.library.library_browsers.insert(root.clone(), browser);
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "Status".into(),
            path: root.clone(),
            project_id: None,
            kind: crate::app::TabKind::LibraryBrowser(root.clone()),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        (app, window, root, row_id)
    }

    fn shown(app: &Signex, window: iced::window::Id) -> Option<String> {
        app.library_status(window)
            .map(|text| plain(&text.to_string()))
    }

    /// `text` without the isolation marks the catalog puts around arguments.
    fn plain(text: &str) -> String {
        text.replace(['\u{2068}', '\u{2069}'], "")
    }

    /// #2262 (Caner, 2026-12-10): a Library Browser tab's status bar is the
    /// table's state: how many rows the search and filters leave of all,
    /// how many are selected, and whether a filter is on.
    #[test]
    fn a_library_browser_tab_summarises_the_table_selection_and_filter() {
        let (mut app, window, root, row_id) = app_with_browser();
        assert_eq!(shown(&app, window).as_deref(), Some("R · 1 of 1 shown"));
        let _ = app.update(Message::Library(LibraryMessage::BrowserSelectRow {
            library_path: root.clone(),
            table: TABLE.into(),
            row_id,
        }));
        assert_eq!(
            shown(&app, window).as_deref(),
            Some("R · 1 of 1 shown · 1 selected")
        );
        app.library
            .library_browsers
            .get_mut(&root)
            .expect("the browser is open")
            .search = "no such part".into();
        assert_eq!(
            shown(&app, window).as_deref(),
            Some("R · 0 of 1 shown · 1 selected · filtered")
        );
    }

    /// #2262: the summary is the bar's own segment, so the canvas read-outs
    /// a Library Browser has none of (cursor, grid, snap, tool, zoom) are gone
    /// and the summary is not drawn twice.
    #[test]
    fn a_library_browser_bar_shows_the_summary_and_no_canvas_read_outs() {
        let (app, window, _root, _row) = app_with_browser();
        let texts: Vec<String> = crate::layout_probe::lay_out_texts(
            app.view_status_bar(window),
            iced::Size::new(1200.0, 40.0),
        )
        .into_iter()
        .map(|t| plain(&t.text))
        .collect();
        assert_eq!(
            texts.iter().filter(|t| t.contains("1 of 1 shown")).count(),
            1,
            "{texts:#?}"
        );
        for gone in ["Grid", "Snap", "Select", "%", "mm"] {
            assert!(
                !texts.iter().any(|t| t.contains(gone)),
                "{gone}: {texts:#?}"
            );
        }
    }

    /// A component editor tab on `app_with_browser`'s row, its editor open
    /// (`open`) or not.
    fn show_component_editor(app: &mut Signex, root: &std::path::Path, row_id: RowId, open: bool) {
        let address =
            crate::library::state::EditorAddress::new(root.to_path_buf(), TABLE.into(), row_id);
        if open {
            let editor = crate::library::state::ComponentPreviewState::from_row(
                crate::library::component_preview::test_row(),
            );
            app.open_row_editor(address.clone(), editor);
        }
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "U1".into(),
            path: address.synthetic_tab_path(),
            project_id: None,
            kind: crate::app::TabKind::ComponentEditor(crate::app::ComponentEditorTab {
                library_path: root.to_path_buf(),
                table: TABLE.into(),
                row_id,
            }),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
    }

    /// #2262 (Caner, 2026-12-10): a component editor tab reads "<Internal
    /// PN> · <lifecycle> · <N> errors, <M> warnings" from the editor's own
    /// checks; with no editor open no check has run, so there is no count.
    #[test]
    fn a_component_editor_tab_reads_its_part_lifecycle_and_checks() {
        let (mut app, window, root, row_id) = app_with_browser();
        show_component_editor(&mut app, &root, row_id, false);
        assert_eq!(shown(&app, window).as_deref(), Some("U1 · Draft"));
        show_component_editor(&mut app, &root, row_id, true);
        let address = crate::library::state::EditorAddress::new(root.clone(), TABLE.into(), row_id);
        app.row_editor_mut(&address)
            .expect("the editor is open")
            .gui
            .params_error
            .insert("tcr".into(), "not a number".into());
        assert_eq!(shown(&app, window).as_deref(), Some("U1 · Draft · 1 error"));
    }

    /// The component summary's count part: each check that ran, plural or
    /// one; none when no check ran.
    #[test]
    fn the_component_summary_names_only_the_checks_that_ran() {
        let i18n = signex_i18n::I18n::en_us();
        let read = |errors, warnings| {
            plain(
                &component_summary(
                    &i18n,
                    "ALP-IC-0042",
                    "Draft",
                    CheckCounts { errors, warnings },
                )
                .to_string(),
            )
        };
        assert_eq!(read(None, None), "ALP-IC-0042 · Draft");
        assert_eq!(read(Some(1), None), "ALP-IC-0042 · Draft · 1 error");
        assert_eq!(read(None, Some(2)), "ALP-IC-0042 · Draft · 2 warnings");
        assert_eq!(
            read(Some(1), Some(1)),
            "ALP-IC-0042 · Draft · 1 error, 1 warning"
        );
        assert_eq!(
            read(Some(0), Some(3)),
            "ALP-IC-0042 · Draft · 0 errors, 3 warnings"
        );
    }
}
