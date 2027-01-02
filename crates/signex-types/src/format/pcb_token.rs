//! The `.snxpcb` format tokens and the one rule that picks the token a save
//! writes. Policy: `docs/FORMAT_VERSIONS.md`.

use crate::format_version::{FormatVersion, FormatVersionError, MissingToken, NewerMinor};
use crate::pcb::PcbBoard;

/// Current `.snxpcb` format version. 1.1: pads are keyed to their footprint
/// by uuid (1.0 keyed by reference designator) and the stackup carries
/// `layer_types`. 1.2: the stackup carries `layer_ids`. 1.3: pads may
/// carry a `rotation` column (their own turn), `trapezoid` and `custom` pad
/// shapes are gone, and an unknown shape token or a roundrect ratio outside
/// `0..=0.5` is a load error. 1.4: the `trapezoid` and `custom` pad shapes
/// return with their parameters in the optional `trapezoid_delta` and
/// `custom_outline` pad columns, and a parameter that cannot make copper is
/// a load error. The policy is [`SNXPCB_VERSION`].
pub const SNXPCB_FORMAT_V1: &str = "snxpcb/1.4";

/// Written instead of [`SNXPCB_FORMAT_V1`] when the board carries layer
/// colours (`[board_options.layer_colors]`, 2026-11-18): a build that knows
/// only 1.4 would drop them on save, so it opens 1.5 read-only. A board
/// without layer colours stays 1.4, byte for byte.
pub const SNXPCB_FORMAT_LAYER_COLORS: &str = "snxpcb/1.5";

/// Written when the board has rooms (`[[rooms]]`, #2457, 2026-11-20): a
/// build that knows only 1.5 would drop them on save, so it opens 1.6
/// read-only. A board without rooms keeps 1.4 or 1.5, byte for byte.
pub const SNXPCB_FORMAT_ROOMS: &str = "snxpcb/1.6";

/// Written when the board sketch carries a slot, a pour, a mechanical
/// drawing or a component anchor (decision 2, 2026-11-20), or any of the
/// `snxfpt/1.2` sketch lists (reference dimensions, pattern links and
/// mirrors, pad overrides): an older build would drop those from
/// `[board_sketch.sketch]` on save, so it opens 1.7 read-only.
pub const SNXPCB_FORMAT_BOARD_SKETCH_TARGETS: &str = "snxpcb/1.7";

/// Written when the stackup has a name (`stack_name` in `[stackup]`, mockup
/// row 105, 2026-11-22), when a board sketch pattern repeats a baked target
/// (#2517), or when an array has a non-default numbering sweep (mockup row
/// 126): a build that knows only 1.7 would lose each on save or re-bake, so
/// it opens 1.8 read-only. A board with none keeps its token, byte for byte.
pub const SNXPCB_FORMAT_V1_8: &str = "snxpcb/1.8";

/// Written when a pour is shelved (#2738, 2026-11-23): a build that does not
/// know the key would flood the pour and export copper the author took out,
/// so it opens 1.9 read-only. A board with no shelved pour keeps its token,
/// byte for byte.
pub const SNXPCB_FORMAT_V1_9: &str = "snxpcb/1.9";

/// Written when the stackup carries a finish (`[stackup.finish]`) or a row
/// carries a loss tangent from the material library (mockup rows 176 and
/// 177, 2026-11-24): a build that knows only 1.9 would drop the row's Df on
/// save, so it opens 1.10 read-only. A board with neither keeps its token,
/// byte for byte.
pub const SNXPCB_FORMAT_V1_10: &str = "snxpcb/1.10";

/// Written when the board has a pour cutout (`[[pour_cutouts]]`, #2871), a
/// dimension with a non-default look or a kind other than aligned
/// ([`super::board_uses_dimension_style`], #2868, #2507), DECISIONS
/// 2026-11-24, or drawn copper: a board drawing or string
/// on a copper layer ([`super::board_has_drawn_copper`], #2883), DECISIONS
/// 2026-11-25, or an unfilled pour (`Zone::unfilled`, #2506), DECISIONS
/// 2026-11-25. A build that knows only 1.10 would drop the look keys on
/// save, has never seen a cutout, does not count drawn copper as copper and
/// would flood an unfilled pour, so it opens 1.11 read-only. A board with
/// none keeps its token, byte for byte.
pub const SNXPCB_FORMAT_V1_11: &str = "snxpcb/1.11";

/// Written when the board has a layout plan (`[board_options.layout_plan]`,
/// #2942), a length-matching group (`[[board_options.length_groups]]`,
/// #2797), a teardrop rule other than the default
/// (`[board_options.teardrops]`), or a pour with corners other than Sharp
/// (#2578) or a hatched fill (#2579) (`Zone::has_pour_shape`). A build that
/// knows only 1.11 would drop the plan, the groups and the teardrop rule on
/// save, and would fill a shaped pour solid with sharp corners, so it opens
/// 1.12 read-only. A board with none keeps its token, byte for byte.
pub const SNXPCB_FORMAT_V1_12: &str = "snxpcb/1.12";

/// Written while the board holds any 1.13 content ([`needs_1_13`]): a build
/// that knows only 1.12 would lose it on save, so it opens 1.13 read-only.
/// A board without any keeps its token, byte for byte.
pub const SNXPCB_FORMAT_V1_13: &str = "snxpcb/1.13";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_13`] carries. One rule for
/// every 1.13 trigger: a board sketch whose linear pattern has a
/// suppression list (#2688), or whose pour has corners other than Sharp
/// (#2598).
fn needs_1_13(board: &PcbBoard) -> bool {
    board.sketch.as_ref().is_some_and(|stored| {
        stored.sketch.has_linear_suppression() || stored.sketch.has_pour_corners()
    })
}

/// Written when a board sketch cutout is a pocket with a depth or a bottom
/// side (#2595), baked or on its sketch attribute: a build that knows only
/// 1.13 would drop both on save and cut the pocket through, so it opens
/// 1.14 read-only. A board without one keeps its token, byte for byte. This
/// constant is the only place the number is set.
pub const SNXPCB_FORMAT_POCKETS: &str = "snxpcb/1.14";

/// Whether the board sketch holds pocket data (#2595). A through cutout's
/// stale side or depth is none, as in the footprint file (#3320).
fn board_has_pocket_data(board: &PcbBoard) -> bool {
    board.sketch.as_ref().is_some_and(|stored| {
        stored
            .cutouts
            .iter()
            .any(crate::pcb_sketch::PcbCutout::has_pocket_data)
            || stored
                .sketch
                .entities
                .iter()
                .filter_map(|e| e.board_cutout.as_ref())
                .any(|attr| !attr.through && attr.has_pocket_data())
    })
}

/// Written while the board holds any 1.15 content ([`needs_1_15`]), the one
/// token for every board addition of the P1 batch (Caner, 2026-11-29): a
/// build that knows only 1.14 would lose it on save, so it opens 1.15
/// read-only. A board without any keeps its token, byte for byte. This
/// constant is the only place the number is set.
pub const SNXPCB_FORMAT_V1_15: &str = "snxpcb/1.15";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_15`] carries. One
/// rule for every 1.15 trigger, each its own predicate OR'd here.
fn needs_1_15(board: &PcbBoard) -> bool {
    board_has_blanket_pours(board)
        || board_has_via_plating(board)
        || board_has_via_protection(board)
        || board_has_item_locks(board)
        || board_has_end_caps(board)
}

/// Whether a zone of `board` names the Net Blanket it came from (#2664).
fn board_has_blanket_pours(board: &PcbBoard) -> bool {
    board.zones.iter().any(|zone| zone.is_blanket_pour())
}

/// Whether the stack's finish sets a via plating thickness (#2587). The
/// `plating_thickness` key sits in `[stackup.finish]`, which keeps no
/// unknown keys, so a 1.14 build would drop it on save.
fn board_has_via_plating(board: &PcbBoard) -> bool {
    board
        .stackup
        .as_ref()
        .and_then(|s| s.finish.as_ref())
        .is_some_and(|f| f.plating_mm.is_some())
}

/// Whether the board stores via types with its layer stack, or a via with
/// a fill, plug side or cap (IPC-4761, #2576).
fn board_has_via_protection(board: &PcbBoard) -> bool {
    board
        .stackup
        .as_ref()
        .is_some_and(crate::pcb_stack::LayerStack::has_via_types)
        || board
            .vias
            .iter()
            .any(|via| via.attributes.has_hole_protection())
}

/// Whether an arc, string, dimension, drawing or copper area of `board` is
/// locked (#2582). A build that does not know these locks would drop them
/// on save and let the item be moved and edited.
pub(in crate::format) fn board_has_item_locks(board: &PcbBoard) -> bool {
    board.free.arcs.iter().any(|a| a.locked)
        || board.free.dimensions.iter().any(|d| d.locked)
        || board.texts.iter().any(|t| t.locked)
        || board.graphics.iter().any(|g| g.locked)
        || board.zones.iter().any(|z| z.locked)
}

/// Whether a track, an arc or a board line ends other than Round (#2575).
/// A drawing of another kind draws Round whatever it holds, but a stored
/// cap still needs the token, or an older build would drop it on save.
fn board_has_end_caps(board: &PcbBoard) -> bool {
    board
        .segments
        .iter()
        .any(|s| !s.attributes.end_cap.is_round())
        || board.free.arcs.iter().any(|a| !a.end_cap.is_round())
        || board.graphics.iter().any(|g| !g.end_cap.is_round())
}

/// Written while the board holds any 1.16 content ([`needs_1_16`]): a build
/// that knows only 1.15 would keep a placed part's cutouts and pockets on
/// save but cut none of them, so it opens 1.16 read-only. A board without
/// any keeps its token, byte for byte. 1.15 is #3323's token (the P1
/// batch); 1.16 follows it.
pub const SNXPCB_FORMAT_V1_16: &str = "snxpcb/1.16";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_16`] carries. One
/// rule for every 1.16 trigger: a placed footprint with a cutout or pocket
/// of its own (#3201), or a pad with an exact slotted drill (#3128), which a
/// 1.15 build would keep but cut as long as the pad.
fn needs_1_16(board: &PcbBoard) -> bool {
    board.has_footprint_cutouts() || board_has_drill_slots(board)
}

/// Whether a pad of `board`, placed or free, has an exact slotted drill.
fn board_has_drill_slots(board: &PcbBoard) -> bool {
    let slotted = |pad: &crate::pcb::Pad| pad.drill.as_ref().is_some_and(|d| d.slot.is_some());
    board
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .chain(&board.free.pads)
        .any(slotted)
}

/// Written while the board holds any 1.17 content ([`needs_1_17`]). A build
/// that knows only 1.16 would keep a track's tenting cells on save but open
/// the mask over the track, and would drop a pad mask or paste expansion
/// rule on save and make every opening the copper's size, so it opens 1.17
/// read-only. A board without any keeps its token, byte for byte.
pub const SNXPCB_FORMAT_V1_17: &str = "snxpcb/1.17";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_17`] carries. One
/// rule for every 1.17 trigger: a track tented on either side (#2581), or a
/// pad mask or paste expansion, a value rule in
/// `[board_options.mask_expansion]` or a placed pad's own `mask_expansion`
/// cell ([`crate::pcb_pad_mask::board_has_pad_mask`], #3228).
fn needs_1_17(board: &PcbBoard) -> bool {
    board.segments.iter().any(|s| s.attributes.has_tenting())
        || crate::pcb_pad_mask::board_has_pad_mask(board)
}

/// Written while a board sketch pattern numbers counter-clockwise from pin 1
/// ([`crate::sketch::SketchData::has_counter_clockwise_sweep`], mockup row
/// 221). A build that knows only 1.17 cannot read that sweep value, so it
/// opens the board read-only. A board without one keeps its token, byte for
/// byte.
pub const SNXPCB_FORMAT_V1_18: &str = "snxpcb/1.18";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_18`] carries.
fn needs_1_18(board: &PcbBoard) -> bool {
    board
        .sketch
        .as_ref()
        .is_some_and(|stored| stored.sketch.has_counter_clockwise_sweep())
}

/// Written while the board sets a pour clearance
/// ([`crate::pcb::PcbSetup::pour_clearance`], the Rules tab's Pour – Any,
/// #3479; DECISIONS 2026-12-03). A build that knows only 1.18 would drop the
/// key on save and fill the pours at the board clearance, so it opens the
/// board read-only. A board without one keeps its token, byte for byte.
pub const SNXPCB_FORMAT_V1_19: &str = "snxpcb/1.19";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_19`] carries.
fn needs_1_19(board: &PcbBoard) -> bool {
    board
        .setup
        .as_ref()
        .is_some_and(|setup| setup.has_pour_clearance())
}

/// Written while a board dimension is one of the #2906 kinds (diameter,
/// angular, baseline, datum, leader, centre mark) or sets a key only they
/// read (DECISIONS 2026-12-06). A shipped 1.19 build refuses such a board
/// at load (its kind has no fallback); from this build on, a kind it does
/// not know opens read-only. A board without one keeps its token, byte for
/// byte.
pub const SNXPCB_FORMAT_V1_20: &str = "snxpcb/1.20";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_20`] carries.
fn needs_1_20(board: &PcbBoard) -> bool {
    board
        .free
        .dimensions
        .iter()
        .any(super::board_dimension::dimension_uses_1_20_keys)
}

/// Written while a via, footprint pad or free pad has a ring removed
/// ([`crate::pcb_pad_rings::board_has_removed_rings`], Remove Unused Pad
/// Shapes, #3499; DECISIONS 2026-12-06). A build that knows only 1.20 would
/// keep the `removed_rings` cells on save but draw, check and export the
/// rings, so it opens the board read-only. A board without one keeps its
/// token, byte for byte.
pub const SNXPCB_FORMAT_V1_21: &str = "snxpcb/1.21";

/// Written while the board angle step is on
/// ([`crate::pcb_options::AngleStep`], `[board_options] angle_step`, #3672;
/// DECISIONS 2026-12-08). A build that knows only 1.21 would drop the step
/// on save, so it opens the board read-only. A board with the step Off
/// keeps its token, byte for byte. Code and tests name the token only
/// through this constant, so a renumber is this line and the docs.
pub const SNXPCB_FORMAT_V1_22: &str = "snxpcb/1.22";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_22`] carries.
fn needs_1_22(board: &PcbBoard) -> bool {
    board.options.angle_step.is_on()
}

/// Written while a board drawing is filled (`filled`, #4324). A build that
/// knows only 1.22 would drop the key on save and draw and export the
/// drawing as an outline, so it opens the board read-only. A board without
/// one keeps its token, byte for byte.
pub const SNXPCB_FORMAT_V1_23: &str = "snxpcb/1.23";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_23`] carries: a
/// drawing set filled, whatever its kind or layer, as the key is saved.
fn needs_1_23(board: &PcbBoard) -> bool {
    board.graphics.iter().any(|g| g.filled)
}

/// Written while a length-matching group sets a skew (`skew`, #4365). A
/// build that knows only 1.23 would drop the key on save and check no skew,
/// so it opens the board read-only. A board without one keeps its token,
/// byte for byte.
pub const SNXPCB_FORMAT_V1_24: &str = "snxpcb/1.24";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_24`] carries.
fn needs_1_24(board: &PcbBoard) -> bool {
    (board.options.length_groups.iter()).any(|g| g.skew_mm.is_some())
}

/// Written while a pour sets a neck width (`neck_width`, #4371). A build
/// that knows only 1.24 would drop the key on save and fill the pour with
/// its necks, so it opens the board read-only. A board without one keeps
/// its token, byte for byte. Code and tests name the token only through
/// this constant, so a renumber is this line and the docs.
pub const SNXPCB_FORMAT_POUR_NECKS: &str = "snxpcb/1.25";

/// Whether `board` holds content only [`SNXPCB_FORMAT_POUR_NECKS`] carries:
/// a pour with a neck width above 0 (a negative or non-finite width cuts
/// nothing and does not need it).
fn needs_pour_necks(board: &PcbBoard) -> bool {
    board
        .zones
        .iter()
        .any(|zone| zone.pour_neck_width_mm().is_some())
}

/// Written while a zone carries its own board-edge clearance
/// (`edge_clearance`, #4380). A build that knows only 1.25 would drop the
/// key on save and fill the pour to the board rule's gap, so it opens the
/// board read-only. A board without one keeps its token, byte for byte.
/// Code and tests name the token only through this constant.
pub const SNXPCB_FORMAT_V1_26: &str = "snxpcb/1.26";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_26`] carries: a
/// zone with an edge clearance set, whatever its kind, as the key is saved.
fn needs_1_26(board: &PcbBoard) -> bool {
    board.zones.iter().any(|z| z.edge_clearance.is_some())
}

/// Written while a keepout says what it keeps out (#4355): a keepout zone
/// with a set of its own, a keepout that forbids surface or drilled pads
/// alone, or a keepout a footprint owns. A build that knows only 1.27 would
/// read a partial keepout as all copper and would not see an owned one at
/// all, so it opens the board read-only. A board without any keeps its
/// token, byte for byte. Code and tests name the token only through this
/// constant; the number is the lowest free one and is settled at merge.
pub const SNXPCB_FORMAT_KEEPOUT_KINDS: &str = "snxpcb/1.28";

/// Whether `board` holds content only [`SNXPCB_FORMAT_KEEPOUT_KINDS`]
/// carries.
fn needs_keepout_kinds(board: &PcbBoard) -> bool {
    let pad_kinds = |k: &crate::sketch::attr::KeepoutKinds| k.no_smd_pads || k.no_th_pads;
    let sketch = (board.sketch.iter())
        .flat_map(|stored| stored.keepouts.iter())
        .any(|keepout| pad_kinds(&keepout.forbids));
    board.zones.iter().any(|zone| zone.has_keepout_kinds())
        || board.has_footprint_keepouts()
        || sketch
}

/// Written while a board string sets a face key (`font`, `bold`, `italic`,
/// `inverted`, `inverted_margin`, #4383). A build that knows only an older
/// token would drop the keys on save and write the string back in the
/// stroke font, so it opens the board read-only. A board without one keeps
/// its token, byte for byte. The number is the next free one after the
/// tokens other open changes plan; the final number is set at merge, and
/// code and tests name the token only through this constant.
pub const SNXPCB_FORMAT_V1_27: &str = "snxpcb/1.27";

/// Whether `board` holds content only [`SNXPCB_FORMAT_V1_27`] carries: a
/// string with any face key, as the keys are saved.
fn needs_1_27(board: &PcbBoard) -> bool {
    board.texts.iter().any(|text| !text.face.is_default())
}

/// Written while the board sets a legend clip or its clearance
/// (`[board_options.legend_clip]`, #4426). A build that knows only an older
/// token would drop the table on save and write the legend whole, so it
/// opens the board read-only. A board without one keeps its token, byte for
/// byte. 1.29, the next free number after #4414 took 1.28; code and tests
/// name the token only through this constant.
pub const SNXPCB_FORMAT_LEGEND_CLIP: &str = "snxpcb/1.29";

/// Whether `board` holds content only [`SNXPCB_FORMAT_LEGEND_CLIP`]
/// carries: a legend clip that is not off with no clearance.
fn needs_legend_clip(board: &PcbBoard) -> bool {
    !board.options.legend_clip.is_default()
}

/// Written while a pour holds the fill its source file stored
/// (`Zone::source_fill`, #4540). A build that knows only an older token
/// would keep the key on save but pour the copper itself, so it opens the
/// board read-only. A board without one keeps its token, byte for byte.
/// 1.30, the next free number after the legend clip took 1.29; code and
/// tests name the token only through this constant.
pub const SNXPCB_FORMAT_SOURCE_FILLS: &str = "snxpcb/1.30";

/// Whether `board` holds content only [`SNXPCB_FORMAT_SOURCE_FILLS`]
/// carries: a zone with a source fill, whatever its kind, as the key is
/// saved.
fn needs_source_fills(board: &PcbBoard) -> bool {
    board.zones.iter().any(|zone| zone.source_fill.is_some())
}

/// Written while a footprint pad has a connect style of its own
/// (`PadThermal::connect`, the 4th part of its `thermal` cell, #4559). A
/// build that knows only an older token would fail to read that cell, so this
/// token is what makes it open the board read-only instead. A board without
/// one keeps its token, byte for byte. 1.31, the next free number after the
/// source fills took 1.30; the number is settled at merge, and code and tests
/// name the token only through this constant.
pub const SNXPCB_FORMAT_PAD_CONNECT: &str = "snxpcb/1.31";

/// Whether `board` holds content only [`SNXPCB_FORMAT_PAD_CONNECT`]
/// carries: a footprint pad that does not inherit its connect style. A free
/// pad with one is refused on save, so it needs no token.
fn needs_pad_connect(board: &PcbBoard) -> bool {
    let mut pads = board.footprints.iter().flat_map(|fp| &fp.pads);
    pads.any(|pad| !pad.thermal.connect.is_inherit())
}

/// Written while a footprint's designator or comment sets a face key in its
/// property table (#4383, part 2). A build that knows only an older token
/// would drop keys nested in a footprint's typed property table on save, so
/// it would write the text back in the stroke font: it opens the board
/// read-only. A board without one keeps its token, byte for byte. 1.32, the
/// next free number after the pad connect style took 1.31; the number is
/// settled at merge, and code and tests name the token only through this
/// constant.
pub const SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES: &str = "snxpcb/1.32";

/// Whether `board` holds content only [`SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES`]
/// carries: a footprint's designator or comment with any face key, as the
/// keys are saved.
fn needs_footprint_text_faces(board: &PcbBoard) -> bool {
    (board.footprints.iter())
        .flat_map(|footprint| &footprint.properties)
        .any(|property| !property.face.is_default())
}

/// Written while a board string sets its own mirror (`mirrored`, #4503). A
/// build that knows only an older token would drop the key on save and
/// mirror the string by its layer's side again, so it opens the board
/// read-only. A board without one keeps its token, byte for byte. 1.33, the
/// next free number after the footprint text faces took 1.32; code and
/// tests name the token only through this constant.
pub const SNXPCB_FORMAT_BOARD_TEXT_MIRROR: &str = "snxpcb/1.33";

/// Whether `board` holds content only [`SNXPCB_FORMAT_BOARD_TEXT_MIRROR`]
/// carries: a string with a mirror of its own, either way, as the key is
/// saved.
fn needs_board_text_mirror(board: &PcbBoard) -> bool {
    board.texts.iter().any(|text| text.mirrored.is_some())
}

/// Written while a footprint's free text sets a face, inversion or mirror
/// key (#4582). A build that knows only an older token would drop the keys
/// nested in the footprint's drawing on save, so it opens the board
/// read-only. A board without any keeps its token, byte for byte. 1.34, the
/// next free number after the board string mirror took 1.33; code and
/// tests name the token only through this constant.
pub const SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT: &str = "snxpcb/1.34";

/// Whether `board` holds content only [`SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT`]
/// carries: a footprint drawing with any free-text key, as the keys are
/// saved.
fn needs_footprint_free_text(board: &PcbBoard) -> bool {
    (board.footprints.iter())
        .flat_map(|footprint| &footprint.graphics)
        .any(|graphic| !graphic.text_style.is_default())
}

/// Written while any board text face saves an inverted box size
/// (`inverted_box`, #4585): a board string's, a footprint designator's or
/// comment's, or a footprint free text's. A build that knows only an older
/// token would drop the key on save and draw the knockout as the ink grown
/// by its margin, so it opens the board read-only. A board without one
/// keeps its token, byte for byte. 1.35, the next free number after the
/// footprint free text took 1.34; code and tests name the token only
/// through this constant.
pub const SNXPCB_FORMAT_INVERTED_BOX: &str = "snxpcb/1.35";

/// Whether `board` holds content only [`SNXPCB_FORMAT_INVERTED_BOX`]
/// carries: a text face with a saved inverted box, as the key is saved.
fn needs_inverted_box(board: &PcbBoard) -> bool {
    let saved = |face: &crate::pcb_text_face::BoardTextFace| face.inverted_box.is_some();
    let footprint_faces = (board.footprints.iter()).any(|footprint| {
        (footprint.properties.iter()).any(|property| saved(&property.face))
            || (footprint.graphics.iter()).any(|graphic| saved(&graphic.text_style.face))
    });
    board.texts.iter().any(|text| saved(&text.face)) || footprint_faces
}

/// The token a save of `board` writes, from its content, highest need
/// first: a text face's saved inverted box needs
/// [`SNXPCB_FORMAT_INVERTED_BOX`]; a footprint free text's key needs
/// [`SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT`]; a string's own mirror needs
/// [`SNXPCB_FORMAT_BOARD_TEXT_MIRROR`];
/// a designator's or comment's face key needs
/// [`SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES`]; a pad's connect style needs
/// [`SNXPCB_FORMAT_PAD_CONNECT`]; a pour's source fill needs
/// [`SNXPCB_FORMAT_SOURCE_FILLS`]; a legend clip needs
/// [`SNXPCB_FORMAT_LEGEND_CLIP`]; a keepout with a set of its own or a
/// footprint's keepout needs [`SNXPCB_FORMAT_KEEPOUT_KINDS`]; a string's
/// face key needs [`SNXPCB_FORMAT_V1_27`]; a zone's own edge clearance
/// needs [`SNXPCB_FORMAT_V1_26`]; a pour neck width needs
/// [`SNXPCB_FORMAT_POUR_NECKS`]; a length group's skew needs
/// [`SNXPCB_FORMAT_V1_24`]; a filled
/// drawing needs [`SNXPCB_FORMAT_V1_23`]; a board angle
/// step needs [`SNXPCB_FORMAT_V1_22`]; a removed via
/// or pad ring needs [`SNXPCB_FORMAT_V1_21`]; a
/// #2906 dimension kind or key needs [`SNXPCB_FORMAT_V1_20`]; a
/// pour clearance on the board needs [`SNXPCB_FORMAT_V1_19`]; a
/// counter-clockwise pattern sweep needs [`SNXPCB_FORMAT_V1_18`]; a
/// tented track or a pad mask or paste expansion needs
/// [`SNXPCB_FORMAT_V1_17`]; a placed part's own cutout or pocket
/// [`SNXPCB_FORMAT_V1_16`]; any 1.15 content [`SNXPCB_FORMAT_V1_15`]; a
/// pocket depth [`SNXPCB_FORMAT_POCKETS`]; a board sketch's
/// linear suppression list or pour corners [`SNXPCB_FORMAT_V1_13`]; a
/// layout plan, a length-matching group, a teardrop rule or a shaped pour
/// (corners or hatch) [`SNXPCB_FORMAT_V1_12`]; a pour cutout, a
/// dimension look, drawn copper or an unfilled pour
/// [`SNXPCB_FORMAT_V1_11`],
/// stack materials [`SNXPCB_FORMAT_V1_10`], a shelved pour
/// [`SNXPCB_FORMAT_V1_9`], a stackup name, a
/// patterned baked target or a numbering sweep [`SNXPCB_FORMAT_V1_8`], the
/// board sketch targets [`SNXPCB_FORMAT_BOARD_SKETCH_TARGETS`], rooms
/// [`SNXPCB_FORMAT_ROOMS`], layer colours [`SNXPCB_FORMAT_LAYER_COLORS`],
/// anything else [`SNXPCB_FORMAT_V1`]. A board whose last such item is gone
/// goes back to the lower token.
pub fn snxpcb_token(board: &PcbBoard) -> &'static str {
    let sketch = board.sketch.as_ref().map(|stored| &stored.sketch);
    let patterned = sketch.is_some_and(|s| s.repeats_baked_target() || s.has_numbering_sweep());
    let targets = sketch.is_some_and(|s| s.carries_board_targets() || s.needs_format_1_2());
    let materials = board
        .stackup
        .as_ref()
        .is_some_and(|s| s.has_materials_data());
    let cutout = board.zones.iter().any(|zone| zone.is_pour_cutout());
    let unfilled = board.zones.iter().any(|zone| zone.is_unfilled_pour());
    let look = super::board_uses_dimension_style(board);
    let shaped = board.zones.iter().any(|zone| zone.has_pour_shape());
    let options = &board.options;
    if needs_inverted_box(board) {
        SNXPCB_FORMAT_INVERTED_BOX
    } else if needs_footprint_free_text(board) {
        SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT
    } else if needs_board_text_mirror(board) {
        SNXPCB_FORMAT_BOARD_TEXT_MIRROR
    } else if needs_footprint_text_faces(board) {
        SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES
    } else if needs_pad_connect(board) {
        SNXPCB_FORMAT_PAD_CONNECT
    } else if needs_source_fills(board) {
        SNXPCB_FORMAT_SOURCE_FILLS
    } else if needs_legend_clip(board) {
        SNXPCB_FORMAT_LEGEND_CLIP
    } else if needs_keepout_kinds(board) {
        SNXPCB_FORMAT_KEEPOUT_KINDS
    } else if needs_1_27(board) {
        SNXPCB_FORMAT_V1_27
    } else if needs_1_26(board) {
        SNXPCB_FORMAT_V1_26
    } else if needs_pour_necks(board) {
        SNXPCB_FORMAT_POUR_NECKS
    } else if needs_1_24(board) {
        SNXPCB_FORMAT_V1_24
    } else if needs_1_23(board) {
        SNXPCB_FORMAT_V1_23
    } else if needs_1_22(board) {
        SNXPCB_FORMAT_V1_22
    } else if crate::pcb_pad_rings::board_has_removed_rings(board) {
        SNXPCB_FORMAT_V1_21
    } else if needs_1_20(board) {
        SNXPCB_FORMAT_V1_20
    } else if needs_1_19(board) {
        SNXPCB_FORMAT_V1_19
    } else if needs_1_18(board) {
        SNXPCB_FORMAT_V1_18
    } else if needs_1_17(board) {
        SNXPCB_FORMAT_V1_17
    } else if needs_1_16(board) {
        SNXPCB_FORMAT_V1_16
    } else if needs_1_15(board) {
        SNXPCB_FORMAT_V1_15
    } else if board_has_pocket_data(board) {
        SNXPCB_FORMAT_POCKETS
    } else if needs_1_13(board) {
        SNXPCB_FORMAT_V1_13
    } else if shaped
        || !options.layout_plan.is_empty()
        || !options.length_groups.is_empty()
        || !options.teardrops.is_default()
    {
        SNXPCB_FORMAT_V1_12
    } else if cutout || look || unfilled || super::board_has_drawn_copper(board) {
        SNXPCB_FORMAT_V1_11
    } else if materials {
        SNXPCB_FORMAT_V1_10
    } else if board.zones.iter().any(|zone| zone.is_shelved_pour()) {
        SNXPCB_FORMAT_V1_9
    } else if patterned || board.stackup.as_ref().is_some_and(|s| s.name.is_some()) {
        SNXPCB_FORMAT_V1_8
    } else if targets {
        SNXPCB_FORMAT_BOARD_SKETCH_TARGETS
    } else if !board.rooms.is_empty() {
        SNXPCB_FORMAT_ROOMS
    } else if !board.options.layer_colors.is_empty() {
        SNXPCB_FORMAT_LAYER_COLORS
    } else {
        SNXPCB_FORMAT_V1
    }
}

/// `.snxpcb` version policy: a newer minor opens read-only. A save writes
/// the lowest token its content needs ([`snxpcb_token`]).
pub const SNXPCB_VERSION: FormatVersion = FormatVersion {
    current: SNXPCB_FORMAT_INVERTED_BOX,
    readable: &[
        "snxpcb/1",
        "snxpcb/1.1",
        "snxpcb/1.2",
        "snxpcb/1.3",
        SNXPCB_FORMAT_V1,
        SNXPCB_FORMAT_LAYER_COLORS,
        SNXPCB_FORMAT_ROOMS,
        SNXPCB_FORMAT_BOARD_SKETCH_TARGETS,
        SNXPCB_FORMAT_V1_8,
        SNXPCB_FORMAT_V1_9,
        SNXPCB_FORMAT_V1_10,
        SNXPCB_FORMAT_V1_11,
        SNXPCB_FORMAT_V1_12,
        SNXPCB_FORMAT_V1_13,
        SNXPCB_FORMAT_POCKETS,
        SNXPCB_FORMAT_V1_15,
        SNXPCB_FORMAT_V1_16,
        SNXPCB_FORMAT_V1_17,
        SNXPCB_FORMAT_V1_18,
        SNXPCB_FORMAT_V1_19,
        SNXPCB_FORMAT_V1_20,
        SNXPCB_FORMAT_V1_21,
        SNXPCB_FORMAT_V1_22,
        SNXPCB_FORMAT_V1_23,
        SNXPCB_FORMAT_V1_24,
        SNXPCB_FORMAT_POUR_NECKS,
        SNXPCB_FORMAT_V1_26,
        SNXPCB_FORMAT_V1_27,
        SNXPCB_FORMAT_KEEPOUT_KINDS,
        SNXPCB_FORMAT_LEGEND_CLIP,
        SNXPCB_FORMAT_SOURCE_FILLS,
        SNXPCB_FORMAT_PAD_CONNECT,
        SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES,
        SNXPCB_FORMAT_BOARD_TEXT_MIRROR,
        SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT,
        SNXPCB_FORMAT_INVERTED_BOX,
    ],
    newer_minor: NewerMinor::ReadOnly,
    missing: MissingToken::Refused,
};

/// [`FormatVersion::read`] for `.snxpcb`.
pub fn snxpcb_read(found: Option<&str>) -> Result<String, FormatVersionError> {
    SNXPCB_VERSION.read(found)
}

/// True when a board read as `token` opens read-only: a newer minor.
pub fn snxpcb_opens_read_only(token: &str) -> bool {
    SNXPCB_VERSION.is_newer_minor(token)
}

/// [`FormatVersion::refuse_save`] for `.snxpcb`.
pub fn snxpcb_refuse_save(source: &str) -> Result<(), FormatVersionError> {
    SNXPCB_VERSION.refuse_save(source)
}

#[cfg(test)]
#[path = "angle_step_token_tests.rs"]
mod angle_step_token_tests;
#[cfg(test)]
#[path = "board_text_face_token_tests.rs"]
mod board_text_face_token_tests;
#[cfg(test)]
#[path = "board_text_mirror_token_tests.rs"]
mod board_text_mirror_token_tests;
#[cfg(test)]
#[path = "edge_clearance_token_tests.rs"]
mod edge_clearance_token_tests;
#[cfg(test)]
#[path = "end_cap_format_tests.rs"]
mod end_cap_format_tests;
#[cfg(test)]
#[path = "footprint_free_text_token_tests.rs"]
mod footprint_free_text_token_tests;
#[cfg(test)]
#[path = "footprint_text_face_token_tests.rs"]
mod footprint_text_face_token_tests;
#[cfg(test)]
#[path = "graphic_fill_tests.rs"]
mod graphic_fill_tests;
#[cfg(test)]
#[path = "inverted_box_token_tests.rs"]
mod inverted_box_token_tests;
#[cfg(test)]
#[path = "item_lock_token_tests.rs"]
mod item_lock_token_tests;
#[cfg(test)]
#[path = "keepout_kinds_tests.rs"]
mod keepout_kinds_tests;
#[cfg(test)]
#[path = "legend_clip_token_tests.rs"]
mod legend_clip_token_tests;
#[cfg(test)]
#[path = "pour_neck_token_tests.rs"]
mod pour_neck_token_tests;
#[cfg(test)]
#[path = "source_fill_token_tests.rs"]
mod source_fill_token_tests;
#[cfg(test)]
#[path = "track_tenting_tests.rs"]
mod track_tenting_tests;
#[cfg(test)]
#[path = "via_protection_tests.rs"]
mod via_protection_tests;
