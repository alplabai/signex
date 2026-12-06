//! The details pane's SYMBOL and FOOTPRINT heads share one baseline, whether
//! or not the head carries the 2D / 3D switch (mockup row 52), in both
//! Graphite themes.

use std::path::PathBuf;

use iced::Size;
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, canvas_colors, theme_tokens};

use super::{ComponentDetails, symbol_canvas::SheetGrid, view};
use crate::layout_probe::lay_out_texts;
use crate::library::state::{ComponentsPanelRowKey, ComponentsPanelState};
use crate::render_config::GridStyle;

const WINDOW: Size = Size::new(400.0, 900.0);

fn loaded() -> ComponentsPanelState {
    let mut panel = ComponentsPanelState {
        selected: Some(ComponentsPanelRowKey {
            library_path: PathBuf::from("Lib.snxlib"),
            table: "parts".into(),
            row_id: signex_library::RowId(uuid::Uuid::from_u128(1)),
        }),
        ..Default::default()
    };
    panel.details.loaded = Some(Box::new(ComponentDetails {
        internal_pn: "IC-1".into(),
        class: "IC".into(),
        lifecycle: "Released".into(),
        state: signex_library::LifecycleState::Released,
        manufacturer: "Maker".into(),
        mpn: "MPN-1".into(),
        description: "A part".into(),
        has_footprint_ref: false,
        symbol_unbound: true,
        footprint_unbound: true,
        symbol: None,
        footprint: None,
        default_footprint: None,
        alternate_footprints: Vec::new(),
        parameters: Vec::new(),
        notes: Vec::new(),
    }));
    panel
}

/// #1297: the header pill words a Released row Active, a Deprecated one NRND.
#[test]
fn the_header_pill_words_the_lifecycle_state() {
    let i18n = I18n::en_us();
    let grid = SheetGrid {
        visible: true,
        pitch_mm: 2.54,
        style: GridStyle::Dots,
    };
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let colors = canvas_colors(ThemeId::GraphiteLight);
    for (state, word) in [
        (signex_library::LifecycleState::Released, "Active"),
        (signex_library::LifecycleState::Deprecated, "NRND"),
        (signex_library::LifecycleState::Obsolete, "EOL"),
    ] {
        let mut panel = loaded();
        if let Some(d) = panel.details.loaded.as_mut() {
            d.state = state;
        }
        let laid = lay_out_texts(
            view(&panel, None, &tokens, &colors, grid, 1.0, &i18n),
            WINDOW,
        );
        assert!(
            laid.iter().any(|t| t.text == word),
            "{state:?}: no {word:?} pill in {laid:?}"
        );
    }
}

#[test]
fn the_symbol_and_footprint_heads_share_a_baseline() {
    let panel = loaded();
    let i18n = I18n::en_us();
    let grid = SheetGrid {
        visible: true,
        pitch_mm: 2.54,
        style: GridStyle::Dots,
    };
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let colors = canvas_colors(id);
        let laid = lay_out_texts(
            view(&panel, None, &tokens, &colors, grid, 1.0, &i18n),
            WINDOW,
        );
        let head = |word: &str| {
            laid.iter()
                .find(|t| t.text.eq_ignore_ascii_case(word))
                .unwrap_or_else(|| panic!("{id:?}: no {word:?} head in {laid:?}"))
                .bounds
        };
        let (symbol, footprint) = (head("Symbol"), head("Footprint"));
        let centre = |b: iced::Rectangle| b.y + b.height / 2.0;
        assert!(
            (centre(symbol) - centre(footprint)).abs() < 0.5,
            "{id:?}: SYMBOL {symbol:?} FOOTPRINT {footprint:?}"
        );
    }
}
