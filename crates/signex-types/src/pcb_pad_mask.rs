//! Solder mask and paste expansion of board pads (#3228): how far a pad's
//! mask opening and paste stencil reach past its copper. The board's value
//! rule ([`MaskExpansionRule`], `[board_options.mask_expansion]`) sets one
//! for every pad; a pad may set its own ([`PadMask`], the `mask_expansion`
//! pad column). [`PcbBoard::pad_mask_value`] is the one resolver: the pad's
//! own value, else the rule's, else none. Fabrication output, the 3D view,
//! DRC and the Pad panel all read it. Rules: `docs/PCB_TOOLS.md`, "Pad mask
//! and paste expansion".

use serde::{Deserialize, Serialize};

use crate::format::parse_pcb_layer;
use crate::pcb::{LayerSizes, Pad, PadShape, PadType, PcbBoard, Point};
use crate::pcb_layer::{BoardSide, CopperLayer, PcbLayer, TechnicalLayer};
use crate::pcb_route_attrs::ViaMaskSide;

/// The smallest percentage: an opening of no size.
pub const MIN_PERCENT: f64 = -100.0;

/// The largest percentage: an opening twice the pad's size.
pub const MAX_PERCENT: f64 = 100.0;

/// Which opening of a pad: the solder mask's or the paste stencil's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MaskKind {
    Solder,
    Paste,
}

/// One expansion: a length every edge moves out by, or a share of the
/// pad's size on each axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskValue {
    /// mm each edge moves out; negative shrinks the opening.
    Length { mm: f64 },
    /// Percent of the pad's size added on each axis: -40 makes an opening
    /// 60 % of the pad's width and height.
    Percent { pct: f64 },
}

impl Default for MaskValue {
    fn default() -> Self {
        Self::ZERO
    }
}

impl MaskValue {
    /// No expansion: the opening is the copper.
    pub const ZERO: MaskValue = MaskValue::Length { mm: 0.0 };

    /// Whether the value can be stored: a finite length the file holds as
    /// whole nm, or a finite percentage in [`MIN_PERCENT`]..=[`MAX_PERCENT`].
    pub fn is_valid(self) -> bool {
        match self {
            Self::Length { mm } => crate::format::mm_as_stored_nm(mm).is_some(),
            Self::Percent { pct } => pct.is_finite() && (MIN_PERCENT..=MAX_PERCENT).contains(&pct),
        }
    }

    /// How far each edge of a pad of `size` moves out, mm, per axis.
    pub fn grow(self, size: Point) -> Point {
        match self {
            Self::Length { mm } => Point::new(mm, mm),
            Self::Percent { pct } => Point::new(size.x * pct / 200.0, size.y * pct / 200.0),
        }
    }

    /// The opening over copper of `size`: grown on every edge, never
    /// below nothing.
    pub fn opening(self, size: Point) -> Point {
        let grow = self.grow(size);
        Point::new(
            (size.x + 2.0 * grow.x).max(0.0),
            (size.y + 2.0 * grow.y).max(0.0),
        )
    }

    /// The opening over copper of `size`, or `None` when the expansion
    /// shrinks it to nothing: such an opening opens nothing (#4298). The one
    /// decision the mask images, the test netlist, the 3D view and the
    /// silk check share.
    pub fn opens(self, size: Point) -> Option<Point> {
        let opening = self.opening(size);
        (opening.x > 0.0 && opening.y > 0.0).then_some(opening)
    }

    /// How far this expansion moves the outline of a custom pad of `size`,
    /// mm, as one length (#4327): the per-axis movement nearest zero (the
    /// smaller growth, or the smaller shrink). The one answer the custom-pad
    /// outline offset (`pcb_geom::pad_openings_on`, #4311) and the design
    /// rule check's expansion limits on a custom pad both read, so a limit
    /// never flags an edge the board does not move. A length moves every
    /// edge by itself.
    pub fn edge_mm(self, size: Point) -> f64 {
        let grow = self.grow(size);
        if grow.x.abs() <= grow.y.abs() {
            grow.x
        } else {
            grow.y
        }
    }

    /// The smaller per-edge growth over a box pad of `size`, mm: a sized
    /// pad opens per axis ([`Self::opening`]), so its edges really move by
    /// both growths, and a limit measures the smaller (#3228).
    pub fn box_edge_mm(self, size: Point) -> f64 {
        let grow = self.grow(size);
        grow.x.min(grow.y)
    }
}

/// A pad's own expansions; `None` follows the board's rule.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct PadMask {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solder: Option<MaskValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste: Option<MaskValue>,
}

impl PadMask {
    /// Both follow the rule: the pad writes no cell.
    pub const RULE: PadMask = PadMask {
        solder: None,
        paste: None,
    };

    pub fn is_rule(&self) -> bool {
        *self == Self::RULE
    }

    pub fn get(&self, kind: MaskKind) -> Option<MaskValue> {
        match kind {
            MaskKind::Solder => self.solder,
            MaskKind::Paste => self.paste,
        }
    }

    pub fn set(&mut self, kind: MaskKind, value: Option<MaskValue>) {
        match kind {
            MaskKind::Solder => self.solder = value,
            MaskKind::Paste => self.paste = value,
        }
    }

    /// Every value set can be stored.
    pub fn is_valid(&self) -> bool {
        [self.solder, self.paste]
            .into_iter()
            .flatten()
            .all(MaskValue::is_valid)
    }
}

/// The board's value rule: the expansion of every pad that sets none.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MaskExpansionRule {
    pub solder: MaskValue,
    pub paste: MaskValue,
}

impl MaskExpansionRule {
    /// No expansion: what every board had before the rule existed, so a
    /// board with it writes no table.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn get(&self, kind: MaskKind) -> MaskValue {
        match kind {
            MaskKind::Solder => self.solder,
            MaskKind::Paste => self.paste,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.solder.is_valid() && self.paste.is_valid()
    }
}

/// The expansion of a pad whose own values are `own` under `rule`: the
/// pad's value first, then the rule's. A value that cannot be stored reads
/// as no expansion.
pub fn resolve(rule: &MaskExpansionRule, own: &PadMask, kind: MaskKind) -> MaskValue {
    let value = own.get(kind).unwrap_or_else(|| rule.get(kind));
    if value.is_valid() {
        value
    } else {
        MaskValue::ZERO
    }
}

impl Pad {
    /// The solder mask and paste layers the pad opens on: those it lists,
    /// or, when it lists none, its type's default (a surface pad opens the
    /// mask and takes paste on `side`, its footprint's; a connector pad only
    /// opens the mask there; a hole opens the mask on both faces). The one
    /// rule fabrication output and footprint placement (#4263) read.
    pub fn opening_layers(&self, side: BoardSide) -> Vec<TechnicalLayer> {
        use TechnicalLayer::{PasteBottom, PasteTop, SolderMaskBottom, SolderMaskTop};
        let listed: Vec<TechnicalLayer> = self
            .layers
            .iter()
            .filter_map(|token| match parse_pcb_layer(token) {
                Some(PcbLayer::Technical(
                    layer @ (SolderMaskTop | SolderMaskBottom | PasteTop | PasteBottom),
                )) => Some(layer),
                _ => None,
            })
            .collect();
        if !listed.is_empty() {
            return listed;
        }
        let (mask, paste) = match side {
            BoardSide::Top => (SolderMaskTop, PasteTop),
            BoardSide::Bottom => (SolderMaskBottom, PasteBottom),
        };
        match self.pad_type {
            PadType::Smd => vec![mask, paste],
            PadType::Connect => vec![mask],
            PadType::Thru | PadType::NpThru => vec![SolderMaskTop, SolderMaskBottom],
        }
    }
}

impl PcbBoard {
    /// The solder mask or paste expansion `pad` is made with: its own value,
    /// else the board's rule. The one resolver every output reads.
    pub fn pad_mask_value(&self, pad: &Pad, kind: MaskKind) -> MaskValue {
        resolve(&self.options.mask_expansion, &pad.mask, kind)
    }

    /// The solder mask expansion of one side of a via (#4469): its own
    /// manual length, else the board's rule, read through [`resolve`] as a
    /// pad's is.
    pub fn via_mask_value(&self, side: ViaMaskSide) -> MaskValue {
        let own = PadMask {
            solder: (side.expansion.manual_mm()).map(|mm| MaskValue::Length { mm }),
            paste: None,
        };
        resolve(&self.options.mask_expansion, &own, MaskKind::Solder)
    }

    /// `pad` sized as its `kind` opening on the outer copper `face`: every
    /// copper size, its box, grown by the resolved expansion, and a rounded
    /// rectangle's corner radius with it (#4429, `grown_ratio`). A custom pad
    /// keeps its outline here; outputs read `pcb_geom::pad_openings_on`,
    /// which offsets it (#4311). `None` when the expansion shrinks the
    /// pad's size on `face` to nothing ([`MaskValue::opens`]), as the mask
    /// image of that face then has no opening: for a custom pad too, whose
    /// outline would otherwise stay open (#4298). A pad with per-layer
    /// sizes may open on one face and not the other.
    pub fn pad_box_opening_on(&self, pad: &Pad, kind: MaskKind, face: CopperLayer) -> Option<Pad> {
        let value = self.pad_mask_value(pad, kind);
        value.opens(pad.size_on(face))?;
        let mut opening = pad.clone();
        opening.size = value.opening(pad.size);
        match opening.layer_sizes.as_mut() {
            Some(LayerSizes::TopMiddleBottom {
                top,
                middle,
                bottom,
            }) => {
                for size in [top, middle, bottom] {
                    *size = value.opening(*size);
                }
            }
            Some(LayerSizes::Full { layers }) => {
                for layer in layers {
                    layer.size = value.opening(layer.size);
                }
            }
            None => {}
        }
        opening.roundrect_ratio = grown_ratio(pad, &opening, value, face);
        Some(opening)
    }
}

/// The corner ratio of `opening`, `pad` grown by `value` on `face`: a
/// rounded rectangle's corner radius grows by the edge movement
/// ([`MaskValue::edge_mm`]), as the copper outline offset by it would
/// (#4429), clamped to 0 and to half the grown short edge. The ratio is
/// set from the sizes on `face`, the face the opening is drawn on. Any
/// other shape, or no movement, keeps the pad's ratio.
fn grown_ratio(pad: &Pad, opening: &Pad, value: MaskValue, face: CopperLayer) -> f64 {
    let copper = pad.size_on(face);
    let edge = value.edge_mm(copper);
    let sized = opening.size_on(face);
    let grown = sized.x.min(sized.y);
    if pad.shape != PadShape::RoundRect || edge == 0.0 || grown.is_nan() || grown <= 0.0 {
        return pad.roundrect_ratio;
    }
    let short = copper.x.min(copper.y);
    // A board file may hold a negative or non-finite size: `clamp` panics
    // on such a bound, so that copper keeps its ratio.
    if short.is_nan() || short <= 0.0 {
        return pad.roundrect_ratio;
    }
    let radius = (pad.roundrect_ratio * short).clamp(0.0, short / 2.0);
    (radius + edge).clamp(0.0, grown / 2.0) / grown
}

/// Whether `board` stores any pad expansion: a rule other than none, or a
/// placed pad with its own value. Such a board needs `snxpcb/1.17`.
pub fn board_has_pad_mask(board: &PcbBoard) -> bool {
    !board.options.mask_expansion.is_default()
        || board
            .footprints
            .iter()
            .flat_map(|f| &f.pads)
            .any(|p| !p.mask.is_rule())
}

#[cfg(test)]
#[path = "pcb_pad_mask_tests.rs"]
mod tests;
