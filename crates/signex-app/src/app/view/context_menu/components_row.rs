//! Right-click menu of a Components panel row (Place, Edit Component, Swap
//! Selected Part, Copy Part Number) and
//! the card that follows a row dragged toward the canvas (#2535).

use super::*;

use super::items::{dd_disabled, dd_msg, text};
use crate::dock::{PanelPosition, PanelSite};
use crate::library::messages::LibraryMessage;
use crate::library::state::ComponentsRowAction;
use crate::panels::components_panel::ROW_PLACE_COMMAND;
use signex_i18n::{I18n, menu_ids};
use signex_types::theme::ThemeId;
use signex_widgets::active_bar_dropdown::DropdownEntry;

/// Width of the row menu (mockup row 53); longer labels widen it.
const ROW_MENU_WIDTH: f32 = 212.0;

/// Menu rows: pure data, so the labels and messages are tested without a
/// renderer. `place_hint` is the key the active profile binds to
/// [`ROW_PLACE_COMMAND`] ("" when it binds none), the key that places while
/// the menu is open; the icon column aligns the labels. `can_swap` is true
/// while exactly one placed part is selected on the canvas: Swap Selected
/// Part is greyed otherwise (#1297).
pub(super) fn components_row_menu_entries(
    i18n: &I18n,
    theme: ThemeId,
    place_hint: &str,
    can_swap: bool,
) -> Vec<DropdownEntry<Message>> {
    let pick = |action| Message::Library(LibraryMessage::ComponentsPanelRowMenuPicked(action));
    let swap_icon = Some(crate::icons::icon_dd_part_actions(theme));
    let swap_label = text(i18n, menu_ids::CTX_COMPONENTS_ROW_SWAP);
    let swap = if can_swap {
        dd_msg(
            swap_icon,
            &swap_label,
            "",
            pick(ComponentsRowAction::SwapSelectedPart),
        )
    } else {
        dd_disabled(swap_icon, &swap_label, None)
    };
    vec![
        dd_msg(
            Some(crate::icons::icon_plus(theme)),
            &text(i18n, menu_ids::CTX_COMPONENTS_ROW_PLACE),
            place_hint,
            pick(ComponentsRowAction::Place),
        ),
        dd_msg(
            Some(crate::icons::icon_dd_properties(theme)),
            &text(i18n, menu_ids::CTX_COMPONENTS_ROW_EDIT),
            "",
            pick(ComponentsRowAction::Open),
        ),
        swap,
        DropdownEntry::Separator,
        dd_msg(
            Some(crate::icons::icon_dd_copy(theme)),
            &text(i18n, menu_ids::CTX_COMPONENTS_ROW_COPY_PART_NUMBER),
            "",
            pick(ComponentsRowAction::CopyPartNumber),
        ),
    ]
}

/// Where the row menu opens: right-aligned inside the dock that holds the
/// panel, level with the pointer. A floating or bottom-docked panel keeps
/// the pointer anchor. `area` is the document area between the docks.
pub(super) fn dock_menu_anchor(
    site: Option<PanelSite>,
    area: iced::Rectangle,
    window_width: f32,
    pointer: (f32, f32),
    menu_width: f32,
) -> (f32, f32) {
    let dock_right = match site {
        Some(PanelSite::Docked(PanelPosition::Left, _)) => area.x,
        Some(PanelSite::Docked(PanelPosition::Right, _)) => window_width,
        _ => return pointer,
    };
    let x = (dock_right - menu_width - super::placement::EDGE_MARGIN).max(0.0);
    (x, pointer.1)
}

impl Signex {
    /// The open row menu with its click-outside backdrop; empty when no
    /// menu is open.
    pub(in crate::app::view) fn components_row_context_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        components_row_context_menu_overlay(self, window_id)
    }
}

fn components_row_context_menu_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    let Some(menu_ctx) = app.library.components_panel.row_menu.as_ref() else {
        return Vec::new();
    };
    if !app.overlay_belongs_to(menu_ctx.window, window_id) {
        return Vec::new();
    }
    let panel_ctx = &app.document_view.panel_ctx;
    let entries = components_row_menu_entries(
        &app.ui_state.i18n,
        app.ui_state.effective_theme_id(),
        &app.keymap_shortcut_label(ROW_PLACE_COMMAND),
        app.selected_placed_part().is_some(),
    );
    let pointer = (menu_ctx.x, menu_ctx.y);
    let anchor = match menu_ctx.window {
        None => dock_menu_anchor(
            app.document_view
                .dock
                .locate(crate::panels::PanelKind::Components),
            app.document_area_in(None),
            app.ui_state.window_size.0,
            pointer,
            super::placement::card_width(&entries, &panel_ctx.ui_font_name, ROW_MENU_WIDTH),
        ),
        // An undocked panel window is the panel: the pointer is in it.
        Some(_) => pointer,
    };
    let menu = super::placement::menu_card_at_least(
        entries,
        &panel_ctx.tokens,
        &panel_ctx.ui_font_name,
        ROW_MENU_WIDTH,
    );
    let layers = Signex::menu_overlay(
        Message::Library(LibraryMessage::ComponentsPanelRowMenuDismissed),
        menu.element,
        anchor,
    );
    // A detached panel's pick acts on the document the panel follows.
    match app.overlay_document(menu_ctx.window) {
        None => layers,
        // A pick in an undocked window acts on that window's sheet.
        Some(window) => layers
            .into_iter()
            .map(|layer| {
                layer
                    .map(move |m| {
                        crate::app::dispatch::window_action::scope_row_menu_message(window, m)
                    })
                    .boxed()
            })
            .collect(),
    }
}

impl Signex {
    /// The card beside the pointer while a row is dragged: the symbol
    /// thumbnail, the part number and "release to place". Empty until the
    /// press has become a drag, and once the part itself follows the
    /// pointer on the canvas. Kept left of the canvas's right edge.
    pub(in crate::app::view) fn components_row_drag_label_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        components_row_drag_label_overlay(self, window_id)
    }
}

fn components_row_drag_label_overlay(
    app: &Signex,
    window_id: iced::window::Id,
) -> Vec<Element<'_, Message>> {
    use iced::widget::{column, container, row};

    const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
    const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;
    let panel = &app.library.components_panel;
    let Some(drag) = panel.drag.as_ref().filter(|d| d.started) else {
        return Vec::new();
    };
    if !app.overlay_belongs_to(drag.window, window_id) {
        return Vec::new();
    }
    // Over the canvas the part itself follows the pointer.
    let (px, py) = app.interaction_state.last_mouse_pos;
    let canvas = app.canvas_bounds_in(drag.window);
    if drag.armed
        && (app.interaction_state.placement.is_some() || app.has_pcb_part_in_hand())
        && canvas.contains(iced::Point::new(px, py))
    {
        return Vec::new();
    }
    let key = &drag.key;
    let Some(row_data) = app
        .library
        .library_at(&key.library_path)
        .and_then(|lib| lib.tables.get(&key.table))
        .and_then(|rows| rows.iter().find(|r| r.row_id == key.row_id.0))
    else {
        return Vec::new();
    };
    let panel_ctx = &app.document_view.panel_ctx;
    let tokens = &panel_ctx.tokens;
    let look = crate::panels::components_panel::thumbs::ThumbLook {
        colors: panel_ctx.canvas_colors,
        device_px_per_logical_px: panel_ctx.device_px_per_logical_px,
    };
    let thumb: Element<'_, Message> = match panel.thumbs.get(&row_data.symbol_ref) {
        Some(symbol) => look.thumb(symbol.clone()),
        None => look.placeholder(),
    };
    let ink = signex_widgets::theme_ext::text_primary(tokens);
    let muted = crate::styles::tokens::resolve(tokens).ink4;
    let i18n = &app.ui_state.i18n;
    let card = container(
        row![
            thumb,
            column![
                signex_widgets::text(signex_i18n::UserText::new(row_data.internal_pn.to_string()))
                    .size(TS.caption)
                    .color(ink),
                signex_widgets::text(signex_i18n::t!(
                    i18n,
                    signex_i18n::ids::PANELS_COMPONENTS_DRAG_RELEASE
                ))
                .size(TS.caption)
                .color(muted),
            ]
            .spacing(crate::kit::metrics::STEP_XS_HALF),
        ]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center),
    )
    .padding([SP.xs, SP.s])
    .style(crate::styles::context_menu(tokens));
    // Today's offset from the pointer, then clamped so the card stays
    // left of the canvas's right edge (and inside the window).
    let anchored = super::anchored::AnchoredMenu::new(card.boxed(), (px + SP.l, py + SP.l));
    vec![
        container(anchored.boxed())
            .width(iced::Length::Fixed(canvas.x + canvas.width))
            .height(iced::Length::Fill)
            .boxed(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels_and_hints(entries: Vec<DropdownEntry<Message>>) -> Vec<(String, Option<String>)> {
        entries
            .into_iter()
            .filter_map(|e| match e {
                DropdownEntry::Item(item) => Some((item.label.to_string(), item.shortcut.clone())),
                _ => None,
            })
            .collect()
    }

    /// Place (with Enter on the right), Edit Component, Swap Selected Part
    /// and, below a separator, Copy Part Number, all with an icon so the
    /// labels align.
    #[test]
    fn the_menu_offers_place_with_its_key_and_edit_component() {
        let entries =
            components_row_menu_entries(I18n::en_us_ref(), ThemeId::GraphiteDark, "Enter", true);
        assert!(entries.iter().all(|e| match e {
            DropdownEntry::Item(item) => item.icon.is_some(),
            _ => true,
        }));
        assert_eq!(
            labels_and_hints(entries),
            [
                ("Place".to_owned(), Some("Enter".to_owned())),
                ("Edit Component".to_owned(), None),
                ("Swap Selected Part".to_owned(), None),
                ("Copy Part Number".to_owned(), None),
            ]
        );
    }

    /// A profile that binds no key to the place command shows no hint.
    #[test]
    fn an_unbound_place_key_shows_no_hint() {
        let entries =
            components_row_menu_entries(I18n::en_us_ref(), ThemeId::GraphiteLight, "", false);
        assert_eq!(labels_and_hints(entries)[0].1, None);
    }

    /// #1297: Swap Selected Part is a live row only while one placed part is
    /// selected; otherwise it is greyed and presses nothing.
    #[test]
    fn swap_selected_part_is_greyed_unless_one_part_is_selected() {
        let swap = |can_swap| {
            components_row_menu_entries(I18n::en_us_ref(), ThemeId::GraphiteDark, "", can_swap)
                .into_iter()
                .find_map(|e| match e {
                    DropdownEntry::Item(item) if item.label == "Swap Selected Part" => Some(item),
                    _ => None,
                })
                .expect("the menu lists Swap Selected Part")
        };
        let off = swap(false);
        assert!(off.disabled && off.on_press.is_none());
        let on = swap(true);
        assert!(!on.disabled);
        assert!(matches!(
            on.on_press,
            Some(Message::Library(
                LibraryMessage::ComponentsPanelRowMenuPicked(ComponentsRowAction::SwapSelectedPart)
            ))
        ));
    }

    /// Mockup row 53: the row menu is 212 px wide, wider than the default
    /// menu minimum its short labels gave it.
    #[test]
    fn the_row_menu_is_212_px_wide() {
        let entries =
            components_row_menu_entries(I18n::en_us_ref(), ThemeId::GraphiteLight, "Enter", true);
        let width = super::super::placement::card_width(&entries, "", ROW_MENU_WIDTH);
        assert!(width >= 212.0, "{width}");
    }

    /// The menu opens right-aligned inside the dock holding the panel.
    #[test]
    fn the_menu_opens_right_aligned_inside_its_dock() {
        let area =
            iced::Rectangle::new(iced::Point::new(240.0, 60.0), iced::Size::new(900.0, 700.0));
        let margin = super::super::placement::EDGE_MARGIN;
        let left = dock_menu_anchor(
            Some(PanelSite::Docked(PanelPosition::Left, 0)),
            area,
            1400.0,
            (100.0, 300.0),
            180.0,
        );
        assert_eq!(left, (240.0 - 180.0 - margin, 300.0));
        let right = dock_menu_anchor(
            Some(PanelSite::Docked(PanelPosition::Right, 1)),
            area,
            1400.0,
            (1300.0, 300.0),
            180.0,
        );
        assert_eq!(right, (1400.0 - 180.0 - margin, 300.0));
        let floating = dock_menu_anchor(
            Some(PanelSite::Floating(0)),
            area,
            1400.0,
            (5.0, 6.0),
            180.0,
        );
        assert_eq!(floating, (5.0, 6.0));
    }

    /// The opened menu, laid out, shows each row's label on one line at its
    /// natural width (#2043): the box must not collapse to rows without text.
    #[test]
    fn the_open_menu_lays_out_every_row_label_at_its_natural_width() {
        use crate::layout_probe::{find, lay_out_texts, natural};
        use crate::library::state::{ComponentsPanelRowKey, ComponentsRowMenu};

        let (mut app, _boot) = Signex::new();
        app.library.components_panel.row_menu = Some(ComponentsRowMenu {
            key: ComponentsPanelRowKey {
                library_path: "lib.snxlib".into(),
                table: "t".into(),
                row_id: signex_library::RowId::from_uuid(uuid::Uuid::from_u128(1)),
            },
            x: 100.0,
            y: 100.0,
            window: None,
        });
        let main = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(main);
        let mut overlay = app.components_row_context_menu_overlay(main);
        assert_eq!(overlay.len(), 2, "backdrop and menu");
        let menu = overlay.remove(1);
        let texts = lay_out_texts(menu, iced::Size::new(1400.0, 900.0));

        for label in ["Place", "Edit Component", "Copy Part Number"] {
            let alone = natural::<()>(
                // The size the dropdown draws its labels at.
                signex_widgets::text(signex_widgets::raw(label))
                    .size(signex_widgets::active_bar::dropdown::MENU_LABEL_SIZE)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .boxed(),
                label,
            );
            let laid = find(&texts, label).bounds;
            assert!(
                laid.width >= alone.width - 0.5 && laid.height >= alone.height - 0.5,
                "{label} laid out at {laid:?}, natural {alone:?}"
            );
        }
    }
}
