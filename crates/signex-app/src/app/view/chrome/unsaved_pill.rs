//! The title bar's unsaved pill (mockup row 4): a neutral count chip
//! "● N unsaved" (#3245: a count pill is `PillTone::Neutral`; the dot keeps
//! the tab dirty dot's accent) just left of the theme toggle while any
//! document has unsaved changes. A click runs Save All. The window is
//! borderless, so the OS title that also counts them shows only in the
//! taskbar.

use iced::widget::{container, row, space};
use iced::{Alignment, Background, Border, Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_widgets::{button, text};

use super::{SP, TS};
use crate::app::Message;
use crate::dock::measure::text_width_in;
use crate::menu_bar::MenuMessage;
use crate::styles::{self, PillTone, Radii, ti};

/// Height of the pill: two caption lines' worth, inside the title bar's
/// field height.
const PILL_H: f32 = TS.caption * 2.0;
/// Side padding inside the pill.
const PILL_PAD_X: f32 = SP.m;
/// Diameter of the dot before the count.
const DOT: f32 = TS.caption * 0.6;
/// Space between the dot and the count.
const DOT_GAP: f32 = SP.s;
/// Space between the pill and the theme toggle (mockup row 4: 8 px).
pub(super) const PILL_GAP: f32 = SP.m;

/// The pill's text: "N unsaved".
fn pill_label(i18n: &I18n, count: usize) -> signex_i18n::Localized {
    t!(i18n, ids::CHROME_UNSAVED_PILL, "count" => count)
}

/// Width of the pill for `count` unsaved documents with its text in `font`,
/// rounded up to a whole pixel.
fn pill_width(i18n: &I18n, count: usize, font: iced::Font) -> f32 {
    let label = pill_label(i18n, count).into_string();
    (2.0 * PILL_PAD_X + DOT + DOT_GAP + text_width_in(&label, TS.caption, font)).ceil()
}

/// The shown pill's count, width and font, measured once a frame and shared
/// by the search slot and the pill itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PillSize {
    count: usize,
    width: f32,
    font: iced::Font,
}

impl PillSize {
    /// The pill for `count` unsaved documents with its text in `font`;
    /// `None` at zero, when it is hidden.
    pub(super) fn of(i18n: &I18n, count: usize, font: iced::Font) -> Option<Self> {
        (count > 0).then(|| Self {
            count,
            width: pill_width(i18n, count, font),
            font,
        })
    }

    /// Room `pill` takes in the title bar's right cluster, its gap to the
    /// theme toggle included; zero while it is hidden.
    pub(super) fn room(pill: Option<Self>) -> f32 {
        pill.map_or(0.0, |p| p.width + PILL_GAP)
    }
}

/// Room the pill for `count` unsaved documents takes in the right cluster;
/// zero while nothing is unsaved.
#[cfg(test)]
fn pill_room(i18n: &I18n, count: usize, font: iced::Font) -> f32 {
    PillSize::room(PillSize::of(i18n, count, font))
}

/// The pill `size` describes, `None` while it is hidden. It is exactly the
/// measured width, so the room the search field leaves for it fits.
pub(super) fn unsaved_pill(
    tokens: &signex_types::theme::ThemeTokens,
    i18n: &I18n,
    size: Option<PillSize>,
) -> Option<Element<'static, Message>> {
    let PillSize { count, width, font } = size?;
    let (fill, ink) = styles::pill_colors(tokens, PillTone::Neutral);
    let accent = ti(tokens.accent);
    let line = ti(tokens.border);
    let dot =
        container(space::horizontal())
            .width(DOT)
            .height(DOT)
            .style(move |_: &iced::Theme| container::Style {
                background: Some(Background::Color(accent)),
                border: Border {
                    radius: (DOT / 2.0).into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });
    let content = row![
        dot.boxed(),
        text(pill_label(i18n, count))
            .size(TS.caption)
            .color(ink)
            .font(font)
            .boxed(),
    ]
    .spacing(DOT_GAP)
    .align_y(Alignment::Center);
    let btn = button(
        container(content)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding([0.0, PILL_PAD_X])
    .width(width)
    .height(PILL_H)
    .on_press(Message::Menu(MenuMessage::SaveAll))
    .style(move |_: &iced::Theme, status| button::Style {
        background: Some(Background::Color(fill)),
        text_color: ink,
        border: Border {
            width: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                1.0
            } else {
                0.0
            },
            color: line,
            radius: Radii::GRAPHITE.pill.into(),
            ..Border::default()
        },
        ..button::Style::default()
    });
    let tip = t!(i18n, ids::CHROME_UNSAVED_PILL_TOOLTIP, "count" => count);
    let hover = ti(tokens.hover);
    Some(super::graphite::chrome_tooltip(
        btn.boxed(),
        tip,
        hover,
        line,
        ti(tokens.text),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{lay_out_texts, messages_on_click};

    fn tokens() -> signex_types::theme::ThemeTokens {
        signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight)
    }

    /// Mockup row 4: no pill while nothing is unsaved; with two unsaved
    /// documents it reads "2 unsaved" and a click runs Save All.
    #[test]
    fn the_pill_counts_unsaved_documents_and_saves_all_on_click() {
        let i18n = I18n::en_us();
        let font = iced::Font::DEFAULT;
        assert!(PillSize::of(&i18n, 0, font).is_none());
        assert!(unsaved_pill(&tokens(), &i18n, PillSize::of(&i18n, 0, font)).is_none());
        assert_eq!(pill_room(&i18n, 0, font), 0.0);
        let label = pill_label(&i18n, 2).into_string();
        assert_eq!(label.replace(['\u{2068}', '\u{2069}'], ""), "2 unsaved");
        let window = iced::Size::new(400.0, 38.0);
        let pill =
            || unsaved_pill(&tokens(), &i18n, PillSize::of(&i18n, 2, font)).expect("a pill at 2");
        let texts = lay_out_texts(pill(), window);
        assert!(texts.iter().any(|t| t.text == label), "{texts:?}");
        let sent = messages_on_click(pill(), window, &label);
        assert!(
            sent.iter()
                .any(|m| matches!(m, Message::Menu(MenuMessage::SaveAll))),
            "a click on the pill runs Save All"
        );
    }

    /// The pill fits the title bar, is at least as wide as its text, and its
    /// room is its width plus the gap to the theme toggle.
    #[test]
    fn the_pill_fits_its_text_and_the_title_bar() {
        const {
            assert!(PILL_H <= crate::styles::ChromeMetrics::DEFAULT.field);
            assert!(DOT < PILL_H);
        }
        let i18n = I18n::en_us();
        let font = iced::Font::DEFAULT;
        let label = pill_label(&i18n, 12).into_string();
        let width = pill_width(&i18n, 12, font);
        assert!(width >= text_width_in(&label, TS.caption, font) + 2.0 * PILL_PAD_X);
        assert_eq!(pill_room(&i18n, 12, font), width + PILL_GAP);
        assert!(pill_width(&i18n, 2, font) <= width);
    }

    /// An unsaved document puts the pill in the app's title bar; the search
    /// field on a wide window does not move for it.
    #[test]
    fn an_unsaved_document_shows_the_pill_and_the_field_keeps_its_place() {
        let (mut app, _boot) = crate::app::Signex::new();
        app.ui_state.window_size = (1920.0, 1080.0);
        let before = app.chrome_search_slot();
        app.document_state
            .mark_document_dirty(std::path::Path::new("/w/carrier.snxpcb"));
        assert_eq!(app.unsaved_file_count(), 1);
        assert_eq!(app.chrome_search_slot(), before);
        let label = pill_label(&app.ui_state.i18n, 1).into_string();
        let tokens = app.document_view.panel_ctx.tokens.clone();
        let chrome = app.view_graphite_window_chrome(None, &tokens);
        let texts = lay_out_texts(chrome, iced::Size::new(1920.0, 38.0));
        assert!(texts.iter().any(|t| t.text == label), "{texts:?}");
    }

    /// Mockup row 4: with the pill in the right cluster the search field
    /// stays centred on a wide window and never runs under the pill.
    #[test]
    fn the_search_field_stays_centred_with_the_pill() {
        use super::super::graphite::{RIGHT_CLUSTER_W, SearchSlot, search_geometry};
        let i18n = I18n::en_us();
        let room = pill_room(&i18n, 2, iced::Font::DEFAULT);
        assert!(room > 0.0);
        let (app, _boot) = crate::app::Signex::new();
        let (_, trailing) =
            super::super::buttons::extents_for(&app.window_controls_layout(), false, true);
        for window_w in [1600.0_f32, 1920.0] {
            let menu_w = crate::menu_bar::approx_graphite_menu_bar_width(&i18n);
            let SearchSlot::Field { x, w } =
                search_geometry(window_w, 0.0, trailing + room, menu_w)
            else {
                panic!("expected the field at {window_w}");
            };
            assert!(
                (x + w / 2.0 - window_w / 2.0).abs() < 0.01,
                "off centre at {window_w}: x={x} w={w}"
            );
            let pill_left = window_w - trailing - RIGHT_CLUSTER_W - room;
            assert!(x + w <= pill_left, "runs under the pill at {window_w}");
        }
    }

    /// Through the app, from 200 px (the search button on every platform,
    /// the macOS system menu bar included) to 1920 px: on a window narrow
    /// enough for the field to clamp, an
    /// unsaved document moves or shrinks the search so it ends left of the
    /// pill, as the pill's text lands in the laid-out title bar; the search
    /// button, on a narrower window, sits left of the pill too.
    #[test]
    fn the_app_clamps_the_search_clear_of_the_pill_on_a_mid_width_window() {
        use super::super::graphite::{RIGHT_CLUSTER_W, SearchSlot};
        let (mut app, _boot) = crate::app::Signex::new();
        let fullscreen = app.ui_state.main_window_is_fullscreen();
        let (_, trailing) =
            super::super::buttons::extents_for(&app.window_controls_layout(), fullscreen, true);
        let mut clean = Vec::new();
        let widths: Vec<f32> = (10..=96).map(|n| n as f32 * 20.0).collect();
        for &window_w in &widths {
            app.ui_state.window_size = (window_w, 900.0);
            clean.push(app.chrome_search_slot());
        }
        app.document_state
            .mark_document_dirty(std::path::Path::new("/w/carrier.snxpcb"));
        let room = pill_room(&app.ui_state.i18n, 1, app.chrome_ui_font());
        let label = pill_label(&app.ui_state.i18n, 1).into_string();
        let tokens = app.document_view.panel_ctx.tokens.clone();
        let mut moved = 0;
        let mut buttons = 0;
        for (&window_w, before) in widths.iter().zip(&clean) {
            app.ui_state.window_size = (window_w, 900.0);
            let slot = app.chrome_search_slot();
            let pill_left = window_w - trailing - RIGHT_CLUSTER_W - room;
            let (x, w) = slot.anchor();
            assert!(
                x + w <= pill_left + 0.01,
                "under the pill at {window_w}: {slot:?}"
            );
            if slot != *before {
                moved += 1;
            }
            if matches!(slot, SearchSlot::Button { .. }) {
                buttons += 1;
                continue;
            }
            let chrome = app.view_graphite_window_chrome(None, &tokens);
            let texts = lay_out_texts(chrome, iced::Size::new(window_w, 38.0));
            let pill_text = crate::layout_probe::find(&texts, &label);
            assert!(
                pill_text.bounds.x >= x + w,
                "the pill's text at {} starts inside the field ending at {} ({window_w})",
                pill_text.bounds.x,
                x + w
            );
        }
        assert!(moved > 0, "the pill never moved or shrank the search");
        assert!(buttons > 0, "no width narrow enough for the search button");
    }
}
