//! What a generation left out, so the dialog can say it rather than hand
//! over files that silently miss copper.

use pcb_geom::DrawnCopperFault;
use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::pcb_copper_order::CopperOrder;
use signex_types::pcb_graphic::BoardGraphicKind;
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_sketch::PocketFault;
use signex_types::pcb_text_face::GlyphMiss;
use signex_types::sketch::attr::PocketSide;
use uuid::Uuid;

/// Something the fabrication files do not hold. The app words it; this
/// crate only counts and names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FabNote {
    /// Copper zones whose fill was not supplied (zone filling, #2216). An
    /// outline is never written in place of a fill: it would short every
    /// other net it crosses.
    ZonesNotFilled { count: usize },
    /// Pours written with the fill their source file stored, not poured
    /// here (#4540, `Zone::source_fill`): a Repour replaces it.
    SourceFills { count: usize },
    /// Placed parts the BOM lists that have no designator, so the
    /// pick-and-place file has no row for them.
    PartsWithoutDesignator { count: usize },
    /// Items with a coordinate or size the geometry cannot hold (not
    /// finite, or beyond 1 km), or a graphic missing its points.
    ItemsSkipped { count: usize },
    /// A board drawing or string on copper that the shared conversion
    /// (`pcb_geom::board_graphic_copper` / `board_text_copper`) refuses
    /// (#2883): the design rule check sees no copper there, so the copper
    /// images hold none either.
    DrawnCopperSkipped {
        item: DrawnCopperItem,
        layer: CopperLayer,
        /// The layer's stack number, 1 for the top copper: the name the
        /// note gives it (#2569).
        number: u32,
        fault: DrawnCopperFault,
    },
    /// A footprint's own drawing on copper that the shared conversion
    /// (`pcb_geom::footprint_graphic_copper`) refuses (#2912): the design
    /// rule check names it too, and the copper images hold none of it.
    FootprintCopperSkipped {
        /// The footprint's designator.
        designator: String,
        footprint: Uuid,
        /// The drawing's place in the footprint's `graphics`, from 0.
        index: u32,
        layer: CopperLayer,
        /// The layer's stack number, as for `DrawnCopperSkipped`.
        number: u32,
        fault: DrawnCopperFault,
    },
    /// A board sketch pocket (#2595) left off its depth-routing image,
    /// by the cutout's uuid: it has no depth, or its depth is not inside
    /// the board's thickness. The 3D view and the STEP model do not cut
    /// it either.
    PocketSkipped { id: Uuid, fault: PocketFault },
    /// The depth-routing Gerber image of `side` holds pockets but the
    /// Export Job's Gerber layer list does not name it (#3301): a list
    /// saved before the `depthrout-*` ids existed names neither, and the
    /// list does not say when it was saved. IPC-2581 and ODB++ carry the
    /// pockets either way.
    PocketImageNotListed { side: PocketSide },
    /// A footprint that still has a stock land drawn mirrored before 0.0.2
    /// (#4244), as DRC names it: the files are written as the board is,
    /// with the part's pins on the wrong pads.
    StaleStockLand {
        /// The footprint's designator; its id when it has none.
        designator: String,
        /// The stock land's name.
        land: &'static str,
    },
    /// A board drawing, string or footprint drawing on a layer name this
    /// build does not know (#4216): no image takes it, so the files leave
    /// it out.
    UnknownLayer { item: super::UnknownLayerItem },
    /// A board string in a TrueType family that drew no glyphs (#4383): it
    /// is written in the board's stroke font, as the canvas shows it.
    /// `miss` says why, so the note gives the fix.
    TextInStrokeFont {
        id: Uuid,
        family: String,
        miss: GlyphMiss,
    },
    /// A footprint's designator or comment in a TrueType family that drew
    /// no glyphs (#4383): written in the stroke font, as the canvas shows
    /// it; `miss` says why.
    FootprintTextInStrokeFont {
        /// The footprint's designator.
        designator: String,
        /// `designator` or `comment`.
        field: &'static str,
        family: String,
        miss: GlyphMiss,
    },
    /// A footprint's free text in a TrueType family that drew no glyphs
    /// (#4582): written in the stroke font; `miss` says why.
    FreeTextInStrokeFont {
        /// The footprint's designator.
        designator: String,
        /// The text's place among the footprint's drawings, from 1, as the
        /// glyph notes name it.
        number: usize,
        family: String,
        miss: GlyphMiss,
    },
}

/// A note for each board string, then each shown footprint designator and
/// comment, then each footprint free text (#4582), of `board` the glyph
/// pass left without glyphs, with why, in board order. A text the pass has
/// not reached yet (its budget carried it over) gives no note.
pub fn stroke_font_text_notes(board: &PcbBoard) -> Vec<FabNote> {
    let strings = (board.texts.iter()).filter_map(|text| {
        let miss = text.glyph_miss()?;
        Some(FabNote::TextInStrokeFont {
            id: text.uuid,
            family: text.face.family()?.to_owned(),
            miss: miss.clone(),
        })
    });
    let footprint_texts = board.footprints.iter().flat_map(|footprint| {
        (pcb_geom::BoardTextField::ALL.into_iter()).filter_map(move |field| {
            let index = pcb_geom::property_index(footprint, field)?;
            let property = &footprint.properties[index];
            if property.hidden || property.value.trim().is_empty() {
                return None;
            }
            let miss = property.glyph_miss()?;
            Some(FabNote::FootprintTextInStrokeFont {
                designator: footprint.reference.clone(),
                field: field.id(),
                family: property.face.family()?.to_owned(),
                miss: miss.clone(),
            })
        })
    });
    strings
        .chain(footprint_texts)
        .chain(free_text_notes(board))
        .collect()
}

/// The stroke font note of each footprint free text the glyph pass left
/// without glyphs.
fn free_text_notes(board: &PcbBoard) -> impl Iterator<Item = FabNote> + '_ {
    board.footprints.iter().flat_map(|footprint| {
        let graphics = footprint.graphics.iter().enumerate();
        graphics.filter_map(move |(index, graphic)| {
            let text = pcb_geom::footprint_free_text(footprint, graphic).ok()??;
            let miss = text.glyph_miss()?;
            Some(FabNote::FreeTextInStrokeFont {
                designator: footprint.reference.clone(),
                number: index + 1,
                family: text.face.family()?.to_owned(),
                miss: miss.clone(),
            })
        })
    })
}

/// A [`FabNote::StaleStockLand`] for each footprint of `board` that still
/// has an old mirrored stock land, in board order. The glTF export says the
/// same notes (#4272).
pub fn stale_stock_land_notes(board: &PcbBoard) -> Vec<FabNote> {
    (signex_drc::stale_stock_lands(board).into_iter())
        .map(|stale| FabNote::StaleStockLand {
            designator: stale.designator,
            land: stale.land,
        })
        .collect()
}

/// A board drawing or string, by identity, as a note names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawnCopperItem {
    /// A board drawing; `None` for a kind this build does not know.
    Drawing {
        id: Uuid,
        kind: Option<BoardGraphicKind>,
    },
    /// A board string.
    Text { id: Uuid },
    /// A footprint's designator or comment on copper (#4383).
    FootprintText {
        footprint: Uuid,
        field: pcb_geom::BoardTextField,
    },
}

/// The running counts behind the notes.
#[derive(Debug, Default)]
pub(crate) struct Tally {
    pub unnamed_parts: usize,
    pub skipped: usize,
    /// Every [`FabNote::DrawnCopperSkipped`], in board order, each once.
    pub drawn_copper_skipped: Vec<FabNote>,
    /// Every [`FabNote::PocketSkipped`], in board order, each once.
    pub pockets_skipped: Vec<FabNote>,
    /// Every [`FabNote::PocketImageNotListed`], top first.
    pub pocket_images_not_listed: Vec<FabNote>,
}

impl Tally {
    /// The notes, in a fixed order, leaving out every zero count; the
    /// drawn copper left out follows, one note per item, then the pockets
    /// left out, then the pocket images the Gerber layer list leaves out.
    /// `zones` is the zones not filled, then the pours written with their
    /// source file's fill.
    pub(crate) fn notes(&self, zones: (usize, usize)) -> Vec<FabNote> {
        let (zones_not_filled, source_fills) = zones;
        [
            FabNote::ZonesNotFilled {
                count: zones_not_filled,
            },
            FabNote::SourceFills {
                count: source_fills,
            },
            FabNote::PartsWithoutDesignator {
                count: self.unnamed_parts,
            },
            FabNote::ItemsSkipped {
                count: self.skipped,
            },
        ]
        .into_iter()
        .filter(|note| note.count() > 0)
        .chain(self.drawn_copper_skipped.iter().cloned())
        .chain(self.pockets_skipped.iter().cloned())
        .chain(self.pocket_images_not_listed.iter().cloned())
        .collect()
    }

    /// Note that the pocket image of `side` was left out by the layer list.
    pub(crate) fn pocket_image_not_listed(&mut self, side: PocketSide) {
        let note = FabNote::PocketImageNotListed { side };
        if !self.pocket_images_not_listed.contains(&note) {
            self.pocket_images_not_listed.push(note);
        }
    }

    /// Note that the pocket `id` was left out for `fault`.
    pub(crate) fn skip_pocket(&mut self, id: Uuid, fault: PocketFault) {
        let note = FabNote::PocketSkipped { id, fault };
        if !self.pockets_skipped.contains(&note) {
            self.pockets_skipped.push(note);
        }
    }

    /// Note that `item` on `layer` of `copper` was left out of the copper
    /// for `fault`.
    pub(crate) fn skip_drawn_copper(
        &mut self,
        item: DrawnCopperItem,
        (layer, copper): (CopperLayer, &CopperOrder),
        fault: DrawnCopperFault,
    ) {
        self.note_drawn_copper(FabNote::DrawnCopperSkipped {
            item,
            layer,
            number: copper.number(layer),
            fault,
        });
    }

    /// Note that drawing `index` of `footprint`, on `layer` of `copper`, was
    /// left out of the copper (#2912): why, from the shared conversion.
    pub(crate) fn skip_footprint_copper(
        &mut self,
        (footprint, index): (&Footprint, usize),
        (layer, copper): (CopperLayer, &CopperOrder),
    ) {
        let fault = footprint
            .graphics
            .get(index)
            .and_then(|graphic| pcb_geom::footprint_graphic_copper(footprint, graphic).err());
        let Some(fault) = fault else {
            self.skipped += 1;
            return;
        };
        self.note_drawn_copper(FabNote::FootprintCopperSkipped {
            designator: footprint.reference.clone(),
            footprint: footprint.uuid,
            index: u32::try_from(index).unwrap_or(u32::MAX),
            layer,
            number: copper.number(layer),
            fault,
        });
    }

    /// Take the per-item notes (drawn copper, pockets) of another output's
    /// tally: the images of every output skip the same items, named once.
    pub(crate) fn merge_named(&mut self, other: &Tally) {
        for note in &other.drawn_copper_skipped {
            self.note_drawn_copper(note.clone());
        }
        for note in &other.pockets_skipped {
            if let FabNote::PocketSkipped { id, fault } = *note {
                self.skip_pocket(id, fault);
            }
        }
    }

    fn note_drawn_copper(&mut self, note: FabNote) {
        if !self.drawn_copper_skipped.contains(&note) {
            self.drawn_copper_skipped.push(note);
        }
    }
}

impl FabNote {
    /// How many items the note is about: one for a named item.
    pub fn count(&self) -> usize {
        match *self {
            FabNote::ZonesNotFilled { count }
            | FabNote::SourceFills { count }
            | FabNote::PartsWithoutDesignator { count }
            | FabNote::ItemsSkipped { count } => count,
            FabNote::DrawnCopperSkipped { .. }
            | FabNote::FootprintCopperSkipped { .. }
            | FabNote::PocketSkipped { .. }
            | FabNote::PocketImageNotListed { .. }
            | FabNote::StaleStockLand { .. }
            | FabNote::UnknownLayer { .. }
            | FabNote::TextInStrokeFont { .. }
            | FabNote::FootprintTextInStrokeFont { .. }
            | FabNote::FreeTextInStrokeFont { .. } => 1,
        }
    }
}
