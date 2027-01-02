//! The `.snxsch` format tokens and the rule that picks the one a save writes
//! (`docs/FORMAT_VERSIONS.md`).

use crate::format_version::{FormatVersion, MissingToken, NewerMinor};
use crate::schematic::{NoteFrame, SchDirective, SchDrawing, SchematicSheet};

/// The `.snxsch` token a sheet without No-ERC rule lists writes; the policy
/// is [`SNXSCH_VERSION`] (`docs/FORMAT_VERSIONS.md`). 1.1 (#2209):
/// `lib_symbols` is keyed by body ref (`<lib_id>#<hash>`) and a symbol names
/// its body in `body_ref`. A 1.0 build reads that table by `lib_id` and would
/// show parts without pins, so 1.0 builds open 1.1 files read-only
/// (`is_newer_minor`) instead.
pub const SNXSCH_FORMAT_V1: &str = "snxsch/1.1";

/// Written instead of [`SNXSCH_FORMAT_V1`] when a No-ERC directive names the
/// rules it silences (#1699). A 1.1 build would drop the list on its next
/// save and the marker would silence every rule, so it opens 1.2 read-only.
/// A sheet without lists stays 1.1, byte for byte.
pub const SNXSCH_FORMAT_NO_ERC_RULES: &str = "snxsch/1.2";

/// Written when the sheet holds Schematic Refinement content: a harness
/// object, a union, a Bezier, dimension or table drawing, a Net Parameters
/// directive, or a Blanket or Differential Pair directive using a field
/// added with them. A 1.2 build would drop it on its next save, so it opens
/// 1.3 read-only. Format: `docs/architecture/snxsch-refinement-objects.md`.
pub const SNXSCH_FORMAT_REFINEMENT: &str = "snxsch/1.3";

/// Written when a bus stores its own width or colour (#2813). A 1.3 build
/// drops unknown keys of a typed bus row on save, so it opens 1.4 read-only.
pub const SNXSCH_FORMAT_BUS_STYLE: &str = "snxsch/1.4";

/// Written when the sheet holds an ellipse, elliptical arc or round
/// rectangle drawing (#1267). A 1.4 build sees a newer minor, but its
/// drawing list has no `curve` kind, so it refuses to open the sheet at all
/// (`unknown variant`); nothing is read or overwritten (#3251).
pub const SNXSCH_FORMAT_CURVES: &str = "snxsch/1.5";

/// Written by a sheet of a project (#2212, DECISIONS 2026-11-27): its
/// library symbol bodies live in the project's table and the sheet names
/// them by ref only (`body_table` in the manifest names the `.snxprj`). A
/// build that reads up to 1.5 would find no bodies and draw every part
/// without pins, so it opens 1.6 read-only (a build that reads up to 1.4
/// refuses one holding a curve drawing; a build that reads 1.7 but not 1.6
/// refuses it by name). A standalone sheet keeps embedding its bodies and
/// writes 1.1-1.5 or 1.7 as before. 1.5 is curve
/// drawings ([`SNXSCH_FORMAT_CURVES`], #1267); this constant is the only
/// place the number 1.6 is set. Format: `docs/architecture/snxprj-format.md`.
pub const SNXSCH_FORMAT_PROJECT_BODIES: &str = "snxsch/1.6";

/// Written when a placed symbol's library body has a shape its author left
/// unfilled on purpose (the Symbol Editor's No fill, #2511). A build before
/// it would give that shape the default body fill, so it opens 1.7
/// read-only. A fill colour (#2512) needs no token: an older build reads the
/// shape as filled and draws the theme fill. Numbered after the 1.5 and 1.6
/// of other changes (DECISIONS 2026-11-27).
pub const SNXSCH_FORMAT_EXPLICIT_NO_FILL: &str = "snxsch/1.7";

/// Written when a Net Blanket asks for a board pour (#2664), refs-only or
/// embedding: a build that reads up to 1.7 would drop the pour setting on
/// save, so it opens 1.8 read-only. A refs-only 1.8 sheet names its body
/// holder as a 1.6 sheet does. A sheet without one keeps its token, byte for
/// byte.
pub const SNXSCH_FORMAT_BLANKET_POURS: &str = "snxsch/1.8";

/// Written while an embedded library body has a pin with a second inside-edge
/// mark (`inside_mark`: a Schmitt loop beside a clock or a bubble, or an
/// analog, digital, shift, pi, sigma, open-collector, open-emitter or Hi-Z
/// glyph; #3229). A build that reads up to 1.8 ignores the key, draws the
/// pin without the mark and would drop it on save, so it opens 1.9
/// read-only. A refs-only sheet holds no body: its project says it in
/// `snxprj/1.5`.
pub const SNXSCH_FORMAT_PIN_INSIDE_MARKS: &str = "snxsch/1.9";

/// Written while a Net Parameters, Differential Pair or Net Blanket directive
/// has a Display other than Box (`display`, #3397), refs-only or embedding: a
/// build that reads up to 1.9 would drop the style on save, so it opens 1.10
/// read-only. A refs-only 1.10 sheet names its body holder as a 1.6 sheet
/// does. A sheet whose directives are all Box keeps its token, byte for byte.
pub const SNXSCH_FORMAT_DIRECTIVE_DISPLAY: &str = "snxsch/1.10";

/// Written while any net of the sheet has a name/value parameter
/// (`[extras.sheet.net_parameters]`, #3482), refs-only or embedding, whatever
/// else the sheet holds (1.11 is 1.10 plus net parameters). A build that
/// reads up to 1.10 keeps the key as unknown but would not show or edit it,
/// so it opens 1.11 read-only. A sheet with no net parameter keeps its
/// token, byte for byte.
pub const SNXSCH_FORMAT_NET_PARAMETERS: &str = "snxsch/1.11";

/// Written while the sheet holds a timing diagram
/// (`[[extras.sheet.timing_diagrams]]`, #3522) and no device sheet link,
/// refs-only or embedding, whatever else the sheet holds (1.12 is 1.11 plus
/// timing diagrams). A build that reads up to 1.11 keeps the rows as an
/// unknown key but would not show or edit them, so it opens 1.12 read-only. A
/// sheet without one keeps its token, byte for byte. Format:
/// `docs/architecture/snxsch-timing-diagram.md`.
pub const SNXSCH_FORMAT_TIMING_DIAGRAMS: &str = "snxsch/1.12";

/// Written while a sheet symbol links its child sheet to a library device
/// schematic (`library_sheet` in `[extras.sheet] child_sheets`, #3511),
/// refs-only or embedding, whatever else the sheet holds (1.13 is 1.12 plus
/// device sheet links, so a sheet with both writes 1.13). A build that reads
/// up to 1.12 drops the unknown key of its typed sheet symbol on save, so it
/// opens 1.13 read-only. A sheet without a link keeps its token, byte for
/// byte.
pub const SNXSCH_FORMAT_DEVICE_SHEETS: &str = "snxsch/1.13";

/// Written while a part carries a parameter text (`field_texts` in
/// `[extras.symbols.<uuid>]`, #4070), refs-only or embedding, whatever else
/// the sheet holds (1.14 is 1.13 plus parameter texts). A build that reads up
/// to 1.13 keeps the key as unknown but would not draw or move the texts, so
/// it opens 1.14 read-only. A sheet without one keeps its token, byte for
/// byte.
pub const SNXSCH_FORMAT_FIELD_TEXTS: &str = "snxsch/1.14";

/// Written while a Net Parameters directive or a Differential Pair has a
/// colour of its own, or a Net Parameters flag points other than up
/// (`color`, `direction`, #4358), refs-only or embedding, whatever else the
/// sheet holds (1.15 is 1.14 plus the flag look). A build that reads up to
/// 1.14 would drop the keys on save, so it opens 1.15 read-only. A sheet
/// without them keeps its token, byte for byte.
pub const SNXSCH_FORMAT_DIRECTIVE_LOOK: &str = "snxsch/1.15";

/// Written while an embedded library body holds a picture (`Graphic::Image`,
/// #4367), whatever else the sheet holds (1.16 is 1.15 plus symbol pictures).
/// A build that reads up to 1.15 sees a newer minor, but its body graphics
/// have no `image` type, so it refuses to open the sheet at all; nothing is
/// read or overwritten (as with 1.5 curves, #3251). A refs-only sheet
/// holds no body: its project says it in `snxprj/1.9`. A sheet without one
/// keeps its token, byte for byte.
pub const SNXSCH_FORMAT_SYMBOL_IMAGES: &str = "snxsch/1.16";

/// Written while a text note has a colour of its own (`fill`, `border_color`,
/// `text_color`) or a non-blank author (`author`, #4368), refs-only or embedding,
/// whatever else the sheet holds (1.17 is 1.16 plus note colours and
/// author). A build that reads up to 1.16 drops the keys of a typed note on
/// save, so it opens 1.17 read-only. A sheet whose notes set none keeps its
/// token, byte for byte.
pub const SNXSCH_FORMAT_NOTE_STYLE: &str = "snxsch/1.17";

/// Written while a designator, value, parameter text, net label or text note
/// is bold or italic (`ref_style` / `val_style` in `[extras.symbols.<uuid>]`,
/// `note_styles` in `[extras.sheet]`, the label `text_style` column, #4394),
/// refs-only or embedding, whatever else the sheet holds (1.18 is 1.17 plus
/// text styles). A build that reads up to 1.17 keeps the keys and the column
/// as unknown but would draw the texts plain, so it opens 1.18 read-only. A
/// sheet whose texts are all plain keeps its token, byte for byte. The final
/// number is set when the change lands.
pub const SNXSCH_FORMAT_TEXT_STYLE: &str = "snxsch/1.18";

/// Written while a sheet symbol's name, its file name or a sheet entry has a
/// font set (`sheet_name_fonts`, `sheet_file_fonts`, `sheet_entry_fonts` in
/// `[extras.sheet]`, #4400), refs-only or embedding, whatever else the sheet
/// holds (1.19 is 1.18 plus those fonts). A build that reads up to 1.18 keeps
/// the tables as unknown but would draw the texts without them, so it opens
/// 1.19 read-only. A sheet with none keeps its token, byte for byte. The
/// final number is set at merge.
pub const SNXSCH_FORMAT_SHEET_FONTS: &str = "snxsch/1.19";

/// Written while a symbol body the sheet draws with has a text with its own
/// font family (`font_family` of a `lib_symbols` text graphic, #4401), by an
/// embedding save, whatever else the sheet holds (1.20 is 1.19 plus
/// that family). A build that reads up to 1.19 keeps no unknown key in a
/// body and would drop the family on save, so it opens 1.20 read-only. A
/// sheet with none keeps its token, byte for byte. The final number is set
/// at merge.
pub const SNXSCH_FORMAT_BODY_TEXT_FAMILY: &str = "snxsch/1.20";

/// Written while a rich note has the sticky frame (`frame = "sticky"`), an
/// image has a border width or colour of its own (`border_width_mm`,
/// `border_color`) or a Net Blanket has a colour, a fill or a line style
/// (`color`, `fill`, `line_style`, #4423), refs-only or embedding, whatever
/// else the sheet holds (1.21 is 1.20 plus those looks). A build that reads
/// up to 1.20 drops the blanket keys on save and draws the note without its
/// frame, so it opens 1.21 read-only. A sheet that sets none keeps its
/// token, byte for byte. 1.21, the next free number after #4394, #4400 and
/// #4401 took 1.18 to 1.20; code and tests name the token only through
/// this constant.
pub const SNXSCH_FORMAT_SCH_LOOKS: &str = "snxsch/1.21";

/// Written while an embedded library body has a pin that lists several pads
/// (`number` like `1,10`, #4424), whatever else the sheet holds (1.22 is 1.21
/// plus pad lists). A build that reads up to 1.21 would read the list as one
/// pad that no footprint has and leave every listed pad off the net, so it
/// opens 1.22 read-only. A refs-only sheet holds no body: its project says it
/// in `snxprj/1.11`. A sheet without one keeps its token, byte for byte.
/// 1.22, the next free number after #4423 took 1.21.
pub const SNXSCH_FORMAT_PIN_PAD_LISTS: &str = "snxsch/1.22";

/// `.snxsch` version policy: a newer minor opens read-only. A save writes the
/// lowest token its content needs ([`snxsch_token`]).
pub const SNXSCH_VERSION: FormatVersion = FormatVersion {
    current: SNXSCH_FORMAT_PIN_PAD_LISTS,
    readable: &[
        "snxsch/1",
        SNXSCH_FORMAT_V1,
        SNXSCH_FORMAT_NO_ERC_RULES,
        SNXSCH_FORMAT_REFINEMENT,
        SNXSCH_FORMAT_BUS_STYLE,
        SNXSCH_FORMAT_CURVES,
        SNXSCH_FORMAT_PROJECT_BODIES,
        SNXSCH_FORMAT_EXPLICIT_NO_FILL,
        SNXSCH_FORMAT_BLANKET_POURS,
        SNXSCH_FORMAT_PIN_INSIDE_MARKS,
        SNXSCH_FORMAT_DIRECTIVE_DISPLAY,
        SNXSCH_FORMAT_NET_PARAMETERS,
        SNXSCH_FORMAT_TIMING_DIAGRAMS,
        SNXSCH_FORMAT_DEVICE_SHEETS,
        SNXSCH_FORMAT_FIELD_TEXTS,
        SNXSCH_FORMAT_DIRECTIVE_LOOK,
        SNXSCH_FORMAT_SYMBOL_IMAGES,
        SNXSCH_FORMAT_NOTE_STYLE,
        SNXSCH_FORMAT_TEXT_STYLE,
        SNXSCH_FORMAT_SHEET_FONTS,
        SNXSCH_FORMAT_BODY_TEXT_FAMILY,
        SNXSCH_FORMAT_SCH_LOOKS,
        SNXSCH_FORMAT_PIN_PAD_LISTS,
    ],
    newer_minor: NewerMinor::ReadOnly,
    missing: MissingToken::Refused,
};

/// Whether a directive of `sheet` has a Display other than Box (#3397).
fn has_directive_display(sheet: &SchematicSheet) -> bool {
    sheet
        .directives
        .iter()
        .any(SchDirective::needs_display_format)
}

/// Whether `sheet` holds a Net Blanket asking for a board pour (#2664).
fn has_blanket_pours(sheet: &SchematicSheet) -> bool {
    sheet
        .directives
        .iter()
        .any(SchDirective::needs_board_pour_format)
}

/// Whether an embedded library body has a pin with a second inside-edge mark
/// (#3229).
fn has_pin_inside_marks(sheet: &SchematicSheet) -> bool {
    sheet
        .lib_symbols
        .values()
        .any(crate::schematic::LibSymbol::has_pin_inside_marks)
}

/// Whether any net of `sheet` has a parameter (#3482). A list is never kept
/// empty, but an empty one is not content.
fn has_net_parameters(sheet: &SchematicSheet) -> bool {
    sheet.net_parameters.values().any(|rows| !rows.is_empty())
}

/// Whether a sheet symbol of `sheet` links a library device schematic
/// (#3511).
fn has_device_sheets(sheet: &SchematicSheet) -> bool {
    sheet
        .child_sheets
        .iter()
        .any(|child| child.library_sheet.is_some())
}

/// Whether `sheet` holds a timing diagram (#3522).
fn has_timing_diagrams(sheet: &SchematicSheet) -> bool {
    sheet.drawings.iter().any(SchDrawing::needs_timing_format)
}

/// Whether a part of `sheet` carries a parameter text (#4070).
fn has_field_texts(sheet: &SchematicSheet) -> bool {
    sheet.symbols.iter().any(|s| !s.field_texts.is_empty())
}

/// Whether a directive of `sheet` has a flag look of its own (#4358).
fn has_directive_look(sheet: &SchematicSheet) -> bool {
    sheet.directives.iter().any(SchDirective::needs_look_format)
}

/// Whether an embedded library body holds a picture (#4367).
fn has_symbol_images(sheet: &SchematicSheet) -> bool {
    sheet
        .lib_symbols
        .values()
        .any(crate::schematic::LibSymbol::has_images)
}

/// Whether an embedded library body has a pin that lists several pads
/// (#4424).
fn has_pin_pad_lists(sheet: &SchematicSheet) -> bool {
    sheet
        .lib_symbols
        .values()
        .any(crate::schematic::LibSymbol::has_pin_pad_lists)
}

/// Whether a text note of `sheet` has a colour or an author of its own
/// (#4368).
fn has_note_style(sheet: &SchematicSheet) -> bool {
    sheet
        .text_notes
        .iter()
        .any(crate::schematic::TextNote::has_own_style)
}

/// Whether a text of `sheet` is bold or italic (#4394): a part's
/// designator, value or parameter text, a net label or a text note.
fn has_text_style(sheet: &SchematicSheet) -> bool {
    let part = |s: &crate::schematic::Symbol| {
        (s.ref_text.iter())
            .chain(s.val_text.iter())
            .chain(s.field_texts.iter().map(|field| &field.text))
            .any(|text| !text.style.is_plain())
    };
    sheet.symbols.iter().any(part)
        || sheet.labels.iter().any(|label| !label.style.is_plain())
        || sheet.text_notes.iter().any(|note| !note.style.is_plain())
}

/// Whether a sheet symbol text of `sheet` has a font set (#4400).
fn has_sheet_fonts(sheet: &SchematicSheet) -> bool {
    sheet.child_sheets.iter().any(|child| {
        !child.name_font.is_default()
            || !child.filename_font.is_default()
            || child.pins.iter().any(|pin| !pin.font.is_default())
    })
}

/// Whether a symbol body of `sheet` has a text with its own font family
/// (#4401).
fn has_body_text_family(sheet: &SchematicSheet) -> bool {
    sheet
        .lib_symbols
        .values()
        .any(crate::schematic::LibSymbol::has_text_family)
}

/// Whether a note, an image or a Net Blanket of `sheet` has a look that
/// needs [`SNXSCH_FORMAT_SCH_LOOKS`] (#4423).
fn has_sch_looks(sheet: &SchematicSheet) -> bool {
    let sticky = (sheet.text_notes.iter()).any(|n| n.rich.frame == NoteFrame::Sticky);
    let image = sheet.drawings.iter().any(|d| match d {
        SchDrawing::Image(image) => image.has_own_border_look(),
        _ => false,
    });
    let blanket = (sheet.directives.iter()).any(SchDirective::needs_blanket_look_format);
    sticky || image || blanket
}

/// The token a save of `sheet` writes: an embedding save whose body has a pin
/// that lists several pads writes [`SNXSCH_FORMAT_PIN_PAD_LISTS`]; else
/// [`SNXSCH_FORMAT_SCH_LOOKS`] while a
/// note, an image or a Net Blanket has a look of #4423; else an embedding
/// save holding a symbol body text with a family writes
/// [`SNXSCH_FORMAT_BODY_TEXT_FAMILY`] (a refs-only save carries no body: its
/// table's `snxprj` token covers it), else [`SNXSCH_FORMAT_SHEET_FONTS`]
/// while a sheet symbol text has a font, else [`SNXSCH_FORMAT_TEXT_STYLE`]
/// while a text is bold or italic, else [`SNXSCH_FORMAT_NOTE_STYLE`] while a
/// text note has a colour or an author; else an embedding save holding a
/// symbol picture writes [`SNXSCH_FORMAT_SYMBOL_IMAGES`]; else
/// [`SNXSCH_FORMAT_DIRECTIVE_LOOK`] while a directive has a flag look of its
/// own, else [`SNXSCH_FORMAT_FIELD_TEXTS`] while a part carries a parameter
/// text, else [`SNXSCH_FORMAT_DEVICE_SHEETS`] while a sheet symbol links a
/// device schematic, else
/// [`SNXSCH_FORMAT_TIMING_DIAGRAMS`] while it holds a timing diagram, else
/// [`SNXSCH_FORMAT_NET_PARAMETERS`] while a net has a parameter; else a
/// refs-only save (its bodies leave the file) writes
/// [`SNXSCH_FORMAT_DIRECTIVE_DISPLAY`] when a directive has a Display other
/// than Box, else [`SNXSCH_FORMAT_BLANKET_POURS`] when a Net Blanket asks for
/// a board pour, else [`SNXSCH_FORMAT_PROJECT_BODIES`]; an embedding save
/// writes [`snxsch_token`].
pub(super) fn snxsch_token_for(sheet: &SchematicSheet, refs_only: bool) -> &'static str {
    if !refs_only && has_pin_pad_lists(sheet) {
        SNXSCH_FORMAT_PIN_PAD_LISTS
    } else if has_sch_looks(sheet) {
        SNXSCH_FORMAT_SCH_LOOKS
    } else if !refs_only && has_body_text_family(sheet) {
        SNXSCH_FORMAT_BODY_TEXT_FAMILY
    } else if has_sheet_fonts(sheet) {
        SNXSCH_FORMAT_SHEET_FONTS
    } else if has_text_style(sheet) {
        SNXSCH_FORMAT_TEXT_STYLE
    } else if has_note_style(sheet) {
        SNXSCH_FORMAT_NOTE_STYLE
    } else if !refs_only && has_symbol_images(sheet) {
        SNXSCH_FORMAT_SYMBOL_IMAGES
    } else if has_directive_look(sheet) {
        SNXSCH_FORMAT_DIRECTIVE_LOOK
    } else if has_field_texts(sheet) {
        SNXSCH_FORMAT_FIELD_TEXTS
    } else if has_device_sheets(sheet) {
        SNXSCH_FORMAT_DEVICE_SHEETS
    } else if has_timing_diagrams(sheet) {
        SNXSCH_FORMAT_TIMING_DIAGRAMS
    } else if has_net_parameters(sheet) {
        SNXSCH_FORMAT_NET_PARAMETERS
    } else if !refs_only {
        snxsch_token(sheet)
    } else if has_directive_display(sheet) {
        SNXSCH_FORMAT_DIRECTIVE_DISPLAY
    } else if has_blanket_pours(sheet) {
        SNXSCH_FORMAT_BLANKET_POURS
    } else {
        SNXSCH_FORMAT_PROJECT_BODIES
    }
}

/// The token an embedding save of `sheet` writes:
/// [`SNXSCH_FORMAT_PIN_PAD_LISTS`] when an embedded body has a pin that lists
/// several pads, else
/// [`SNXSCH_FORMAT_SCH_LOOKS`] when a note, an image or a Net Blanket has a
/// look of #4423, else
/// [`SNXSCH_FORMAT_BODY_TEXT_FAMILY`] when a symbol body text has a family,
/// else [`SNXSCH_FORMAT_SHEET_FONTS`] when a sheet symbol text has a font, else
/// [`SNXSCH_FORMAT_TEXT_STYLE`] when a text is bold or italic, else
/// [`SNXSCH_FORMAT_NOTE_STYLE`] when a text note has a colour or an author,
/// else [`SNXSCH_FORMAT_SYMBOL_IMAGES`] when an embedded body holds a picture,
/// else [`SNXSCH_FORMAT_DIRECTIVE_LOOK`] when a directive has a flag look of
/// its own, else
/// [`SNXSCH_FORMAT_FIELD_TEXTS`] when a part carries a parameter text, else
/// [`SNXSCH_FORMAT_DEVICE_SHEETS`] when a sheet symbol links a device
/// schematic, else
/// [`SNXSCH_FORMAT_TIMING_DIAGRAMS`] when it holds a timing diagram, else
/// [`SNXSCH_FORMAT_NET_PARAMETERS`] when a net has a parameter, else
/// [`SNXSCH_FORMAT_DIRECTIVE_DISPLAY`] when a directive has a Display other
/// than Box, else
/// [`SNXSCH_FORMAT_PIN_INSIDE_MARKS`] when an embedded body has a pin with a
/// second inside-edge mark, else [`SNXSCH_FORMAT_BLANKET_POURS`] when a Net
/// Blanket asks for a board pour,
/// else [`SNXSCH_FORMAT_EXPLICIT_NO_FILL`] when an embedded library body has an
/// explicit No fill, else [`SNXSCH_FORMAT_CURVES`] with a curve drawing, else
/// [`SNXSCH_FORMAT_BUS_STYLE`] when a bus has its own style, else
/// [`SNXSCH_FORMAT_REFINEMENT`] with Schematic Refinement content, else
/// [`SNXSCH_FORMAT_NO_ERC_RULES`] when a No-ERC directive names rules, else
/// [`SNXSCH_FORMAT_V1`]. From content, not the token the file loaded with, so
/// a sheet whose last such object is removed goes back to the lower token. A
/// refs-only save carries no body, so no explicit No fill either.
pub fn snxsch_token(sheet: &SchematicSheet) -> &'static str {
    if has_pin_pad_lists(sheet) {
        SNXSCH_FORMAT_PIN_PAD_LISTS
    } else if has_sch_looks(sheet) {
        SNXSCH_FORMAT_SCH_LOOKS
    } else if has_body_text_family(sheet) {
        SNXSCH_FORMAT_BODY_TEXT_FAMILY
    } else if has_sheet_fonts(sheet) {
        SNXSCH_FORMAT_SHEET_FONTS
    } else if has_text_style(sheet) {
        SNXSCH_FORMAT_TEXT_STYLE
    } else if has_note_style(sheet) {
        SNXSCH_FORMAT_NOTE_STYLE
    } else if has_symbol_images(sheet) {
        SNXSCH_FORMAT_SYMBOL_IMAGES
    } else if has_directive_look(sheet) {
        SNXSCH_FORMAT_DIRECTIVE_LOOK
    } else if has_field_texts(sheet) {
        SNXSCH_FORMAT_FIELD_TEXTS
    } else if has_device_sheets(sheet) {
        SNXSCH_FORMAT_DEVICE_SHEETS
    } else if has_timing_diagrams(sheet) {
        SNXSCH_FORMAT_TIMING_DIAGRAMS
    } else if has_net_parameters(sheet) {
        SNXSCH_FORMAT_NET_PARAMETERS
    } else if has_directive_display(sheet) {
        SNXSCH_FORMAT_DIRECTIVE_DISPLAY
    } else if has_pin_inside_marks(sheet) {
        SNXSCH_FORMAT_PIN_INSIDE_MARKS
    } else if has_blanket_pours(sheet) {
        SNXSCH_FORMAT_BLANKET_POURS
    } else if has_explicit_no_fill(sheet) {
        SNXSCH_FORMAT_EXPLICIT_NO_FILL
    } else if sheet.drawings.iter().any(SchDrawing::needs_curve_format) {
        SNXSCH_FORMAT_CURVES
    } else if sheet.buses.iter().any(crate::schematic::Bus::has_own_style) {
        SNXSCH_FORMAT_BUS_STYLE
    } else if needs_refinement(sheet) {
        SNXSCH_FORMAT_REFINEMENT
    } else if sheet
        .no_erc_directives
        .iter()
        .any(|directive| !directive.rules.is_empty())
    {
        SNXSCH_FORMAT_NO_ERC_RULES
    } else {
        SNXSCH_FORMAT_V1
    }
}

/// Whether the save writes Schematic Refinement content. An entry type whose
/// sheet pin is gone is not written, so it does not count.
fn needs_refinement(sheet: &SchematicSheet) -> bool {
    !sheet.harness.connectors.is_empty()
        || !sheet.harness.wires.is_empty()
        || !super::refinement_extras::entry_types_for_write(sheet).is_empty()
        || !sheet.unions.is_empty()
        || sheet.drawings.iter().any(SchDrawing::needs_format_1_3)
        || sheet.directives.iter().any(SchDirective::needs_format_1_3)
}

/// Whether an embedded library body has a shape marked No fill (#2511).
fn has_explicit_no_fill(sheet: &SchematicSheet) -> bool {
    sheet
        .lib_symbols
        .values()
        .flat_map(|lib| &lib.graphics)
        .any(crate::schematic::LibGraphic::is_explicitly_unfilled)
}
