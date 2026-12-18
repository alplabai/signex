//! The title bar a borderless dialog window draws in place of the OS one:
//! the Signex mark, the title, an optional subtitle and the Graphite close.
//! Pressing the bar moves the window; the close runs the OS close path, so
//! the dialog's own cancel (and any dirty guard) still decides.

use std::sync::LazyLock;

use iced::widget::{Row, Space, container, mouse_area, svg};
use iced::{Alignment, Element, Length};
use signex_types::theme::ThemeTokens;
use signex_widgets::{raw, text};

use super::*;
use crate::styles::{LINE_HEIGHT, Spacing, TypeScale, ti, tokens};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Height of the title bar of a borderless dialog window (the kit's
/// `dialog_header::window_bar`).
pub(crate) const DIALOG_TITLE_BAR_H: f32 = crate::kit::dialog_header::HEIGHT;
/// Side of the mark in the title bar: one line of the title text (#2397).
const MARK_SIZE: f32 = TS.heading * LINE_HEIGHT;

/// The Signex mark, as in the main window's menu bar.
static MARK: LazyLock<svg::Handle> = LazyLock::new(|| {
    svg::Handle::from_memory(
        include_bytes!("../../../../assets/icons/chrome/signex_mark.svg").as_slice(),
    )
});

/// The title bar of the borderless dialog window `window`.
pub(crate) fn dialog_title_bar<'a>(
    window: iced::window::Id,
    title: String,
    subtitle: Option<String>,
    theme_tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = tokens::resolve(theme_tokens);
    let mut line: Row<Element<'a, Message>> = Row::new().spacing(SP.m).align_y(Alignment::Center);
    line = line.push(svg(MARK.clone()).width(MARK_SIZE).height(MARK_SIZE).boxed());
    // raw: the title and subtitle come from `detached_modal_title` /
    // `detached_modal_subtitle`, already rendered from the catalog.
    line = line.push(
        text(raw(title))
            .size(TS.heading)
            .color(ti(theme_tokens.text))
            .boxed(),
    );
    if let Some(sub) = subtitle.filter(|s| !s.trim().is_empty()) {
        line = line.push(text(raw(sub)).size(TS.label).color(r.ink3).boxed());
    }
    line = line.push(Space::new().width(Length::Fill).boxed());
    line = line.push(super::header::neutral_close_button(
        theme_tokens,
        Message::Window(WindowMsg::DialogCloseClicked(window)),
    ));
    let bar = crate::kit::dialog_header::window_bar(theme_tokens, line.boxed());
    mouse_area(bar)
        .on_press(Message::Window(WindowMsg::DialogTitleBarPressed(window)))
        .boxed()
}

impl Signex {
    /// The whole of the dialog window `window` showing `modal`: the body on
    /// the dialog surface, under the title bar (and inside resize edges for
    /// a resizable dialog) when the window was opened borderless. The net
    /// colour palette keeps its card size in a larger window.
    pub(in crate::app::view) fn view_dialog_window(
        &self,
        window: iced::window::Id,
        modal: crate::app::state::ModalId,
    ) -> Element<'_, Message> {
        view_dialog_window(self, window, modal)
    }
}

fn view_dialog_window(
    app: &Signex,
    window: iced::window::Id,
    modal: crate::app::state::ModalId,
) -> Element<'_, Message> {
    let theme_tokens = &app.document_view.panel_ctx.tokens;
    let body = container(app.view_detached_modal(window, modal))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(crate::styles::modal_card(theme_tokens))
        .boxed();
    let borderless = app.dialog_window_is_borderless(window);
    let carded = |framed| {
        if modal == crate::app::state::ModalId::NetColorPalette {
            app.view_net_color_palette_window(framed, borderless)
        } else {
            framed
        }
    };
    if !borderless {
        return carded(body);
    }
    let bar = dialog_title_bar(
        window,
        app.title(window),
        app.detached_modal_subtitle(modal),
        theme_tokens,
    );
    let framed = carded(
        iced::widget::column![bar, body]
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed(),
    );
    if crate::app::handlers::erc::modal_is_fixed(modal) {
        return framed;
    }
    iced::widget::stack![
        framed,
        Signex::resize_edges_overlay_with(move |direction| {
            Message::Window(WindowMsg::DialogEdgePressed(window, direction))
        })
    ]
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mark the bar draws is the bundled Signex mark.
    #[test]
    fn the_title_bar_mark_is_the_signex_mark() {
        let src = include_str!("../../../../assets/icons/chrome/signex_mark.svg");
        assert!(src.contains("aria-label=\"Signex\""));
    }

    /// #2397: the mark is at least as tall as the laid-out title line, and
    /// fits the bar.
    #[test]
    fn the_mark_is_as_tall_as_the_title_line() {
        let t = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::BUILTINS[0]);
        let bar = dialog_title_bar(iced::window::Id::unique(), "Exit Signex".into(), None, &t);
        let texts = crate::layout_probe::lay_out_texts(bar, iced::Size::new(640.0, 200.0));
        let title = crate::layout_probe::find(&texts, "Exit Signex").bounds;
        assert!(
            MARK_SIZE >= title.height - 0.5,
            "mark {MARK_SIZE} px, title line {} px",
            title.height
        );
        const { assert!(MARK_SIZE < DIALOG_TITLE_BAR_H, "the mark fits the bar") };
    }

    #[test]
    fn the_title_bar_builds_for_every_theme() {
        for id in signex_types::theme::ThemeId::BUILTINS {
            let t = signex_types::theme::theme_tokens(*id);
            let w = iced::window::Id::unique();
            let _ = dialog_title_bar(w, "Copy to Library".into(), None, &t);
            let _ = dialog_title_bar(w, "ERC".into(), Some("Board".into()), &t);
        }
    }
}
