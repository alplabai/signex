//! #4153: where the title bar has no room for the search field with its
//! whole placeholder and key cap, the search is one icon button in the
//! right cluster. The breakpoint is the field's measured content at the
//! live text scale, so a larger Text size collapses it on a wider window.
//! Clicking the button, or pressing Ctrl+K, opens the same command search.

use iced::keyboard;
use iced::widget::text::Shaping;
use iced::{Element, Point, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use super::graphite::{SEARCH_TEXT_MIN_W, SearchSlot};
use super::search_field::SearchFieldMetrics;
use super::title_bar_order_tests::{NARROWEST, each_menu_layout};
use crate::app::{CommandPaletteMsg, Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::layout_probe::{lay_out_inputs, lay_out_texts, messages_on_click_at, natural};
use crate::styles::TextScale;

const STRIP_H: f32 = crate::menu_bar::MENU_BAR_HEIGHT;

/// The title bar item's face and the label it shows beside it.
const FACE: MessageId = ids::PANELS_KIND_ERC;
const LABEL: MessageId = ids::PANELS_KIND_VARIANTS;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;

struct Face;

impl TitleBarView for Face {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }
}

/// One title bar item sized to its content: its square, then its label.
struct Labelled;

impl Extension for Labelled {
    fn name(&self) -> &str {
        "labelled"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .title_bar
            .add_shaped(
                "ext.labelled.item",
                TIP,
                TitleBarItemShape::SQUARE.with_text(LABEL),
                Face,
            )
            .expect("the item");
    }
}

/// The default scale and a larger Text size.
fn scales() -> [TextScale; 2] {
    [TextScale::DEFAULT, TextScale::from_base(16.0)]
}

/// The smallest Text size the preference offers: the field's measured
/// minimum is under the 330 px step there.
fn smallest() -> TextScale {
    TextScale::from_base(f32::from(crate::text_size::TEXT_SIZE_MIN_PX))
}

fn app_at(scale: TextScale, width: f32) -> Signex {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.text_scale = scale;
    app.ui_state.window_size = (width, 900.0);
    app
}

/// [`app_at`] with the labelled item on the title bar.
fn app_with_item(scale: TextScale, width: f32) -> Signex {
    let host = ExtensionHost::install(vec![Box::new(Labelled)]).expect("installs");
    let mut app = app_at(scale, width).with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app
}

/// Width of the placeholder as a text widget lays it out at `scale`, shaped
/// as a text input shapes its placeholder.
fn placeholder_w(app: &Signex, scale: TextScale) -> f32 {
    let metrics = SearchFieldMetrics::at(scale);
    let shown = text(t!(app.ui_state.i18n, ids::MENU_BAR_SEARCH_PLACEHOLDER))
        .size(metrics.input_text)
        .font(app.chrome_ui_font())
        .shaping(Shaping::Advanced)
        .boxed();
    natural::<Message>(shown, &placeholder(app)).width
}

fn placeholder(app: &Signex) -> String {
    app.ui_state
        .i18n
        .message(ids::MENU_BAR_SEARCH_PLACEHOLDER, &[])
        .into_string()
}

fn chrome(app: &Signex) -> iced::Element<'_, Message> {
    app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens)
}

/// The widest window, at or under 2400 px, that shows the button.
fn breakpoint(scale: TextScale) -> f32 {
    let mut app = app_at(scale, 2400.0);
    for step in (200..=2400).rev() {
        let width = step as f32;
        app.ui_state.window_size = (width, 900.0);
        if matches!(app.chrome_search_slot(), SearchSlot::Button { .. }) {
            return width;
        }
    }
    panic!("no window down to 200 px shows the search button at {scale:?}");
}

/// A window narrow enough for the button at `scale`.
fn collapsed(scale: TextScale) -> Signex {
    let width = breakpoint(scale);
    let app = app_at(scale, width);
    assert!(matches!(
        app.chrome_search_slot(),
        SearchSlot::Button { .. }
    ));
    app
}

/// From the narrowest layout to the widest, with and without a labelled
/// title bar item, in each menu layout and with the field's minimum under
/// and over the 330 px step: wherever the field shows, its laid-out input
/// is at least as wide as the placeholder laid out as text (the report:
/// "Search commands, p" at 1024 px); wherever it does not fit, no input is
/// drawn.
#[test]
fn the_field_shows_its_whole_placeholder_or_becomes_the_button() {
    let [default, larger] = scales();
    for scale in [smallest(), default, larger] {
        let bare = each_menu_layout(|| app_at(scale, 2400.0));
        let with_item = each_menu_layout(|| app_with_item(scale, 2400.0));
        for app in bare.into_iter().chain(with_item) {
            placeholder_never_clipped(app, scale);
        }
    }
}

fn placeholder_never_clipped(mut app: Signex, scale: TextScale) {
    let (mut fields, mut buttons) = (0, 0);
    let text = placeholder(&app);
    let needed = placeholder_w(&app, scale);
    let widths = (40..=240).map(|step| step as f32 * 8.0).chain([1024.0]);
    for width in widths {
        app.ui_state.window_size = (width, 900.0);
        let slot = app.chrome_search_slot();
        let inputs = lay_out_inputs(chrome(&app), Size::new(width, STRIP_H));
        match slot {
            SearchSlot::Field { .. } => {
                fields += 1;
                let input = inputs
                    .iter()
                    .find(|input| input.text == text)
                    .unwrap_or_else(|| panic!("no placeholder at {width}: {inputs:?}"));
                assert!(
                    input.bounds.width + 0.5 >= needed,
                    "the placeholder is cut off at {width} ({scale:?}): \
                         input {} px, text {needed} px",
                    input.bounds.width
                );
            }
            SearchSlot::Button { .. } => {
                buttons += 1;
                assert!(
                    inputs.is_empty(),
                    "an input beside the button at {width}: {inputs:?}"
                );
            }
        }
    }
    assert!(fields > 0 && buttons > 0, "fixture: {scale:?} sweeps both");
}

/// The maintainer's ruling on #4153: the items keep #4039's 330 px step and
/// only the search uses its measured minimum. On the widest window where the
/// room for the field is just under that minimum, the search is its button
/// and the item shows its label. One pixel wider, beside the field, the
/// label shows only where the minimum is over 330 px; up to that the item
/// had dropped it for the field. The smallest and the largest Text size
/// put the minimum under and over the step on every platform.
#[test]
fn just_under_the_measured_minimum_the_search_collapses_and_the_item_keeps_its_label() {
    let [default, larger] = scales();
    let minimum = |scale| app_with_item(scale, 2400.0).search_field_min_w();
    assert!(minimum(smallest()) < SEARCH_TEXT_MIN_W, "fixture: under");
    assert!(minimum(larger) > SEARCH_TEXT_MIN_W, "fixture: over");
    for scale in [smallest(), default, larger] {
        for app in each_menu_layout(|| app_with_item(scale, 2400.0)) {
            label_shows_beside_the_new_button(app);
        }
    }
}

fn label_shows_beside_the_new_button(mut app: Signex) {
    let min_w = app.search_field_min_w();
    let width = (NARROWEST..=2400)
        .rev()
        .map(|step| step as f32)
        .find(|&width| {
            app.ui_state.window_size = (width, 900.0);
            matches!(app.chrome_search_slot(), SearchSlot::Button { .. })
        })
        .expect("a window narrow enough for the button");
    let label = app.ui_state.i18n.message(LABEL, &[]).into_string();
    let mut shows_label = |width: f32| {
        app.ui_state.window_size = (width, 900.0);
        let texts = lay_out_texts(chrome(&app), Size::new(width, STRIP_H));
        let drawn = texts
            .iter()
            .any(|laid| laid.text == label && laid.bounds.width > 0.0);
        let sized = app.title_bar_item_sizes(None).with_text();
        assert_eq!(drawn, sized, "the label drawn and sized at {width}");
        drawn
    };
    assert!(
        shows_label(width),
        "the item dropped its label at {width}, where the search just collapsed"
    );
    assert_eq!(
        shows_label(width + 1.0),
        min_w > SEARCH_TEXT_MIN_W,
        "the label beside the narrowest field at {}, minimum {min_w} px",
        width + 1.0
    );
}

/// From 2400 px down to 480 px, one pixel at a time, with a labelled item
/// at the default size: once the search is its button no narrower window
/// shows the field again (the room the item text gives back when it drops
/// must not bring it back), and the field never widens as the window
/// narrows.
#[test]
fn the_search_never_comes_back_or_widens_as_the_window_narrows() {
    let mut app = app_with_item(TextScale::DEFAULT, 2400.0);
    let mut collapsed_at = None;
    let mut last_w = f32::INFINITY;
    for step in (480..=2400).rev() {
        let width = step as f32;
        app.ui_state.window_size = (width, 900.0);
        match app.chrome_search_slot() {
            SearchSlot::Field { w, .. } => {
                assert!(
                    collapsed_at.is_none(),
                    "the field came back at {width} after the button at {collapsed_at:?}"
                );
                assert!(
                    w <= last_w,
                    "the field grew to {w} at {width} from {last_w}"
                );
                last_w = w;
            }
            SearchSlot::Button { .. } if collapsed_at.is_none() => collapsed_at = Some(width),
            SearchSlot::Button { .. } => {}
        }
    }
    assert!(
        collapsed_at.is_some(),
        "fixture: the sweep reaches the button"
    );
}

/// A click on the button sends the message the field's palette opens on.
#[test]
fn a_click_on_the_search_button_opens_the_command_search() {
    let app = collapsed(TextScale::DEFAULT);
    let (x, w) = app.chrome_search_slot().anchor();
    let width = app.ui_state.window_size.0;
    let at = Point::new(x + w / 2.0, STRIP_H / 2.0);
    let messages = messages_on_click_at(chrome(&app), Size::new(width, STRIP_H), None, at);
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::CommandPalette(CommandPaletteMsg::Open))),
        "the click at {at:?} sent {messages:?}"
    );
}

/// Ctrl+K opens the palette while the title bar shows the button, and the
/// open palette keeps the button in place.
#[test]
fn ctrl_k_opens_the_command_search_with_the_search_collapsed() {
    let mut app = collapsed(TextScale::DEFAULT);
    let slot = app.chrome_search_slot();
    assert!(!app.ui_state.command_palette.open);
    let window = app.ui_state.main_window_id.expect("main window");
    let key = keyboard::Key::Character("k".into());
    let event = keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::CTRL,
        text: None,
        repeat: false,
    };
    let _ = app.handle_key_input(window, event);
    assert!(app.ui_state.command_palette.open, "Ctrl+K left it closed");
    assert_eq!(app.chrome_search_slot(), slot);
}

/// A larger Text size (or its preview, which sets the same live scale)
/// collapses the search on a wider window.
#[test]
fn a_larger_text_size_collapses_the_search_on_a_wider_window() {
    let [default, larger] = scales();
    let (at_default, at_larger) = (breakpoint(default), breakpoint(larger));
    assert!(
        at_larger > at_default,
        "the button shows up to {at_larger} px at the larger size, {at_default} px at the default"
    );
    let app = app_at(larger, at_default + 1.0);
    assert!(matches!(
        app.chrome_search_slot(),
        SearchSlot::Button { .. }
    ));
}
