//! A title bar item may word its tooltip at run time
//! (`TitleBarView::tooltip`); without one it shows its catalog label as
//! before. The extension's menu row keeps its own catalog label.

use iced::{Element, Size, Widget as _};
use signex_commands::catalog::{CommandFlags, CommandMetadata};
use signex_i18n::{Localized, MessageId, ids, t};
use signex_widgets::text;

use super::items::ITEM_W;
use crate::app::Signex;
use crate::extension::points::MenuRoot;
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemInvoked, TitleBarView,
    ViewContext,
};
use crate::layout_probe::Capture;

const WORDED: &str = "ext.tips.worded";
const PLAIN: &str = "ext.tips.plain";
const FACE: MessageId = ids::PANELS_KIND_ERC;
/// Both items' catalog label, and the Help row's.
const LABEL: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
/// The text the worded item gives at run time.
const RUNTIME: MessageId = ids::PANELS_KIND_FILTER;
const WIDTH: f32 = 1280.0;

static OPEN_WORDED: CommandMetadata = CommandMetadata {
    id: "ext.tips.open",
    category: "tips",
    flags: CommandFlags::GUI_ONLY,
    ..CommandMetadata::DEFAULT
};

struct Face {
    worded: bool,
}

impl TitleBarView for Face {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE))
            .size(crate::styles::TypeScale::DEFAULT.badge)
            .boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn tooltip(&self, cx: ViewContext<'_>) -> Option<Localized> {
        self.worded.then(|| cx.i18n.message(RUNTIME, &[]))
    }
}

struct Tips;

impl Extension for Tips {
    fn name(&self) -> &str {
        "tips"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .title_bar
            .add(WORDED, LABEL, Face { worded: true })
            .expect("the worded");
        points
            .title_bar
            .add_next(PLAIN, LABEL, Face { worded: false })
            .expect("the plain");
        points
            .commands
            .add(&OPEN_WORDED, |_| Ok(TitleBarItemInvoked::menu(WORDED)))
            .expect("the command");
        points
            .menu_rows
            .add_menu_row(MenuRoot::Help, LABEL, OPEN_WORDED.id)
            .expect("the Help row");
    }
}

fn app() -> Signex {
    let host = ExtensionHost::install(vec![Box::new(Tips)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    app
}

fn says(id: MessageId) -> String {
    signex_i18n::I18n::en_us().message(id, &[]).into_string()
}

/// The tooltip shown with the pointer at `x` in the strip.
fn tooltip_at(app: &Signex, x: f32) -> Vec<String> {
    let chrome = app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens);
    let mut capture = Capture::new(chrome, Size::new(WIDTH, 900.0));
    let y = crate::menu_bar::MENU_BAR_HEIGHT / 2.0;
    let _moved = capture.move_to(iced::Point::new(x, y));
    capture
        .overlay_texts()
        .into_iter()
        .map(|laid| laid.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// The centre of item `index`.
fn centre(app: &Signex, index: usize) -> f32 {
    let sizes = app.title_bar_item_sizes(None);
    let controls = super::buttons::extents_for(&app.window_controls_layout(), false, true).1;
    WIDTH - sizes.right_inset(index, controls) - ITEM_W / 2.0
}

#[test]
fn an_item_without_a_tooltip_hook_shows_its_catalog_label() {
    let app = app();
    let shown = tooltip_at(&app, centre(&app, 1));
    assert!(shown.contains(&says(LABEL)), "{shown:?}");
    assert!(!shown.contains(&says(RUNTIME)), "{shown:?}");
    let items = app.extensions.title_bar_items();
    let cx = app.title_bar_view_context();
    assert_eq!(items[1].tooltip(cx).into_string(), says(LABEL));
}

#[test]
fn an_item_with_a_tooltip_hook_shows_the_runtime_text() {
    let app = app();
    let shown = tooltip_at(&app, centre(&app, 0));
    assert!(shown.contains(&says(RUNTIME)), "{shown:?}");
    assert!(!shown.contains(&says(LABEL)), "{shown:?}");
    let items = app.extensions.title_bar_items();
    let cx = app.title_bar_view_context();
    assert_eq!(items[0].tooltip(cx).into_string(), says(RUNTIME));
    assert_eq!(items[0].label, LABEL, "the catalog label is kept");
}

/// The Help row is labelled by its catalog message whatever the item's
/// tooltip says.
#[test]
fn the_help_row_keeps_its_catalog_label() {
    let app = app();
    let rows = app.extensions.menu_rows();
    let help: Vec<_> = rows
        .iter()
        .filter(|row| row.root == MenuRoot::Help)
        .collect();
    assert_eq!(help.len(), 1);
    assert_eq!(help[0].label, LABEL);
    let i18n = app.ui_state.i18n.as_ref();
    assert_eq!(t!(i18n, help[0].label).into_string(), says(LABEL));
}
