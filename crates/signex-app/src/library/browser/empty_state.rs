//! Library Browser — empty-state CTA card.
//!
//! Centred call-to-action shown when the library has no tables yet.
//! Extracted verbatim from the former single-file `browser` module.

use super::*;
use iced::widget::column;

/// Default type / spacing scales; equal to the old literals at the default size.
const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;

pub(super) fn view_empty_state<'a>(
    library_path: &'a std::path::Path,
    lib: &'a OpenLibrary,
    tokens: &'a ThemeTokens,
    read_only: bool,
) -> Element<'a, LibraryMessage> {
    let text_c = theme_ext::text_primary(tokens);
    let muted = theme_ext::text_secondary(tokens);
    let border = theme_ext::border_color(tokens);
    // Hoisted owned path — see the comment in `sidebar::view_table_list`.
    let lib_pb: std::path::PathBuf = library_path.to_path_buf();

    let library_for_add = lib_pb.clone();
    let add_btn = button(
        text(raw("Add Component"))
            .size(BROWSER_TEXT_SIZE)
            .color(crate::styles::tokens::resolve(tokens).primary_ink),
    )
    .padding(crate::kit::library_faces::empty_action_pad())
    .on_press_maybe((!read_only).then(|| LibraryMessage::BrowserAddComponent {
        library_path: library_for_add,
        table: None,
    }))
    .style(crate::styles::primary_button(tokens));

    let card_bg = super::look::inert_fill(tokens);
    let card_radius = crate::styles::Radii::GRAPHITE.card;
    let card = container(
        column![
            text(raw(format!("{}.snxlib", lib.display_name)))
                .size(TS.heading)
                .color(text_c),
            Space::new().height(4).boxed(),
            text(raw("No components — Add Component to begin"))
                .size(TS.label)
                .color(muted)
                .boxed(),
            Space::new().height(14).boxed(),
            add_btn.boxed(),
        ]
        .align_x(iced::Alignment::Center),
    )
    .padding(crate::kit::library_faces::empty_card_pad())
    .style(crate::kit::surface::framed(
        Some(card_bg),
        border,
        card_radius,
    ))
    .boxed();

    container(card)
        .padding(crate::kit::library_faces::empty_page_pad())
        .center(Length::Fill)
        .style(crate::styles::modal_card(tokens))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::lay_out_texts;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The empty-state card draws its title, hint and action in both
    /// Graphite themes.
    #[test]
    fn the_empty_state_builds_in_both_graphite_themes() {
        let app = super::super::narrow_tests::app_with_the_stock_open();
        let stock = super::super::narrow_tests::stock_file();
        let lib = app
            .library
            .open_libraries
            .iter()
            .find(|lib| lib.root == stock)
            .expect("the stock library is open");
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            let view = view_empty_state(&stock, lib, &tokens, false);
            let texts = lay_out_texts(view, iced::Size::new(600.0, 400.0));
            let shows = |label: &str| texts.iter().any(|t| t.text == label);
            assert!(shows("Add Component"), "{id:?}: the action");
            assert!(
                shows("No components — Add Component to begin"),
                "{id:?}: the hint"
            );
        }
    }
}
