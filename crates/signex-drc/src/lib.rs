//! Read-only design-rule check of a board (#2222): clearance, shorts,
//! unconnected nets and board-sketch keepouts (#2234), in integer nm, plus
//! the limits of written rules (#2307, #2435): track width, via size,
//! holes, board edge, via-in-pad, silkscreen, mask, paste, courtyards and
//! the parts' 3D bodies (#2939), and pockets that overlap or cut through
//! copper (#3201), and parts outside the board outline. Pour fills are
//! copper of their net (#3616), and so are solid zones (#4155). The
//! board's length-matching groups are checked too (#4365).
//! Pure: the board goes in, a report comes out, and nothing here edits it.
//! Rules and what is not checked yet: `docs/architecture/pcb-drc.md`.

pub mod bodies;
mod check;
mod checklist;
mod copper_pairs;
mod courtyard;
mod drawings;
mod edge;
pub mod edit_findings;
mod explain;
mod fab_floor;
pub mod findings;
mod flags;
mod grown;
mod holes;
mod keepout;
pub mod layout_plan;
pub mod length_groups;
mod limit_kind;
mod limits;
mod mask;
mod mask_strings;
mod near;
pub mod notes;
pub mod outside_board;
mod pending_strings;
mod pockets;
mod pours;
mod profile;
pub mod rooms;
mod rule_notes;
mod rules;
mod severity;
mod silk;
mod solid_zones;
mod stale_stock_lands;
mod stored_fills;
mod unbuildable_openings;
mod unbuildable_pads;
mod unknown_layers;
mod user_rules;
mod waiver;

pub use unknown_layers::{
    UnknownLayerItem, UnknownLayerKind, unknown_layer_items, unknown_layer_notes,
};

use uuid::Uuid;

use pcb_geom::{FailedFill, GeomError, ItemRef, PointNm, Rejected};
use signex_types::violation::Severity;

pub use pcb_geom::{EdgeGaps, OneWorker, Workers};

pub use bodies::{BodyModel, BodyModels, HeightSource, PartBody, part_bodies, part_body};
pub use check::{
    CheckParts, CheckScope, Checked, Drawn, Earlier, FullCheck, Known, RunError, run, run_after,
    run_known, run_on, run_with_bodies,
};
pub use checklist::RuleResult;
pub use courtyard::CourtyardPair;
pub use drawings::{SkippedDrawing, skipped_drawing_warning};
pub use explain::{Candidate, Effective, Explanation, Source, Verdict};
pub use fab_floor::{FAB_RULE_PREFIX, is_fab_rule};
pub use flags::{FlaggedRule, RuleFlag};
pub use length_groups::{LengthSubject, UnmeasuredMember, unmeasured_member_warning};
pub use mask_strings::{MaskString, mask_string_warning};
pub use profile::{DrcRuleChange, DrcRuleSection, adopt_profile_drc, diff_drc_against_profile};
pub use rules::{DEFAULT_CLEARANCE_MM, DrcRules};
pub use severity::{
    DrcSeverities, WrittenRuleEdit, follow_written_rule_edit, resolve_severities,
    resolve_severities_with, written_rule_override,
};
pub use stale_stock_lands::{StaleStockLand, old_stock_land, stale_stock_lands};
pub use unbuildable_openings::{
    GrownOpening, UnbuildableOpening, grown_openings, opening_copper, pad_opening_faces,
    unbuildable_opening_item, unbuildable_openings, unbuildable_openings_list,
};
pub use unbuildable_pads::{
    UnbuildablePad, designator_of, pad_shape_fault_message, unbuildable_pad_item, unbuildable_pads,
    unbuildable_pads_list,
};
use user_rules::USER_RULE_ID_PREFIX;
pub use user_rules::{CopperObject, Limit, LimitKind, NetScope, UserRule};
pub use waiver::{WaiverState, fingerprint, rule_id, waiver_json, waiver_key, waiver_state};

/// What a violation breaks. Declared most severe first: a report sorts by
/// kind, so a capped list of rows keeps the shorts. A new kind goes after
/// the existing ones, so their rows keep their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ViolationKind {
    /// Copper of two nets that touches or overlaps.
    Short,
    /// Copper of two nets, on a shared layer, closer than the rule.
    Clearance,
    /// One missing link of a net the ratsnest still shows open.
    Unconnected,
    /// A track, via, pad or footprint inside a board-sketch keepout that
    /// forbids it, on a layer the keepout covers (#2234).
    Keepout,
    /// A track narrower than a rule's minimum or wider than its maximum
    /// (`required_nm` is the limit broken).
    TrackWidth,
    /// A via whose copper diameter is under a rule's minimum.
    ViaDiameter,
    /// A via whose drill is under a rule's minimum.
    ViaDrill,
    /// A pad or via hole smaller than a rule's minimum or larger than its
    /// maximum (#2435).
    HoleSize,
    /// The copper ring around a via or plated pad hole narrower than a
    /// rule's minimum.
    AnnularRing,
    /// Two holes closer, edge to edge, than a rule's minimum.
    HoleToHole,
    /// Copper closer to the board outline than a rule's minimum.
    EdgeClearance,
    /// A via in, or closer than a rule's minimum to, a surface-mount pad.
    ViaInPad,
    /// Silkscreen over, or closer than a rule's minimum to, an exposed pad.
    SilkToPad,
    /// Silkscreen of two parts (or a part and a board drawing) closer than
    /// a rule's minimum.
    SilkToSilk,
    /// A strip of solder mask between two openings narrower than a rule's
    /// minimum.
    MaskSliver,
    /// A manual solder mask expansion outside a rule's range.
    MaskExpansion,
    /// A manual paste expansion outside a rule's range.
    PasteExpansion,
    /// The courtyards of two parts on one side overlapping or closer than
    /// a rule's minimum.
    CourtyardOverlap,
    /// A member part of a room with Keep parts inside whose body is
    /// outside the room's outline shrunk by its margin (#2457):
    /// `measured_nm` is how far, `required_nm` the margin.
    PartOutsideRoom,
    /// A part whose 3D body reaches higher above its face than a rule's
    /// maximum (#2939): `measured_nm` is its height.
    ComponentHeight,
    /// The 3D bodies of two parts on one side closer than a rule's
    /// minimum, measured in 3D (#2939).
    BodyClearance,
    /// A pocket that overlaps another cutout or pocket, at least one of
    /// them a placed part's own (#3201).
    PocketOverlap,
    /// A pocket that cuts through copper on the face it is milled from
    /// (#3201).
    PocketCopper,
    /// A part whose body (courtyard outline, else its pads' box) reaches
    /// outside the board outline: `measured_nm` is how far, 0 when only an
    /// edge crosses a notch.
    PartOutsideBoard,
    /// A member of a length-matching group over or short of the group's
    /// band (#4365): `measured_nm` is its length, `required_nm` the target.
    MatchedLength,
    /// A length-matching group whose longest and shortest routed members
    /// are further apart than its skew (#4365): `nets` are those two,
    /// `measured_nm` the spread, `required_nm` the skew.
    MatchedLengthSkew,
    /// A member of a length-matching group with no routed length, or a net
    /// the board does not have (`nets` 0) (#4365). A warning by default,
    /// like an unconnected link, so a part-routed board does not fail twice
    /// for the same fact.
    MatchedLengthUnrouted,
}

/// One finding, sorted by `(kind, items, ..)` in a report.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Violation {
    pub kind: ViolationKind,
    /// The items involved, sorted: two for a clearance or short; for an
    /// unconnected link the pads at its ends (fewer when an end holds none);
    /// the one item for a keepout.
    pub items: Vec<ItemRef>,
    /// The two nets; the same net twice for an unconnected link or a
    /// keepout (0 for a footprint).
    pub nets: (u32, u32),
    /// Copper layers both items reach, as a bit mask (see
    /// [`copper_layers`](pcb_geom::copper_layers)); 0 for an unconnected link.
    /// For a keepout, the layers the item and the keepout share.
    pub layers: u32,
    /// Where it is: the midpoint of the closest points, the centre of the
    /// overlap, or the middle of the missing link.
    pub at: PointNm,
    /// The gap found, in nm: 0 for a short, the length of the missing link
    /// for an unconnected one. Under `required_nm` for a clearance.
    pub measured_nm: i64,
    /// The clearance the rules ask for between these nets; 0 for an
    /// unconnected link or a keepout.
    pub required_nm: i64,
    /// The keepout broken, for a [`ViolationKind::Keepout`].
    pub keepout: Option<Uuid>,
    /// The written rule (`user::<name>`) that set `required_nm`; `None`
    /// when the board setup or a net class did.
    pub rule: Option<String>,
    /// The length-matching group (and member) of a length finding; `None`
    /// for every other kind.
    pub length_group: Option<LengthSubject>,
    /// The two parts of a courtyard finding and their overlap, as the check
    /// measured them (#4116); `None` for every other kind.
    pub courtyard: Option<CourtyardPair>,
}

/// The result of one run.
#[derive(Debug, Clone, PartialEq)]
pub struct DrcReport {
    /// The rules the run used, so the report says what it checked against.
    pub rules: DrcRules,
    pub violations: Vec<Violation>,
    /// Items left unchecked because their geometry did not convert; a
    /// footprint body a `no_components` keepout needed is one (#2300).
    pub skipped: Vec<Rejected>,
    /// Keepouts left unchecked because their boundary did not convert.
    pub skipped_keepouts: Vec<SkippedKeepout>,
    /// Footprint drawings on copper left unchecked because they give no
    /// copper (#2912); the Gerber leaves them out too.
    pub skipped_drawings: Vec<SkippedDrawing>,
    /// Why the board-edge clearance was not checked: an outline point that
    /// did not convert (#3764). `None` when it was checked or not asked for.
    pub edge_unchecked: Option<GeomError>,
    /// Pours whose fill could not be computed (#4013), in board order: their
    /// copper was not checked. A shelved or unfilled pour is not one.
    pub failed_fills: Vec<FailedFill>,
    /// Pads whose shape cannot be built (#4288), footprints' pads in board
    /// order then the free pads: their copper was not checked.
    pub unbuildable_pads: Vec<UnbuildablePad>,
    /// Mask and paste openings that cannot be built (#4335), on pads whose
    /// copper can: the fabrication outputs refuse them, so the run is not
    /// clean either.
    pub unbuildable_openings: Vec<UnbuildableOpening>,
    /// Length-group members whose via barrels could not be measured (#4381
    /// review), in group then member order: their length was not checked.
    pub unmeasured_lengths: Vec<UnmeasuredMember>,
    /// TrueType board strings on a copper, silkscreen or solder mask layer
    /// whose glyphs were not worked out when the run read the board
    /// (#4383): what they print as was not checked.
    pub pending_strings: usize,
    /// Strings on a solder mask layer (#4408), in board order: the mask
    /// checks do not read strings, so they were not checked.
    pub mask_strings: Vec<MaskString>,
    /// Footprints that still have a stock land drawn mirrored before 0.0.2
    /// (#4244), in board order: a caution, so the run stays clean.
    pub stale_stock_lands: Vec<StaleStockLand>,
    /// Pours whose copper is the fill their source file stored, not poured
    /// here (#4540), in board order: checked as stored, a caution, so the
    /// run stays clean. A Repour replaces the fill.
    pub source_fills: Vec<Uuid>,
    /// Items on a layer name this build does not know whose copper the
    /// check left out (#4341): not checked, so the run is not clean.
    pub unknown_layers: Vec<UnknownLayerItem>,
}

/// A keepout the run did not check in full, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkippedKeepout {
    pub keepout: Uuid,
    pub reason: KeepoutGap,
}

/// Why a keepout was not checked in full.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepoutGap {
    /// Its boundary did not convert, so nothing was checked against it
    /// (#2300).
    Geometry(GeomError),
    /// It forbids no kind, as a file can hold it (every flag off): it keeps
    /// nothing out, so nothing was checked against it, and the run says so
    /// as for a keepout with no area (#4355).
    KeepsNothing,
}

impl DrcReport {
    pub fn count(&self, kind: ViolationKind) -> usize {
        self.violations.iter().filter(|v| v.kind == kind).count()
    }

    pub fn is_clean(&self) -> bool {
        self.violations.is_empty()
            && self.skipped.is_empty()
            && self.skipped_keepouts.is_empty()
            && self.skipped_drawings.is_empty()
            && self.edge_unchecked.is_none()
            && self.failed_fills.is_empty()
            && self.unbuildable_pads.is_empty()
            && self.unbuildable_openings.is_empty()
            && self.unknown_layers.is_empty()
            && self.unmeasured_lengths.is_empty()
            && self.pending_strings == 0
            && self.mask_strings.is_empty()
    }

    /// The items the run could not check, as the DRC panel and the summary
    /// line count them: unconverted items, footprint copper drawings left
    /// out (#2912), pours whose fill could not be computed (#4013), pads
    /// whose shape (#4288) or mask or paste opening (#4335) cannot be built,
    /// items on an unknown layer name (#4341), length-group members whose
    /// length was not measured (#4381 review), TrueType strings whose
    /// glyphs were not worked out (#4383) and strings on a solder mask
    /// layer (#4408), a string that is both counted once.
    pub fn items_not_checked(&self) -> usize {
        self.skipped.len()
            + self.skipped_drawings.len()
            + self.failed_fills.len()
            + self.unbuildable_pads.len()
            + self.unbuildable_openings.len()
            + self.unknown_layers.len()
            + self.unmeasured_lengths.len()
            + self.pending_strings
            + (self.mask_strings.iter())
                .filter(|string| !string.pending)
                .count()
    }

    /// The resolved severity of `violation`'s rule; `None` when switched off.
    /// A violation of a written rule takes that rule's severity.
    pub fn severity_of(&self, violation: &Violation) -> Option<Severity> {
        match &violation.rule {
            Some(id) => self.rules.severities.of_rule(id),
            None => self.rules.severities.of(violation.kind),
        }
    }
}

#[cfg(test)]
mod base_rules_tests;
#[cfg(test)]
mod class_pair_tests;
#[cfg(test)]
mod clearance_scope_tests;
#[cfg(test)]
mod custom_pad_opening_tests;
#[cfg(test)]
mod drawn_copper_tests;
#[cfg(test)]
mod edge_clearance_tests;
#[cfg(test)]
mod edge_zone_tests;
#[cfg(test)]
mod edit_findings_tests;
#[cfg(test)]
mod expansion_edge_tests;
#[cfg(test)]
mod explain_tests;
#[cfg(test)]
mod face_size_tests;
#[cfg(test)]
mod failed_fills_tests;
#[cfg(test)]
mod filled_drawing_tests;
#[cfg(test)]
mod findings_tests;
#[cfg(test)]
mod footprint_copper_tests;
#[cfg(test)]
mod grown_sweep_tests;
#[cfg(test)]
mod keepout_area_tests;
#[cfg(test)]
mod keepout_kinds_tests;
#[cfg(test)]
mod keepout_tests;
#[cfg(test)]
mod mask_strings_tests;
#[cfg(test)]
mod net_tie_tests;
#[cfg(test)]
mod no_net_copper_tests;
#[cfg(test)]
mod note_level_tests;
#[cfg(test)]
mod notes_tests;
#[cfg(test)]
mod pad_mask_opening_tests;
#[cfg(test)]
mod pending_strings_tests;
#[cfg(test)]
mod per_layer_pairs_tests;
#[cfg(test)]
mod pours_tests;
#[cfg(test)]
mod profile_tests;
#[cfg(test)]
mod removed_rings_tests;
#[cfg(test)]
mod run_after_tests;
#[cfg(test)]
mod self_crossing_zone_tests;
#[cfg(test)]
mod severity_tests;
#[cfg(test)]
mod silk_string_tests;
#[cfg(test)]
mod slot_hole_tests;
#[cfg(test)]
mod solid_zone_rule_tests;
#[cfg(test)]
mod solid_zone_tests;
#[cfg(test)]
mod source_fills_tests;
#[cfg(test)]
mod stale_stock_lands_tests;
#[cfg(test)]
mod stop_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unbuildable_openings_tests;
#[cfg(test)]
mod unbuildable_pads_tests;
#[cfg(test)]
mod unknown_layers_tests;
#[cfg(test)]
mod user_rules_tests;
#[cfg(test)]
mod worker_tests;
