//! The `.snxfpt` format version (#2242, Caner 2026-11-20, decisions 5, 9 and 10): the token a
//! save writes follows the content, as the schematic's does. A file whose
//! sketches hold no link and whose footprints generate nothing writes
//! `snxfpt/1.1` byte for byte; one that embeds a STEP model writes
//! `snxfpt/1.4` (#3108), as does one whose pad sets its own thermal relief
//! (#2593), and one with any of the 1.5 content
//! (`FootprintFile::needs_1_5`) writes [`SNXFPT_FORMAT_V1_5`]. One with
//! graphics on other board layers (`FootprintFile::needs_1_7`, #3133)
//! writes [`SNXFPT_FORMAT_V1_7`]; one with a suppressed sketch constraint
//! (`FootprintFile::needs_1_8`, #2687) writes [`SNXFPT_FORMAT_V1_8`]; one
//! with any 1.9 content (`FootprintFile::needs_1_9`, #3257) writes
//! [`SNXFPT_FORMAT_V1_9`]; one whose Grid Manager list differs from the
//! defaults (`FootprintFile::needs_1_10`, #3284) writes
//! [`SNXFPT_FORMAT_V1_10`]; one with a pocket depth writes
//! [`SNXFPT_FORMAT_POCKETS`], `snxfpt/1.11` (#2595), whatever else it holds;
//! one with a pattern numbered counter-clockwise from pin 1
//! (`FootprintFile::needs_1_12`) writes [`SNXFPT_FORMAT_V1_12`]; one whose
//! Pin 1 marker names its pad (`FootprintFile::needs_1_13`, #4219) writes
//! [`SNXFPT_FORMAT_V1_13`].
//! `snxfpt/1.6` is retired: it is not read here, so a file carrying it is
//! refused by name.

use signex_types::format_version::{FormatVersion, MissingToken, NewerMinor};

use super::{Footprint, FootprintFile};

/// 1.1 (#2242): a pad may carry the `trapezoid:<dx>,<dy>` shape token.
pub(super) const SNXFPT_FORMAT_V1_1: &str = "snxfpt/1.1";

/// Written instead of [`SNXFPT_FORMAT_V1_1`] when a footprint's sketch holds
/// reference dimensions, pattern sources or mirrors, or per-instance pad
/// overrides: a 1.1 build would drop them on save, so it refuses the file
/// by name instead.
pub(super) const SNXFPT_FORMAT_SKETCH_LINKS: &str = "snxfpt/1.2";

/// Written when a footprint has generated features (mockup row 124, #2834)
/// or a pattern with a non-default numbering sweep (mockup row 126): a 1.2
/// build would drop them on save, so it refuses the file by name.
pub(super) const SNXFPT_FORMAT_V1_3: &str = "snxfpt/1.3";

/// Written while the file embeds a STEP model (`[[models]]`, #3107/#3108)
/// or a pad or a sketch pad sets its own thermal relief values (#2593): a
/// 1.3 build ignores the models section and would drop the models on save,
/// refuses the pad columns as a schema mismatch and would drop the sketch
/// pad's values on save, so it refuses the file by name. Wins over every
/// lower token.
pub(super) const SNXFPT_FORMAT_V1_4: &str = "snxfpt/1.4";

/// Written while the file holds any 1.5 content (`FootprintFile::needs_1_5`):
/// a 1.4 build would ignore it and lose it on save, so it refuses the file
/// by name. Wins over every lower token.
pub(super) const SNXFPT_FORMAT_V1_5: &str = "snxfpt/1.5";

/// Written while the file holds any 1.7 content (`FootprintFile::needs_1_7`):
/// a lower build would ignore the graphics on other board layers and lose
/// them on save, so it refuses the file by name. Wins over every lower token.
pub(super) const SNXFPT_FORMAT_V1_7: &str = "snxfpt/1.7";

/// Written while the file holds any 1.8 content (`FootprintFile::needs_1_8`):
/// a lower build would solve and bake a suppressed constraint and drop the
/// flag on save, so it refuses the file by name. Wins over every lower
/// token.
pub(super) const SNXFPT_FORMAT_V1_8: &str = "snxfpt/1.8";

/// Written while the file holds any 1.9 content (`FootprintFile::needs_1_9`):
/// a lower build would drop a Close up pattern's `suppressed_pads` key and
/// bake the gap again, so it refuses the file by name. Wins over every lower
/// token. The one token for every 1.9 field (DECISIONS 2026-11-28, Caner).
pub(super) const SNXFPT_FORMAT_V1_9: &str = "snxfpt/1.9";

/// Written while the file's stored grid list differs from the defaults
/// (`FootprintFile::needs_1_10`, `[[grids]]`, #3284): a lower build would
/// ignore the list and drop it on save, so it refuses the file by name. Wins
/// over every lower token. The minor compares as a number: 1.10 is above 1.9.
pub(super) const SNXFPT_FORMAT_V1_10: &str = "snxfpt/1.10";

/// Written while a cutout is a pocket with a depth or a bottom side
/// (#2595), on the baked cutout or its sketch attribute, whatever else the
/// file holds. Every build released without pockets reads at most 1.10, so
/// it refuses the file by name rather than drop both on save and cut the
/// pocket through (Caner, 2026-11-29). Above 1.9 and 1.10 (L5+L6); this
/// constant is the only place the number is set.
pub(super) const SNXFPT_FORMAT_POCKETS: &str = "snxfpt/1.11";

/// Written while a pattern's numbering sweep is Counter-clockwise from pin 1
/// (`FootprintFile::needs_1_12`, mockup row 221), whatever else the file
/// holds. A build that reads up to 1.11 cannot read that sweep value, so it
/// refuses the file by name. Above 1.11; this constant is the only place the
/// number is set.
pub(super) const SNXFPT_FORMAT_V1_12: &str = "snxfpt/1.12";

/// Written while a footprint's Pin 1 marker names the pad it sits beside
/// (`generated.pin_one_pad`, `FootprintFile::needs_1_13`, #4219), whatever
/// else the file holds. A build that reads up to 1.12 would ignore the key,
/// draw the dot beside pad 1 and drop the key on save, so it refuses the
/// file by name. Above 1.12; this constant is the only place the number is
/// set.
pub(super) const SNXFPT_FORMAT_V1_13: &str = "snxfpt/1.13";

/// `.snxfpt` version policy. A newer token, minor included, is refused by
/// name: an older build cannot tell which of its shapes it would misread.
/// `snxfpt/1.6` (retired) is not in the list, so a file carrying it is
/// refused by name too.
pub(super) const FOOTPRINT_FILE_VERSION: FormatVersion = FormatVersion {
    current: SNXFPT_FORMAT_V1_13,
    readable: &[
        "snxfpt/1",
        SNXFPT_FORMAT_V1_1,
        SNXFPT_FORMAT_SKETCH_LINKS,
        SNXFPT_FORMAT_V1_3,
        SNXFPT_FORMAT_V1_4,
        SNXFPT_FORMAT_V1_5,
        SNXFPT_FORMAT_V1_7,
        SNXFPT_FORMAT_V1_8,
        SNXFPT_FORMAT_V1_9,
        SNXFPT_FORMAT_V1_10,
        SNXFPT_FORMAT_POCKETS,
        SNXFPT_FORMAT_V1_12,
        SNXFPT_FORMAT_V1_13,
    ],
    newer_minor: NewerMinor::Refused,
    missing: MissingToken::Refused,
};

/// Whether `fp` holds pocket data (#2595): a baked cutout or a sketch
/// cutout attribute with a depth or a bottom side.
fn has_pocket_data(fp: &Footprint) -> bool {
    fp.cutouts.iter().any(super::FpCutout::has_pocket_data)
        || fp.sketch.as_ref().is_some_and(|sketch| {
            sketch
                .entities
                .iter()
                .filter_map(|e| e.board_cutout.as_ref())
                .any(|attr| attr.has_pocket_data())
        })
}

impl FootprintFile {
    /// The lowest token that holds this file's content. From content, so a
    /// file whose last pocket, model, link, sweep or generated feature goes
    /// drops back down.
    pub fn format_token(&self) -> &'static str {
        if self.needs_1_13() {
            return SNXFPT_FORMAT_V1_13;
        }
        if self.needs_1_12() {
            return SNXFPT_FORMAT_V1_12;
        }
        if self.footprints.iter().any(has_pocket_data) {
            return SNXFPT_FORMAT_POCKETS;
        }
        if self.needs_1_10() {
            return SNXFPT_FORMAT_V1_10;
        }
        if self.needs_1_9() {
            return SNXFPT_FORMAT_V1_9;
        }
        if self.needs_1_8() {
            return SNXFPT_FORMAT_V1_8;
        }
        if self.needs_1_7() {
            return SNXFPT_FORMAT_V1_7;
        }
        if self.needs_1_5() {
            return SNXFPT_FORMAT_V1_5;
        }
        if self.writes_models() || self.footprints.iter().any(has_pad_thermal) {
            return SNXFPT_FORMAT_V1_4;
        }
        let needs_1_3 = |fp: &Footprint| {
            !fp.generated.is_default()
                || fp.sketch.as_ref().is_some_and(|s| s.has_numbering_sweep())
        };
        if self.footprints.iter().any(needs_1_3) {
            return SNXFPT_FORMAT_V1_3;
        }
        let links = self
            .footprints
            .iter()
            .filter_map(|fp| fp.sketch.as_ref())
            .any(|sketch| sketch.needs_format_1_2());
        if links {
            SNXFPT_FORMAT_SKETCH_LINKS
        } else {
            SNXFPT_FORMAT_V1_1
        }
    }

    /// Whether the file holds content only [`SNXFPT_FORMAT_V1_13`] carries.
    /// The one rule for every 1.13 trigger: a Pin 1 marker that names its
    /// pad. A file without one keeps its lower token, byte for byte.
    fn needs_1_13(&self) -> bool {
        (self.footprints.iter()).any(|fp| fp.generated.pin_one_pad.is_some())
    }

    /// Whether the file holds content only [`SNXFPT_FORMAT_V1_12`] carries.
    /// The one rule for every 1.12 trigger: a pattern numbered
    /// counter-clockwise from pin 1. A file without one keeps its lower
    /// token, byte for byte.
    fn needs_1_12(&self) -> bool {
        self.footprints
            .iter()
            .filter_map(|fp| fp.sketch.as_ref())
            .any(|sketch| sketch.has_counter_clockwise_sweep())
    }

    /// Whether the file holds content only [`SNXFPT_FORMAT_V1_10`] carries.
    /// The one rule for every 1.10 trigger: a stored grid list that differs
    /// from the defaults (`FootprintFile::has_custom_grids`, #3284). A file
    /// without one keeps its lower token, byte for byte.
    fn needs_1_10(&self) -> bool {
        self.has_custom_grids()
    }

    /// Whether the file holds content only [`SNXFPT_FORMAT_V1_9`] carries.
    /// The one rule for every 1.9 trigger, all in
    /// `SketchData::has_1_9_content`: a Close up pattern (#3257), and
    /// #3255's pad names. A file without any keeps its lower token, byte for
    /// byte.
    fn needs_1_9(&self) -> bool {
        self.footprints
            .iter()
            .filter_map(|fp| fp.sketch.as_ref())
            .any(|sketch| sketch.has_1_9_content())
    }

    /// Whether the file holds content only [`SNXFPT_FORMAT_V1_8`] carries.
    /// One rule for every 1.8 trigger: a footprint sketch with a suppressed
    /// constraint (#2687). A file without one keeps its lower token, byte
    /// for byte.
    fn needs_1_8(&self) -> bool {
        self.footprints
            .iter()
            .filter_map(|fp| fp.sketch.as_ref())
            .any(|sketch| sketch.has_suppressed_constraint())
    }

    /// Whether the file holds content only [`SNXFPT_FORMAT_V1_7`] carries.
    /// One rule for every 1.7 trigger: a footprint with graphics on other
    /// board layers (`layer_graphics`, #3133). A file without any keeps its
    /// lower token, byte for byte.
    fn needs_1_7(&self) -> bool {
        self.footprints
            .iter()
            .any(|fp| !fp.layer_graphics.is_empty())
    }

    /// Whether the file holds content only [`SNXFPT_FORMAT_V1_5`] carries. One rule
    /// for every 1.5 trigger: a footprint sketch whose linear pattern has a
    /// suppression list (#2688), or a sketch pour with corners other than
    /// Sharp (#2598). A file without any keeps its lower token, byte for
    /// byte.
    fn needs_1_5(&self) -> bool {
        self.footprints
            .iter()
            .filter_map(|fp| fp.sketch.as_ref())
            .any(|sketch| sketch.has_linear_suppression() || sketch.has_pour_corners())
    }
}

/// Whether a pad or a sketch pad of `fp` sets its own thermal relief values.
fn has_pad_thermal(fp: &Footprint) -> bool {
    let mut sketch_pads = fp
        .sketch
        .iter()
        .flat_map(|sketch| sketch.entities.iter())
        .filter_map(|entity| entity.pad.as_ref());
    fp.pads.iter().any(|pad| !pad.thermal.is_rule())
        || sketch_pads.any(|attr| !attr.stack.thermal.is_rule())
}
