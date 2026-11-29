//! Library Browser — the rails a narrow tab folds its side panes into
//! (#2701, see `fit.rs`): the sidebar's icon rail at the left and the
//! preview pane's rail, with its show / hide toggle, at the right.

use super::fit::RAIL_W;
use super::toolbar::COLUMN_BUTTON;
use super::*;
use super::{grid, header, look};
use iced::widget::svg::Handle;

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// The chrome glyphs are drawn in the theme ink by [`header::tinted_icon`],
/// so any one theme picks the file.
const GLYPH_THEME: signex_types::theme::ThemeId = signex_types::theme::ThemeId::GraphiteDark;

/// The sidebar folded to icons: one button per open library, then one per
/// table of this library, the open library and the active table on the
/// neutral `selected` fill. Each names itself in a tooltip.
pub(super) fn sidebar_rail<'a>(
    library_path: &'a std::path::Path,
    library_state: &'a LibraryState,
    lib: &'a OpenLibrary,
    browser: &'a LibraryBrowserState,
    tokens: &'a ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let mut col: Column<Element<'a, LibraryMessage>> = Column::new()
        .spacing(SP.xs)
        .padding([SP.m, SP.xs])
        .align_x(iced::Alignment::Center)
        .width(Length::Fill);
    for open in &library_state.open_libraries {
        col = col.push(rail_button(
            crate::icons::icon_chrome_library(GLYPH_THEME),
            open.root == library_path,
            LibraryMessage::OpenLibraryBrowser(open.root.clone()),
            UserText::new(open.display_name.clone()),
            tokens,
        ));
    }
    let line = crate::styles::tokens::resolve(tokens).line_soft;
    col = col.push(
        container(Space::new())
            .width(Length::Fill)
            .height(1.0)
            .style(move |_: &Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(line)),
                ..iced::widget::container::Style::default()
            })
            .boxed(),
    );
    let mut names: Vec<&String> = lib.tables.keys().collect();
    names.sort();
    for name in names {
        col = col.push(rail_button(
            crate::icons::icon_dd_table(GLYPH_THEME),
            browser.active_table.as_deref() == Some(name.as_str()),
            LibraryMessage::BrowserSelectTable {
                library_path: library_path.to_path_buf(),
                table: name.clone(),
            },
            UserText::new(name.clone()),
            tokens,
        ));
    }
    rail_frame(
        scrollable(col)
            .direction(crate::styles::thin_vertical())
            .style(crate::styles::scrollbar_style(tokens))
            .height(Length::Fill)
            .boxed(),
        false,
        tokens,
    )
}

/// One icon button of the sidebar rail, `name` in its tooltip.
fn rail_button<'a>(
    icon: Handle,
    active: bool,
    on_press: LibraryMessage,
    name: UserText,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    use iced::widget::button::{Status, Style};
    let (active_bg, hover_bg) = (look::active_fill(tokens), look::row_hover_fill(tokens));
    let ink = if active {
        crate::panels::graphite::selected_row_inks(tokens).0
    } else {
        crate::styles::tokens::resolve(tokens).ink3
    };
    let b = button(container(header::tinted_icon(icon, TS.body, ink)).center(Length::Fill))
        .width(COLUMN_BUTTON)
        .height(COLUMN_BUTTON)
        .padding(0)
        .on_press(on_press)
        .style(move |_: &Theme, status: Status| Style {
            background: if active {
                Some(iced::Background::Color(active_bg))
            } else if matches!(status, Status::Hovered | Status::Pressed) {
                Some(iced::Background::Color(hover_bg))
            } else {
                None
            },
            text_color: ink,
            border: Border {
                radius: crate::styles::Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..Style::default()
        });
    grid::with_tooltip(b.boxed(), name, tokens)
}

/// The rail the preview pane folds into. Its toggle, at the top and level
/// with the toolbar's column button, shows the pane again (the collapsed
/// dock panel's expand arrow) and, while the pane shows, folds it back.
pub(super) fn preview_rail<'a>(
    library_path: &std::path::Path,
    open: bool,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    use iced::widget::button::{Status, Style};
    let r = crate::styles::tokens::resolve(tokens);
    let (edge, ink) = (theme_ext::border_color(tokens), r.ink3);
    let hover = crate::styles::tokens::overlay(tokens, crate::styles::tokens::Overlay::Hover);
    let (icon, tip) = if open {
        (
            crate::icons::icon_collapse_right(GLYPH_THEME),
            ids::LIBRARY_BROWSER_PREVIEW_HIDE,
        )
    } else {
        (
            crate::icons::icon_expand_right(GLYPH_THEME),
            ids::LIBRARY_BROWSER_PREVIEW_SHOW,
        )
    };
    let toggle = button(container(header::tinted_icon(icon, TS.body, ink)).center(Length::Fill))
        .width(COLUMN_BUTTON)
        .height(COLUMN_BUTTON)
        .padding(0)
        .on_press(LibraryMessage::BrowserPreviewToggled {
            library_path: library_path.to_path_buf(),
        })
        .style(move |_: &Theme, status: Status| Style {
            background: (open || matches!(status, Status::Hovered | Status::Pressed))
                .then_some(iced::Background::Color(hover)),
            text_color: ink,
            border: Border {
                width: 1.0,
                color: edge,
                radius: crate::styles::Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..Style::default()
        });
    let body = iced::widget::column![grid::with_tooltip(toggle.boxed(), t!(i18n, tip), tokens)]
        .align_x(iced::Alignment::Center)
        .width(Length::Fill)
        .padding(iced::Padding {
            top: SP.m,
            ..iced::Padding::ZERO
        });
    rail_frame(body.boxed(), true, tokens)
}

/// A rail `RAIL_W` wide on the panel fill, its line on the side facing the
/// grid: the right edge for the sidebar's, the left edge for the preview's.
fn rail_frame<'a>(
    content: Element<'a, LibraryMessage>,
    line_left: bool,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let panel = crate::styles::ti(tokens.panel_bg);
    let line = theme_ext::border_color(tokens);
    container(content)
        .width(Length::Fixed(RAIL_W))
        .height(Length::Fill)
        .style(move |_: &Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(panel)),
            border: if line_left {
                Border {
                    color: line,
                    left: iced::border::Side::default().width(1.0),
                    ..Border::default()
                }
            } else {
                Border {
                    color: line,
                    right: iced::border::Side::default().width(1.0),
                    ..Border::default()
                }
            },
            ..iced::widget::container::Style::default()
        })
        .boxed()
}
