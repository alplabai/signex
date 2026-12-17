//! Which footprint or board fields the sketch owns.
//!
//! The sketch bakes into footprint (or, for a board sketch, board) fields
//! that can also be authored
//! elsewhere (an imported or hand-edited `.snxfpt`, silk drawn in Pads
//! mode). The sketch owns a kind when it holds an entity tagged for it, or
//! when an earlier bake produced that kind and recorded it in
//! [`SketchData::baked_kinds`]. Only an owned kind is cleared by an empty
//! bake. See `docs/FOOTPRINT_SKETCH.md`, "Bake ownership".

use crate::pcb_layer::{PcbLayer, TechnicalLayer};

use crate::sketch::data::SketchData;
use crate::sketch::entity::EntityKind;
use crate::sketch::plane::PlaneKind;

/// One bakeable footprint or board field. Keepouts, cutouts and V-scores
/// are shared by both; the outline and mounting holes are board-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BakedKind {
    /// Pads and array expansions (always replaced by a bake of a non-empty
    /// sketch; recorded so that emptying the sketch clears them).
    Pads,
    SilkF,
    SilkB,
    Courtyard,
    MaskOpenings,
    MaskExcludes,
    PasteApertures,
    Pours,
    Keepouts,
    Cutouts,
    VScores,
    /// The board outline (#2234).
    BoardOutline,
    /// Board mounting holes (#2234).
    MountingHoles,
    /// Board copper pours (decision 2, 2026-11-20): the board's own zones,
    /// not [`Self::Pours`], which a footprint bakes into its own fields.
    BoardPours,
    /// Drawings on the board's mechanical layers.
    Mechanical,
    /// Placed components moved to a sketch point.
    ComponentAnchors,
    /// The footprint's 3D body outline, from a closed profile on the
    /// BodyTop plane. Cleared only when recorded: the courtyard mint sets
    /// the same field.
    BodyOutline,
}

impl BakedKind {
    /// The stored token. Never reuse or rename one: a file written by a
    /// newer build must keep meaning the same thing to an older one.
    pub const fn token(self) -> &'static str {
        match self {
            Self::Pads => "pads",
            Self::SilkF => "silk_f",
            Self::SilkB => "silk_b",
            Self::Courtyard => "courtyard",
            Self::MaskOpenings => "mask_openings",
            Self::MaskExcludes => "mask_excludes",
            Self::PasteApertures => "paste_apertures",
            Self::Pours => "pours",
            Self::Keepouts => "keepouts",
            Self::Cutouts => "cutouts",
            Self::VScores => "v_scores",
            Self::BoardOutline => "board_outline",
            Self::MountingHoles => "mounting_holes",
            Self::BoardPours => "board_pours",
            Self::Mechanical => "mechanical",
            Self::ComponentAnchors => "component_anchors",
            Self::BodyOutline => "body_outline",
        }
    }

    /// Name for messages.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pads => "pads",
            Self::SilkF => "top silk",
            Self::SilkB => "bottom silk",
            Self::Courtyard => "courtyard",
            Self::MaskOpenings => "mask openings",
            Self::MaskExcludes => "mask excludes",
            Self::PasteApertures => "paste apertures",
            Self::Pours => "pours",
            Self::Keepouts => "keepouts",
            Self::Cutouts => "cutouts",
            Self::VScores => "V-scores",
            Self::BoardOutline => "board outline",
            Self::MountingHoles => "mounting holes",
            Self::BoardPours => "pours",
            Self::Mechanical => "mechanical layer",
            Self::ComponentAnchors => "component anchors",
            Self::BodyOutline => "3D body outline",
        }
    }
}

impl SketchData {
    /// Whether an entity is tagged for `kind`. Silk counts only entities
    /// `bake_silk` emits a graphic for (`Entity::bakes_silk_on`).
    pub fn tags_kind(&self, kind: BakedKind) -> bool {
        self.entities.iter().any(|e| match kind {
            BakedKind::Pads => e.pad.is_some(),
            BakedKind::SilkF => e.bakes_silk_on(PcbLayer::Technical(TechnicalLayer::SilkscreenTop)),
            BakedKind::SilkB => {
                e.bakes_silk_on(PcbLayer::Technical(TechnicalLayer::SilkscreenBottom))
            }
            BakedKind::Courtyard => e.courtyard.is_some(),
            BakedKind::MaskOpenings => e.mask_opening.is_some(),
            BakedKind::MaskExcludes => e.mask_exclude.is_some(),
            BakedKind::PasteApertures => e.paste_aperture.is_some(),
            BakedKind::Pours => e.pour.is_some(),
            BakedKind::Keepouts => e.keepout.is_some(),
            BakedKind::Cutouts => e.board_cutout.is_some(),
            BakedKind::VScores => e.v_score.is_some(),
            BakedKind::BoardOutline => e.board_outline,
            BakedKind::MountingHoles => e.mounting_hole.is_some(),
            // A board pour is a pour on a board sketch: the host picks the kind.
            BakedKind::BoardPours => e.pour.is_some(),
            BakedKind::Mechanical => e.mechanical.is_some(),
            BakedKind::ComponentAnchors => e.component_anchor.is_some(),
            BakedKind::BodyOutline => {
                !e.bake_skipped()
                    && matches!(e.kind, EntityKind::Line { .. } | EntityKind::Arc { .. })
                    && self
                        .planes
                        .iter()
                        .any(|p| p.id == e.plane && matches!(p.kind, PlaneKind::BodyTop { .. }))
            }
        })
    }

    /// Whether a bake produced `kind` earlier (stored in the file).
    pub fn was_baked(&self, kind: BakedKind) -> bool {
        self.baked_kinds.iter().any(|t| t == kind.token())
    }

    /// Whether the sketch owns `kind`: tagged, or baked before.
    pub fn owns_kind(&self, kind: BakedKind) -> bool {
        self.tags_kind(kind) || self.was_baked(kind)
    }

    /// Record that a bake did (`true`) or no longer does (`false`) produce
    /// `kind`. Tokens this build does not know are left alone.
    pub fn record_baked(&mut self, kind: BakedKind, baked: bool) {
        match (baked, self.was_baked(kind)) {
            (true, false) => self.baked_kinds.push(kind.token().to_string()),
            (false, true) => self.baked_kinds.retain(|t| t != kind.token()),
            _ => {}
        }
    }
}
