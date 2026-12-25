//! #4039: the title bar draws and measures its items in the font the app
//! launched with. A UI font saved in Preferences applies after a restart
//! (`signex_widgets::ui_font`), so until then the items keep the launch font
//! and the widths measured in it; drawing and measuring never disagree.

use iced::Element;
use iced::Widget as _;
use iced::font::Family;
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::item_sizes::{ITEM_TEXT_SIZE, item_width};
use crate::app::{Message, PreferencesMsg, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::preferences::PrefMsg;

const FACE: MessageId = ids::PANELS_KIND_ERC;
const TEXT: MessageId = ids::PANELS_KIND_VARIANTS;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const WIDTH: f32 = 1920.0;
/// Two families the launch font is not, both bundled, so each measures in
/// its own face; the test saves whichever differs from the launch family
/// (the default one when a test process never set it).
const OTHER_FAMILIES: [&str; 2] = ["JetBrains Mono", "Iosevka"];

struct Item;

impl TitleBarView for Item {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }
}

struct Ext;

impl Extension for Ext {
    fn name(&self) -> &str {
        "launch_font"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .title_bar
            .add_shaped(
                "ext.launch_font.item",
                TIP,
                TitleBarItemShape::SQUARE.with_text(TEXT),
                Item,
            )
            .expect("the item");
    }
}

fn app() -> Signex {
    let host = ExtensionHost::install(vec![Box::new(Ext)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    let _ = app.update(Message::noop());
    app
}

fn send(app: &mut Signex, msg: PrefMsg) {
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(msg)));
}

/// The item's width with its text measured in `font`.
fn width_in(font: iced::Font) -> f32 {
    let says = signex_i18n::I18n::en_us().message(TEXT, &[]).into_string();
    let text_w = crate::dock::measure::text_width_in(&says, ITEM_TEXT_SIZE, font).ceil();
    item_width(TitleBarItemShape::SQUARE.with_text(TEXT), Some(text_w))
}

#[test]
fn a_ui_font_saved_without_restart_leaves_the_title_bar_in_the_launch_font() {
    let launch = signex_widgets::ui_font::regular();
    let saved = OTHER_FAMILIES
        .into_iter()
        .find(|name| launch.family != Family::name(name))
        .expect("a family the launch font is not");
    let mut app = app();
    assert_eq!(app.chrome_ui_font(), launch, "fixture: the launch font");
    let before = app.title_bar_item_sizes(None);
    assert!(before.with_text(), "fixture: the item shows its text");
    assert_eq!(before.width(0), width_in(launch), "fixture: measured");
    assert_ne!(
        width_in(crate::fonts::iced_font_for_family(saved)),
        width_in(launch),
        "fixture: {saved} measures apart from the launch font"
    );

    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    send(&mut app, PrefMsg::DraftFont(saved.to_string()));
    send(&mut app, PrefMsg::Save);
    assert_eq!(app.ui_state.ui_font_name, saved, "the font is saved");
    assert_eq!(
        app.document_view.panel_ctx.ui_font_name, saved,
        "and reaches the panels' context"
    );

    assert_eq!(
        app.chrome_ui_font(),
        launch,
        "the items draw in the launch font until a restart"
    );
    let after = app.title_bar_item_sizes(None);
    assert_eq!(after.width(0), before.width(0), "and measure in it");
    assert_eq!(after.total(), before.total());
}
