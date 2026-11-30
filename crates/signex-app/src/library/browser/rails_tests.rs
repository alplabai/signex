//! #2701 (Caner, 2026-11-29): the sidebar's icon rail keeps what the
//! sidebar's library rows have. A right-click on a library's icon opens the
//! row's menu, with View import report, and a read-only library's icon
//! carries a lock badge and says it is read-only in its tooltip.

use std::path::{Path, PathBuf};

use iced::{Element, Point, Rectangle, Size, Theme, mouse};
use signex_i18n::{ids, t};
use signex_types::theme::{ThemeId, theme_tokens};

use super::fit::{Fit, RAIL_W};
use super::narrow_tests::{app_with_a_selected_row, stock_file};
use super::rails::{library_entry_id, read_only_badge_id};
use crate::app::path_ops::settle;
use crate::app::{Message, Signex};
use crate::layout_probe::{
    find, lay_out_containers, lay_out_overlay_texts, messages_for_events, probe_points,
};
use crate::library::import_dialog::ImportDialogMsg;
use crate::library::messages::{LibraryImportMsg, LibraryMessage};
use crate::library::state::OpenLibrary;

/// The tab's smallest width: the sidebar is folded to its icon rail.
const WIDTH: f32 = super::MIN_BROWSER_W;
const HEIGHT: f32 = 800.0;
const WINDOW: Size = Size::new(WIDTH, HEIGHT);

fn writable_root() -> PathBuf {
    PathBuf::from("/tmp/Writable.snxlib")
}

/// The stock library (read-only) open in its browser tab with a row picked,
/// and a writable library open beside it.
fn app_with_two_libraries() -> Signex {
    let mut app = app_with_a_selected_row();
    app.library.open_libraries.push(OpenLibrary {
        root: writable_root(),
        display_name: "Writable".into(),
        library_id: uuid::Uuid::from_u128(7),
        tables: std::collections::HashMap::new(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: Default::default(),
        provenance: Default::default(),
    });
    assert!(app.library.is_read_only(&stock_file()));
    assert!(!app.library.is_read_only(&writable_root()));
    app
}

fn view<'a>(
    app: &'a Signex,
    stock: &'a Path,
    tokens: &'a signex_types::theme::ThemeTokens,
) -> Element<'a, LibraryMessage, Theme, iced::Renderer> {
    super::view_at(
        WIDTH,
        stock,
        &app.library,
        &app.library.library_browsers[stock],
        tokens,
        &app.ui_state.i18n,
        super::PreviewLook::for_tests(),
    )
}

/// Where the rail icon of the library at `root` lays out.
fn icon_of(app: &Signex, root: &Path) -> Rectangle {
    let stock = stock_file();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let id = library_entry_id(root);
    lay_out_containers(view(app, &stock, &tokens), WINDOW)
        .into_iter()
        .find(|(found, _)| *found == id)
        .map(|(_, bounds)| bounds)
        .unwrap_or_else(|| panic!("no rail icon for {}", root.display()))
}

#[test]
fn a_right_click_on_a_rail_icon_opens_the_librarys_menu() {
    assert!(Fit::at(WIDTH).sidebar_folded());
    let mut app = app_with_two_libraries();
    let stock = stock_file();
    let at = icon_of(&app, &stock);
    assert!(at.x + at.width <= RAIL_W, "the icon is on the rail: {at:?}");

    let right_click = [
        mouse::Event::ButtonPressed(mouse::Button::Right),
        mouse::Event::ButtonReleased(mouse::Button::Right),
    ]
    .map(iced::Event::Mouse);
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let sent = messages_for_events(
        view(&app, &stock, &tokens),
        WINDOW,
        at.center(),
        &right_click,
    );
    let toggle = sent
        .into_iter()
        .find(|m| {
            matches!(
                m,
                LibraryMessage::Import(LibraryImportMsg::Dialog(
                    ImportDialogMsg::LibraryMenuToggled(root)
                )) if *root == stock
            )
        })
        .expect("the right-click toggled the stock library's menu");
    settle(&mut app, Message::Library(toggle));
    assert_eq!(app.library.import_menu.as_deref(), Some(stock.as_path()));

    let report = t!(
        app.ui_state.i18n,
        ids::LIBRARY_IMPORT_DIALOG_MENU_VIEW_REPORT
    )
    .to_string();
    let menu = lay_out_overlay_texts(view(&app, &stock, &tokens), WINDOW);
    let item = find(&menu, &report).bounds;
    assert!(
        item.x >= at.x + at.width && item.x + item.width <= WIDTH,
        "the menu opens beside the icon, whole: {item:?}"
    );
}

#[test]
fn a_read_only_librarys_rail_icon_carries_the_badge_and_says_so() {
    let app = app_with_two_libraries();
    let stock = stock_file();
    let i18n = &app.ui_state.i18n;
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let containers = lay_out_containers(view(&app, &stock, &tokens), WINDOW);
    let bounds_of = |id: iced::widget::Id| {
        containers
            .iter()
            .find(|(found, _)| *found == id)
            .map(|(_, bounds)| *bounds)
    };

    let stock_icon = icon_of(&app, &stock);
    let badge = bounds_of(read_only_badge_id(&stock)).expect("the stock icon's lock badge");
    assert!(
        stock_icon.contains(Point::new(badge.x, badge.y))
            && stock_icon.contains(Point::new(
                badge.x + badge.width - 0.5,
                badge.y + badge.height - 0.5
            ))
            && badge.center().x > stock_icon.center().x
            && badge.center().y > stock_icon.center().y,
        "the badge sits in the icon's bottom right corner: {badge:?} in {stock_icon:?}"
    );
    assert_eq!(
        bounds_of(read_only_badge_id(&writable_root())),
        None,
        "a writable library's icon has no badge"
    );

    let writable_icon = icon_of(&app, &writable_root());
    let probes = probe_points(
        view(&app, &stock, &tokens),
        WINDOW,
        &[stock_icon.center(), writable_icon.center()],
    );
    let stock_name = app
        .library
        .library_at(&stock)
        .expect("mounted")
        .display_name
        .clone();
    let read_only_tip = t!(
        i18n,
        ids::LIBRARY_BROWSER_RAIL_READ_ONLY,
        "name" => stock_name
    )
    .to_string();
    assert_eq!(probes[0].tips, [read_only_tip], "the stock icon's tooltip");
    assert_eq!(probes[1].tips, ["Writable"], "the writable icon's tooltip");
}
