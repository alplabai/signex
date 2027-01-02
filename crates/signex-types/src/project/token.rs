//! The `.snxprj` format tokens and the rule that picks the token a save
//! writes. Policy: `docs/FORMAT_VERSIONS.md`.

use super::ProjectData;
use crate::format_version::{FormatVersion, FormatVersionError, MissingToken, NewerMinor};

/// The `.snxprj` token of a project without variant settings. A file
/// without a token predates it and reads as this.
pub const SNXPRJ_FORMAT_V1: &str = "snxprj/1";

/// Written instead of [`SNXPRJ_FORMAT_V1`] when the project has variant
/// settings (`variant_settings`, mockup row 32), DECISIONS 2026-11-25: a
/// build that knows only `snxprj/1` would keep the section but not follow
/// a variant rename or removal, so it opens 1.1 read-only (builds before
/// this policy refuse it on load). A project without them stays
/// `snxprj/1`, byte for byte.
pub const SNXPRJ_FORMAT_V1_1: &str = "snxprj/1.1";

/// Written when a requirement carries a `waiver` (#3066): a build that
/// knows only 1.1 reads such an entry as unreadable and reports it not
/// checked, so it opens 1.2 read-only. A project without one keeps its
/// lower token, byte for byte.
pub const SNXPRJ_FORMAT_V1_2: &str = "snxprj/1.2";

/// Written when the project holds library symbol bodies (`lib_symbols`,
/// #2212, DECISIONS 2026-11-27): its `snxsch/1.6` sheets draw with them. A
/// build that reads up to 1.2 would keep the key but never add a body a
/// sheet needs, so it opens 1.3 read-only. A project without bodies stays
/// as it was, byte for byte. 1.2 is the requirement waivers' token
/// ([`SNXPRJ_FORMAT_V1_2`], #3066); this constant is the only place the
/// number is set.
pub const SNXPRJ_FORMAT_LIB_SYMBOLS: &str = "snxprj/1.3";

/// Written when a body of the project's table has a shape with an explicit
/// No fill (#2511; Caner, 2026-11-29). A library graphic keeps no unknown
/// keys, so a build that reads up to 1.3 would read the shape as filled and
/// drop its `authored_fill` on save; it opens 1.4 read-only instead. A table
/// without one keeps 1.3, byte for byte.
pub const SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL: &str = "snxprj/1.4";

/// Written when a body of the project's table has a pin with a second
/// inside-edge mark (`inside_mark`, #3229). A library pin keeps no unknown
/// keys, so a build that reads up to 1.4 would drop the mark on save; it
/// opens 1.5 read-only instead. A table without one keeps its token, byte
/// for byte.
pub const SNXPRJ_FORMAT_PIN_INSIDE_MARKS: &str = "snxprj/1.5";

/// Written when the project numbers by sheet prefix or stores a sheet
/// prefix (`annotation.numbering = "sheet_prefix"`, `sheet_prefixes`,
/// #3458; Caner, 2026-12-02). A build that reads up to 1.5 reads the scheme
/// as unknown and would replace the whole annotation section, prefixes
/// included, on its next annotation edit; it opens 1.6 read-only instead.
/// A project without either keeps its lower token, byte for byte.
pub const SNXPRJ_FORMAT_SHEET_PREFIXES: &str = "snxprj/1.6";

/// Written when the project holds a To-Do list (`tasks`, #3505; Caner,
/// 2026-12-03), readable or not. A build that reads up to 1.6 would keep
/// the key in its unknown-key bag but never show, follow or edit a task;
/// it opens 1.7 read-only instead, so no task is dropped or left stale. A
/// project without tasks keeps its lower token, byte for byte.
pub const SNXPRJ_FORMAT_TASKS: &str = "snxprj/1.7";

/// Written when a BOM line keeps a pick rule, a fixed cell or a variant
/// override (`pick`, `fixed` and `variants` on a `bom_alternates` line,
/// #2793). A build that reads up to 1.7 keeps these keys in the line's
/// unknown-key bag but never follows them, and the line would be bought by
/// the default rule; it opens 1.8 read-only instead. BOM Studio's overages
/// and Build quantity (a line's `overage`, the top-level `bom_overage` and
/// `bom_build_quantity`, #3715) write it too, so a build that would price
/// with other numbers only reads them. A project without any keeps its
/// lower token, byte for byte.
pub const SNXPRJ_FORMAT_BOM_PICKS: &str = "snxprj/1.8";

/// Written when a body of the project's table holds a picture
/// (`Graphic::Image`, #4367), whatever else the project holds (1.9 is 1.8
/// plus symbol pictures). A build that reads up to 1.8 cannot read such a
/// body and would not keep it on save; it opens 1.9 read-only instead. A
/// project without one keeps its lower token, byte for byte.
pub const SNXPRJ_FORMAT_SYMBOL_IMAGES: &str = "snxprj/1.9";

/// Written when a body of the project's table has a text with its own font
/// family (#4401), whatever else the project holds (1.10 is 1.9 plus that
/// family). A library graphic keeps no unknown keys, so a build that reads
/// up to 1.9 would drop the family on save; it opens 1.10 read-only
/// instead. A table without one keeps its token, byte for byte. The number
/// is set at merge.
pub const SNXPRJ_FORMAT_BODY_TEXT_FAMILY: &str = "snxprj/1.10";

/// Written when a body of the project's table has a pin that lists several
/// pads (`number` like `1,10`, #4424), whatever else the project holds (1.11
/// is 1.10 plus pad lists). A build that reads up to 1.10 would read the
/// list as one pad no footprint has and leave every listed pad off the net;
/// it opens 1.11 read-only instead. A project without one keeps its lower
/// token, byte for byte. 1.11, the next free number after #4401 took 1.10.
pub const SNXPRJ_FORMAT_PIN_PAD_LISTS: &str = "snxprj/1.11";

/// `.snxprj` version policy: a newer minor opens read-only, a newer major
/// is refused, a missing token reads as `snxprj/1`. A save writes the
/// lowest token its content needs ([`snxprj_token`]).
pub const SNXPRJ_VERSION: FormatVersion = FormatVersion {
    current: SNXPRJ_FORMAT_PIN_PAD_LISTS,
    readable: &[
        SNXPRJ_FORMAT_V1,
        SNXPRJ_FORMAT_V1_1,
        SNXPRJ_FORMAT_V1_2,
        SNXPRJ_FORMAT_LIB_SYMBOLS,
        SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL,
        SNXPRJ_FORMAT_PIN_INSIDE_MARKS,
        SNXPRJ_FORMAT_SHEET_PREFIXES,
        SNXPRJ_FORMAT_TASKS,
        SNXPRJ_FORMAT_BOM_PICKS,
        SNXPRJ_FORMAT_SYMBOL_IMAGES,
        SNXPRJ_FORMAT_BODY_TEXT_FAMILY,
        SNXPRJ_FORMAT_PIN_PAD_LISTS,
    ],
    newer_minor: NewerMinor::ReadOnly,
    missing: MissingToken::ReadAs(SNXPRJ_FORMAT_V1),
};

/// The token a save of `data` writes: [`SNXPRJ_FORMAT_PIN_PAD_LISTS`] when a
/// table body has a pin that lists several pads, else
/// [`SNXPRJ_FORMAT_BODY_TEXT_FAMILY`]
/// when a table body has a text with a family, else
/// [`SNXPRJ_FORMAT_SYMBOL_IMAGES`] when a table body holds a picture, else
/// [`SNXPRJ_FORMAT_BOM_PICKS`] when a
/// BOM line keeps a pick rule, a fixed cell or an overage, or the project
/// keeps a BOM overage or Build quantity, else [`SNXPRJ_FORMAT_TASKS`]
/// when the project holds a To-Do list, else [`SNXPRJ_FORMAT_SHEET_PREFIXES`] when
/// the project numbers by sheet prefix or stores one, else
/// [`SNXPRJ_FORMAT_PIN_INSIDE_MARKS`] when
/// a table body has a pin with a second inside-edge mark, else
/// [`SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL`] when a table body has an explicit No
/// fill, else
/// [`SNXPRJ_FORMAT_LIB_SYMBOLS`] when it holds library symbol bodies, else
/// [`SNXPRJ_FORMAT_V1_2`] when a requirement has a waiver, else
/// [`SNXPRJ_FORMAT_V1_1`] when it has variant settings beyond the
/// not-fitted style (#3393: an older build keeps a lone style in its
/// unknown-key bag), else [`SNXPRJ_FORMAT_V1`]. From content, so a project
/// whose table is emptied goes back to the lower token.
pub fn snxprj_token(data: &ProjectData) -> &'static str {
    if data.lib_symbols.has_pin_pad_lists() {
        SNXPRJ_FORMAT_PIN_PAD_LISTS
    } else if data.lib_symbols.has_text_family() {
        SNXPRJ_FORMAT_BODY_TEXT_FAMILY
    } else if data.lib_symbols.has_symbol_images() {
        SNXPRJ_FORMAT_SYMBOL_IMAGES
    } else if data.holds_bom_picks() || data.holds_bom_settings() {
        SNXPRJ_FORMAT_BOM_PICKS
    } else if data.holds_tasks() {
        SNXPRJ_FORMAT_TASKS
    } else if data.holds_sheet_prefix_numbering() {
        SNXPRJ_FORMAT_SHEET_PREFIXES
    } else if data.lib_symbols.has_pin_inside_marks() {
        SNXPRJ_FORMAT_PIN_INSIDE_MARKS
    } else if data.lib_symbols.has_explicit_no_fill() {
        SNXPRJ_FORMAT_LIB_SYMBOLS_NO_FILL
    } else if !data.lib_symbols.is_empty() || data.has_unreadable_lib_symbols() {
        SNXPRJ_FORMAT_LIB_SYMBOLS
    } else if data.requirements.iter().any(|entry| entry.has_waiver()) {
        SNXPRJ_FORMAT_V1_2
    } else if !data.variant_settings.holds_variant_edits() {
        SNXPRJ_FORMAT_V1
    } else {
        SNXPRJ_FORMAT_V1_1
    }
}

/// True when a project read as `token` opens read-only: a newer minor.
pub fn snxprj_opens_read_only(token: &str) -> bool {
    SNXPRJ_VERSION.is_newer_minor(token)
}

impl ProjectData {
    /// Read from a newer minor: it opens for viewing and every save of it
    /// is refused.
    pub fn is_from_newer_minor(&self) -> bool {
        self.unknown.newer_minor_source.is_some()
    }

    /// The fingerprint of the file bytes this copy was read from; `None` for
    /// a project no file was read for.
    pub fn source_hash(&self) -> Option<[u8; 32]> {
        self.unknown.source_hash.as_deref().copied()
    }

    /// [`FormatVersion::refuse_save`] for the token the project was read as.
    pub fn refuse_save(&self) -> Result<(), FormatVersionError> {
        match &self.unknown.newer_minor_source {
            Some(source) => SNXPRJ_VERSION.refuse_save(source),
            None => Ok(()),
        }
    }
}
