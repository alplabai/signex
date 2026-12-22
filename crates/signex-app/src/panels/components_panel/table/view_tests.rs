//! The table's views build and lay out in Graphite Light and Dark, show
//! what the model says, and a part row keeps its gestures (#2631).

use iced::Size;
use signex_i18n::I18n;
use signex_library::templates::ColumnKey;
use signex_types::theme::{ThemeId, theme_tokens};

use super::super::tests::thumb_look;
use super::test_fixture::{key_of, parts, show};
use super::{table_block, toolbar};
use crate::layout_probe::{find, lay_out_texts, messages_for_events, messages_on_click};
use crate::library::messages::{
    ComponentsTableMsg as M, LibraryMessage, RangeBound, RangeFilterMsg,
};
use crate::library::state::LibraryState;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const DOCK: Size = Size::new(900.0, 700.0);

fn texts_of(state: &LibraryState, theme: ThemeId) -> Vec<String> {
    let tokens = theme_tokens(theme);
    let i18n = I18n::en_us();
    let mut out: Vec<String> =
        lay_out_texts(toolbar(&state.components_panel, &tokens, &i18n), DOCK)
            .into_iter()
            .map(|t| t.text)
            .collect();
    out.extend(
        lay_out_texts(table_block(state, thumb_look(), &tokens, &i18n), DOCK)
            .into_iter()
            .map(|t| t.text),
    );
    // Catalog arguments come wrapped in isolation marks.
    out.into_iter()
        .map(|t| t.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn apply(state: &mut LibraryState, msg: M) {
    let _ = state.components_panel.table.apply(msg);
    state.sync_view_caches();
}

/// The grouped capacitor view: the tool line, the group bar's chips, the
/// headers with the sort mark, a group line per package with "Not set"
/// last, and the status line, in both themes.
#[test]
fn the_grouped_view_builds_in_both_graphite_themes() {
    let mut state = parts();
    show(&mut state, "capacitor");
    for theme in THEMES {
        let texts = texts_of(&state, theme);
        let has = |s: &str| texts.iter().any(|t| t == s);
        for expected in [
            "Filter",
            "Columns",
            "+ Group",
            "Expand all",
            "Package",
            "Voltage_max",
            "↑",
            "0402",
            "0603",
            "Not set",
            "Results 5",
            "Sort: Voltage_max ↑",
        ] {
            assert!(has(expected), "{theme:?}: no {expected:?} in {texts:#?}");
        }
    }
}

/// Every popover builds in both themes: Columns, Filter with a min-to-max
/// range row, a header menu and the "+ Group" menu.
#[test]
fn every_popover_builds_in_both_graphite_themes() {
    let mut state = parts();
    show(&mut state, "opamp");
    apply(
        &mut state,
        M::RangeFilter(RangeFilterMsg::ColumnPicked {
            key: "supply".into(),
            unit: signex_types::quantity::Unit::Volt,
        }),
    );
    for (open, expected) in [
        (M::ColumnsToggled, "Reset to category default"),
        (M::FilterToggled, "In stock only"),
        (
            M::HeaderRightClicked(ColumnKey::param("supply")),
            "Group by this",
        ),
        (M::GroupMenuToggled, "Group by"),
    ] {
        apply(&mut state, M::PopoverDismissed);
        apply(&mut state, open);
        for theme in THEMES {
            let texts = texts_of(&state, theme);
            assert!(
                texts.iter().any(|t| t == expected),
                "{theme:?}: no {expected:?} in {texts:#?}"
            );
        }
    }
    apply(&mut state, M::ColumnsToggled);
    let texts = texts_of(&state, ThemeId::GraphiteDark);
    assert!(texts.iter().any(|t| t == "Using category default"));
}

/// A filter that leaves nothing says so and offers Clear filters and
/// Search all parts.
#[test]
fn an_empty_table_offers_its_way_back() {
    let mut state = parts();
    show(&mut state, "capacitor");
    apply(&mut state, M::InStockToggled(true));
    let texts = texts_of(&state, ThemeId::GraphiteLight);
    for expected in ["Clear filters", "Search all parts", "Filter 1"] {
        assert!(texts.iter().any(|t| t == expected), "no {expected:?}");
    }
}

/// A press on a part's cell selects it, a right press opens its menu and a
/// double-click places it (mockup row 52); each publishes only that.
#[test]
fn a_part_row_publishes_press_right_click_and_double_click_place() {
    use iced::mouse::{Button, Event};
    let state = parts();
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    let build = || table_block(&state, thumb_look(), &tokens, &i18n);
    let texts = lay_out_texts(build(), DOCK);
    let at = find(&texts, "C1").bounds.center();
    let events = |buttons: &[(Button, bool)]| -> Vec<LibraryMessage> {
        let events: Vec<iced::Event> = buttons
            .iter()
            .map(|(b, down)| {
                iced::Event::Mouse(if *down {
                    Event::ButtonPressed(*b)
                } else {
                    Event::ButtonReleased(*b)
                })
            })
            .collect();
        let mut published = messages_for_events(build(), DOCK, at, &events);
        published.retain(|m| {
            !matches!(
                m,
                LibraryMessage::ComponentsPanelRowEntered(_)
                    | LibraryMessage::ComponentsPanelRowExited(_)
                    | LibraryMessage::ComponentsTable(M::Scrolled { .. })
                    // The table's pointer-over flag (keyboard focus, #3199).
                    | LibraryMessage::ComponentsTable(M::PointerEntered)
                    | LibraryMessage::ComponentsTable(M::PointerLeft)
            )
        });
        published
    };
    let c1 = key_of(&state, "C1");
    let pressed = events(&[(Button::Left, true), (Button::Left, false)]);
    assert!(
        matches!(pressed.as_slice(), [LibraryMessage::ComponentsPanelRowPressed(k)] if *k == c1),
        "{pressed:?}"
    );
    let right = events(&[(Button::Right, true), (Button::Right, false)]);
    assert!(
        matches!(right.as_slice(), [LibraryMessage::ComponentsPanelRowRightClicked(k)] if *k == c1),
        "{right:?}"
    );
    let double = events(&[
        (Button::Left, true),
        (Button::Left, false),
        (Button::Left, true),
        (Button::Left, false),
    ]);
    assert!(
        double.iter().any(|m| matches!(
            m,
            LibraryMessage::ComponentsPanelPlace { row_id, .. } if *row_id == c1.row_id
        )),
        "{double:?}"
    );
}

/// A part's cells: a value that is not set draws "—", a min-to-max pair
/// "3 to 3.6 V", a half-set pair "≥ 2.7 V".
#[test]
fn cells_show_not_set_ranges_and_half_set_pairs() {
    let mut state = parts();
    show(&mut state, "opamp");
    let texts = texts_of(&state, ThemeId::GraphiteLight);
    for expected in ["3 to 3.6 V", "4.5 to 5.5 V", "≥ 2.7 V", "\u{2014}"] {
        assert!(
            texts.iter().any(|t| t == expected),
            "no {expected:?} in {texts:#?}"
        );
    }
}

/// The selected part's row is the selected one; its key is the one a
/// press published.
#[test]
fn the_selected_part_keeps_its_key_across_a_sort() {
    let mut state = parts();
    let key = key_of(&state, "U2");
    state.components_panel.selected = Some(key.clone());
    apply(&mut state, M::HeaderPressed(ColumnKey::PartNumber));
    let table = &state.components_panel.table;
    assert!(table.cache.base.iter().any(|r| r.key == key));
    assert_eq!(table.cache.details.key.as_ref(), Some(&key));
}

const STOCK_MISSING: &str =
    "Stock library not found. Reinstall Signex to restore the bundled parts.";

/// The bundled stock library was looked for and did not mount: the panel
/// says so over the table, with another library open (#2785 kept the
/// notice the source chips showed).
#[test]
fn a_missing_stock_library_is_named_over_the_table() {
    let mut state = parts();
    state.stock_expected = true;
    state.stock_library_root = Some(std::path::PathBuf::from("Stock.snxlib"));
    assert!(state.is_stock_missing());
    for theme in THEMES {
        let texts = texts_of(&state, theme);
        assert!(texts.iter().any(|t| t == STOCK_MISSING), "{texts:#?}");
    }
}

/// #3473: the stock notice keeps a section gap above the group bar instead
/// of sitting on it.
#[test]
fn the_stock_notice_keeps_a_gap_above_the_group_bar() {
    let mut state = parts();
    state.stock_expected = true;
    state.stock_library_root = Some(std::path::PathBuf::from("Stock.snxlib"));
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let texts = lay_out_texts(table_block(&state, thumb_look(), &tokens, &i18n), DOCK);
    let notice = find(&texts, STOCK_MISSING).bounds;
    let group = find(&texts, "+ Group").bounds;
    let gap = group.y - (notice.y + notice.height);
    assert!(
        gap >= super::view::NOTICE_GAP,
        "gap {gap}: {notice:?} {group:?}"
    );
}

/// With the stock library mounted, or still mounting, no notice shows.
#[test]
fn a_mounted_or_mounting_stock_library_shows_no_notice() {
    let stock = std::path::PathBuf::from("Stock.snxlib");
    let mut state = parts();
    state.stock_expected = true;
    state.stock_library_root = Some(stock.clone());
    state.stock_library = Some(stock.clone());
    let texts = texts_of(&state, ThemeId::GraphiteLight);
    assert!(!texts.iter().any(|t| t == STOCK_MISSING), "{texts:#?}");

    state.stock_library = None;
    state
        .pending_mounts
        .insert(stock, crate::library::mount::MountIntent::Silent);
    assert!(!state.is_stock_missing(), "still mounting");
    let texts = texts_of(&state, ThemeId::GraphiteLight);
    assert!(!texts.iter().any(|t| t == STOCK_MISSING), "{texts:#?}");
}

/// #2573. Old: a prefix pick list beside each bound's number. New: the
/// editors' joined slot, whose face reads "Any prefix" for a new filter
/// and opens the unit menu's Prefix section.
#[test]
fn a_filter_bound_is_the_joined_slot_with_the_prefix_menu() {
    let mut state = parts();
    show(&mut state, "capacitor");
    apply(
        &mut state,
        M::RangeFilter(RangeFilterMsg::ColumnPicked {
            key: "value".into(),
            unit: signex_types::quantity::Unit::Farad,
        }),
    );
    apply(&mut state, M::FilterToggled);
    for theme in THEMES {
        let texts = texts_of(&state, theme);
        assert!(texts.iter().any(|t| t == "Any prefix"), "{texts:#?}");
    }
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let block = table_block(&state, thumb_look(), &tokens, &i18n);
    let sent = messages_on_click(block, DOCK, "Any prefix");
    assert!(
        matches!(
            sent.as_slice(),
            [LibraryMessage::ComponentsTable(M::RangeFilter(
                RangeFilterMsg::PrefixMenuOpened { key, bound: RangeBound::Low }
            ))] if key == "value"
        ),
        "{sent:?}"
    );
}

/// A pick of Any prefix, which skips the shared range-filter reducer, still
/// closes the menu.
#[test]
fn picking_any_prefix_closes_the_bound_menu() {
    let mut state = parts();
    show(&mut state, "capacitor");
    apply(
        &mut state,
        M::RangeFilter(RangeFilterMsg::ColumnPicked {
            key: "value".into(),
            unit: signex_types::quantity::Unit::Farad,
        }),
    );
    let open = |state: &LibraryState| {
        let filters = state.components_panel.table.filters().unwrap();
        filters.range.open_prefix_menu("value")
    };
    let opened = RangeFilterMsg::PrefixMenuOpened {
        key: "value".into(),
        bound: RangeBound::Low,
    };
    apply(&mut state, M::RangeFilter(opened));
    assert_eq!(open(&state), Some(RangeBound::Low));
    apply(
        &mut state,
        M::BoundPrefixPicked {
            key: "value".into(),
            high: false,
            prefix: None,
        },
    );
    assert_eq!(open(&state), None);
}

/// #2182: on a comma layout the keypad's decimal key types `.` in a
/// Filter popover bound.
#[test]
fn the_keypad_decimal_key_types_a_point_in_a_filter_bound() {
    let mut state = parts();
    show(&mut state, "capacitor");
    apply(
        &mut state,
        M::RangeFilter(RangeFilterMsg::ColumnPicked {
            key: "value".into(),
            unit: signex_types::quantity::Unit::Farad,
        }),
    );
    apply(
        &mut state,
        M::RangeFilter(RangeFilterMsg::NumberEdited {
            key: "value".into(),
            bound: RangeBound::Low,
            text: "77".into(),
        }),
    );
    apply(&mut state, M::FilterToggled);
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let messages = crate::keypad_probe::keypad_decimal_in(
        || table_block(&state, thumb_look(), &tokens, &i18n),
        DOCK,
        "77",
    );
    let typed = crate::keypad_probe::last_typed(messages, |m| match m {
        LibraryMessage::ComponentsTable(M::RangeFilter(RangeFilterMsg::NumberEdited {
            bound: RangeBound::Low,
            text,
            ..
        })) => Some(text),
        _ => None,
    });
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}

/// At the 240 px default dock every tool lies inside the panel, and the
/// category picker has a line of its own above the tools (#3359).
#[test]
fn the_tool_line_fits_a_240_px_dock_below_the_category_line() {
    let mut state = parts();
    show(&mut state, "capacitor");
    let inner = 240.0 - 2.0 * crate::panels::components_panel::look::EDGE;
    let window = Size::new(inner, 700.0);
    for theme in THEMES {
        let tokens = theme_tokens(theme);
        let i18n = I18n::en_us();
        let texts = lay_out_texts(toolbar(&state.components_panel, &tokens, &i18n), window);
        for t in &texts {
            assert!(
                t.bounds.x >= 0.0 && t.bounds.x + t.bounds.width <= inner,
                "{theme:?}: {:?} is outside the panel: {texts:#?}",
                t.text
            );
        }
        let filter = find(&texts, "Filter").bounds;
        let columns = find(&texts, "Columns").bounds;
        let previews = find(&texts, "Previews").bounds;
        // A picker line sits above the first tool.
        assert!(filter.y > 20.0, "{theme:?}: tools share the picker line");
        assert!(columns.y >= filter.y && previews.y >= filter.y);
    }
}

/// #3504 (mockup row 224): a hovered row's star says "Add to Favorites"
/// and stars the part; a starred row keeps its lit star, which says
/// "Remove from Favorites" and unstars it.
#[test]
fn a_rows_star_stars_and_unstars_the_part_in_both_themes() {
    use crate::library::messages::FavoritesMsg;
    use crate::library::state::ComponentsPanelRowKey;
    let i18n = I18n::en_us();
    let star_click = |state: &LibraryState, theme: ThemeId, tip: &str| -> Vec<LibraryMessage> {
        let tokens = theme_tokens(theme);
        let texts = lay_out_texts(table_block(state, thumb_look(), &tokens, &i18n), DOCK);
        let y = find(&texts, "C1").bounds.center().y;
        let points: Vec<iced::Point> = (0..(DOCK.width as usize / 2))
            .map(|i| iced::Point::new(i as f32 * 2.0, y))
            .collect();
        let block = table_block(state, thumb_look(), &tokens, &i18n);
        crate::layout_probe::probe_points(block, DOCK, &points)
            .into_iter()
            .find(|probe| probe.tips.iter().any(|t| t == tip))
            .map(|probe| probe.clicked)
            .unwrap_or_default()
    };
    let toggles = |clicked: &[LibraryMessage], key: &ComponentsPanelRowKey| {
        clicked.iter().any(
            |m| matches!(m, LibraryMessage::Favorites(FavoritesMsg::StarToggled(k)) if k == key),
        )
    };
    for theme in THEMES {
        let mut state = parts();
        let c1 = key_of(&state, "C1");
        state.components_panel.hovered = Some(c1.clone());
        let clicked = star_click(&state, theme, "Add to Favorites");
        assert!(toggles(&clicked, &c1), "{theme:?}: {clicked:?}");
        state.components_panel.hovered = None;
        state
            .components_panel
            .favorites
            .list
            .push(crate::fonts::FavoriteComponent {
                key: c1.clone(),
                part: "C1".into(),
                library: "one".into(),
            });
        let clicked = star_click(&state, theme, "Remove from Favorites");
        assert!(toggles(&clicked, &c1), "{theme:?}: {clicked:?}");
    }
}

/// A tool is the kit's small bordered button, 22 px high, lit or not.
#[test]
fn a_tool_button_is_22_px_high_in_both_themes() {
    for theme in THEMES {
        let tokens = theme_tokens(theme);
        for on in [false, true] {
            let button = super::view::tool_button(
                super::super::look::columns_glyph,
                signex_i18n::t!(
                    I18n::en_us(),
                    signex_i18n::ids::PANELS_COMPONENTS_COLUMNS_BUTTON
                ),
                on,
                M::ColumnsToggled,
                &tokens,
            );
            let size = crate::layout_probe::root_size(button, DOCK);
            assert!(
                (size.height - 22.0).abs() < 0.5,
                "{theme:?} on={on}: {size:?}"
            );
        }
    }
}

/// The header strip and the body scroll to the same horizontal maximum, so
/// the columns stay under their titles at the far right: both end in the bar
/// clearance, in both Graphite themes.
#[test]
fn the_header_and_the_body_reach_the_same_scroll_offset() {
    let mut state = parts();
    show(&mut state, "capacitor");
    let narrow = Size::new(300.0, 500.0);
    for theme in THEMES {
        let tokens = theme_tokens(theme);
        let i18n = I18n::en_us();
        let table = &state.components_panel.table;
        let header = crate::layout_probe::lay_out_scrollables(
            super::header::view(table, false, &tokens, &i18n),
            narrow,
        );
        let body = crate::layout_probe::lay_out_scrollables(
            super::body::view(&state, thumb_look(), &tokens, &i18n),
            narrow,
        );
        let header = header.first().expect("the header strip scrolls");
        let body = body.first().expect("the body scrolls");
        assert!(
            body.max_x() > 0.0,
            "{theme:?}: the table is wider than 300 px"
        );
        assert!(
            (header.max_x() - body.max_x()).abs() < 0.5,
            "{theme:?}: header {header:?} body {body:?}"
        );
    }
}

/// The group row is a chrome strip (`toolbar_bg`), not bare panel colour.
#[test]
fn the_group_row_is_a_chrome_strip() {
    let mut state = parts();
    show(&mut state, "capacitor");
    for theme in THEMES {
        let tokens = theme_tokens(theme);
        let i18n = I18n::en_us();
        let row = super::group_bar::view(&state.components_panel.table, &tokens, &i18n);
        let window = Size::new(240.0, 40.0);
        let pixels = crate::layout_probe::draw_pixels(row, window);
        let want = crate::styles::ti(tokens.toolbar_bg);
        let want = [want.r, want.g, want.b].map(|c| (c * 255.0).round() as i32);
        // A pixel inside the strip's padding, clear of any chip.
        let at = (window.width as usize + 1) * 4;
        for c in 0..3 {
            assert!(
                (pixels[at + c] as i32 - want[c]).abs() <= 2,
                "{theme:?}: {:?} vs {want:?}",
                &pixels[at..at + 3]
            );
        }
    }
}
