//! The kinds of board drawing the Graphics tools place (#2424), as
//! [`BoardGraphic::graphic_type`](crate::pcb::BoardGraphic) names them, and
//! the layers a board drawing may go on.

use crate::pcb::BoardGraphic;
use crate::pcb_layer::{PcbLayer, TechnicalLayer};

/// What a board drawing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BoardGraphicKind {
    /// From `start` to `end`.
    Line,
    /// About `center` from `start` to `end`, the way of increasing angle in
    /// the model's axes; `radius` is the distance to `start`.
    Arc,
    /// About `center` through `end`, of `radius`.
    Circle,
    /// The upright rectangle with opposite corners `start` and `end`.
    Rectangle,
    /// `text` wrapped inside the upright box with opposite corners `start`
    /// and `end`, at `font_size`, the box drawn around it.
    TextFrame,
}

impl BoardGraphicKind {
    pub const ALL: [Self; 5] = [
        Self::Line,
        Self::Arc,
        Self::Circle,
        Self::Rectangle,
        Self::TextFrame,
    ];

    /// The `graphic_type` token on disk.
    pub fn token(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Arc => "arc",
            Self::Circle => "circle",
            Self::Rectangle => "rect",
            Self::TextFrame => "text_frame",
        }
    }

    /// The kind a `graphic_type` token names; `None` for a token this build
    /// does not place.
    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.token() == token)
    }

    /// The name an agent passes (`kind=`): the token, but `rectangle`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Rectangle => "rectangle",
            other => other.token(),
        }
    }

    /// The kind an agent's `kind=` names.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id.trim())
    }
}

impl BoardGraphic {
    /// The kind of drawing this is; `None` for a kind no Graphics tool
    /// places (a polygon, say).
    pub fn kind(&self) -> Option<BoardGraphicKind> {
        BoardGraphicKind::from_token(&self.graphic_type)
    }

    /// Whether the drawing is drawn filled (#4324): it is set so, its kind
    /// closes an area (a rectangle, a circle, a polygon), and its layer is
    /// not copper, where a drawing is copper of no net along its stroke
    /// only (#2883). A text frame is never filled: its box holds text.
    pub fn drawn_filled(&self) -> bool {
        self.filled && takes_fill(&self.graphic_type, &self.layer)
    }
}

/// Whether `graphic_type` names a closed polygon through its points: the
/// `poly` and `polygon` tokens.
pub fn is_polygon_token(graphic_type: &str) -> bool {
    matches!(graphic_type, "poly" | "polygon")
}

/// Whether a drawing of `graphic_type` on `layer` can be filled (#4324): a
/// rectangle, circle or polygon on a layer that is not copper, nor the
/// board outline or its margin, which are lines a router follows.
pub fn takes_fill(graphic_type: &str, layer: &str) -> bool {
    let closed = matches!(graphic_type, "rect" | "circle") || is_polygon_token(graphic_type);
    let lines_only = crate::format::parse_pcb_layer(layer).is_some_and(|l| {
        l.is_copper()
            || matches!(
                l,
                PcbLayer::Technical(TechnicalLayer::EdgeCuts | TechnicalLayer::Margin)
            )
    });
    closed && !lines_only
}

/// A text frame's text as a one-line field shows it: each line break as
/// `\n`.
pub fn text_to_field(text: &str) -> String {
    text.replace('\n', "\\n")
}

/// A one-line field's text as a text frame holds it: each `\n` a line
/// break.
pub fn text_from_field(field: &str) -> String {
    field.replace("\\n", "\n")
}

/// Whether a board drawing may go on `layer`: any layer but the keep-out
/// layers, whose areas the design rule check reads as rules. On copper a
/// drawing is copper of no net along its stroke (Caner, 2026-11-24, #2883).
pub fn takes_board_graphics(layer: PcbLayer) -> bool {
    !matches!(
        layer,
        PcbLayer::Technical(TechnicalLayer::KeepoutTop | TechnicalLayer::KeepoutBottom)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcb_layer::CopperLayer;

    /// #4324: a closed drawing off copper is filled when set so; a line, an
    /// arc, a text frame or anything on copper never is.
    #[test]
    fn only_closed_drawings_off_copper_are_filled() {
        for (kind, layer, filled) in [
            ("rect", "TopPaste", true),
            ("circle", "BottomSolderMask", true),
            ("poly", "TopSilkscreen", true),
            ("polygon", "Mechanical1", true),
            ("line", "TopPaste", false),
            ("arc", "TopPaste", false),
            ("text_frame", "TopSilkscreen", false),
            ("rect", "TopCopper", false),
            ("circle", "Inner1Copper", false),
            ("rect", "EdgeCuts", false),
            ("poly", "Margin", false),
        ] {
            assert_eq!(takes_fill(kind, layer), filled, "{kind} on {layer}");
        }
    }

    #[test]
    fn every_kind_reads_back_from_its_token_and_its_id() {
        for kind in BoardGraphicKind::ALL {
            assert_eq!(BoardGraphicKind::from_token(kind.token()), Some(kind));
            assert_eq!(BoardGraphicKind::from_id(kind.id()), Some(kind));
        }
        assert_eq!(BoardGraphicKind::from_token("poly"), None);
        assert_eq!(
            BoardGraphicKind::from_id("rectangle"),
            Some(BoardGraphicKind::Rectangle)
        );
    }

    #[test]
    fn a_line_break_is_written_as_backslash_n_in_a_field() {
        assert_eq!(text_to_field("REV A\nDATE"), "REV A\\nDATE");
        assert_eq!(text_from_field("REV A\\nDATE"), "REV A\nDATE");
        assert_eq!(text_from_field(&text_to_field("a\nb\nc")), "a\nb\nc");
    }

    /// Was `drawings_go_on_non_copper_layers_but_keep_outs`; copper takes a
    /// drawing since Caner's 2026-11-24 decision (#2883).
    #[test]
    fn drawings_go_on_every_layer_but_keep_outs() {
        assert!(takes_board_graphics(PcbLayer::Technical(
            TechnicalLayer::SilkscreenTop
        )));
        assert!(takes_board_graphics(PcbLayer::Technical(
            TechnicalLayer::CourtyardBottom
        )));
        assert!(takes_board_graphics(PcbLayer::Copper(CopperLayer::Top)));
        assert!(!takes_board_graphics(PcbLayer::Technical(
            TechnicalLayer::KeepoutTop
        )));
    }
}
