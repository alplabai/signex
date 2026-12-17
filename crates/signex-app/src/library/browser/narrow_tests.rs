//! #2701 (decided 2026-11-29): the Library Browser tab at the widths it
//! supports, laid out with real fonts. Wide, the sidebar, grid and preview
//! pane all show; narrower, the preview folds into a rail whose toggle shows
//! it again; at the smallest supported width the sidebar is icons too. The
//! grid's columns keep their width at every step. The whole tab also lays
//! out, and reads, in Graphite Light and Graphite Dark.

use std::path::PathBuf;

use iced::{Point, Size};
use signex_i18n::{ids, t};
use signex_library::RowId;
use signex_types::theme::{ThemeId, theme_tokens};

use super::fit::{Fit, RAIL_W};
use super::look;
use crate::app::path_ops::settle;
use crate::app::{Message, Signex};
use crate::layout_probe::{LaidOutText, find, lay_out_texts, messages_on_click_at};
use crate::library::messages::LibraryMessage;
use crate::styles::tokens::{MIN_TEXT_CONTRAST, contrast_ratio};

/// A wide tab: every pane at its own width.
const WIDE: f32 = 1600.0;
/// A tab too narrow for the preview pane, wide enough for the sidebar.
const PREVIEW_FOLDED: f32 = 1200.0;
/// The tab's smallest supported width.
const NARROWEST: f32 = super::MIN_BROWSER_W;
const HEIGHT: f32 = 800.0;

pub(crate) fn stock_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("stock-library")
        .join("Stock.snxlib")
}

/// An app with the stock library open, read-only, in a Library Browser tab
/// and no row selected.
pub(crate) fn app_with_the_stock_open() -> Signex {
    let stock = stock_file();
    let (mut app, _boot) = Signex::new();
    app.library.pending_mounts.clear();
    app.library
        .open_library_read_only(stock.clone())
        .expect("mount read-only");
    settle(
        &mut app,
        Message::Library(LibraryMessage::OpenLibraryBrowser(stock)),
    );
    app
}

/// An app with the stock library open in a Library Browser tab and its
/// STOCK-R row selected, so the preview pane has a row to show.
pub(super) fn app_with_a_selected_row() -> Signex {
    let stock = stock_file();
    let mut app = app_with_the_stock_open();
    let lib = app.library.library_at(&stock).expect("mounted");
    let (table, row_id) = lib
        .tables
        .iter()
        .find_map(|(table, rows)| {
            rows.iter()
                .find(|r| r.internal_pn.as_str() == "STOCK-R")
                .map(|r| (table.clone(), RowId::from_uuid(r.row_id)))
        })
        .expect("the stock library lists STOCK-R");
    settle(
        &mut app,
        Message::Library(LibraryMessage::BrowserSelectRow {
            library_path: stock,
            table,
            row_id,
        }),
    );
    app
}

/// The tab of `app` laid out `width` wide in theme `id`.
fn laid_out(app: &Signex, width: f32, id: ThemeId) -> Vec<LaidOutText> {
    let stock = stock_file();
    let tokens = theme_tokens(id);
    let view = super::view_at(
        width,
        &stock,
        &app.library,
        &app.library.library_browsers[&stock],
        &tokens,
        &app.ui_state.i18n,
        super::PreviewLook::for_tests(),
    );
    lay_out_texts(view, Size::new(width, HEIGHT))
}

fn shows(texts: &[LaidOutText], label: &str) -> bool {
    texts.iter().any(|t| t.text == label)
}

/// The grid's column captions, left to right, each with the width up to the
/// next one: the captions sit on the header line with the Lifecycle pill's,
/// between the sidebar (`left`) and the preview pane (`right`).
fn column_widths(
    texts: &[LaidOutText],
    lifecycle: &str,
    left: f32,
    right: f32,
) -> Vec<(String, f32)> {
    let line = find(texts, lifecycle).bounds.y;
    let mut header: Vec<&LaidOutText> = texts
        .iter()
        .filter(|t| (t.bounds.y - line).abs() < 0.5)
        .filter(|t| t.bounds.x >= left && t.bounds.x < right)
        .collect();
    header.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x));
    header
        .windows(2)
        .map(|pair| (pair[0].text.clone(), pair[1].bounds.x - pair[0].bounds.x))
        .collect()
}

/// Where the preview's rail toggle sits on a tab `width` wide with the pane
/// folded: the middle of the right-hand rail, level with the toolbar's count
/// line.
fn toggle_point(texts: &[LaidOutText], width: f32) -> Point {
    let count = texts
        .iter()
        .find(|t| t.text.contains("shown"))
        .unwrap_or_else(|| panic!("no count line: {texts:#?}"));
    Point::new(width - RAIL_W / 2.0, count.bounds.center().y)
}

#[test]
fn the_preview_folds_first_then_the_sidebar_and_the_columns_keep_their_width() {
    assert_eq!(Fit::at(WIDE), Fit::Full);
    assert_eq!(Fit::at(PREVIEW_FOLDED), Fit::PreviewFolded);
    assert_eq!(Fit::at(NARROWEST), Fit::SidebarFolded);

    let app = app_with_a_selected_row();
    let i18n = &app.ui_state.i18n;
    let libraries = t!(i18n, ids::LIBRARY_BROWSER_LIBRARIES).to_string();
    let tables = t!(i18n, ids::LIBRARY_BROWSER_TABLES).to_string();
    let edit = t!(i18n, ids::LIBRARY_BROWSER_EDIT_DETAILS).to_string();
    let add = t!(i18n, ids::LIBRARY_BROWSER_ADD_COMPONENT).to_string();
    // The column head is drawn in capitals.
    let lifecycle = t!(i18n, ids::LIBRARY_BROWSER_LIFECYCLE)
        .to_string()
        .to_uppercase();

    let wide = laid_out(&app, WIDE, ThemeId::GraphiteLight);
    assert!(shows(&wide, &libraries) && shows(&wide, &tables), "sidebar");
    assert!(shows(&wide, &edit), "the preview pane shows");

    let folded = laid_out(&app, PREVIEW_FOLDED, ThemeId::GraphiteLight);
    assert!(shows(&folded, &libraries) && shows(&folded, &tables));
    assert!(!shows(&folded, &edit), "the preview pane folded");

    let narrowest = laid_out(&app, NARROWEST, ThemeId::GraphiteLight);
    assert!(!shows(&narrowest, &libraries) && !shows(&narrowest, &tables));
    assert!(!shows(&narrowest, &edit));
    let add_at = find(&narrowest, &add).bounds;
    assert!(
        add_at.x + add_at.width <= NARROWEST,
        "the header line fits the smallest width: {add_at:?}"
    );

    // Wide, the preview pane holds the right of the tab; folded, only the
    // rails, which draw no text, flank the grid.
    let wide_columns = column_widths(
        &wide,
        &lifecycle,
        Fit::Full.sidebar_w(),
        WIDE - super::preview::PREVIEW_W,
    );
    assert!(wide_columns.len() >= 5, "{wide_columns:?}");
    for (width, texts) in [(PREVIEW_FOLDED, &folded), (NARROWEST, &narrowest)] {
        let left = Fit::at(width).sidebar_w();
        let columns = column_widths(texts, &lifecycle, left, f32::INFINITY);
        // With the preview folded the grid has more room, so it may show
        // more columns; the ones the wide tab shows keep their widths.
        assert!(
            columns.len() >= wide_columns.len(),
            "at {width}: {columns:?}"
        );
        for ((name, w), (wide_name, wide_w)) in columns.iter().zip(&wide_columns) {
            assert_eq!(name, wide_name, "at {width}");
            assert!(
                (w - wide_w).abs() < 0.5,
                "{name} at {width}: {w} != {wide_w}"
            );
        }
    }
}

#[test]
fn the_folded_previews_toggle_shows_the_pane_again() {
    let mut app = app_with_a_selected_row();
    let stock = stock_file();
    let edit = t!(app.ui_state.i18n, ids::LIBRARY_BROWSER_EDIT_DETAILS).to_string();
    let folded = laid_out(&app, PREVIEW_FOLDED, ThemeId::GraphiteLight);
    let at = toggle_point(&folded, PREVIEW_FOLDED);

    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let view = super::view_at(
        PREVIEW_FOLDED,
        &stock,
        &app.library,
        &app.library.library_browsers[&stock],
        &tokens,
        &app.ui_state.i18n,
        super::PreviewLook::for_tests(),
    );
    let sent = messages_on_click_at(view, Size::new(PREVIEW_FOLDED, HEIGHT), None, at);
    let toggle = sent
        .into_iter()
        .find(|m| matches!(m, LibraryMessage::BrowserPreviewToggled { .. }))
        .expect("the rail's toggle was pressed");

    settle(&mut app, Message::Library(toggle));
    assert!(shows(
        &laid_out(&app, PREVIEW_FOLDED, ThemeId::GraphiteLight),
        &edit
    ));
    assert!(
        shows(&laid_out(&app, NARROWEST, ThemeId::GraphiteLight), &edit),
        "open at the smallest width too"
    );
}

/// The fold steps and the rail's toggle in Graphite Dark, as in Light above.
#[test]
fn the_folds_and_the_previews_toggle_hold_in_graphite_dark() {
    let dark = ThemeId::GraphiteDark;
    let mut app = app_with_a_selected_row();
    let stock = stock_file();
    let i18n = &app.ui_state.i18n;
    let libraries = t!(i18n, ids::LIBRARY_BROWSER_LIBRARIES).to_string();
    let tables = t!(i18n, ids::LIBRARY_BROWSER_TABLES).to_string();
    let edit = t!(i18n, ids::LIBRARY_BROWSER_EDIT_DETAILS).to_string();

    let wide = laid_out(&app, WIDE, dark);
    assert!(shows(&wide, &libraries) && shows(&wide, &tables) && shows(&wide, &edit));
    let folded = laid_out(&app, PREVIEW_FOLDED, dark);
    assert!(shows(&folded, &libraries) && shows(&folded, &tables));
    assert!(!shows(&folded, &edit), "the preview pane folded");
    let narrowest = laid_out(&app, NARROWEST, dark);
    assert!(!shows(&narrowest, &libraries) && !shows(&narrowest, &tables));
    assert!(!shows(&narrowest, &edit));

    let at = toggle_point(&folded, PREVIEW_FOLDED);
    let tokens = theme_tokens(dark);
    let view = super::view_at(
        PREVIEW_FOLDED,
        &stock,
        &app.library,
        &app.library.library_browsers[&stock],
        &tokens,
        &app.ui_state.i18n,
        super::PreviewLook::for_tests(),
    );
    let sent = messages_on_click_at(view, Size::new(PREVIEW_FOLDED, HEIGHT), None, at);
    let toggle = sent
        .into_iter()
        .find(|m| matches!(m, LibraryMessage::BrowserPreviewToggled { .. }))
        .expect("the rail's toggle was pressed");
    settle(&mut app, Message::Library(toggle));
    assert!(shows(&laid_out(&app, PREVIEW_FOLDED, dark), &edit));
    assert!(shows(&laid_out(&app, NARROWEST, dark), &edit));
}

/// `label` laid out whole inside a window `width` wide.
fn assert_inside(texts: &[LaidOutText], label: &str, id: ThemeId, width: f32) {
    let at = find(texts, label).bounds;
    assert!(
        at.width > 0.0 && at.height > 0.0,
        "{id:?} at {width}: {label}: {at:?}"
    );
    assert!(
        at.x >= 0.0 && at.x + at.width <= width && at.y + at.height <= HEIGHT,
        "{id:?} at {width}: {label} off the window: {at:?}"
    );
}

fn assert_readable(what: &str, ink: iced::Color, fill: iced::Color) {
    let ratio = contrast_ratio(ink, fill);
    assert!(
        ratio >= MIN_TEXT_CONTRAST,
        "{what}: contrast {ratio:.2} < {MIN_TEXT_CONTRAST}"
    );
}

/// The whole tab in Graphite Light and Graphite Dark, at each fit (wide, the
/// preview folded, the sidebar folded too): the header, sidebar, toolbar,
/// grid header and preview labels that fit shows lay out in the window, and
/// the inks they are drawn in read on the fills under them, the grid body's
/// on the grid card's `paper` among them.
#[test]
fn the_whole_tab_lays_out_and_reads_in_light_and_dark() {
    let app = app_with_a_selected_row();
    let i18n = &app.ui_state.i18n;
    let add = t!(i18n, ids::LIBRARY_BROWSER_ADD_COMPONENT).to_string();
    let libraries = t!(i18n, ids::LIBRARY_BROWSER_LIBRARIES).to_string();
    let tables = t!(i18n, ids::LIBRARY_BROWSER_TABLES).to_string();
    let lifecycle = t!(i18n, ids::LIBRARY_BROWSER_LIFECYCLE)
        .to_string()
        .to_uppercase();
    let edit = t!(i18n, ids::LIBRARY_BROWSER_EDIT_DETAILS).to_string();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        for width in [WIDE, PREVIEW_FOLDED, NARROWEST] {
            let fit = Fit::at(width);
            let mut labels = vec![&add, &lifecycle];
            if !fit.sidebar_folded() {
                labels.extend([&libraries, &tables]);
            }
            if !fit.preview_folded() {
                labels.push(&edit);
            }
            let texts = laid_out(&app, width, id);
            for label in labels {
                assert_inside(&texts, label, id, width);
            }
            assert!(
                texts.iter().any(|t| t.text.contains("shown")),
                "{id:?} at {width}: the count line"
            );
            let part_numbers = texts
                .iter()
                .filter(|t| t.text.starts_with("STOCK-"))
                .count();
            assert!(part_numbers >= 2, "{id:?} at {width}: the grid body's rows");
        }

        let tokens = theme_tokens(id);
        let r = crate::styles::tokens::resolve(&tokens);
        let panel = crate::styles::ti(tokens.panel_bg);
        assert_readable(
            &format!("{id:?} text"),
            signex_widgets::theme_ext::text_primary(&tokens),
            panel,
        );
        assert_readable(
            &format!("{id:?} secondary text"),
            signex_widgets::theme_ext::text_secondary(&tokens),
            panel,
        );
        assert_readable(&format!("{id:?} captions"), r.ink4, panel);
        // The grid body is drawn on the grid card's `paper`.
        let paper = crate::styles::ti(tokens.paper);
        assert_readable(
            &format!("{id:?} grid text on paper"),
            signex_widgets::theme_ext::text_primary(&tokens),
            paper,
        );
        assert_readable(
            &format!("{id:?} grid secondary text on paper"),
            signex_widgets::theme_ext::text_secondary(&tokens),
            paper,
        );
        assert_readable(
            &format!("{id:?} column header"),
            look::header_ink(&tokens),
            look::header_fill(&tokens),
        );
        assert_readable(
            &format!("{id:?} selected row"),
            crate::panels::graphite::selected_row_inks(&tokens).0,
            look::selected_fill(&tokens),
        );
    }
}
