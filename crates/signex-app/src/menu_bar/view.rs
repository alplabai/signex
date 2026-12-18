//! Menu-bar view: renders the declarative [`MenuBarModel`] as iced_aw menus
//! plus the Signex wordmark. What the menus contain lives in `model/`.

use super::model::{
    ItemState, Menu as MenuModel, MenuBarModel, MenuEntry, MenuItem, menu_bar_model,
};
use super::*;
use crate::kit::bar_faces;

type MenuItemView = Item<'static, MenuMessage, Theme, iced::Renderer>;

// ─── View: Menu Bar ──────────────────────────────────────────

/// The menu bar in `tokens`' theme; `ui_font` is the face its labels draw
/// in, which the Graphite dropdowns are fitted to.
pub fn view(
    tokens: &ThemeTokens,
    ui_font: &str,
    ctx: MenuContext<'_>,
) -> Element<'static, MenuMessage> {
    view_with_edition(tokens, ui_font, ctx, None)
}

/// [`view`] with `edition`, the label the branding draws beside the mark
/// (#4039); with `None` the row is the mark and the roots alone.
pub fn view_with_edition(
    tokens: &ThemeTokens,
    ui_font: &str,
    ctx: MenuContext<'_>,
    edition: Option<&str>,
) -> Element<'static, MenuMessage> {
    let mc = MenuColors::from_tokens(tokens);
    let planned = ctx
        .i18n
        .message(signex_i18n::menu_ids::MENU_PLANNED_TOOLTIP, &[]);
    let mb = render_menu_bar(&menu_bar_model(&ctx), mc, ui_font, &planned);

    let mut bar = row![graphite::mark()]
        .spacing(graphite::MARK_GAP)
        .align_y(iced::Alignment::Center);
    if let Some(label) = edition {
        bar = bar.push(graphite::edition_label(label, mc));
    }
    iced::advanced::Widget::_boxed(bar.push(mb.into()))
}

fn render_menu_bar(
    model: &MenuBarModel,
    mc: MenuColors,
    ui_font: &str,
    planned: &signex_i18n::Localized,
) -> MenuBar<'static, MenuMessage, Theme, iced::Renderer> {
    MenuBar::new(
        model
            .menus
            .iter()
            .map(|menu| render_root(menu, mc, ui_font, planned))
            .collect(),
    )
    .spacing(bar_faces::MENU_ROOT_GAP)
    .padding(bar_faces::menu_bar_pad())
    .close_on_item_click_global(true)
    .close_on_background_click_global(true)
    // `Backdrop` paints `styling.path` behind the active root while its
    // dropdown is open, so "File / Edit / Place / …" stays visibly lit
    // after the pointer leaves the root and enters the submenu — matches
    // Altium. `FakeHovering` (the default) only affects items inside the
    // dropdown and leaves the root dark.
    .draw_path(DrawPath::Backdrop)
    .style(graphite::bar_style(mc))
}

fn render_root(
    menu: &MenuModel,
    mc: MenuColors,
    ui_font: &str,
    planned: &signex_i18n::Localized,
) -> MenuItemView {
    Item::with_menu(
        graphite::root_btn(&menu.title, mc),
        render_dropdown(menu, mc, ui_font, planned),
    )
}

fn render_submenu(
    menu: &MenuModel,
    mc: MenuColors,
    ui_font: &str,
    planned: &signex_i18n::Localized,
) -> MenuItemView {
    let launcher = graphite::submenu_btn(&menu.title, mc);
    Item::with_menu(launcher, render_dropdown(menu, mc, ui_font, planned))
}

fn render_dropdown(
    menu: &MenuModel,
    mc: MenuColors,
    ui_font: &str,
    planned: &signex_i18n::Localized,
) -> Menu<'static, MenuMessage, Theme, iced::Renderer> {
    let shape = graphite::RowShape::of(menu);
    let items = menu
        .entries
        .iter()
        .map(|entry| render_entry(entry, mc, shape, ui_font, planned))
        .collect();
    // Fitted to its rows, 28 px rows with no gaps between them, so every
    // hover fill touches the next and the card pads its rows evenly.
    Menu::new(items)
        .width(Length::Fixed(graphite::dropdown_width(menu, ui_font)))
        .offset(4.0)
        .padding(graphite::dropdown_padding())
}

fn render_entry(
    entry: &MenuEntry,
    mc: MenuColors,
    shape: graphite::RowShape,
    ui_font: &str,
    planned: &signex_i18n::Localized,
) -> MenuItemView {
    match entry {
        MenuEntry::Item(item) => render_item(item, mc, shape, planned),
        MenuEntry::Submenu(menu) => render_submenu(menu, mc, ui_font, planned),
        MenuEntry::Separator => Item::new(graphite::separator(mc)),
    }
}

/// A row dispatches only when it has a handler and is enabled; otherwise it
/// renders greyed out with no press handler. A header is a caption, not a
/// button, so it takes neither hover nor press.
fn render_item(
    item: &MenuItem,
    mc: MenuColors,
    shape: graphite::RowShape,
    planned: &signex_i18n::Localized,
) -> MenuItemView {
    if item.is_header() {
        return Item::new(graphite::header_row(&item.label, mc));
    }
    let shortcut = item.shortcut.as_ref().map(|s| s.text.clone());
    let row = graphite::item_btn(
        &item.label,
        item.checked,
        item.icon,
        shortcut,
        item.dispatches().cloned(),
        mc,
        shape,
    );
    // Mockup row 207: a tile row previews its panes while hovered.
    if let Some(preview) = &item.preview {
        let card = super::tile_preview::card(preview, mc);
        return Item::new(iced::advanced::Widget::_boxed(
            signex_widgets::tooltip(row, card, iced::widget::tooltip::Position::Right).gap(8),
        ));
    }
    let ItemState::Placeholder { reason } = &item.state else {
        return Item::new(row);
    };
    // A planned feature reads as planned rather than broken (#1251); a row
    // with a reason says why it is greyed (#2360).
    let hint_text = match reason {
        Some(reason) => text(signex_i18n::UserText::new(reason)),
        None => text(planned.clone()),
    };
    let hint = container(hint_text.size(MENU_SHORTCUT_SIZE).color(mc.text))
        .padding(bar_faces::hint_pad())
        .style(signex_widgets::active_bar_dropdown::tooltip_style(
            mc.hover, mc.border,
        ));
    Item::new(iced::advanced::Widget::_boxed(
        signex_widgets::tooltip(row, hint, iced::widget::tooltip::Position::Right).gap(4),
    ))
}
