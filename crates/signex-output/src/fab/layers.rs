//! Which fabrication file a board layer goes to, the copper stack, and the
//! file names and X2 file functions.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_copper_order::CopperOrder;
use signex_types::pcb_layer::{BoardSide, CopperLayer, PcbLayer, TechnicalLayer};

use super::FabExtras;

/// One Gerber image: a copper layer, a side's legend, mask or paste, the
/// board profile, a side's pockets, or the V-score lines. Ordered the way
/// the files are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FabLayer {
    Copper(CopperLayer),
    Legend(Face),
    Mask(Face),
    Paste(Face),
    Profile,
    /// The pockets cut from one side to a depth (#2595).
    DepthRout(Face),
    /// The V-score lines (#2410): the board sketch's and a panel's.
    VScore,
}

/// A board face, ordered top first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Face {
    Top,
    Bottom,
}

impl From<BoardSide> for Face {
    fn from(side: BoardSide) -> Self {
        match side {
            BoardSide::Top => Face::Top,
            BoardSide::Bottom => Face::Bottom,
        }
    }
}

impl Face {
    fn word(self) -> &'static str {
        match self {
            Face::Top => "Top",
            Face::Bottom => "Bot",
        }
    }

    fn file_word(self) -> &'static str {
        match self {
            Face::Top => "top",
            Face::Bottom => "bottom",
        }
    }
}

/// Every image a board can have but the inner copper layers, which depend
/// on the stack: the outer copper, each side's legend, mask, paste and
/// pockets, the profile and the V-score lines. `listed_layers_cover_every_kind`
/// fails to build until a new kind of image is added here.
pub(crate) fn listed_layers() -> Vec<FabLayer> {
    let mut layers = vec![
        FabLayer::Copper(CopperLayer::Top),
        FabLayer::Copper(CopperLayer::Bottom),
    ];
    for face in [Face::Top, Face::Bottom] {
        layers.extend([
            FabLayer::Legend(face),
            FabLayer::Mask(face),
            FabLayer::Paste(face),
            FabLayer::DepthRout(face),
        ]);
    }
    layers.extend([FabLayer::Profile, FabLayer::VScore]);
    layers
}

impl FabLayer {
    /// The image a board layer goes to; `None` for a layer that is not part
    /// of the fabrication data (assembly, courtyard, documentation, ...).
    pub(crate) fn of(layer: PcbLayer) -> Option<FabLayer> {
        use TechnicalLayer as T;
        match layer {
            PcbLayer::Copper(copper) => Some(FabLayer::Copper(copper)),
            PcbLayer::Technical(T::SilkscreenTop) => Some(FabLayer::Legend(Face::Top)),
            PcbLayer::Technical(T::SilkscreenBottom) => Some(FabLayer::Legend(Face::Bottom)),
            PcbLayer::Technical(T::SolderMaskTop) => Some(FabLayer::Mask(Face::Top)),
            PcbLayer::Technical(T::SolderMaskBottom) => Some(FabLayer::Mask(Face::Bottom)),
            PcbLayer::Technical(T::PasteTop) => Some(FabLayer::Paste(Face::Top)),
            PcbLayer::Technical(T::PasteBottom) => Some(FabLayer::Paste(Face::Bottom)),
            PcbLayer::Technical(T::EdgeCuts) => Some(FabLayer::Profile),
            _ => None,
        }
    }

    /// The image a layer token goes to; `None` for an unknown token too.
    pub(crate) fn of_token(token: &str) -> Option<FabLayer> {
        parse_pcb_layer(token).and_then(FabLayer::of)
    }

    pub(crate) fn is_copper(self) -> bool {
        matches!(self, FabLayer::Copper(_))
    }

    /// Whether the image's marks carry object attributes: copper (net and
    /// pin) and the depth-routing images (a pocket's depth, #2595).
    pub(crate) fn has_object_attributes(self) -> bool {
        matches!(self, FabLayer::Copper(_) | FabLayer::DepthRout(_))
    }
}

/// The board's copper layers top to bottom: top and bottom always, every
/// inner layer the stack lists, and any inner layer an item is drawn on.
/// Numbered and named by the board's own copper order (`CopperOrder`), the
/// one the app names its layers by (#2569, #3331).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CopperStack {
    order: CopperOrder,
}

impl CopperStack {
    pub(crate) fn of(board: &PcbBoard, used: impl Iterator<Item = CopperLayer>) -> Self {
        let listed = board
            .layers
            .iter()
            .filter_map(|def| def.pcb_layer())
            .filter_map(PcbLayer::copper);
        let outer = [CopperLayer::Top, CopperLayer::Bottom];
        Self {
            order: CopperOrder::from_layers(outer.into_iter().chain(listed).chain(used)),
        }
    }

    pub(crate) fn layers(&self) -> &[CopperLayer] {
        self.order.layers()
    }

    pub(crate) fn count(&self) -> usize {
        self.order.count()
    }

    /// 1-based position of `layer` in the stack, top first.
    pub(crate) fn number(&self, layer: CopperLayer) -> Option<usize> {
        self.layers()
            .contains(&layer)
            .then(|| self.order.number(layer) as usize)
    }

    /// The stack name of `layer`, `L1` the top: the name the ODB++ and
    /// IPC-2581 layers and the Gerber file names carry.
    pub(crate) fn name(&self, layer: CopperLayer) -> String {
        self.order.name(layer)
    }

    /// The number in [`Self::name`]: what a message names `layer` by, so it
    /// agrees with the file names (#4232).
    pub(crate) fn name_number(&self, layer: CopperLayer) -> u32 {
        self.order.number(layer)
    }

    /// The copper order the stack numbers and names by, for the notes that
    /// name a layer (#4232).
    pub(crate) fn order(&self) -> &CopperOrder {
        &self.order
    }
}

/// The layers of copper that could not be computed (#4232): a pour whose
/// fill failed (#4012) and a solid zone the geometry cannot hold (#4211).
/// Their copper is in no image, but the layer is still in the board, so it
/// counts toward the stack: a set that is still written (drill files, a
/// Gerber set without the layer) numbers the layers as the board has them.
pub(crate) fn uncomputed_copper<'a>(
    board: &'a PcbBoard,
    extras: &'a FabExtras,
) -> impl Iterator<Item = CopperLayer> + 'a {
    let failed_pours = extras.failed_fills.iter().filter_map(|failed| {
        let zone = board.zones.iter().find(|z| z.uuid == failed.zone)?;
        zone.pcb_layer()?.copper()
    });
    let failed_zones = extras.failed_zones.iter().map(|failed| failed.copper);
    failed_pours.chain(failed_zones)
}

/// The X2 `.FileFunction` value of an image.
pub(crate) fn file_function(layer: FabLayer, stack: &CopperStack) -> String {
    match layer {
        FabLayer::Copper(copper) => {
            let n = stack.number(copper).unwrap_or(0);
            let kind = match copper {
                CopperLayer::Top => "Top",
                CopperLayer::Bottom => "Bot",
                CopperLayer::Inner(_) => "Inr",
            };
            format!("Copper,L{n},{kind}")
        }
        FabLayer::Legend(face) => format!("Legend,{}", face.word()),
        FabLayer::Mask(face) => format!("Soldermask,{}", face.word()),
        FabLayer::Paste(face) => format!("Paste,{}", face.word()),
        FabLayer::Profile => "Profile,NP".to_string(),
        FabLayer::DepthRout(face) => format!("Depthrout,{}", face.word()),
        FabLayer::VScore => "Vcut".to_string(),
    }
}

/// The X2 `.FilePolarity` of an image: a mask image draws the openings.
pub(crate) fn file_polarity(layer: FabLayer) -> &'static str {
    match layer {
        FabLayer::Mask(_) => "Negative",
        _ => "Positive",
    }
}

/// The id an Export Job's Gerber layer list names the image by (#1299):
/// the file suffix without the copper layer's number, so an id keeps its
/// layer when the stack changes (`copper-top`, `copper-inner2`,
/// `legend-top`, `soldermask-bottom`, `profile`, ...).
pub(crate) fn layer_id(layer: FabLayer) -> String {
    match layer {
        FabLayer::Copper(CopperLayer::Top) => "copper-top".to_string(),
        FabLayer::Copper(CopperLayer::Bottom) => "copper-bottom".to_string(),
        FabLayer::Copper(CopperLayer::Inner(inner)) => format!("copper-inner{}", inner.index()),
        FabLayer::Legend(face) => format!("legend-{}", face.file_word()),
        FabLayer::Mask(face) => format!("soldermask-{}", face.file_word()),
        FabLayer::Paste(face) => format!("paste-{}", face.file_word()),
        FabLayer::Profile => "profile".to_string(),
        FabLayer::DepthRout(face) => format!("depthrout-{}", face.file_word()),
        FabLayer::VScore => "vscore".to_string(),
    }
}

/// The file-name suffix of an image, before `.gbr`. Copper is named by its
/// stack name, the outer layers with their side as the app names them
/// (`copper-l1-top`, `copper-l2`, `copper-l4-bottom`; #3331).
pub(crate) fn file_suffix(layer: FabLayer, stack: &CopperStack) -> String {
    match layer {
        FabLayer::Copper(copper) => {
            let n = stack.number(copper).unwrap_or(0);
            match copper {
                CopperLayer::Top => format!("copper-l{n}-top"),
                CopperLayer::Bottom => format!("copper-l{n}-bottom"),
                CopperLayer::Inner(_) => format!("copper-l{n}"),
            }
        }
        FabLayer::Legend(face) => format!("legend-{}", face.file_word()),
        FabLayer::Mask(face) => format!("soldermask-{}", face.file_word()),
        FabLayer::Paste(face) => format!("paste-{}", face.file_word()),
        FabLayer::Profile => "profile".to_string(),
        FabLayer::DepthRout(face) => format!("depthrout-{}", face.file_word()),
        FabLayer::VScore => "vscore".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::pcb_layer::InnerCopper;

    fn inner(n: u8) -> CopperLayer {
        CopperLayer::Inner(InnerCopper::new(n).unwrap())
    }

    #[test]
    fn the_stack_numbers_top_first_and_keeps_used_inner_layers() {
        let board = super::super::tests::fixture::empty_board();
        let stack = CopperStack::of(&board, [inner(2)].into_iter());
        assert_eq!(
            stack.layers(),
            &[CopperLayer::Top, inner(2), CopperLayer::Bottom]
        );
        assert_eq!(stack.number(CopperLayer::Bottom), Some(3));
        assert_eq!(
            file_function(FabLayer::Copper(inner(2)), &stack),
            "Copper,L2,Inr"
        );
        assert_eq!(file_suffix(FabLayer::Copper(inner(2)), &stack), "copper-l2");
        assert_eq!(stack.name(inner(2)), "L2");
        assert_eq!(stack.number(inner(3)), None);
    }

    /// #2569: a 4- and a 6-layer board's images carry the stack numbers the
    /// app names the layers by, L1 the top and Ln the bottom, in the file
    /// function and the file name.
    #[test]
    fn the_images_carry_the_stack_numbers_for_four_and_six_layers() {
        let board = super::super::tests::fixture::empty_board();
        for count in [4u8, 6] {
            let stack = CopperStack::of(&board, (1..count - 1).map(inner));
            assert_eq!(
                file_function(FabLayer::Copper(CopperLayer::Bottom), &stack),
                format!("Copper,L{count},Bot")
            );
            assert_eq!(
                file_suffix(FabLayer::Copper(CopperLayer::Bottom), &stack),
                format!("copper-l{count}-bottom")
            );
            assert_eq!(
                file_function(FabLayer::Copper(CopperLayer::Top), &stack),
                "Copper,L1,Top"
            );
            assert_eq!(
                file_suffix(FabLayer::Copper(CopperLayer::Top), &stack),
                "copper-l1-top"
            );
            for n in 1..count - 1 {
                assert_eq!(
                    file_function(FabLayer::Copper(inner(n)), &stack),
                    format!("Copper,L{},Inr", n + 1)
                );
                // #3331: an inner file is named by its stack name alone.
                assert_eq!(
                    file_suffix(FabLayer::Copper(inner(n)), &stack),
                    format!("copper-l{}", n + 1)
                );
            }
        }
    }

    #[test]
    fn only_fabrication_layers_have_an_image() {
        use TechnicalLayer as T;
        assert_eq!(
            FabLayer::of(PcbLayer::Technical(T::SolderMaskBottom)),
            Some(FabLayer::Mask(Face::Bottom))
        );
        assert_eq!(FabLayer::of(PcbLayer::Technical(T::CourtyardTop)), None);
        assert_eq!(FabLayer::of_token("EdgeCuts"), Some(FabLayer::Profile));
        assert_eq!(FabLayer::of_token("NoSuchLayer"), None);
    }

    /// Every kind of image is in [`listed_layers`], each side of a sided kind
    /// included: the match has no wildcard, so a new kind does not build
    /// until it is listed (#2595, #1299).
    #[test]
    fn listed_layers_cover_every_kind() {
        let listed = listed_layers();
        let kinds = [
            FabLayer::Copper(CopperLayer::Top),
            FabLayer::Legend(Face::Top),
            FabLayer::Mask(Face::Top),
            FabLayer::Paste(Face::Top),
            FabLayer::Profile,
            FabLayer::DepthRout(Face::Top),
            FabLayer::VScore,
        ];
        for kind in kinds {
            let wanted: Vec<FabLayer> = match kind {
                FabLayer::Copper(_) => vec![
                    FabLayer::Copper(CopperLayer::Top),
                    FabLayer::Copper(CopperLayer::Bottom),
                ],
                FabLayer::Legend(_) => {
                    vec![FabLayer::Legend(Face::Top), FabLayer::Legend(Face::Bottom)]
                }
                FabLayer::Mask(_) => vec![FabLayer::Mask(Face::Top), FabLayer::Mask(Face::Bottom)],
                FabLayer::Paste(_) => {
                    vec![FabLayer::Paste(Face::Top), FabLayer::Paste(Face::Bottom)]
                }
                FabLayer::DepthRout(_) => vec![
                    FabLayer::DepthRout(Face::Top),
                    FabLayer::DepthRout(Face::Bottom),
                ],
                FabLayer::Profile | FabLayer::VScore => vec![kind],
            };
            for layer in wanted {
                assert!(listed.contains(&layer), "{layer:?} is not listed");
            }
        }
        assert_eq!(
            layer_id(FabLayer::DepthRout(Face::Bottom)),
            "depthrout-bottom"
        );
    }
}
