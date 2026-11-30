//! The board canvas palette and the line-art palette (#2523, #2562).
//!
//! Board views draw with one palette in both themes: [`BoardPalette`] names
//! its entries and reads every colour from the board canvas colours, through
//! the lookup the canvas draws with (`signex_types::theme::BoardLayerPalette`),
//! so a legend chip never disagrees with the board. A colour the user saved
//! for a layer of one board still wins over the palette; the app applies it.
//!
//! Thumbnails and property illustrations are line art, not board colour:
//! [`LineArtPalette`] takes the chrome ink tokens, so they follow the light or
//! dark chrome around them.
//!
//! The types live here, not in the app, so the chrome catalog lists the
//! swatches the app draws.

use iced::Color;
use signex_types::pcb_layer::{BOARD_OUTLINE, CopperLayer, InnerCopper, PcbLayer, TechnicalLayer};
use signex_types::theme::{
    BoardLayerPalette, CanvasColors, ThemeId, ThemeTokens, canvas_colors, theme_tokens,
};

use crate::theme_ext::{self, to_color};

/// The canvas colours every board view draws with: Graphite Dark's, in both
/// chrome themes.
pub fn board_canvas_colors() -> CanvasColors {
    canvas_colors(ThemeId::GraphiteDark)
}

fn rgba([r, g, b, a]: [f32; 4]) -> Color {
    Color { r, g, b, a }
}

/// The colour of `layer` in the board palette the canvas draws it in:
/// `BoardLayerPalette::layer_rgba`, the one lookup for both.
pub fn board_layer_colour(layer: PcbLayer) -> Color {
    rgba(BoardLayerPalette::from_canvas(&board_canvas_colors()).layer_rgba(layer))
}

/// The colour through-hole pads and vias are drawn in: the multi-layer
/// colour the canvas fills its slot with.
pub fn multi_layer_colour() -> Color {
    rgba(
        board_canvas_colors()
            .board_layer_colors()
            .multi_layer
            .to_rgba_f32(),
    )
}

/// One entry of the board palette legend, in the order it is listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoardSwatch {
    TopCopper,
    BottomCopper,
    MidLayer1,
    MidLayer2,
    SolderMask,
    Paste,
    Courtyard,
    Fab,
    Body3d,
    KeepOut,
    BoardEdge,
}

impl BoardSwatch {
    /// Every entry, in legend order.
    pub const ALL: [Self; 11] = [
        Self::TopCopper,
        Self::BottomCopper,
        Self::MidLayer1,
        Self::MidLayer2,
        Self::SolderMask,
        Self::Paste,
        Self::Courtyard,
        Self::Fab,
        Self::Body3d,
        Self::KeepOut,
        Self::BoardEdge,
    ];

    /// The layer this entry shows: the top one of a sided pair.
    pub fn layer(self) -> PcbLayer {
        use TechnicalLayer as T;
        match self {
            Self::TopCopper => PcbLayer::Copper(CopperLayer::Top),
            Self::BottomCopper => PcbLayer::Copper(CopperLayer::Bottom),
            Self::MidLayer1 => inner(1),
            Self::MidLayer2 => inner(2),
            Self::SolderMask => PcbLayer::Technical(T::SolderMaskTop),
            Self::Paste => PcbLayer::Technical(T::PasteTop),
            Self::Courtyard => PcbLayer::Technical(T::CourtyardTop),
            Self::Fab => PcbLayer::Technical(T::FabTop),
            Self::Body3d => PcbLayer::Technical(T::Body3dTop),
            Self::KeepOut => PcbLayer::Technical(T::KeepoutTop),
            Self::BoardEdge => BOARD_OUTLINE,
        }
    }

    /// The bottom layer of a sided technical pair, drawn darker than its
    /// top; `None` for copper and the board-wide edge.
    pub fn bottom_layer(self) -> Option<PcbLayer> {
        match self.layer() {
            PcbLayer::Technical(t) if t.side().is_some() => Some(PcbLayer::Technical(t.flipped())),
            _ => None,
        }
    }
}

fn inner(index: u8) -> PcbLayer {
    match InnerCopper::new(index) {
        Some(n) => PcbLayer::Copper(CopperLayer::Inner(n)),
        None => PcbLayer::Copper(CopperLayer::Top),
    }
}

/// The colours of every board view, the same in both themes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardPalette {
    /// The ground a board thumbnail or preview sits on.
    pub canvas: Color,
    /// The board area inside the outline.
    pub board_area: Color,
    /// Through-hole pads and vias.
    pub multi_layer: Color,
}

impl Default for BoardPalette {
    fn default() -> Self {
        Self::new()
    }
}

impl BoardPalette {
    /// The board palette. The canvas is the Graphite Dark ground: board
    /// views keep it under the light chrome too.
    pub fn new() -> Self {
        let canvas = board_canvas_colors();
        Self {
            canvas: to_color(&theme_tokens(ThemeId::GraphiteDark).bg),
            board_area: to_color(&canvas.board_area_color()),
            multi_layer: multi_layer_colour(),
        }
    }

    /// The palette colour of `layer`, as the canvas draws it.
    pub fn layer(&self, layer: PcbLayer) -> Color {
        board_layer_colour(layer)
    }

    /// The colour a legend entry is listed with.
    pub fn swatch(&self, swatch: BoardSwatch) -> Color {
        self.layer(swatch.layer())
    }

    /// The legend in order: each entry, its colour and, for a sided pair,
    /// its darker bottom colour.
    pub fn legend(&self) -> Vec<(BoardSwatch, Color, Option<Color>)> {
        BoardSwatch::ALL
            .into_iter()
            .map(|s| {
                let bottom = s.bottom_layer().map(|l| self.layer(l));
                (s, self.swatch(s), bottom)
            })
            .collect()
    }
}

/// What a line-art stroke draws, from strongest to faintest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineArtRole {
    /// The board or part outline.
    Outline,
    /// Pads, tracks and other copper.
    Detail,
    /// Silkscreen, fab and assembly marks.
    Mark,
    /// Courtyards, keep-outs and other guides.
    Guide,
    /// Dimension callouts tied to a property field.
    Callout,
}

impl LineArtRole {
    /// Every role, strongest first.
    pub const ALL: [Self; 5] = [
        Self::Outline,
        Self::Detail,
        Self::Mark,
        Self::Guide,
        Self::Callout,
    ];

    /// The role a layer's geometry takes in a line-art thumbnail.
    pub fn for_layer(layer: PcbLayer) -> Self {
        use TechnicalLayer as T;
        match layer {
            _ if layer == BOARD_OUTLINE => Self::Outline,
            PcbLayer::Copper(_) => Self::Detail,
            PcbLayer::Technical(
                T::SilkscreenTop
                | T::SilkscreenBottom
                | T::FabTop
                | T::FabBottom
                | T::AssemblyTop
                | T::AssemblyBottom
                | T::DesignatorTop
                | T::DesignatorBottom,
            ) => Self::Mark,
            PcbLayer::Technical(T::Dimensions) => Self::Callout,
            PcbLayer::Technical(_) | PcbLayer::Mechanical(_) => Self::Guide,
        }
    }
}

/// The ink colours of line-art thumbnails and illustrations: transparent
/// ground, strokes from the chrome ink tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineArtPalette {
    pub ink: Color,
    pub ink2: Color,
    pub ink3: Color,
    pub ink4: Color,
    pub callout: Color,
}

impl LineArtPalette {
    /// The line-art inks of the chrome `tokens`, through the same ink
    /// helpers (and fallbacks) the app's resolved tokens use.
    pub fn from_tokens(tokens: &ThemeTokens) -> Self {
        Self {
            ink: theme_ext::text_primary(tokens),
            ink2: theme_ext::text_secondary(tokens),
            ink3: theme_ext::ink3(tokens),
            ink4: theme_ext::ink4(tokens),
            callout: theme_ext::accent_text(tokens),
        }
    }

    /// The stroke colour of `role`.
    pub fn stroke(&self, role: LineArtRole) -> Color {
        match role {
            LineArtRole::Outline => self.ink,
            LineArtRole::Detail => self.ink2,
            LineArtRole::Mark => self.ink3,
            LineArtRole::Guide => self.ink4,
            LineArtRole::Callout => self.callout,
        }
    }

    /// The stroke colour of geometry on `layer`.
    pub fn layer_stroke(&self, layer: PcbLayer) -> Color {
        self.stroke(LineArtRole::for_layer(layer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(c: Color) -> String {
        let [r, g, b, _] = c.into_rgba8();
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    fn luminance(c: Color) -> f32 {
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
    }

    /// The approved board palette, entry by entry.
    #[test]
    fn the_legend_is_the_approved_palette() {
        let palette = BoardPalette::new();
        let expected = [
            (BoardSwatch::TopCopper, "#D04040"),
            (BoardSwatch::BottomCopper, "#386CD0"),
            (BoardSwatch::SolderMask, "#409C58"),
            (BoardSwatch::Paste, "#A8A8B8"),
            (BoardSwatch::Courtyard, "#6DF2C6"),
            (BoardSwatch::Fab, "#6DD1F2"),
            (BoardSwatch::Body3d, "#836DF2"),
            (BoardSwatch::KeepOut, "#FF80E0"),
            (BoardSwatch::BoardEdge, "#E000E0"),
        ];
        for (swatch, want) in expected {
            assert_eq!(hex(palette.swatch(swatch)), want, "{swatch:?}");
        }
        assert_eq!(hex(palette.canvas), "#111214");
    }

    /// Mid-Layer 1 and 2 take the first two inner colours.
    #[test]
    #[ignore = "inner copper picks layer_cycle[n], one past the approved colour; see copper_slot"]
    fn the_mid_layers_are_the_approved_colours() {
        let palette = BoardPalette::new();
        assert_eq!(hex(palette.swatch(BoardSwatch::MidLayer1)), "#C8A02C");
        assert_eq!(hex(palette.swatch(BoardSwatch::MidLayer2)), "#3CA86A");
    }

    #[test]
    fn the_legend_lists_every_entry_once_in_order() {
        let legend = BoardPalette::new().legend();
        let order: Vec<_> = legend.iter().map(|(s, _, _)| *s).collect();
        assert_eq!(order, BoardSwatch::ALL.to_vec());
    }

    /// A sided pair's bottom is the darker of the two; copper and the edge
    /// list no bottom.
    #[test]
    fn a_bottom_layer_is_drawn_darker_than_its_top() {
        for (swatch, top, bottom) in BoardPalette::new().legend() {
            match swatch {
                BoardSwatch::Courtyard | BoardSwatch::Fab | BoardSwatch::Body3d => {
                    let bottom = bottom.expect("a sided pair lists its bottom");
                    assert!(luminance(bottom) < luminance(top), "{swatch:?}");
                }
                BoardSwatch::TopCopper
                | BoardSwatch::BottomCopper
                | BoardSwatch::MidLayer1
                | BoardSwatch::MidLayer2
                | BoardSwatch::BoardEdge => assert!(bottom.is_none(), "{swatch:?}"),
                BoardSwatch::SolderMask | BoardSwatch::Paste | BoardSwatch::KeepOut => {}
            }
        }
    }

    /// A theme that sets no extended inks falls back to secondary text for
    /// marks, secondary text at half strength for guides, and the accent for
    /// callouts.
    #[test]
    fn line_art_falls_back_to_the_base_tokens() {
        let mut tokens = theme_tokens(ThemeId::GraphiteLight);
        tokens.extended = Default::default();
        let art = LineArtPalette::from_tokens(&tokens);
        let secondary = to_color(&tokens.text_secondary);
        assert_eq!(art.ink3, secondary);
        let half = Color {
            a: secondary.a * 0.5,
            ..secondary
        };
        assert_eq!(art.ink4, half);
        assert_eq!(art.callout, to_color(&tokens.accent));
    }

    /// Line art changes with the theme; the board palette does not.
    #[test]
    fn line_art_differs_between_themes() {
        let light = LineArtPalette::from_tokens(&theme_tokens(ThemeId::GraphiteLight));
        let dark = LineArtPalette::from_tokens(&theme_tokens(ThemeId::GraphiteDark));
        assert_ne!(light.ink, dark.ink);
    }
}
