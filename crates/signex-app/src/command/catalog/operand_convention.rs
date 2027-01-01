//! Test-only views of the catalog operands (#1934): the naming convention a
//! test holds every catalog row to, and the golden column text.

use signex_commands::catalog::{Operand, OperandKind};

/// The allowed operand names and the one kind each has, on every command.
pub const CONVENTION: &[(&str, OperandKind)] = &[
    ("at", OperandKind::Point),
    ("start", OperandKind::Point),
    ("end", OperandKind::Point),
    ("rotation", OperandKind::Angle),
    ("degrees", OperandKind::Turn),
    ("text", OperandKind::Text),
    ("net_name", OperandKind::Text),
    ("class", OperandKind::Text),
    ("lib_id", OperandKind::Text),
    ("path", OperandKind::Path),
    ("overwrite", OperandKind::Bool),
    ("color", OperandKind::Color),
    ("document", OperandKind::Document),
    ("id", OperandKind::Text),
    ("kind", OperandKind::Text),
    ("project", OperandKind::Text),
    ("name", OperandKind::Text),
    ("dirty", OperandKind::Bool),
    ("allow_merge", OperandKind::Bool),
    ("allow_open", OperandKind::Bool),
    ("dry_run", OperandKind::Bool),
    ("designator", OperandKind::Text),
    ("value", OperandKind::Text),
    // Delete what the command names instead of setting it.
    ("remove", OperandKind::Bool),
    ("net", OperandKind::Text),
    // #2326: the items a command acts on, by uuid; see `IDS_STILL_TEXT`.
    ("ids", OperandKind::Targets),
    ("kinds", OperandKind::Text),
    ("region", OperandKind::Text),
    ("fields", OperandKind::Text),
    ("offset", OperandKind::Text),
    ("limit", OperandKind::Text),
    // #4227: the board coordinate limit, a length (`limit` is a count).
    ("coordinate_limit", OperandKind::Length),
    ("expect_revision", OperandKind::Text),
    ("expect_revisions", OperandKind::Text),
    ("edits", OperandKind::Text),
    ("summary", OperandKind::Text),
    ("group", OperandKind::Text),
    ("documents", OperandKind::Text),
    // #3895: `revert` takes back an older step nothing later depends on.
    ("allow_older", OperandKind::Bool),
    // #4132: `revert` of chosen edits also takes back the edits using them.
    ("with_dependents", OperandKind::Bool),
    // #3894: `restore_revisions`, document to revision, and its consent to
    // put back a document with unsaved changes.
    ("revisions", OperandKind::Text),
    ("allow_dirty", OperandKind::Bool),
    ("location", OperandKind::Path),
    ("make_folder", OperandKind::Bool),
    ("profile", OperandKind::Text),
    ("overrides", OperandKind::Text),
    ("library", OperandKind::Text),
    ("part", OperandKind::Text),
    ("unit", OperandKind::Text),
    ("mirror", OperandKind::Text),
    ("sheet", OperandKind::Text),
    ("size", OperandKind::Point),
    ("file", OperandKind::Text),
    ("direction", OperandKind::Text),
    // #1276: a sheet symbol by id or name.
    ("symbol", OperandKind::Text),
    ("apply", OperandKind::Bool),
    ("baseline", OperandKind::Text),
    // #3032: the library files a DRC read opens, a PATH-style list.
    ("libraries", OperandKind::Text),
    ("layer", OperandKind::Text),
    ("style", OperandKind::Text),
    ("layers", OperandKind::Text),
    ("pages", OperandKind::Text),
    ("scale", OperandKind::Text),
    ("monochrome", OperandKind::Bool),
    ("mirror_bottom", OperandKind::Bool),
    ("outline", OperandKind::Bool),
    ("drill_marks", OperandKind::Bool),
    ("title_block", OperandKind::Bool),
    // #4426: the Gerber legend cut at solder mask openings.
    ("clip", OperandKind::Bool),
    // #2486: the assembly drawings by side.
    ("side", OperandKind::Text),
    ("sides", OperandKind::Text),
    // #2488: the STEP schema of a board export.
    ("schema", OperandKind::Text),
    // #2470: the fabrication outputs of a board's panel, not the board alone.
    ("whole_panel", OperandKind::Bool),
    ("field", OperandKind::Text),
    ("requirement", OperandKind::Text),
    ("on", OperandKind::Bool),
    // #3310: the Gerber Viewer's Measure snap switch.
    ("snap", OperandKind::Bool),
    // #3311: the board file Compare with board reads.
    ("board", OperandKind::Path),
    ("scope", OperandKind::Text),
    ("values", OperandKind::Text),
    ("pair", OperandKind::Text),
    ("severity", OperandKind::Text),
    ("enabled", OperandKind::Bool),
    ("violation", OperandKind::Text),
    ("rule", OperandKind::Text),
    ("waived", OperandKind::Bool),
    ("width", OperandKind::Text),
    // #3075: a render's pixel height and its theme (`light` or `dark`).
    ("height", OperandKind::Text),
    ("theme", OperandKind::Text),
    // #3067: the revision `query_provenance` lists the steps after.
    ("since", OperandKind::Text),
    ("clearance", OperandKind::Text),
    ("via_diameter", OperandKind::Text),
    ("via_drill", OperandKind::Text),
    ("diff_pair_gap", OperandKind::Text),
    ("diff_pair_width", OperandKind::Text),
    ("stack", OperandKind::Text),
    ("sizes", OperandKind::Text),
    ("pitch", OperandKind::Length),
    ("exclude", OperandKind::Text),
    ("class_a", OperandKind::Text),
    ("class_b", OperandKind::Text),
    ("object_pair", OperandKind::Text),
    ("set", OperandKind::Text),
    ("preset", OperandKind::Text),
    ("pins", OperandKind::Text),
    // #2954: the user parameters Change Component clears.
    ("drop", OperandKind::Text),
    ("units", OperandKind::Text),
    ("shape", OperandKind::Text),
    ("delta", OperandKind::Text),
    ("corners", OperandKind::Text),
    // The shared waiver form's Author (#2449).
    ("author", OperandKind::Text),
    // #1699: the ERC rule ids a No-ERC directive silences, comma separated.
    ("rules", OperandKind::Text),
    // #1489: a Net Parameters directive's diff-pair class, via hole and
    // current (A).
    ("diff_pair_class", OperandKind::Text),
    ("via_hole", OperandKind::Text),
    ("current", OperandKind::Text),
    // #1283: the template a new sheet or project starts from; #1988: a BOM
    // template's text and the BOM grouping (`variant` is declared with the
    // priced BOM below).
    ("template", OperandKind::Text),
    ("grouping", OperandKind::Text),
    // #2665: the Smart Paste dialog's array count, numbering and net names
    // (`nets` is declared with the routes below).
    ("copies", OperandKind::Text),
    ("designators", OperandKind::Text),
    ("net_pattern", OperandKind::Text),
    ("net_start", OperandKind::Text),
    // #2795: the Design Notebook tab's view, side panel and next problem
    // (its `line`, from 1, is the #2938 row below).
    ("view", OperandKind::Text),
    ("panel", OperandKind::Text),
    // `set_dock_panel` (#2470): open, close, collapse or expand.
    ("state", OperandKind::Text),
    ("next_problem", OperandKind::Bool),
    // Mockup rows 196 and 199: the fix of a stale notebook reference, the
    // name it is updated to and the pin (`U3.3`) it or a timeline names.
    ("fix", OperandKind::Text),
    ("to", OperandKind::Text),
    // #2949: Compare variants' left-hand variant (its right-hand one is `to`).
    ("from", OperandKind::Text),
    ("pin", OperandKind::Text),
    // #2945, mockup row 201: Generate design notebook's sections (a comma
    // list or `all`), page template, document number, revision, check
    // source (`run`, `last`), the `--fail-on` conditions, and whether it
    // writes the report and replaces one that is there (its `template` is
    // the #1283 row above). Its `variant`, and
    // a notebook timeline's `quantity` (mockup row 199), are the #2938 rows
    // below.
    ("sections", OperandKind::Text),
    ("document_number", OperandKind::Text),
    ("revision", OperandKind::Text),
    ("checks", OperandKind::Text),
    ("fail_on", OperandKind::Text),
    ("save", OperandKind::Bool),
    ("update", OperandKind::Bool),
    // Mockup row 202: the notebook PDF export's notebook file, paper, stale
    // rule, annotation kinds and what it prints.
    ("notebook", OperandKind::Text),
    ("paper", OperandKind::Text),
    ("stale", OperandKind::Text),
    ("annotations", OperandKind::Text),
    ("contents", OperandKind::Bool),
    ("bookmarks", OperandKind::Bool),
    ("block_source", OperandKind::Bool),
    ("python_source", OperandKind::Bool),
    // #2495: a key binding: the command id it runs, its key sequence and
    // the shortcut context it applies in.
    ("command", OperandKind::Text),
    ("keys", OperandKind::Text),
    ("context", OperandKind::Text),
    // #2552: a move's wire handling, given by the caller, not the settings.
    ("keep_wires", OperandKind::Bool),
    ("wiring", OperandKind::Text),
    // #4147: an open that leaves the person's tab in front.
    ("behind", OperandKind::Bool),
    // #2719: the Interactive Routing conflict and corner mode tokens.
    ("conflict_mode", OperandKind::Text),
    ("corner_mode", OperandKind::Text),
    // #2580, #2593: thermal relief in mm (a pad's may also be `rule`) and a
    // pad's spoke count.
    ("air_gap", OperandKind::Text),
    ("spoke_width", OperandKind::Text),
    ("spokes", OperandKind::Text),
    // #2797: a length-matching group's band (mm), topology, member nets
    // (comma separated) and new name; its `tolerance` is declared with #1297
    // below.
    ("target", OperandKind::Text),
    ("topology", OperandKind::Text),
    ("members", OperandKind::Text),
    ("rename", OperandKind::Text),
    // #4366: the most a group's longest and shortest member may differ (mm).
    ("skew", OperandKind::Text),
    // #2578, #2579: a pour's corner size, fill mode and hatch gap.
    ("corner_size", OperandKind::Text),
    ("fill", OperandKind::Text),
    ("gap", OperandKind::Text),
    // The board's teardrop rule and a pad's own setting (PCB Routing).
    ("pads", OperandKind::Bool),
    ("vias", OperandKind::Bool),
    ("width_share", OperandKind::Text),
    ("length_share", OperandKind::Text),
    ("teardrop", OperandKind::Text),
    // A pour's fill priority and island removal (#2216).
    ("priority", OperandKind::Text),
    ("islands_below", OperandKind::Text),
    ("neck_width", OperandKind::Text),
    ("dead_copper", OperandKind::Bool),
    // #4380: a pour's own board-edge clearance, mm or `rule`.
    ("edge_clearance", OperandKind::Text),
    // #1298, #2609: the schematic PDF's watermark and its look, and the
    // link annotations switch.
    ("watermark", OperandKind::Text),
    ("watermark_color", OperandKind::Color),
    ("watermark_opacity", OperandKind::Text),
    ("watermark_angle", OperandKind::Text),
    ("watermark_pages", OperandKind::Text),
    ("watermark_revision", OperandKind::Bool),
    ("links", OperandKind::Bool),
    // #1291: a Design Checklist item by id, its owner, a waive reason and
    // the list filter.
    ("item", OperandKind::Text),
    ("owner", OperandKind::Text),
    ("reason", OperandKind::Text),
    ("filter", OperandKind::Text),
    // #1299: a PNG export's resolution, whole dots per inch.
    ("dpi", OperandKind::Text),
    // Mockup row 114: an Export Job's outputs, profiles and triggers.
    ("selected", OperandKind::Bool),
    ("odb_folder", OperandKind::Bool),
    ("default", OperandKind::Bool),
    ("outputs", OperandKind::Text),
    ("validate", OperandKind::Bool),
    ("on_errors", OperandKind::Text),
    ("on_warnings", OperandKind::Text),
    ("folder", OperandKind::Text),
    ("naming", OperandKind::Text),
    ("zip", OperandKind::Bool),
    ("group_folders", OperandKind::Bool),
    ("release_folder", OperandKind::Bool),
    ("clear_folder", OperandKind::Bool),
    ("on_save", OperandKind::Bool),
    ("sources", OperandKind::Text),
    ("wait", OperandKind::Text),
    ("keep_up_to_date", OperandKind::Bool),
    ("before_close", OperandKind::Text),
    ("tag", OperandKind::Text),
    ("run", OperandKind::Text),
    // #1299: a Gerber output's number format, zeros and aperture form
    // (its `units` and `layers` are declared above).
    ("format", OperandKind::Text),
    ("zeros", OperandKind::Text),
    ("apertures", OperandKind::Text),
    // #1267, #2838: the curve shapes of a sheet and of a symbol body.
    ("center", OperandKind::Point),
    ("radius", OperandKind::Length),
    ("radius_x", OperandKind::Length),
    ("radius_y", OperandKind::Length),
    ("start_angle", OperandKind::Turn),
    ("end_angle", OperandKind::Turn),
    ("corner_radius", OperandKind::Length),
    ("control_1", OperandKind::Point),
    ("control_2", OperandKind::Point),
    // #4418: an arc's point between its ends, a harness connector's type and
    // the connector an entry goes on (its id).
    ("middle", OperandKind::Point),
    ("harness_type", OperandKind::Text),
    ("connector", OperandKind::Text),
    // #2817: the Pin table's Paste rows text (its paste `mode` is declared
    // with #2470 below).
    ("paste", OperandKind::Text),
    // #1114: a text note's format and a rich note's Frame, Size, source,
    // editor cursor and link (`format` and `target` are declared above).
    ("frame", OperandKind::Text),
    ("border", OperandKind::Text),
    ("padding", OperandKind::Text),
    ("sizing", OperandKind::Text),
    ("height", OperandKind::Text),
    ("source", OperandKind::Text),
    ("column", OperandKind::Text),
    // #1178: a project font by family.
    ("family", OperandKind::Text),
    // #2836: a dimension's decimals and arrow style.
    ("precision", OperandKind::Text),
    ("arrows", OperandKind::Text),
    // #3013: footprint pads by number (`pad_numbers`; `pads` is the teardrop
    // rule's switch above), an offset, and an alignment per axis.
    ("pad_numbers", OperandKind::Text),
    ("by", OperandKind::Point),
    ("horizontal", OperandKind::Text),
    ("vertical", OperandKind::Text),
    // #3013: the library dialogs' fields (`designators` is declared with
    // #2665 above).
    ("sheet_color", OperandKind::Text),
    ("grid", OperandKind::Bool),
    ("grid_spacing", OperandKind::Length),
    ("use_library", OperandKind::Text),
    ("action", OperandKind::Text),
    ("located", OperandKind::Path),
    ("git", OperandKind::Bool),
    ("lfs", OperandKind::Bool),
    // #2796: a block diagram's blocks, ports, connections and groups.
    ("function", OperandKind::Text),
    ("note", OperandKind::Text),
    ("rails", OperandKind::Text),
    ("specs", OperandKind::Text),
    ("clear", OperandKind::Text),
    ("block", OperandKind::Text),
    ("interface", OperandKind::Text),
    ("label", OperandKind::Text),
    // #2796: a block diagram PDF's page orientation, `landscape` or
    // `portrait` (its `paper` is declared with mockup row 202 above).
    ("orientation", OperandKind::Text),
    // #2968, mockup row 210: what a regenerate does with a block whose sheet
    // left the project, `apply` (unlink it) or `skip` (leave it, listed).
    ("unlink", OperandKind::Text),
    // #3038: a part's fit in a variant, and an alternate part's part number
    // (its `footprint` is declared with #2937 below).
    ("fitted", OperandKind::Bool),
    ("mpn", OperandKind::Text),
    // #2470: Re-Annotate Board's numbering order and bottom side.
    ("order", OperandKind::Text),
    ("bottom", OperandKind::Text),
    // #2470: a board route's corners between its ends (`x,y;x,y`), how each
    // leg bends, walk around or push, and the nets of a Multi-Route.
    ("through", OperandKind::Text),
    ("corner", OperandKind::Text),
    ("mode", OperandKind::Text),
    ("nets", OperandKind::Text),
    // #2936: one board point `x,y` per id of `ids`, `;` separated.
    ("points", OperandKind::Text),
    // #2937: a library footprint, `<library>:<footprint>`, and what a swap
    // does with an old pad no new pad takes over (`refuse` or `keep`).
    ("footprint", OperandKind::Text),
    ("unmatched", OperandKind::Text),
    // #2457, #2941: rooms and Auto Place in Rooms.
    ("margin", OperandKind::Length),
    ("move_parts", OperandKind::Bool),
    ("keep_parts_inside", OperandKind::Bool),
    ("replace", OperandKind::Bool),
    ("room", OperandKind::Text),
    ("rooms", OperandKind::Text),
    ("weights", OperandKind::Text),
    ("thermal_gap", OperandKind::Length),
    ("separation_gap", OperandKind::Length),
    // #2942: a stage of the board's layout plan and its settings, each a
    // comma list (`weights`, `rooms` and `nets` as above).
    ("stage", OperandKind::Text),
    ("keep", OperandKind::Text),
    ("skip", OperandKind::Text),
    ("pours", OperandKind::Text),
    ("requirements", OperandKind::Text),
    // #2938: a BOM line by its key, an alternate's place in the line's
    // order, and the build a priced BOM is for.
    ("line", OperandKind::Text),
    ("position", OperandKind::Text),
    ("quantity", OperandKind::Text),
    ("currency", OperandKind::Text),
    ("variant", OperandKind::Text),
    // #1297: the part search's query, parameters and stock, and whether
    // it asks for fresh supplier data.
    ("query", OperandKind::Text),
    ("package", OperandKind::Text),
    ("tolerance", OperandKind::Text),
    ("rating", OperandKind::Text),
    ("min_stock", OperandKind::Text),
    ("refresh", OperandKind::Bool),
    // #2943, #3052: a rail's voltage, tolerance and current limit, as typed.
    ("voltage", OperandKind::Text),
    ("tolerance_percent", OperandKind::Text),
    ("current_limit_a", OperandKind::Text),
    // #2462: the difference ids taken to the board and to the schematic.
    ("to_board", OperandKind::Text),
    ("to_schematic", OperandKind::Text),
    // #2977: `run_notebook_cells` runs one cell by its label, or stops the
    // cells that are running (`stop=true`).
    ("cell", OperandKind::Text),
    ("stop", OperandKind::Text),
    // #2944: a library row's table and description, and the manufacturer of
    // its primary part (`library`, `part`, `class`, `field`, `value`, `mpn`,
    // `state` and `revision` are declared above).
    ("table", OperandKind::Text),
    ("description", OperandKind::Text),
    ("manufacturer", OperandKind::Text),
    // Board routing's loop removal switches (#3498): `on` / `off` words, read
    // by the board route commands and refused by `route_options`.
    ("remove_loops", OperandKind::Text),
    ("loop_vias", OperandKind::Text),
    ("net_antennas", OperandKind::Text),
    // Board routing's gloss strengths: `off`, `weak` or `strong`, read by the
    // board route commands.
    ("gloss_route", OperandKind::Text),
    ("gloss_pushed", OperandKind::Text),
    // #3522: a lane of a sheet timing diagram, by its index from 0.
    ("lane", OperandKind::Text),
    // #3499: Remove Unused Pad Shapes takes a via's outer rings too.
    ("include_outer", OperandKind::Bool),
    // #3666: a net drawing policy, the sheets a sheet rule applies to, its
    // least spacing, a keepout's place and size in mm, and a module's title
    // and core part.
    ("policy", OperandKind::Text),
    ("applies", OperandKind::Text),
    ("min_spacing", OperandKind::Text),
    ("x", OperandKind::Text),
    ("y", OperandKind::Text),
    ("w", OperandKind::Text),
    ("h", OperandKind::Text),
    ("title", OperandKind::Text),
    ("core", OperandKind::Text),
    // #3720: a sketch entity by its id (`footprint_sketch_move`).
    ("entity", OperandKind::Text),
    // Part roles for one `auto_place` run, nothing written (`marks=`).
    ("marks", OperandKind::Text),
    // Whether `set_board_room` also carries the room's locked parts.
    ("locked", OperandKind::Bool),
    // #4070: `set_part_text` shows a part's text, a parameter's name in
    // front, its font family and its justification per axis.
    ("shown", OperandKind::Bool),
    ("show_name", OperandKind::Bool),
    ("font", OperandKind::Text),
    ("justify_h", OperandKind::Text),
    ("justify_v", OperandKind::Text),
    // A text's height in mm; `size` stays the w,h of a sheet symbol or block.
    ("font_size", OperandKind::Length),
    // A schematic text's weight and slant (#4394).
    ("bold", OperandKind::Bool),
    ("italic", OperandKind::Bool),
    // #4331: the mechanical layer `set_mechanical_pair` pairs `layer` with.
    ("partner", OperandKind::Text),
    // #4355: what a board keepout keeps out, kind names separated by commas.
    ("forbids", OperandKind::Text),
    // #4418: a free pad's hole, a track arc's end cap, and whether a circle
    // dimension measures the hole of the pad it names.
    ("hole", OperandKind::Length),
    ("end_cap", OperandKind::Text),
    ("pad_hole", OperandKind::Bool),
];

/// The commands whose `ids` is still text, not targets (#2326): a design
/// reuse block takes designators too, and `read_document` filters by ids
/// rather than acting on them. The list only shrinks; #2709 empties it.
pub const IDS_STILL_TEXT: &[&str] = &["read_document", "save_board_reuse_block"];

/// The golden column:`name:kind` with `/unit`, `?` when optional, comma
/// separated; `-` when the command takes none.
pub fn describe(operands: &[Operand]) -> String {
    if operands.is_empty() {
        return "-".into();
    }
    let parts: Vec<String> = operands
        .iter()
        .map(|op| {
            let unit = op.kind.unit().map_or(String::new(), |u| format!("/{u}"));
            let opt = if op.required { "" } else { "?" };
            format!("{}:{}{unit}{opt}", op.name, op.kind.name())
        })
        .collect();
    parts.join(",")
}
