//! The text of the Export PDF Pages box: sheet numbers and ranges such as
//! `1-2, 4` (mockup row 111).

/// The page-list rule is `signex_output`'s; the headless `pdf --pages` reads
/// the same function (#1304).
pub(crate) use signex_output::parse_page_list;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use signex_output::PageRange;
    use signex_types::schematic::SchematicSheet;

    use crate::app::Signex;

    /// An app with one sheet and the Export PDF dialog open on Specific.
    fn app_on_specific() -> Signex {
        let path = PathBuf::from("page-list.snxsch");
        let sheet = SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: "A4".to_string(),
            ..Default::default()
        };
        let engine = signex_engine::Engine::new(sheet).expect("engine");
        let (mut app, _boot) = Signex::new();
        app.document_state.engines.insert(path.clone(), engine);
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "page-list".to_string(),
            path: path.clone(),
            project_id: None,
            kind: crate::app::TabKind::Schematic,
        });
        app.document_state.active_tab = 0;
        app.document_state.active_path = Some(path);
        let _ = app.handle_print_preview_requested();
        let _ = app.handle_print_preview_set_page_range_specific();
        app
    }

    /// The pages of a Specific range; `None` for any other.
    fn specific(app: &Signex) -> Option<Vec<usize>> {
        let preview = app.document_view.preview.as_ref().expect("preview");
        match &preview.pdf_options.page_range {
            PageRange::Specific(pages) => Some(pages.clone()),
            _ => None,
        }
    }

    #[test]
    fn going_back_to_specific_takes_the_whole_list_in_the_box() {
        let mut app = app_on_specific();
        let _ = app.handle_print_preview_set_specific_page_input("1-2, 4".to_string());
        let _ = app.handle_print_preview_set_page_range_all();
        let _ = app.handle_print_preview_set_page_range_specific();
        assert_eq!(specific(&app), Some(vec![1, 2, 4]));
    }

    #[test]
    fn bad_text_stays_in_the_box_keeps_the_range_and_export_is_refused() {
        let mut app = app_on_specific();
        let _ = app.handle_print_preview_set_specific_page_input("1".to_string());
        let _ = app.handle_print_preview_set_specific_page_input("1-".to_string());
        let preview = app.document_view.preview.as_ref().expect("preview");
        assert_eq!(preview.specific_page_input, "1-");
        assert_eq!(specific(&app), Some(vec![1]));

        assert!(app.document_view.error_notice.is_none());
        let _ = app.handle_print_preview_export();
        assert!(app.document_view.error_notice.is_some(), "refused");
    }
}
