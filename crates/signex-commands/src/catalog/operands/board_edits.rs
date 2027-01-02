//! Board edit operands: DXF import, length tuning, drawings and footprint
//! text, pin and gate swaps, reuse blocks, routing options, the board Tools,
//! the layer stack, and edits of items by uuid.

use super::{Operand, OperandKind, optional, required};

/// DXF import onto a layer (#2410): the file, the layer token (the active
/// layer when left out) and the board.
pub const IMPORT_DXF: &[Operand] = &[
    required("path", OperandKind::Path),
    optional("layer", OperandKind::Text),
    optional("document", OperandKind::Document),
];
/// DXF import as the board outline (#2410): the file and the board.
pub const IMPORT_DXF_OUTLINE: &[Operand] = &[
    required("path", OperandKind::Path),
    optional("document", OperandKind::Document),
];
/// Length tuning on the named board (#2389): `net` names the net to tune,
/// or `ids` a track of each net (else the selected tracks), `value` the
/// target length in mm (else the longest of those nets).
pub const TUNE_LENGTH: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("net", OperandKind::Text),
    optional("ids", OperandKind::Targets),
    optional("value", OperandKind::Text),
];

/// Match a differential pair's lengths on the named board (#2389): `net`
/// names either net of the pair, or `ids` tracks of it (else the selected
/// track).
pub const TUNE_PAIR: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("net", OperandKind::Text),
    optional("ids", OperandKind::Targets),
];

/// The width of a differential pair's tracks (#2585): `net` names either
/// net of the pair (every track of both nets), or `ids` tracks of it (else
/// the selected tracks) and the tracks coupled to them; `width` in mm.
pub const SET_PAIR_WIDTH: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("net", OperandKind::Text),
    optional("ids", OperandKind::Targets),
    required("width", OperandKind::Text),
];

/// A length-matching group of the named board (#2797), made when the board
/// has none of that `name`: `target` and `tolerance` in mm, `topology`
/// (`star`, `chain`, `fly_by`, `t`), `members` the net names, comma
/// separated, and `rename` its new name. `skew` is the most the longest
/// and shortest member may differ, in mm (#4366); given empty it clears the
/// skew, not given it keeps it. A new group needs `target` and `tolerance`,
/// or a `skew` (#4365 item 1): a skew-only group is held to its skew only.
/// `target` given empty, alone or with `tolerance` empty, drops the band of
/// a group that keeps a skew; an emptied band field beside a value for the
/// other, or `tolerance` empty alone, is refused.
pub const LENGTH_GROUP: &[Operand] = &[
    required("document", OperandKind::Document),
    required("name", OperandKind::Text),
    optional("rename", OperandKind::Text),
    optional("target", OperandKind::Text),
    optional("tolerance", OperandKind::Text),
    optional("skew", OperandKind::Text),
    optional("topology", OperandKind::Text),
    optional("members", OperandKind::Text),
];

/// The length-matching group `name` of the named board (#2797).
pub const REMOVE_LENGTH_GROUP: &[Operand] = &[
    required("document", OperandKind::Document),
    required("name", OperandKind::Text),
];

/// A mechanical layer pair of the named board (#4331): `layer` and
/// `partner` are mechanical layer numbers (`13`) or names (`Mechanical13`);
/// without `partner`, the pair `layer` is in is cleared.
pub const MECHANICAL_PAIR: &[Operand] = &[
    required("document", OperandKind::Document),
    required("layer", OperandKind::Text),
    optional("partner", OperandKind::Text),
];
/// `add_board_graphic` (#2424): a drawing of `kind` (`line`, `arc`,
/// `circle`, `rectangle`, `text_frame`) on the board `document` names. A
/// line, rectangle or text frame takes `start` and `end`; an arc its centre
/// `at`, `start` and `end`; a circle its centre `at` and a point `end` on it.
/// `layer` is a layer name (`TopSilkscreen`), else the active layer;
/// `text` is a text frame's text.
pub const BOARD_GRAPHIC_ADD: &[Operand] = &[
    required("document", OperandKind::Document),
    required("kind", OperandKind::Text),
    optional("at", OperandKind::Point),
    optional("start", OperandKind::Point),
    optional("end", OperandKind::Point),
    optional("layer", OperandKind::Text),
    optional("text", OperandKind::Text),
];
/// `set_board_graphic` (#2424): one `field` (`layer`, `width`, `start_x`,
/// `start_y`, `end_x`, `end_y`, `center_x`, `center_y`, `radius`, `text`,
/// `text_height`, `filled`, `end_cap`) of the drawing `id` set to `value`;
/// lengths in mm, X and Y from the board origin with Y up, as Properties
/// shows them. `filled` (`true` or `false`) takes a rectangle, circle or
/// polygon off copper and the board outline, `end_cap` (`round`, `square`
/// or `flat`) a line (#4342).
pub const BOARD_GRAPHIC_SET: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    required("field", OperandKind::Text),
    required("value", OperandKind::Text),
];
/// `set_board_string` (#4383): one face `field` (`font`, `bold`, `italic`,
/// `inverted`, `inverted_margin`) or the own `mirrored` (#4503) of the
/// string `id` set to `value`; a family name (`stroke` for the stroke
/// font), `true` or `false`, a margin in mm, or `side` for a mirror that
/// follows the layer's side.
pub const BOARD_STRING_SET: &[Operand] = &[
    required("document", OperandKind::Document),
    required("id", OperandKind::Text),
    required("field", OperandKind::Text),
    required("value", OperandKind::Text),
];
/// `move_board_origin` (#4418): the new origin `at`, from the present one.
pub const BOARD_ORIGIN_MOVE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("at", OperandKind::Point),
];
/// `add_board_pad` (#4418): a free pad `at` on `layer` (a surface pad on the
/// top or bottom copper, else a through-hole one); `size` is `width,height`.
/// Without `net` it takes the net of the copper under it.
pub const BOARD_PAD_ADD: &[Operand] = &[
    required("document", OperandKind::Document),
    required("at", OperandKind::Point),
    required("layer", OperandKind::Text),
    optional("designator", OperandKind::Text),
    optional("size", OperandKind::Point),
    optional("hole", OperandKind::Length),
    optional("shape", OperandKind::Text),
    optional("degrees", OperandKind::Turn),
    optional("net", OperandKind::Text),
];
/// `add_board_string` (#4418): `text` placed `at` on `layer`.
pub const BOARD_STRING_ADD: &[Operand] = &[
    required("document", OperandKind::Document),
    required("at", OperandKind::Point),
    required("layer", OperandKind::Text),
    required("text", OperandKind::Text),
    optional("font_size", OperandKind::Length),
    optional("degrees", OperandKind::Turn),
];
/// `add_board_arc` (#4418): a track arc from `start` through the point
/// `through` (`x,y`) to `end`. Without `net` it takes the net under `start`.
pub const BOARD_ARC_ADD: &[Operand] = &[
    required("document", OperandKind::Document),
    required("layer", OperandKind::Text),
    required("start", OperandKind::Point),
    required("through", OperandKind::Text),
    required("end", OperandKind::Point),
    optional("width", OperandKind::Text),
    optional("net", OperandKind::Text),
    optional("end_cap", OperandKind::Text),
];
/// `slice_board_pours` (#4418): cut the pours of `layer` that the segment
/// `start` to `end` meets.
pub const BOARD_POUR_SLICE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("layer", OperandKind::Text),
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
];
/// `add_board_dimension` (#4418): which of the places a dimension needs
/// depends on its `kind`; the command names the missing one. `target` is the
/// id of a circle or an arc, two edge ids `<id>,<id>` for `angular`, or what
/// a `leader` follows.
pub const BOARD_DIMENSION_ADD: &[Operand] = &[
    required("document", OperandKind::Document),
    required("kind", OperandKind::Text),
    required("layer", OperandKind::Text),
    optional("start", OperandKind::Point),
    optional("end", OperandKind::Point),
    optional("at", OperandKind::Point),
    optional("target", OperandKind::Text),
    optional("pad_hole", OperandKind::Bool),
    optional("points", OperandKind::Text),
    optional("width", OperandKind::Text),
    optional("font_size", OperandKind::Length),
    optional("precision", OperandKind::Text),
];
/// `set_footprint_text` (#2368): one `field` (`x`, `y`, `rotation`,
/// `height`, `justify`, or a face field of `set_board_string`, #4383) of
/// the `text` (`designator` or `comment`) of the component `designator` set
/// to `value`; X and Y in mm from the board origin with Y up, as Properties
/// shows them, `justify` one of `left`, `center`, `right`. `text<N>` names
/// the footprint's N-th drawing, a free text (#4582), which takes the face
/// fields and `mirrored` (`true`, `false` or `side`) of `set_board_string`.
pub const FOOTPRINT_TEXT_SET: &[Operand] = &[
    required("document", OperandKind::Document),
    required("designator", OperandKind::Text),
    required("text", OperandKind::Text),
    required("field", OperandKind::Text),
    required("value", OperandKind::Text),
];
/// `swap_pins` (#2410): two pins of one component on the board `document`,
/// as `pins` = `a,b` (pad numbers). The component is named by `ids` (its
/// uuid) or by `designator`, exactly one of them (#2326). `swap_schematic_pins`
/// (#1261) reads the same on a sheet: `ids` is a placed unit of the part.
pub const SWAP_PINS: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("ids", OperandKind::Targets),
    optional("designator", OperandKind::Text),
    required("pins", OperandKind::Text),
];
/// `swap_gates` (#2410): two gates of one component, named as for
/// `swap_pins`, as `units` = `a,b` (unit numbers).
pub const SWAP_GATES: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("ids", OperandKind::Targets),
    optional("designator", OperandKind::Text),
    required("units", OperandKind::Text),
];
/// `save_board_reuse_block` (#2410): the block `name` made of `ids`
/// (designators, or footprint, track and via ids, comma separated).
pub const SAVE_REUSE_BLOCK: &[Operand] = &[
    required("document", OperandKind::Document),
    required("name", OperandKind::Text),
    required("ids", OperandKind::Text),
];
/// `place_board_reuse_block` (#2410): the block `name` around one component,
/// named by `ids` (its uuid) or by `designator` (exactly one, #2326), turned
/// by `degrees`.
pub const PLACE_REUSE_BLOCK: &[Operand] = &[
    required("document", OperandKind::Document),
    required("name", OperandKind::Text),
    optional("ids", OperandKind::Targets),
    optional("designator", OperandKind::Text),
    optional("degrees", OperandKind::Turn),
];
/// `route_options` (#2719): the Interactive Routing options for the named
/// board; each one given is set first. `conflict_mode` is
/// `ignore_obstacles`, `walkaround`, `push_and_shove` or `stop_at_obstacle`
/// (#3497), `corner_mode` `90`, `45_start`, `45_end` or `any_angle`.
/// `remove_loops`, `loop_vias` and `net_antennas` are refused with the
/// reason (#3498): loop removal is the person's setting, and a routing
/// command takes it per call. So are `gloss_route` and `gloss_pushed`.
pub const ROUTE_OPTIONS: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("conflict_mode", OperandKind::Text),
    optional("corner_mode", OperandKind::Text),
    optional("width", OperandKind::Text),
    optional("via_diameter", OperandKind::Text),
    optional("via_hole", OperandKind::Text),
    optional("remove_loops", OperandKind::Text),
    optional("loop_vias", OperandKind::Text),
    optional("net_antennas", OperandKind::Text),
    optional("gloss_route", OperandKind::Text),
    optional("gloss_pushed", OperandKind::Text),
];
/// `stitch_vias` (#2408): the area as a zone (`id`) or a rectangle (`start`,
/// `end`), the net by name (the zone's when left out) and the grid step
/// (`pitch`, the default step when left out).
pub const STITCH: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("id", OperandKind::Text),
    optional("start", OperandKind::Point),
    optional("end", OperandKind::Point),
    optional("net", OperandKind::Text),
    optional("pitch", OperandKind::Length),
];
/// Add or remove teardrops (#2408): on the net named, or on every net.
pub const TEARDROPS: &[Operand] = &[
    required("document", OperandKind::Document),
    optional("net", OperandKind::Text),
];
/// `arrange_in_box` (#2409): the components (uuids or designators) and the box's corners.
pub const ARRANGE_BOX: &[Operand] = &[
    required("document", OperandKind::Document),
    required("ids", OperandKind::Targets),
    required("start", OperandKind::Point),
    required("end", OperandKind::Point),
];
/// `set_board_panel` (#2410): one setting of the named board's panel, by its
/// name (`columns`, `spacing_x`, `separation`, ...) and its value: a whole
/// number, a length in mm, or `mouse_bites` / `v_score`.
pub const SET_BOARD_PANEL: &[Operand] = &[
    required("document", OperandKind::Document),
    required("field", OperandKind::Text),
    required("value", OperandKind::Text),
];

/// `set_layer_stack` (#2401): the named board's whole stack, top to bottom,
/// as JSON rows (`{"layers": [...]}` or the list); a copper row names the
/// board layer it was, or none for a new layer.
pub const SET_LAYER_STACK: &[Operand] = &[
    required("document", OperandKind::Document),
    required("stack", OperandKind::Text),
];
/// `lock_board_items` and `unlock_board_items` (#2407), and the board Tools
/// edits (#2408, #2409: the tracks to gloss, the lines to close, the area or
/// lines to make a keepout): items of the named board by uuid, comma
/// separated.
pub const BOARD_ITEMS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("ids", OperandKind::Targets),
];
/// The drawing order commands (#1583) and `delete_selection` (#2326): items
/// of the named sheet (for a delete, of the sheet or board) by uuid, comma
/// separated. The person's menu row, key and palette fill both in from the
/// document in view and its selection.
pub const DOCUMENT_ITEMS: &[Operand] = &[
    required("document", OperandKind::Document),
    required("ids", OperandKind::Targets),
];
/// The drawing order of any object (#2326): `bring_to_front` and its
/// siblings. Here and in the four lists below `document` and `ids` come both
/// or not at all (`names_its_objects_or_none`).
pub const ORDER_ITEMS: &[Operand] = &[
    optional("document", OperandKind::Document),
    optional("ids", OperandKind::Targets),
];
/// The align and distribute commands (#2326): objects of the named sheet, or
/// footprints of the named board, by uuid. `keep_wires` (default true), on a
/// sheet only, says whether a part's wires follow, as for `OBJECT_POSITION`.
pub const ALIGN_ITEMS: &[Operand] = &[
    optional("document", OperandKind::Document),
    optional("ids", OperandKind::Targets),
    optional("keep_wires", OperandKind::Bool),
];
/// `align_to_grid` (#2326): [`ALIGN_ITEMS`], and on a sheet the
/// `grid_spacing` to align to; the sheet's own grid when left out. A board
/// always uses its own.
pub const ALIGN_ITEMS_TO_GRID: &[Operand] = &[
    optional("document", OperandKind::Document),
    optional("ids", OperandKind::Targets),
    optional("keep_wires", OperandKind::Bool),
    optional("grid_spacing", OperandKind::Length),
];
/// The rotate and mirror commands (#2326): objects of the named sheet, or
/// footprints of the named board, by uuid. On a sheet `keep_wires` is as for
/// [`ALIGN_ITEMS`] and `grid_spacing` the grid several objects turn on, the
/// sheet's own when left out; on a board `snap` (default true) keeps their
/// centre on its grid.
pub const TURN_ITEMS: &[Operand] = &[
    optional("document", OperandKind::Document),
    optional("ids", OperandKind::Targets),
    optional("keep_wires", OperandKind::Bool),
    optional("grid_spacing", OperandKind::Length),
    optional("snap", OperandKind::Bool),
];
/// `flip_selection` (#2326): footprints of the named board, by uuid, to its
/// other side; `snap` as for [`TURN_ITEMS`].
pub const FLIP_FOOTPRINTS: &[Operand] = &[
    optional("document", OperandKind::Document),
    optional("ids", OperandKind::Targets),
    optional("snap", OperandKind::Bool),
];
/// `set_via_span` (#2407): vias by uuid and the two copper layers they join,
/// `TopCopper,Inner2Copper`.
pub const SET_VIA_SPAN: &[Operand] = &[
    required("document", OperandKind::Document),
    required("ids", OperandKind::Targets),
    required("layers", OperandKind::Text),
];
/// `set_layer_sizes` (#2401): vias or pads by uuid and their per-layer sizes
/// in mm: `simple`, `top=..;middle=..;bottom=..` or `<copper layer>=..;..`,
/// a via size one number, a pad size `<x>x<y>`.
pub const SET_LAYER_SIZES: &[Operand] = &[
    required("document", OperandKind::Document),
    required("ids", OperandKind::Targets),
    required("sizes", OperandKind::Text),
];
/// `set_pad_shape` (#2242): pads by uuid and their `shape` (`circle`, `rect`,
/// `oval`, `roundrect`, `trapezoid` or `custom`); a trapezoid's `delta`
/// `<x>,<y>` and a custom pad's `corners` `<x>,<y>;<x>,<y>;..`, in mm in the
/// pad's own frame.
pub const SET_PAD_SHAPE: &[Operand] = &[
    required("document", OperandKind::Document),
    required("ids", OperandKind::Targets),
    required("shape", OperandKind::Text),
    optional("delta", OperandKind::Text),
    optional("corners", OperandKind::Text),
];
/// `set_pour_thermal_relief` (#2580): polygon pours by uuid, the switch and
/// the spoke width and air gap in mm; at least one of the three.
pub const SET_POUR_THERMAL_RELIEF: &[Operand] = &[
    required("document", OperandKind::Document),
    required("ids", OperandKind::Targets),
    optional("on", OperandKind::Bool),
    optional("spoke_width", OperandKind::Text),
    optional("air_gap", OperandKind::Text),
];
/// `set_pad_thermal_relief` (#2593): footprint pads by uuid; each of
/// `air_gap` and `spoke_width` is `rule` or mm, `spokes` is `rule` or a count
/// from 1 to 4; at least one of the three.
pub const SET_PAD_THERMAL_RELIEF: &[Operand] = &[
    required("document", OperandKind::Document),
    required("ids", OperandKind::Targets),
    optional("air_gap", OperandKind::Text),
    optional("spoke_width", OperandKind::Text),
    optional("spokes", OperandKind::Text),
];
