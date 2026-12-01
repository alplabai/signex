//! #3363, mockup row 119: the toolbar at the 240 px default left dock.
//! Place, Add and Edit are icon-only (their name is the tooltip) on one line
//! at every width, so the row-style switch and Delete stay inside the panel.

use iced::Point;
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, theme_tokens};

use super::frame::{self, Tools};
use crate::dock::{DEFAULT_LEFT_DOCK_WIDTH, DockMessage};
use crate::layout_probe::{lay_out_texts, probe_points};
use crate::library::messages::{LibraryMessage, PickerMsg};
use crate::library::state::LibraryRowStyle;
use crate::panels::PanelMsg;
use crate::styles::ChromeMetrics;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

fn all_enabled() -> Tools {
    Tools {
        place: Some(DockMessage::Panel(PanelMsg::FpLibrarySelectInternal(1))),
        place_blocked: None,
        add: Some(DockMessage::Panel(PanelMsg::FpLibrarySelectInternal(2))),
        edit: Some(DockMessage::Panel(PanelMsg::FpLibraryEditInternal(3))),
        delete: Some(DockMessage::Panel(PanelMsg::FpLibraryDeleteInternal(4))),
        delete_blocked: None,
    }
}

/// The toolbar in a panel `width` wide, in `theme`.
fn toolbar_at(
    width: f32,
    theme: ThemeId,
    tools: Tools,
) -> (iced::Element<'static, DockMessage>, iced::Size) {
    // The tokens live for the whole test run.
    let tokens: &'static _ = Box::leak(Box::new(theme_tokens(theme)));
    let bar = frame::toolbar(
        tools,
        LibraryRowStyle::Compact,
        tokens,
        I18n::en_us_ref(),
    );
    (bar, iced::Size::new(width, 120.0))
}

/// Every message a click publishes on the toolbar line, moving across the
/// panel from its left edge to `width`.
fn sent_along_the_line(width: f32, theme: ThemeId, tools: Tools) -> Vec<DockMessage> {
    let (bar, window) = toolbar_at(width, theme, tools);
    let y = ChromeMetrics::DEFAULT.row / 2.0;
    let points: Vec<Point> = (0..width as u32).map(|x| Point::new(x as f32, y)).collect();
    probe_points(bar, window, &points)
        .into_iter()
        .flat_map(|probe| probe.clicked)
        .collect()
}

#[test]
fn place_add_and_edit_draw_no_caption() {
    for theme in THEMES {
        let (bar, window) = toolbar_at(DEFAULT_LEFT_DOCK_WIDTH, theme, all_enabled());
        let texts = lay_out_texts(bar, window);
        for caption in ["Place", "Add", "Edit"] {
            assert!(
                texts.iter().all(|t| t.text != caption),
                "{theme:?}: {caption} still has a caption: {texts:#?}"
            );
        }
    }
}

/// Delete is found by pressing down the toolbar line: its icon button is the
/// last control and publishes the delete message. At 240 px it must answer
/// a press that lies inside the panel width.
#[test]
fn delete_and_the_switch_answer_a_press_inside_a_240_px_panel() {
    let width = DEFAULT_LEFT_DOCK_WIDTH;
    for theme in THEMES {
        let sent = sent_along_the_line(width, theme, all_enabled());
        let has = |want: &dyn Fn(&DockMessage) -> bool| sent.iter().any(want);
        assert!(
            has(&|m| matches!(
                m,
                DockMessage::Panel(PanelMsg::FpLibraryDeleteInternal(4))
            )),
            "{theme:?}: Delete is out of reach: {sent:?}"
        );
        for style in [LibraryRowStyle::Compact, LibraryRowStyle::Thumbnail] {
            assert!(
                has(&|m| matches!(
                    m,
                    DockMessage::Library(LibraryMessage::Picker(
                        PickerMsg::PanelRowStylePicked(s)
                    )) if *s == style
                )),
                "{theme:?}: the {style:?} switch button is out of reach: {sent:?}"
            );
        }
        for (name, want) in [
            ("Place", PanelMsg::FpLibrarySelectInternal(1)),
            ("Add", PanelMsg::FpLibrarySelectInternal(2)),
            ("Edit", PanelMsg::FpLibraryEditInternal(3)),
        ] {
            assert!(
                has(&|m| matches!(m, DockMessage::Panel(p) if format!("{p:?}") == format!("{want:?}"))),
                "{theme:?}: {name} is out of reach: {sent:?}"
            );
        }
    }
}

/// Delete sits at the right end: its press point is the last `row` of the
/// panel width less the right padding, so a press there, and not one past
/// the padding, deletes.
#[test]
fn delete_ends_the_toolbar_inside_the_right_padding() {
    let width = DEFAULT_LEFT_DOCK_WIDTH;
    let cm = ChromeMetrics::DEFAULT;
    let (bar, window) = toolbar_at(width, ThemeId::GraphiteLight, all_enabled());
    let y = cm.row / 2.0;
    let inside = Point::new(width - frame::SP.m - cm.row / 2.0, y);
    let past = Point::new(width - frame::SP.m + 2.0, y);
    let probes = probe_points(bar, window, &[inside, past]);
    assert!(
        probes[0].clicked.iter().any(|m| matches!(
            m,
            DockMessage::Panel(PanelMsg::FpLibraryDeleteInternal(4))
        )),
        "{:?}",
        probes[0].clicked
    );
    assert!(probes[1].clicked.is_empty(), "{:?}", probes[1].clicked);
}

/// A tool with no target takes no press, with or without a reason.
#[test]
fn a_disabled_toolbar_publishes_nothing() {
    let tools = Tools {
        place_blocked: Some(signex_i18n::ids::LIBRARY_PANEL_PLACE),
        ..Tools::default()
    };
    let sent = sent_along_the_line(DEFAULT_LEFT_DOCK_WIDTH, ThemeId::GraphiteDark, tools);
    assert!(
        sent.iter()
            .all(|m| matches!(m, DockMessage::Library(LibraryMessage::Picker(_)))),
        "only the row-style switch is live: {sent:?}"
    );
}
