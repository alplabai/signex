//! Caner (2026-12-03), mockup v16 (Library Browser sidebar): the LIBRARIES
//! header is the label only, a row shows its name and count, and a table
//! row's Rename and Remove live in its right-click menu. Checked in Graphite
//! Light and Dark.

use std::path::Path;

use iced::{Element, Size, mouse};
use signex_i18n::{ids, t};
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

use super::narrow_tests::{app_with_a_selected_row, stock_file};
use super::sidebar::{SIDEBAR_W, view_sidebar};
use crate::app::Signex;
use crate::app::path_ops::settle;
use crate::layout_probe::{find, lay_out_texts, messages_for_events, messages_on_click};
use crate::library::messages::LibraryMessage;

const WINDOW: Size = Size::new(SIDEBAR_W, 800.0);
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// The stock library's sidebar, drawn as a writable library's.
fn sidebar<'a>(
    app: &'a Signex,
    stock: &'a Path,
    tokens: &'a ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let lib = app
        .library
        .open_libraries
        .iter()
        .find(|lib| lib.root == stock)
        .expect("the stock library is open");
    view_sidebar(
        stock,
        &app.library,
        lib,
        &app.library.library_browsers[stock],
        tokens,
        &app.ui_state.i18n,
        false,
    )
}

fn first_table(app: &Signex, stock: &Path) -> String {
    let lib = app
        .library
        .open_libraries
        .iter()
        .find(|lib| lib.root == stock)
        .expect("the stock library is open");
    let mut names: Vec<&String> = lib.tables.keys().collect();
    names.sort();
    (*names.first().expect("the stock library has a table")).clone()
}

#[test]
fn the_header_has_no_import_link_and_a_row_has_no_pencil_or_cross() {
    let app = app_with_a_selected_row();
    let stock = stock_file();
    let i18n = &app.ui_state.i18n;
    let libraries = t!(i18n, ids::LIBRARY_BROWSER_LIBRARIES).to_string();
    let table = first_table(&app, &stock);
    for id in THEMES {
        let tokens = theme_tokens(id);
        let texts = lay_out_texts(sidebar(&app, &stock, &tokens), WINDOW);
        let shown = |label: &str| texts.iter().any(|t| t.text == label);
        assert!(shown(&libraries), "{id:?}: the header label");
        assert!(shown(&table), "{id:?}: the table row's name");
        for gone in ["Import…", "Import", "\u{270E}", "×"] {
            assert!(!shown(gone), "{id:?}: no {gone:?} in the sidebar");
        }
    }
}

#[test]
fn a_right_click_on_a_table_row_opens_its_menu_with_rename_and_remove() {
    let mut app = app_with_a_selected_row();
    let stock = stock_file();
    let table = first_table(&app, &stock);
    let rename = t!(app.ui_state.i18n, ids::LIBRARY_BROWSER_TABLE_MENU_RENAME).to_string();
    let remove = t!(app.ui_state.i18n, ids::LIBRARY_BROWSER_TABLE_MENU_REMOVE).to_string();
    for id in THEMES {
        let tokens = theme_tokens(id);
        app.library
            .library_browsers
            .get_mut(&stock)
            .expect("the stock browser")
            .table_menu = None;
        let closed = lay_out_texts(sidebar(&app, &stock, &tokens), WINDOW);
        assert!(
            !closed.iter().any(|t| t.text == rename || t.text == remove),
            "{id:?}: the menu is closed until the right-click"
        );

        let at = find(&closed, &table).bounds.center();
        let right_click = [
            mouse::Event::ButtonPressed(mouse::Button::Right),
            mouse::Event::ButtonReleased(mouse::Button::Right),
        ]
        .map(iced::Event::Mouse);
        let sent = messages_for_events(sidebar(&app, &stock, &tokens), WINDOW, at, &right_click);
        let toggle = sent
            .into_iter()
            .find(|m| {
                matches!(
                    m,
                    LibraryMessage::BrowserTableMenuToggled { library_path, table: t }
                        if *library_path == stock && *t == table
                )
            })
            .expect("the right-click toggled the table's menu");
        settle(&mut app, crate::app::Message::Library(toggle));
        assert_eq!(
            app.library.library_browsers[&stock].table_menu.as_deref(),
            Some(table.as_str()),
            "{id:?}"
        );

        let open = lay_out_texts(sidebar(&app, &stock, &tokens), WINDOW);
        assert!(open.iter().any(|t| t.text == rename), "{id:?}: Rename");
        assert!(open.iter().any(|t| t.text == remove), "{id:?}: Remove");

        let sent = messages_on_click(sidebar(&app, &stock, &tokens), WINDOW, &rename);
        assert!(
            matches!(
                sent.as_slice(),
                [LibraryMessage::BrowserBeginRenameTable { library_path, table: t }]
                    if *library_path == stock && *t == table
            ),
            "{id:?}: Rename sends what the pencil sent: {sent:?}"
        );
        let sent = messages_on_click(sidebar(&app, &stock, &tokens), WINDOW, &remove);
        assert!(
            matches!(
                sent.as_slice(),
                [LibraryMessage::BrowserDeleteTable { library_path, table: t }]
                    if *library_path == stock && *t == table
            ),
            "{id:?}: Remove sends what the cross sent: {sent:?}"
        );
    }
}

#[test]
fn a_read_only_library_menu_sends_nothing() {
    let path = Path::new("parts.snxlib");
    let (rename, remove) = super::sidebar::table_menu_messages(path, "Resistors", true);
    assert!(rename.is_none() && remove.is_none());
}
