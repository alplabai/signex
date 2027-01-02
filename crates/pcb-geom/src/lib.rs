//! Board geometry in integer nanometres (#2174): the base that board
//! connectivity, ratsnest, hit-test and the design rule check
//! (`signex-drc`) are built on.
//!
//! The board model stays `f64` mm. Every value enters through
//! [`mm_to_nm`] / [`PointNm::from_mm`], which refuse a length the
//! geometry cannot hold, and leaves through [`nm_to_mm`]. Inside the crate
//! every coordinate is an `i64` nm and every product an `i128`. Why, and
//! how it relates to the `Distance` type of #1058: see
//! `docs/architecture/adr-0005-integer-nm-board-geometry.md`.
//!
//! Hit-testing reads the model, never the render output (#662).

mod area_touch;
mod arrange;
mod bare_hole;
mod board_text_glyphs;
mod board_text_shape;
mod body;
mod cff_cost;
mod cff_tables;
mod closed_path;
mod connections;
mod copper;
mod drawn_copper;
mod drill_slot;
mod end_cap;
mod extent;
mod fill_index;
mod fills_and_rats;
mod flip;
mod font_face;
mod footprint_copper;
mod free;
#[cfg(test)]
mod free_tests;
mod gloss;
mod glyph_lookup;
mod glyph_parts;
#[cfg(test)]
mod glyph_parts_tests;
mod graphic;
mod graphic_index;
mod index;
mod item_box;
mod keepout_area;
mod measure;
mod mst;
mod net_graph;
mod net_length;
mod net_report;
mod obstacle;
mod off_board;
mod pad_opening;
pub mod panel;
mod pick_filter;
mod piece_index;
mod pocket_copper;
mod pour_edit;
mod progress;
mod project_faces;
mod ratsnest;
mod rect;
mod region;
mod ring_cross;
pub mod route;
mod route_rats;
mod selection;
mod shape;
mod shape_cut;
mod shape_gap;
mod shape_overlap;
mod shape_polygon;
mod simple_region;
mod staging;
mod stats;
mod stitch;
mod stroke_font;
mod teardrop;
mod text;
mod text_frame;
#[cfg(test)]
mod tool_fixture;
mod track_follow;
mod transform;
mod truetype_glyphs;
mod turned_marquee;
mod union_find;
mod units;
mod via_barrel;
mod via_opening;
mod workers;
mod zone_fill;

pub use area_touch::shape_meets_area;
pub use arrange::{arrange_in_box, pack_in_box, placed_extent};
pub use board_text_glyphs::{
    FaceBytes, FaceLookup, FaceWanted, GlyphTarget, GlyphWork, MAX_GLYPH_PASSES, fill_glyphs,
    glyph_work, pick_face, put_glyphs,
};
pub use board_text_shape::{
    BoardTextInk, TextLine, board_text_ink, board_text_refusal, text_ink, text_refusal,
};
pub use body::{checked_body, courtyard_outline, footprint_body, is_courtyard, placed_box};
pub use closed_path::{PathRefusal, closed_path};
pub use connections::{ConnectionCounts, NetUnrouted, PadName, connection_counts};
pub use copper::{
    CheckedCopper, CopperItem, checked_copper, collect_copper, copper_layers, layer_bit,
    layer_mask, net_at, no_net_copper, pad_layers, pad_pieces, pad_pieces_full, pad_removed_layers,
    pieces_on, via_layers, via_pieces, via_pieces_full, via_removed_layers,
};
pub use drawn_copper::{
    DrawnCopperFault, board_graphic_copper, board_text_copper, board_text_silk, drawn_copper,
    footprint_text_copper,
};
pub use drill_slot::{pad_drill_slot, pad_hole_shape};
pub use end_cap::{board_graphic_strokes, piece_shape, square_ended};
pub use extent::{items_extent, items_named};
pub use fill_index::{FillGap, FillIndex};
pub use fills_and_rats::{
    FillsAndRats, fills_and_rats, fills_and_rats_keeping_edges_on, fills_and_rats_on,
};
pub use flip::{flip_footprint, rebind_bottom_footprint};
pub use font_face::{
    BoundedNames, MAX_FAMILY_NAMES, MAX_NAME_RECORD_BYTES, MAX_NAME_RECORDS, NamesCut,
    bounded_family_names, collection_offsets_fit, faces_in_file, font_system_families,
};
pub use footprint_copper::{
    FootprintCopperDrawing, footprint_copper_drawing, footprint_copper_drawings,
    footprint_copper_faults, footprint_drawn_copper, footprint_graphic, footprint_graphic_copper,
    free_text_index, free_text_name, placed_free_text,
};
pub use free::{
    ARC_CHORD_ERROR_MM, arc_is_copper, arc_shapes, dimension_shapes, free_copper_on,
    free_pad_shape, text_shape,
};
pub use gloss::{GlossDirections, GlossRules, Glossed, StrictGloss, gloss, gloss_with};
pub use glyph_parts::{glyph_cost_within_bounds, glyph_within_bounds, outline_glyph_within_bounds};
pub use graphic::{
    GraphicShape, PlacedGraphic, board_graphic_placement, board_text_placement, circle_radius,
    footprint_free_text, footprint_graphic_placement, is_polygon_token, solid_area,
};
pub use graphic_index::graphic_strokes;
pub use index::{
    BoardIndex, IndexedItem, ItemRef, ROOM_LABEL_HEIGHT_MM, ROOM_LABEL_INSET_MM, RectSelect,
    Rejected, item_by_uuid, room_label_box, track_shape, via_shape,
};
pub use item_box::item_box;
pub use keepout_area::board_keepouts;
pub use measure::{Span, edge_gap, outline_gap, shape_gap};
pub use mst::{Edge, euclidean_mst, spanning_forest};
pub use net_graph::{
    IslandCheck, NetGraph, NetNode, NodeKind, end_contacts, islands_match,
    islands_match_keeping_edges, net_graph, net_graph_all_rings, nodes_touch,
};
pub use net_length::{
    item_net, net_copper, net_items, net_members, net_routed_length_mm, nets_of, track_length_mm,
    tracks_length_mm, via_span,
};
pub use net_report::{NetReport, net_named, net_reports, net_reports_keeping_edges};
pub use off_board::{
    OffBoard, OffBoardPart, board_outline_polygon, body_overhang, distance_to_ring,
    off_board_footprints, parts_off_board,
};
pub use pad_opening::pad_openings_on;
pub use pick_filter::{PickFilter, PickKind};
pub use piece_index::PieceIndex;
pub use pocket_copper::{PocketCopper, pocket_copper, unresolved_pockets};
pub use pour_edit::{AreaShape, cut_area, slice_area};
pub use progress::total_routed_length_mm;
pub use project_faces::{
    ListedFile, MAX_FACES_PER_FILE, ProjectFace, listed_family, project_face_lookup, project_faces,
};
pub use ratsnest::{RatLine, ratsnest, ratsnest_with_copper, ratsnest_with_fills};
pub use rect::RectNm;
pub use region::{
    OFFSET_ARC_POINTS, Polygon, changed_area, chord_sag, difference, drawn_or_normalised,
    fill_rings, hole_free_pieces, intersection, normalised, offset, twice_signed_area, union,
};
pub use route_rats::{RouteRats, route_rats};
pub use selection::{
    ClickMode, LayerOrder, LayerPlace, Selection, marquee_mode, marquee_select, pick,
    pick_filtered, pick_stack, pick_under_texts, pick_under_texts_bodies,
};
pub use shape::Shape;
pub use shape_cut::CutShape;
pub use shape_gap::Separation;
pub use shape_polygon::ccw_ring;
pub use staging::{Staging, footprint_extent, stage, stage_up};
pub use stats::BoardStats;
pub use stitch::{StitchSpec, stitch_points, stitch_spec_mm};
pub use stroke_font::{
    TEXT_STROKE_EM, justify_start_mm, stroke_text_width_mm, text_stroke_width_mm, text_strokes,
    text_strokes_within,
};
pub use teardrop::{Teardrop, TeardropPlan, teardrops};
pub use text::{
    BoardTextField, FootprintText, TextPlacement, footprint_text, footprint_texts,
    is_board_text_key, justified_centre, local_text_position, local_text_rotation, property_index,
    property_text_layer, property_text_placement, property_text_size_mm, shown_footprint_texts,
    text_box,
};
pub use text_frame::{
    FrameLine, TEXT_FRAME_ADVANCE_EM, TEXT_FRAME_LINE_PITCH_EM, TEXT_FRAME_MARGIN_EM,
    text_frame_lines, text_frame_size_mm, wrap as wrap_text_frame,
};
pub use track_follow::{
    ARC_FOLLOW_MAX_GROWTH, ArcEnds, ArcFollowFault, TrackEnds, arcs_on_moved, arcs_on_pads,
    arcs_on_vias, stretch_rule, tracks_on_pads, tracks_on_tracks, tracks_on_vias,
};
pub use transform::{Placement, Side, pad_shape, pad_world_center, pad_world_rotation_deg};
pub use truetype_glyphs::{
    GLYPH_TOLERANCE_MM, GlyphFault, MAX_BOARD_GLYPH_POINTS, MAX_GLYPH_POINTS, draw_glyphs,
    draw_glyphs_counted, glyph_charge,
};
pub use turned_marquee::{turned_marquee_corners, turned_marquee_mode, turned_marquee_select};
pub use union_find::UnionFind;
pub use units::{GeomError, MAX_ABS_NM, NM_PER_MM, PointNm, mm_to_nm, nm_to_mm};
pub use via_barrel::{net_matched_length_mm, net_via_barrels_measurable, net_via_barrels_mm};
pub use via_opening::{ViaMaskOpening, via_mask_opening};
pub use workers::{OneWorker, Workers, both_on, results_on};
pub use zone_fill::{
    EdgeGaps, FailedFill, FillPlan, MissingFills, Unfilled, ZoneFill, ZoneFills, pour_fill_order,
    shaped_outline_mm, source_fills_touched, zone_area, zone_area_pieces, zone_fills,
    zone_fills_after, zone_fills_after_keeping_edges, zone_fills_after_keeping_edges_on,
    zone_fills_after_on, zone_fills_for_output, zone_fills_for_output_keeping_edges,
    zone_fills_keeping_edges, zone_fills_of_nets, zone_fills_of_nets_keeping_edges,
    zones_affected_by,
};
