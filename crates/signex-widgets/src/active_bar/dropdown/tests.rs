use super::*;
use signex_types::theme::{ThemeId, theme_tokens};

#[test]
fn disabled_icon_is_tinted_muted() {
    let muted = Color::from_rgb(0.5, 0.5, 0.5);
    assert_eq!(icon_style(true, muted, Color::BLACK).color, Some(muted));
}

/// The Graphite look draws every row icon in one ink, so a menu's icon
/// column reads monochrome.
#[test]
fn graphite_icons_are_monochrome() {
    let graphite = Look::of(&theme_tokens(ThemeId::GraphiteLight));
    let ink = graphite.icon_ink;
    assert_eq!(icon_style(false, graphite.muted, ink).color, Some(ink));
}

/// The fork's `Shrink` compresses contents to their minimum, which
/// collapsed menu rows to boxes without labels; the panel sizes to its
/// content with `Fit` (#2043).
#[test]
fn panel_without_a_width_hint_fits_its_content() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let entries = vec![DropdownEntry::Item(DropdownItem::new("Place", ()))];
    let panel = view(entries, &tokens, None);
    use iced::advanced::Widget as _;
    assert_eq!(panel.size().width, Length::Fit);
}

/// Width of a card of `entries` under the Graphite metrics.
fn fit(entries: &[DropdownEntry<()>], max_w: f32, ui_family: &str) -> f32 {
    MenuMetrics::GRAPHITE.fitted_width(entries, max_w, ui_family)
}

fn labelled(label: &str) -> Vec<DropdownEntry<()>> {
    vec![DropdownEntry::Item(DropdownItem::new(label, ()))]
}

/// A context menu fits its labels: narrower than the cap, wider for a
/// longer label, and held at the cap (#2100).
#[test]
fn a_fitted_menu_is_narrower_than_the_cap_and_grows_with_its_label() {
    let short = fit(&labelled("Copy"), 260.0, "");
    let long = fit(&labelled("Copy Designator And Value"), 260.0, "");
    assert!(short < 260.0 && short < long, "{short} {long}");
    assert_eq!(fit(&labelled(&"W".repeat(200)), 260.0, ""), 260.0);
}

/// Graphite cards are fitted to their content between 200 and 320 px.
#[test]
fn a_graphite_card_is_fitted_between_200_and_320_px() {
    let tiny = fit(&labelled("Cut"), f32::MAX, "Inter");
    let huge = fit(&labelled(&"W".repeat(200)), f32::MAX, "Inter");
    let mid = fit(&labelled("Find Similar Objects Of This Kind"), f32::MAX, "");
    assert_eq!(tiny, 200.0);
    assert_eq!(huge, 320.0);
    assert!(mid > 200.0 && mid < 320.0, "{mid}");
    // A caller's own cap still wins.
    assert_eq!(fit(&labelled(&"W".repeat(200)), 250.0, ""), 250.0);
}

/// A shortcut and a chevron column widen the fitted card.
#[test]
fn the_shortcut_and_chevron_columns_are_part_of_the_fitted_width() {
    let m = MenuMetrics::GRAPHITE;
    let plain = m.fitted_width(&labelled("Find Similar Objects"), f32::MAX, "");
    let with_shortcut = m.fitted_width(
        &[DropdownEntry::Item(
            DropdownItem::new("Find Similar Objects", ()).shortcut("Shift+F"),
        )],
        f32::MAX,
        "",
    );
    let with_chevron = m.fitted_width(
        &[DropdownEntry::Item(
            DropdownItem::new("Find Similar Objects", ()).submenu(),
        )],
        f32::MAX,
        "",
    );
    assert!(with_shortcut > plain, "{with_shortcut} {plain}");
    assert!(with_chevron > plain, "{with_chevron} {plain}");
}

/// Graphite rows are dense: the shared menu label token on 26 px rows
/// (mockup `.mi`), with or without icons.
#[test]
fn graphite_rows_are_26_px_with_dense_type() {
    let m = MenuMetrics::GRAPHITE;
    assert_eq!(m, MenuMetrics::GRAPHITE);
    assert_eq!(m.item_height(false), 26.0);
    assert_eq!(m.item_height(true), 26.0);
    assert_eq!(m.row_pad_x, 8.0);
    assert_eq!(m.panel_pad, 4.0);
    assert_eq!(m.label_size, super::MENU_LABEL_SIZE);
    assert_eq!(m.shortcut_size, super::MENU_SHORTCUT_SIZE);
    assert_eq!(m.icon_size, 16.0);
    assert!(m.mono_shortcut);
}

/// The open launcher's top is the sum of the rows above it, from the card
/// top; no open launcher gives none.
#[test]
fn the_open_launcher_top_counts_the_rows_and_separators_above_it() {
    let m = MenuMetrics::GRAPHITE;
    let entries = vec![
        DropdownEntry::Item(DropdownItem::new("Alpha", ())),
        DropdownEntry::Separator,
        DropdownEntry::Item(DropdownItem::new("Place", ()).submenu().active(true)),
    ];
    assert_eq!(
        m.active_submenu_top(&entries),
        Some(m.panel_pad + m.item_height(false) + m.separator_height())
    );
    let closed = vec![DropdownEntry::Item(
        DropdownItem::new("Place", ()).submenu(),
    )];
    assert_eq!(m.active_submenu_top(&closed), None);
    assert_eq!(
        m.card_height(&entries),
        Some(2.0 * m.panel_pad + 2.0 * m.item_height(false) + m.separator_height())
    );
}

/// Mockup row 104: a launcher drawn as the selected row anchors its flyout
/// as an active one does.
#[test]
fn a_selected_launcher_anchors_the_flyout() {
    let m = MenuMetrics::GRAPHITE;
    let entries = vec![
        DropdownEntry::Item(DropdownItem::new("Alpha", ())),
        DropdownEntry::Item(
            DropdownItem::new("Hide layers", ())
                .submenu()
                .selected(true),
        ),
    ];
    assert_eq!(
        m.active_submenu_top(&entries),
        Some(m.panel_pad + m.item_height(false))
    );
}

/// A swatch row reserves the icon column, so a net-colour row's label lines
/// up with the icon rows below it.
#[test]
fn a_swatch_row_reserves_the_icon_column() {
    let swatch = vec![DropdownEntry::Item(
        DropdownItem::new("Blue", ()).swatch(Color::from_rgb(0.2, 0.4, 0.9)),
    )];
    assert!(metrics::has_icons(&swatch));
    assert!(!metrics::has_icons(&labelled("Blue")));
}

/// A caption is measured like a shortcut: the card widens for it.
#[test]
fn a_caption_widens_the_fitted_card() {
    let long = "W".repeat(18);
    let bare = fit(&labelled(&long), f32::MAX, "");
    let captioned = fit(
        &[DropdownEntry::Item(
            DropdownItem::new(long.as_str(), ()).caption("0.0254 mm"),
        )],
        f32::MAX,
        "",
    );
    assert!(captioned > bare, "{captioned} {bare}");
}

/// #3245: the current choice reads in the `selected` tokens of both themes
/// under both Selected-option looks, never the copper wash.
#[test]
fn the_selected_row_uses_the_selected_tokens_under_both_looks() {
    use signex_types::theme::SelectedSegmentLook;
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        for look_pref in [SelectedSegmentLook::Neutral, SelectedSegmentLook::Accent] {
            let tokens = look_pref.apply(id, theme_tokens(id));
            let look = Look::of(&tokens);
            let fill = tokens.extended.selected.expect("graphite token");
            let ink = tokens.extended.selected_ink.expect("graphite token");
            assert_eq!(look.selected_fill, theme_ext::to_color(&fill), "{id:?}");
            assert_eq!(look.selected_ink, theme_ext::to_color(&ink), "{id:?}");
            assert_ne!(
                look.selected_fill,
                theme_ext::accent_soft(&tokens),
                "{id:?}"
            );
        }
    }
}

/// The builders set what the renderer reads.
#[test]
fn the_new_builders_set_their_fields() {
    let red = Color::from_rgb(0.75, 0.22, 0.17);
    let item = DropdownItem::new("GND", ())
        .icon_tint(red)
        .caption("1.27 mm")
        .selected(true)
        .strong();
    assert_eq!(item.icon_tint, Some(red));
    assert_eq!(item.caption.as_deref(), Some("1.27 mm"));
    assert!(item.selected && item.strong);
}

/// A new row is plain: not strong, not danger, no badge, so every menu that
/// does not ask for them draws as before.
#[test]
fn a_new_row_is_neither_strong_nor_danger_and_has_no_badge() {
    let item = DropdownItem::new("Open", ());
    assert!(!item.strong && !item.danger && item.badge.is_none());
    let item = DropdownItem::<()>::passive("Share...");
    assert!(!item.strong && !item.danger && item.badge.is_none());
}

#[test]
fn the_builders_set_strong_danger_and_badge() {
    let item = DropdownItem::new("Remove from Project...", ())
        .danger()
        .strong()
        .badge(pill());
    assert!(item.strong);
    assert!(item.danger);
    assert_eq!(item.badge.as_ref().map(Label::as_str), Some("planned"));
}

/// Badge text as a caller passes it: never a `raw` literal.
fn pill() -> signex_i18n::UserText {
    signex_i18n::UserText::new("planned")
}

/// A danger row draws its label and icon in the theme's error ink in both
/// Graphite themes; greyed, it reads muted like any disabled row.
#[test]
fn a_danger_row_uses_the_error_ink_unless_it_is_disabled() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let look = Look::of(&tokens);
        let error = theme_ext::error_color(&tokens);
        assert_eq!(look.label_ink(false, true), error);
        assert_eq!(look.row_icon_ink(true), error);
        assert_eq!(look.label_ink(true, true), look.muted);
        assert_eq!(look.label_ink(false, false), look.primary);
        assert_eq!(look.row_icon_ink(false), look.icon_ink);
        assert_ne!(error, look.primary, "{id:?}: danger must read apart");
    }
}

/// The danger ink changes the text, not the hover wash.
#[test]
fn a_danger_row_hovers_like_any_other_row() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    assert_eq!(Look::of(&tokens).hover, RowPaint::of(&tokens).hover);
}

/// The strong row is set in the semibold weight; a plain row keeps the
/// card's default face.
#[test]
fn a_strong_row_uses_the_semibold_weight() {
    assert_eq!(
        label_font(true).map(|f| f.weight),
        Some(iced::font::Weight::Semibold)
    );
    assert_eq!(label_font(false), None);
}

/// A badge pill widens the fitted card by at least its text and padding.
#[test]
fn a_badge_is_part_of_the_fitted_width() {
    let m = MenuMetrics::GRAPHITE;
    let label = "Project Releaser...";
    let plain = m.fitted_width(&labelled(label), f32::MAX, "");
    let badged = m.fitted_width(
        &[DropdownEntry::Item(
            DropdownItem::new(label, ()).badge(pill()),
        )],
        f32::MAX,
        "",
    );
    assert!(badged >= plain + 2.0 * m.badge_pad_x, "{badged} {plain}");
}

/// The view builds with every new flag set, in both Graphite themes.
#[test]
fn a_card_with_strong_danger_and_badge_rows_builds() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let entries = vec![
            DropdownEntry::Item(DropdownItem::new("Open", ()).strong()),
            DropdownEntry::Item(DropdownItem::new("Remove", ()).danger()),
            DropdownEntry::Item(
                DropdownItem::passive("Share...")
                    .disabled(true)
                    .badge(pill()),
            ),
        ];
        let panel = view(entries, &tokens, Some(240.0));
        use iced::advanced::Widget as _;
        assert_eq!(panel.size().width, Length::Fixed(240.0));
    }
}

/// A row built without the new builders is an ordinary row: not selected,
/// no leading check, no caption, and no icon column.
#[test]
fn a_default_row_is_not_selected_and_has_no_lead_check_or_caption() {
    let item = DropdownItem::new("Place", ());
    assert!(!item.selected && item.lead_check.is_none() && item.caption.is_none());
    assert!(!metrics::has_icons(&labelled("Place")));
}

/// A leading check reserves the icon column (on or off) and replaces the
/// trailing check, so it does not widen the card.
#[test]
fn a_lead_check_row_takes_the_icon_column_not_the_trailing_check() {
    let m = MenuMetrics::GRAPHITE;
    let off = vec![DropdownEntry::Item(
        DropdownItem::new("Signal Layers", ()).lead_check(false),
    )];
    assert!(
        metrics::has_icons(&off),
        "an empty column is still a column"
    );
    // Wide enough to clear the 200 px floor, narrow enough for 320 px, so
    // the widths compare unclamped.
    const WIDE: &str = "Assembly Drawings as SVG Files";
    let on = DropdownItem::new(WIDE, ()).lead_check(true);
    assert_eq!(on.lead_check, Some(true));
    let plain = m.fitted_width(&[DropdownEntry::Item(on)], f32::MAX, "");
    let checked = m.fitted_width(
        &[DropdownEntry::Item(
            DropdownItem::new(WIDE, ()).lead_check(true).checked(true),
        )],
        f32::MAX,
        "",
    );
    assert_eq!(plain, checked, "no trailing check beside a leading one");
    let iconless = m.fitted_width(&labelled(WIDE), f32::MAX, "");
    assert!(iconless > m.min_width, "{iconless} clears the floor");
    assert!(plain > iconless, "{plain} {iconless}");
}

/// A swatch row reserves the icon column like an icon row, so a card mixing
/// the two starts every label at one x, and the swatch fits inside it.
#[test]
fn a_swatch_row_takes_the_icon_column() {
    let swatch_only = vec![DropdownEntry::Item(
        DropdownItem::new("Blue", ()).swatch(Color::from_rgb(0.4, 0.4, 0.93)),
    )];
    assert!(metrics::has_icons(&swatch_only));
    assert!(!metrics::has_icons(&labelled("Blue")));
    let m = MenuMetrics::GRAPHITE;
    assert!(m.swatch_size() > 0.0 && m.swatch_size() < m.icon_size);
}
