//! Schematic sheet operands: placements, wires and buses, the ERC and net
//! directives, sheet symbols, and edits of placed objects.

use super::{Operand, OperandKind, optional, required};

// A placement takes an optional `document`: it then runs on that sheet and
// never on the active tab (#2199); without it, on the sheet the edit targets.

/// Place one object at a point.
pub const AT: &[Operand] = &[
    required("at", OperandKind::Point),
    optional("document", OperandKind::Document),
];
/// Draw from one point to another.
pub const SEGMENT: &[Operand] = &[
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("document", OperandKind::Document),
];
/// A No-ERC directive (#1699): its point and, comma separated, the ERC rule
/// ids it silences there; left out or empty silences every rule.
pub const NO_ERC: &[Operand] = &[
    required("at", OperandKind::Point),
    optional("rules", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// A No-ERC rule list edit (#1699): the directive `id` and the rule ids it
/// silences, comma separated; left out or empty (a required text operand
/// cannot be empty) silences every rule.
pub const EDIT_NO_ERC_RULES: &[Operand] = &[
    required("id", OperandKind::Text),
    optional("rules", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// A Blanket (#2420): its two corners, the net class it gives the nets
/// inside it and the ERC rule ids, comma separated, it does not report there.
pub const BLANKET: &[Operand] = &[
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("class", OperandKind::Text),
    optional("exclude", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// A Blanket edit (#2420): the directive `id` and what to set; an operand
/// left out keeps its value, an empty `class` or `exclude` clears it.
pub const EDIT_BLANKET: &[Operand] = &[
    required("id", OperandKind::Text),
    optional("start", OperandKind::Point),
    optional("end", OperandKind::Point),
    optional("class", OperandKind::Text),
    optional("exclude", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// A Net Parameters directive (#1489): the point on a wire it sits on, the
/// net class and diff-pair class it gives that net, and its routing rules
/// (lengths in mm, `current` in A, information only).
pub const NET_PARAMETERS: &[Operand] = &[
    required("at", OperandKind::Point),
    optional("class", OperandKind::Text),
    optional("diff_pair_class", OperandKind::Text),
    optional("width", OperandKind::Text),
    optional("clearance", OperandKind::Text),
    optional("via_diameter", OperandKind::Text),
    optional("via_hole", OperandKind::Text),
    optional("current", OperandKind::Text),
    optional("color", OperandKind::Color),
    optional("document", OperandKind::Document),
];
/// A Differential Pair directive at a point, with its own flag colour
/// (#4405; left out, the theme's directive colour).
pub const DIFF_PAIR: &[Operand] = &[
    required("at", OperandKind::Point),
    optional("color", OperandKind::Color),
    optional("document", OperandKind::Document),
];
/// A wire run, checked against the sheet before it lands (#2199): `allow_merge`
/// lets it join two differently named nets, `allow_open` leaves an end
/// unconnected, `dry_run` reports without changing anything. `corner` bends
/// the run; left out, the window's draw mode does.
pub const WIRE: &[Operand] = &[
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("corner", OperandKind::Text),
    optional("allow_merge", OperandKind::Bool),
    optional("allow_open", OperandKind::Bool),
    optional("dry_run", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// A junction: `allow_merge` lets it join two differently named nets (#2199).
pub const JUNCTION: &[Operand] = &[
    required("at", OperandKind::Point),
    optional("allow_merge", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// A bus run: as [`WIRE`]; `allow_merge` lets it join two differently named
/// buses.
pub const BUS: &[Operand] = &[
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("corner", OperandKind::Text),
    optional("allow_merge", OperandKind::Bool),
    optional("allow_open", OperandKind::Bool),
    optional("dry_run", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// A wire cut in two (#4418): the wire `id` at a point of it.
pub const SPLIT_WIRE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    required("at", OperandKind::Point),
];
/// A bus entry (#4418): its bus end, and the run from there to its wire end
/// as `size` (width, height); left out, the tool's own size.
pub const BUS_ENTRY: &[Operand] = &[
    required("document", OperandKind::Document),
    required("at", OperandKind::Point),
    optional("size", OperandKind::Point),
];
/// A drawing of `kind` arc, circle, polygon or bezier (#4418). Each kind
/// reads its own operands and refuses another's; `width` in mm and `fill`
/// left out take the project's defaults.
pub const SHEET_DRAWING: &[Operand] = &[
    required("document", OperandKind::Document),
    required("kind", OperandKind::Text),
    optional("start", OperandKind::Point),
    optional("middle", OperandKind::Point),
    optional("end", OperandKind::Point),
    optional("center", OperandKind::Point),
    optional("radius", OperandKind::Length),
    optional("points", OperandKind::Text),
    optional("control_1", OperandKind::Point),
    optional("control_2", OperandKind::Point),
    optional("width", OperandKind::Text),
    optional("fill", OperandKind::Text),
];
/// A harness wire run (#4418). `corner` bends it; left out, 90 degrees with
/// the horizontal leg first, never the window's draw mode.
pub const HARNESS_WIRE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("corner", OperandKind::Text),
];
/// A typed table (#4418): its top-left corner.
pub const SHEET_TABLE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("at", OperandKind::Point),
];
/// A harness connector by the tool's two clicks (#4418), of `harness_type`;
/// left out, of the project's first harness definition.
pub const HARNESS_CONNECTOR: &[Operand] = &[
    required("document", OperandKind::Document),
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    optional("harness_type", OperandKind::Text),
];
/// An entry of the harness connector `connector` (#4418): its `name`, left
/// out the next free one, and the point whose slot it takes, left out after
/// the last entry.
pub const HARNESS_ENTRY: &[Operand] = &[
    required("document", OperandKind::Document),
    required("connector", OperandKind::Text),
    optional("name", OperandKind::Text),
    optional("at", OperandKind::Point),
];
/// A label: its text at a point. `allow_merge` lets it name a net that already
/// has another name (#2199).
pub const LABEL: &[Operand] = &[
    required("at", OperandKind::Point),
    required("text", OperandKind::Text),
    optional("rotation", OperandKind::Angle),
    optional("allow_merge", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// A text note at a point.
pub const TEXT: &[Operand] = &[
    required("at", OperandKind::Point),
    required("text", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// A power port: the net it names and its library symbol.
pub const POWER: &[Operand] = &[
    required("at", OperandKind::Point),
    required("net_name", OperandKind::Text),
    required("lib_id", OperandKind::Text),
    optional("allow_merge", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// A library part (#2199): the row of an open library, where, and which unit;
/// the designator, value, rotation and mirror a click's form would give it.
/// A connection point landing on anything is refused (no `allow_merge`).
pub const PART: &[Operand] = &[
    required("library", OperandKind::Text),
    required("part", OperandKind::Text),
    required("at", OperandKind::Point),
    optional("unit", OperandKind::Text),
    optional("designator", OperandKind::Text),
    optional("value", OperandKind::Text),
    optional("rotation", OperandKind::Angle),
    optional("mirror", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// A sheet symbol between two corners, referring to its child `file` (relative
/// to the sheet, inside the project folder; never written). `allow_merge` lets
/// the nets the file brings in short or rename project nets (#2199).
pub const SHEET_SYMBOL: &[Operand] = &[
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
    required("name", OperandKind::Text),
    required("file", OperandKind::Text),
    optional("allow_merge", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// An entry on the border of the sheet symbol named `sheet`.
pub const SHEET_ENTRY: &[Operand] = &[
    required("sheet", OperandKind::Text),
    required("at", OperandKind::Point),
    required("name", OperandKind::Text),
    optional("direction", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// The entries of the sheet symbol named `sheet` matched to its child file.
pub const SYNC_SHEET: &[Operand] = &[
    required("sheet", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// A sheet symbol for the sheet file `path` with an entry for every port
/// (#1276): its top-left corner at `at`, else under the sheet's content.
pub const SHEET_SYMBOL_FROM_SHEET: &[Operand] = &[
    required("path", OperandKind::Path),
    optional("at", OperandKind::Point),
    optional("allow_merge", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// The sync of the sheet symbol `symbol` (an id or a name) and its sheet,
/// `direction` `to_symbol` or `to_sheet` (#1276).
pub const SYNC_SHEET_ENTRIES: &[Operand] = &[
    required("symbol", OperandKind::Text),
    required("direction", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// An absolute move of the placed object `id` (#2418): `at` is where its
/// position goes (a part's origin, a wire's start, a sheet symbol's top-left).
/// `keep_wires` (default true) and `wiring` (`auto`, `horizontal_first`,
/// `vertical_first`, `straight`; default `auto`) say how wires follow (#2552).
pub const OBJECT_POSITION: &[Operand] = &[
    required("id", OperandKind::Text),
    required("at", OperandKind::Point),
    optional("keep_wires", OperandKind::Bool),
    optional("wiring", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// An absolute turn of the part or label `id`. `keep_wires` (default true)
/// says whether a part's wires follow, as for `OBJECT_POSITION`.
pub const OBJECT_ROTATION: &[Operand] = &[
    required("id", OperandKind::Text),
    required("rotation", OperandKind::Angle),
    optional("keep_wires", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// The width and height of the sheet symbol `id`, written `w,h` in mm.
pub const SHEET_SYMBOL_SIZE: &[Operand] = &[
    required("id", OperandKind::Text),
    required("size", OperandKind::Point),
    optional("document", OperandKind::Document),
];
/// One parameter of the placed part `id`: its `name` and `value` (left out or
/// empty: the parameter stays, with no value).
pub const SYMBOL_PARAMETER: &[Operand] = &[
    required("id", OperandKind::Text),
    required("name", OperandKind::Text),
    optional("value", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// `set_object_text` (#2953): `field` is `designator` or `value` of a placed
/// part, or `text` of a label or a text note; a left-out `value` is empty.
/// `allow_merge` lets a rename join or split the sheet's nets (#4068).
/// `bold` and `italic` set that text's style (#4394); with either and no
/// `value`, only the style is set. `font` and `font_size` are for a sheet
/// symbol's `name` and `file_name` and a sheet entry's `text`, which take no
/// `value` (#4400).
pub const OBJECT_TEXT: &[Operand] = &[
    required("id", OperandKind::Text),
    required("field", OperandKind::Text),
    optional("value", OperandKind::Text),
    optional("document", OperandKind::Document),
    optional("allow_merge", OperandKind::Bool),
    optional("bold", OperandKind::Bool),
    optional("italic", OperandKind::Bool),
    optional("font", OperandKind::Text),
    optional("font_size", OperandKind::Length),
];
/// One sheet variable: its `name` and `value` (left out or empty: the
/// variable stays, with no value), or `remove=true` to delete it.
pub const SHEET_VARIABLE: &[Operand] = &[
    required("name", OperandKind::Text),
    optional("value", OperandKind::Text),
    optional("remove", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// The `format` (`plain` or `typst`) of the text note `id` (#1114).
pub const TEXT_NOTE_FORMAT: &[Operand] = &[
    required("id", OperandKind::Text),
    required("format", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// The placed part `id` made a net tie (`on=true`) or an ordinary part
/// (`on=false`, #1277).
pub const NET_TIE: &[Operand] = &[
    required("id", OperandKind::Text),
    required("on", OperandKind::Bool),
    optional("document", OperandKind::Document),
];
/// The placed part `id` on the sheet `document` (#1667): named, since an
/// agent has no selection.
pub const PART_ON_DOCUMENT: &[Operand] = &[
    required("id", OperandKind::Text),
    required("document", OperandKind::Document),
];
/// The content of the file `path` placed with its centre on `at` (#1667):
/// the dialog's answer and the click.
pub const PLACE_FILE: &[Operand] = &[
    required("path", OperandKind::Path),
    required("at", OperandKind::Point),
    optional("document", OperandKind::Document),
];
/// An image file `path` placed with its centre on `at` (#1116): the
/// dialog's answer and the click. `width` is in mm (the height follows the
/// aspect ratio); without it the image fills the sheet's free area.
pub const PLACE_IMAGE: &[Operand] = &[
    required("path", OperandKind::Path),
    required("at", OperandKind::Point),
    optional("width", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// Colour the net under a point of the named document's sheet.
pub const COLOR_NET: &[Operand] = &[
    required("at", OperandKind::Point),
    required("color", OperandKind::Color),
    required("document", OperandKind::Document),
];
