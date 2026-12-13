//! mockup row 104: the strip's look: its 28 px height and scrolling, a hidden
//! layer's tab, and the layer set button while its menu is open.

use super::*;
use crate::layout_probe::{draw_pixels, lay_out_texts, root_size};
use iced::Size;
use signex_types::pcb::LayerDef;
use signex_types::pcb_layer::CopperLayer;
use signex_types::theme::{ThemeId, theme_tokens};

const BOTTOM: PcbLayer = PcbLayer::Copper(CopperLayer::Bottom);

/// A board that declares the layer tokens `names`, nothing on them.
fn board(names: &[&str]) -> PcbBoard {
    let layers = names
        .iter()
        .zip(0u8..)
        .map(|(name, id)| LayerDef {
            id,
            name: (*name).to_owned(),
            layer_type: String::new(),
            display_name: String::new(),
        })
        .collect();
    PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        unknown: Default::default(),
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: vec![],
        layers,
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    }
}

fn strip<'a>(
    board: &PcbBoard,
    view: &PcbLayerView,
    set_menu_open: bool,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let prefs = LayerStripPrefs::default();
    let strip = StripBoard {
        board,
        view,
        used: None,
        window: None,
        prefs: &prefs,
        set_menu_open,
        theme: ThemeId::GraphiteDark,
    };
    layer_strip(strip, &I18n::en_us(), tokens).expect("the board declares layers")
}

fn names(element: Element<'_, Message>, window: Size) -> Vec<String> {
    lay_out_texts(element, window)
        .into_iter()
        .map(|t| t.text)
        .collect()
}

/// mockup row 104: more tabs than the window is wide scroll inside the strip; every
/// visible layer still has its tab, on one line, and the strip keeps to
/// the window and its 28 px.
#[test]
fn the_strip_lays_out_every_visible_tab_inside_its_scrollable() {
    let board = board(&[
        "TopCopper",
        "BottomCopper",
        "TopSilkscreen",
        "BottomSilkscreen",
        "TopSolderMask",
        "BottomSolderMask",
        "TopPaste",
        "BottomPaste",
        "EdgeCuts",
        "TopCourtyard",
        "BottomCourtyard",
        "Dimensions",
        "Notes",
    ]);
    let view = PcbLayerView::default();
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let window = Size::new(400.0, 600.0);
    let laid_out = lay_out_texts(strip(&board, &view, false, &tokens), window);
    for name in [
        "L1 (Top)",
        "L2 (Bottom)",
        "Top Silkscreen",
        "Bottom Silkscreen",
        "Top Solder",
        "Bottom Solder",
        "Top Paste",
        "Bottom Paste",
        "Board Outline",
        "Top Courtyard",
        "Bottom Courtyard",
        "Dimensions",
        "Notes",
    ] {
        let tab = laid_out
            .iter()
            .find(|t| t.text == name)
            .unwrap_or_else(|| panic!("no tab {name:?}: {laid_out:#?}"));
        assert!(tab.bounds.height < 2.0 * TS.body, "{name} on one line");
    }
    let size = root_size(strip(&board, &view, false, &tokens), window);
    assert!(size.width <= window.width, "the strip keeps to the window");
    assert_eq!(size.height, STRIP_HEIGHT);
}

/// The strip keeps its height and its tabs sit above the scrollbar's lane,
/// whether or not the tabs overflow.
#[test]
fn the_strip_keeps_a_lane_for_the_scrollbar_under_the_tabs() {
    let board = board(&[
        "TopCopper",
        "BottomCopper",
        "TopSilkscreen",
        "BottomSilkscreen",
    ]);
    let view = PcbLayerView::default();
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    for width in [1200.0, 120.0] {
        let window = Size::new(width, STRIP_HEIGHT);
        let texts = lay_out_texts(strip(&board, &view, false, &tokens), window);
        let tab = texts
            .iter()
            .find(|t| t.text == "L1 (Top)")
            .expect("the first tab");
        assert!(
            tab.bounds.center_y() <= STRIP_HEIGHT / 2.0 - SCROLLBAR_GAP / 2.0,
            "width {width}: tab centre {}",
            tab.bounds.center_y()
        );
        let size = root_size(strip(&board, &view, false, &tokens), window);
        assert_eq!(size.height, STRIP_HEIGHT);
    }
}

/// Selecting a layer does not change the width of its tab or move the next.
#[test]
fn the_selected_tab_keeps_the_width_of_its_name() {
    let board = board(&["TopCopper", "BottomCopper", "TopSilkscreen"]);
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let window = Size::new(1200.0, STRIP_HEIGHT);
    let at = |active: PcbLayer, name: &str| {
        let mut view = PcbLayerView::default();
        view.set_active(active);
        let texts = lay_out_texts(strip(&board, &view, false, &tokens), window);
        texts.iter().find(|t| t.text == name).expect(name).bounds
    };
    let top = PcbLayer::Copper(CopperLayer::Top);
    assert_eq!(at(top, "L2 (Bottom)"), at(BOTTOM, "L2 (Bottom)"));
    assert_eq!(at(top, "L1 (Top)"), at(BOTTOM, "L1 (Top)"));
}

/// A line divides two neighbouring tabs, in both Graphite themes.
#[test]
fn a_visible_line_divides_neighbouring_tabs() {
    let board = board(&["TopCopper", "BottomCopper", "TopPaste"]);
    let view = PcbLayerView::default();
    let window = Size::new(900.0, STRIP_HEIGHT.ceil());
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        let texts = lay_out_texts(strip(&board, &view, false, &tokens), window);
        let at = |name: &str| texts.iter().find(|t| t.text == name).expect(name).bounds;
        let (left, right) = (at("L2 (Bottom)"), at("Top Paste"));
        let pixels = draw_pixels(strip(&board, &view, false, &tokens), window);
        let row = 3 * window.width as usize * 4;
        let pixel = |x: usize| &pixels[row + x * 4..row + x * 4 + 3];
        let from = (left.x + left.width).ceil() as usize + 1;
        let ground = pixel(from).to_vec();
        assert!(
            (from..right.x.floor() as usize).any(|x| pixel(x) != ground.as_slice()),
            "{theme:?}: no divider between the tabs"
        );
    }
}

/// #2569: the tabs name a 2-, 4- and 6-layer board's copper L1 .. Ln, the
/// top and bottom with their side.
#[test]
fn the_tabs_name_copper_by_stack_place() {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let window = Size::new(2400.0, STRIP_HEIGHT);
    for count in [2usize, 4, 6] {
        let mut tokens_of_board = vec!["TopCopper".to_owned()];
        tokens_of_board.extend((1..count - 1).map(|n| format!("Inner{n}Copper")));
        tokens_of_board.push("BottomCopper".to_owned());
        let refs: Vec<&str> = tokens_of_board.iter().map(String::as_str).collect();
        let board = board(&refs);
        let shown = names(
            strip(&board, &PcbLayerView::default(), false, &tokens),
            window,
        );
        let mut want = vec!["L1 (Top)".to_owned()];
        want.extend((2..count).map(|n| format!("L{n}")));
        want.push(format!("L{count} (Bottom)"));
        for name in &want {
            assert!(shown.contains(name), "{count} layers: {name} in {shown:?}");
        }
        assert!(!shown.iter().any(|t| t.starts_with("Mid")), "{shown:?}");
    }
}

/// mockup row 104: a hidden layer has no tab; showing every layer brings it back.
/// A layer token this build does not know has no tab: the strip lists what
/// the Layers panel shows (Caner, 2026-11-20).
#[test]
fn a_hidden_layer_has_no_tab_until_it_is_shown() {
    let board = board(&["TopCopper", "BottomCopper", "Nowhere"]);
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let window = Size::new(1200.0, 600.0);
    let mut view = PcbLayerView::default();
    view.hide(BOTTOM);
    let shown = names(strip(&board, &view, false, &tokens), window);
    assert!(!shown.iter().any(|t| t == "L2 (Bottom)"), "{shown:?}");
    assert!(shown.iter().any(|t| t == "L1 (Top)"), "{shown:?}");
    assert!(!shown.iter().any(|t| t == "Nowhere"), "{shown:?}");
    view.show_all();
    let shown = names(strip(&board, &view, false, &tokens), window);
    assert!(shown.iter().any(|t| t == "L2 (Bottom)"), "{shown:?}");
    assert!(!shown.iter().any(|t| t == "Nowhere"), "{shown:?}");
}

/// mockup row 104: the layer set button is filled `selected` while its menu
/// is open (#3245), plain with muted ink otherwise, in both Graphite themes
/// under both Selected-option looks.
#[test]
fn the_set_button_draws_pressed_while_its_menu_is_open() {
    use signex_types::theme::SelectedSegmentLook;
    let board = board(&["TopCopper", "BottomCopper"]);
    let view = PcbLayerView::default();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        for look in [SelectedSegmentLook::Neutral, SelectedSegmentLook::Accent] {
            let tokens = look.apply(theme, theme_tokens(theme));
            let r = resolve(&tokens);
            assert_eq!(set_button_look(&tokens, false), (None, r.ink3), "{theme:?}");
            assert_eq!(
                set_button_look(&tokens, true),
                (Some(r.selected), r.selected_ink),
                "{theme:?} {look:?}"
            );
            assert_ne!(set_button_look(&tokens, true).0, Some(r.accent_soft));
            let window = Size::new(320.0, STRIP_HEIGHT);
            let closed = draw_pixels(strip(&board, &view, false, &tokens), window);
            let open = draw_pixels(strip(&board, &view, true, &tokens), window);
            assert_ne!(closed, open, "{theme:?}: the open button looks pressed");
        }
    }
}

/// D14: a Rotate View button ends the strip, in both Graphite themes; a
/// click at its right end turns the board view 90° clockwise.
#[test]
fn the_strip_ends_with_a_rotate_view_button() {
    let board = board(&["TopCopper", "BottomCopper"]);
    let view = PcbLayerView::default();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        let window = Size::new(600.0, STRIP_HEIGHT);
        let at = iced::Point::new(window.width - 8.0, STRIP_HEIGHT / 2.0);
        let sent = crate::layout_probe::messages_on_click_at(
            strip(&board, &view, false, &tokens),
            window,
            None,
            at,
        );
        assert!(
            sent.iter().any(|m| matches!(
                m,
                Message::Pcb(PcbMsg::ViewRotation(ViewRotationMsg::TurnedBy(d))) if *d == 90.0
            )),
            "{theme:?}: {} messages",
            sent.len()
        );
    }
}
