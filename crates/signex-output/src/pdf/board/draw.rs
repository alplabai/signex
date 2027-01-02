//! The drawing of one printed board page: the chosen sets' copper, pads,
//! vias, drawings and texts, then the drill holes, the outline and the
//! title block.

use std::collections::HashSet;

use pcb_geom::{GraphicShape, PlacedGraphic, PointNm, Polygon, ZoneFills, nm_to_mm};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_layer::{BoardSide, CopperLayer, PcbLayer};
use signex_types::schematic::greyed_ink;
use uuid::Uuid;

use super::super::font::{PdfFont, best_alias_for_text, normalize_pdf_text, text_advance_pt};
use super::super::surface::PdfSurface;
use super::frame::{MARGIN_MM, TITLE_BLOCK_MM};
use super::{BoardLayerSet, BoardPrintOptions, PageFrame};
use crate::assembly::AssemblyInk;
use crate::assembly::not_fitted;
use crate::pdf::MM_TO_PT;

pub(crate) type Rgb = (f32, f32, f32);
pub(crate) type Pt = (f32, f32);

const BLACK: Rgb = (0.0, 0.0, 0.0);
const PAPER: Rgb = (1.0, 1.0, 1.0);
/// The thinnest line a page draws, so a hairline still prints.
const MIN_LINE_PT: f32 = 0.25;
/// The stroke of a pour's or rule area's outline, board mm.
const ZONE_EDGE_MM: f64 = 0.1;
/// Points per quarter turn of a round pad or via.
const ROUND_STEPS: usize = 8;
/// The sets in the order they are drawn: the top side last, on top.
const DRAW_ORDER: [BoardLayerSet; 4] = [
    BoardLayerSet::Mechanical,
    BoardLayerSet::Inner,
    BoardLayerSet::Bottom,
    BoardLayerSet::Top,
];

/// The ink of a set on white paper; black in monochrome.
fn ink(set: BoardLayerSet, monochrome: bool) -> Rgb {
    if monochrome {
        return BLACK;
    }
    match set {
        BoardLayerSet::Top => (0.78, 0.12, 0.12),
        BoardLayerSet::Bottom => (0.12, 0.27, 0.78),
        BoardLayerSet::Inner => (0.10, 0.52, 0.22),
        BoardLayerSet::Mechanical => (0.50, 0.10, 0.55),
        // Drawn by `assembly::page` in the drawing's own inks; never here.
        BoardLayerSet::AssemblyTop | BoardLayerSet::AssemblyBottom => (0.35, 0.35, 0.35),
    }
}

/// The sets a page prints and the footprints it marks not fitted (#3376).
pub(super) struct Marked<'a> {
    pub(super) sets: &'a [BoardLayerSet],
    pub(super) not_fitted: &'a HashSet<Uuid>,
}

/// A set's ink, and the ink of a not-fitted footprint's pads and drawings:
/// faint, moved toward the paper as a sheet greys a not-fitted part; the
/// same black in monochrome.
#[derive(Clone, Copy)]
struct SetInk {
    full: Rgb,
    faint: Rgb,
}

impl SetInk {
    fn of(set: BoardLayerSet, monochrome: bool) -> Self {
        let full = ink(set, monochrome);
        if monochrome {
            return Self { full, faint: full };
        }
        let [r, g, b] = greyed_ink([full.0, full.1, full.2], [PAPER.0, PAPER.1, PAPER.2]);
        Self {
            full,
            faint: (r, g, b),
        }
    }
}

/// Draw `sets` of `board` on the page `frame` describes, every part fitted.
#[cfg(test)]
pub(super) fn page(
    s: &mut PdfSurface<'_>,
    board: &PcbBoard,
    fills: &ZoneFills,
    options: &BoardPrintOptions,
    frame: &PageFrame,
    sets: &[BoardLayerSet],
) {
    let not_fitted = HashSet::new();
    let marked = Marked {
        sets,
        not_fitted: &not_fitted,
    };
    page_marked(s, board, fills, options, frame, &marked);
}

/// Draw `marked`'s sets of `board` on the page `frame` describes.
pub(super) fn page_marked(
    s: &mut PdfSurface<'_>,
    board: &PcbBoard,
    fills: &ZoneFills,
    options: &BoardPrintOptions,
    frame: &PageFrame,
    marked: &Marked<'_>,
) {
    let sets = marked.sets;
    // Round caps and joins, so a bent track has no notch.
    s.raw_operator("1 J 1 j\n");
    for set in DRAW_ORDER.into_iter().filter(|set| sets.contains(set)) {
        let ink = SetInk::of(set, options.monochrome);
        draw_set(s, board, fills, frame, set, ink, marked.not_fitted);
    }
    let copper = sets.iter().any(|set| copper_mask(*set) != 0);
    if options.drill_marks && copper {
        drill_holes(s, board, frame);
    }
    not_fitted_crosses(s, board, frame, marked, options.monochrome);
    if options.outline {
        let edge = ink(BoardLayerSet::Mechanical, options.monochrome);
        let ring: Vec<Pt> = board
            .outline
            .iter()
            .map(|p| frame.to_pt(p.x, p.y))
            .collect();
        stroke(s, &ring, true, frame.length_pt(0.1), edge);
    }
}

/// The copper layers of `set` as a `pcb_geom` layer mask.
fn copper_mask(set: BoardLayerSet) -> u32 {
    CopperLayer::all()
        .filter(|c| set.contains(PcbLayer::Copper(*c)))
        .fold(0, |mask, c| mask | (1 << pcb_geom::layer_bit(c)))
}

fn on_set(set: BoardLayerSet, layer: &str) -> bool {
    parse_pcb_layer(layer).is_some_and(|l| set.contains(l))
}

/// The cross over each not-fitted footprint whose side a set of the page
/// prints (Top Side, Bottom Side), over the copper and drill holes.
fn not_fitted_crosses(
    s: &mut PdfSurface<'_>,
    board: &PcbBoard,
    frame: &PageFrame,
    marked: &Marked<'_>,
    monochrome: bool,
) {
    let sides: Vec<BoardSide> = [
        (BoardLayerSet::Top, BoardSide::Top),
        (BoardLayerSet::Bottom, BoardSide::Bottom),
    ]
    .into_iter()
    .filter(|(set, _)| marked.sets.contains(set))
    .map(|(_, side)| side)
    .collect();
    let width = frame.length_pt(not_fitted::CROSS_STROKE_MM);
    let rgb = AssemblyInk::NotFitted.rgb(monochrome);
    for [a, b] in not_fitted::crosses_on(board, marked.not_fitted, &sides) {
        let ends = [frame.to_pt(a.x, a.y), frame.to_pt(b.x, b.y)];
        stroke(s, &ends, false, width, rgb);
    }
}

/// Each piece of a pad or via on the page's copper `mask`, filled.
fn fill_pieces<E>(
    s: &mut PdfSurface<'_>,
    frame: &PageFrame,
    pieces: Result<Vec<(u32, pcb_geom::Shape)>, E>,
    mask: u32,
    rgb: Rgb,
) {
    let mm = |p: PointNm| frame.to_pt(nm_to_mm(p.x), nm_to_mm(p.y));
    for shape in pcb_geom::pieces_on(pieces.unwrap_or_default(), mask) {
        let ring: Vec<Pt> = shape.ring(ROUND_STEPS).into_iter().map(mm).collect();
        fill(s, &[ring], rgb);
    }
}

fn draw_set(
    s: &mut PdfSurface<'_>,
    board: &PcbBoard,
    fills: &ZoneFills,
    frame: &PageFrame,
    set: BoardLayerSet,
    ink: SetInk,
    not_fitted: &HashSet<Uuid>,
) {
    let mm = |p: PointNm| frame.to_pt(nm_to_mm(p.x), nm_to_mm(p.y));
    let rgb = ink.full;
    let footprint_ink = |fp: &Footprint| {
        if not_fitted.contains(&fp.uuid) {
            ink.faint
        } else {
            rgb
        }
    };
    draw_zones(s, board, fills, frame, set, rgb);
    for track in board.segments.iter().filter(|t| on_set(set, &t.layer)) {
        let ends = [
            frame.to_pt(track.start.x, track.start.y),
            frame.to_pt(track.end.x, track.end.y),
        ];
        let width = frame.length_pt(track.width);
        stroke_capped(s, &ends, width, rgb, track.attributes.end_cap);
    }
    // Free arcs (#2373) along their chords, ending in their cap (#2575).
    for arc in board.free.arcs.iter().filter(|a| on_set(set, &a.layer)) {
        let points: Vec<Pt> = arc
            .points(pcb_geom::ARC_CHORD_ERROR_MM)
            .into_iter()
            .map(|p| frame.to_pt(p.x, p.y))
            .collect();
        let width = frame.length_pt(arc.width.abs());
        stroke_capped(s, &points, width, rgb, arc.end_cap);
    }
    let mask = copper_mask(set);
    if mask != 0 {
        // Each pad and via at its size on this page's layers (#2401); a
        // not-fitted footprint's pads faint (#3376). A layer whose ring was
        // removed (#3499) has no copper of it, as in the Gerber: only the
        // drill hole shows there.
        for fp in &board.footprints {
            let pad_ink = footprint_ink(fp);
            for pad in &fp.pads {
                let on = mask & !pcb_geom::pad_removed_layers(fp, pad);
                fill_pieces(s, frame, pcb_geom::pad_pieces(fp, pad), on, pad_ink);
            }
        }
        for via in &board.vias {
            let on = mask & !pcb_geom::via_removed_layers(via);
            fill_pieces(s, frame, pcb_geom::via_pieces(via), on, rgb);
        }
    }
    for fp in &board.footprints {
        let drawing_ink = footprint_ink(fp);
        for graphic in fp.graphics.iter().filter(|g| on_set(set, &g.layer)) {
            if let Ok(Some(placed)) = pcb_geom::footprint_graphic_placement(fp, graphic) {
                let text = (graphic.text.as_str(), graphic.font_size);
                draw_graphic(s, frame, &placed, drawing_ink, text);
            }
        }
        // The designator and comment (#2368), placed as the board draws them.
        for text in pcb_geom::footprint_texts(fp) {
            if !set.contains(text.layer) {
                continue;
            }
            // Glyphs and an inverted box as filled paths, as a board
            // string's (#4383); a text the geometry refuses draws nothing,
            // as on the canvas and in the Gerber.
            match text.ink() {
                Ok(pcb_geom::BoardTextInk::Filled(areas)) => {
                    for area in &areas {
                        fill(s, &polygon_rings(frame, area), rgb);
                    }
                }
                Ok(pcb_geom::BoardTextInk::Strokes { .. }) => {
                    justified_label(s, frame, &text, rgb);
                }
                Err(_) => {}
            }
        }
    }
    for graphic in board.graphics.iter().filter(|g| on_set(set, &g.layer)) {
        let cap = graphic.drawn_end_cap();
        match pcb_geom::board_graphic_placement(graphic) {
            Ok(Some(PlacedGraphic {
                shape: GraphicShape::Line { a, b },
                width,
                ..
            })) if !cap.is_round() => {
                let width = frame.length_pt(nm_to_mm(width));
                stroke_capped(s, &[mm(a), mm(b)], width, rgb, cap);
            }
            Ok(Some(placed)) => draw_graphic(s, frame, &placed, rgb, ("", 0.0)),
            _ => {}
        }
        // A text frame's lines (#2424), placed as the board draws them.
        let size = pcb_geom::text_frame_size_mm(graphic);
        for line in pcb_geom::text_frame_lines(graphic).unwrap_or_default() {
            let at = line.placement.anchor;
            let at = (nm_to_mm(at.x), nm_to_mm(at.y));
            label(
                s,
                frame,
                at,
                line.placement.rotation_deg,
                &line.text,
                size,
                rgb,
            );
        }
    }
    for text in board.texts.iter().filter(|t| on_set(set, &t.layer)) {
        // TrueType glyphs and an inverted box are drawn as filled paths, the
        // same areas the Gerber writes; no font is embedded (#4383).
        // A string the geometry refuses draws nothing, never stroke text
        // in place of its face.
        match pcb_geom::board_text_ink(text) {
            Ok(pcb_geom::BoardTextInk::Filled(areas)) => {
                for area in &areas {
                    fill(s, &polygon_rings(frame, area), rgb);
                }
                continue;
            }
            Ok(pcb_geom::BoardTextInk::Strokes { .. }) => {}
            Err(_) => continue,
        }
        if let Ok(placement) = pcb_geom::board_text_placement(text) {
            let at = placement.anchor;
            label(
                s,
                frame,
                (nm_to_mm(at.x), nm_to_mm(at.y)),
                placement.rotation_deg,
                &text.text,
                text.font_size,
                rgb,
            );
        }
    }
}

/// The zones of `set`, as the canvas draws them: a pour's computed copper
/// (clear of other nets) with its outline stroked, a rule area or keepout
/// as its outline alone, any other zone filled solid.
pub(super) fn draw_zones(
    s: &mut PdfSurface<'_>,
    board: &PcbBoard,
    fills: &ZoneFills,
    frame: &PageFrame,
    set: BoardLayerSet,
    rgb: Rgb,
) {
    let edge = frame.length_pt(ZONE_EDGE_MM);
    for (index, zone) in board.zones.iter().enumerate() {
        if !on_set(set, &zone.layer) {
            continue;
        }
        let outline: Vec<Pt> = zone.outline.iter().map(|p| frame.to_pt(p.x, p.y)).collect();
        if zone.is_rule_area() {
            stroke(s, &outline, true, edge, rgb);
        } else if zone.is_pour() {
            for piece in fills.of(index).map_or(&[][..], |f| f.pieces.as_slice()) {
                fill(s, &polygon_rings(frame, piece), rgb);
            }
            stroke(s, &outline, true, edge, rgb);
        } else {
            solid_zone(s, zone, frame, rgb);
        }
    }
}

/// A solid zone filled as the copper the Gerbers write (#4266): its outline
/// and usable holes as drawn, or, when the outline crosses itself or holds
/// no area, the area pcb-geom reads (`crate::fill_area`).
fn solid_zone(s: &mut PdfSurface<'_>, zone: &signex_types::pcb::Zone, frame: &PageFrame, rgb: Rgb) {
    let holes = (zone.usable_holes().into_iter()).filter_map(|hole| zone.holes.get(hole));
    let rings_mm: Vec<Vec<(f64, f64)>> = std::iter::once(&zone.outline)
        .chain(holes)
        .map(|ring| ring.iter().map(|p| (p.x, p.y)).collect())
        .collect();
    let to_page =
        |ring: &[(f64, f64)]| -> Vec<Pt> { ring.iter().map(|&(x, y)| frame.to_pt(x, y)).collect() };
    match crate::fill_area::area_rings(&rings_mm, 1e6) {
        None => {
            let rings: Vec<Vec<Pt>> = rings_mm.iter().map(|ring| to_page(ring)).collect();
            fill(s, &rings, rgb);
        }
        Some(pieces) => {
            for piece in pieces {
                let rings: Vec<Vec<Pt>> = piece.iter().map(|ring| to_page(ring)).collect();
                fill(s, &rings, rgb);
            }
        }
    }
}

/// A computed copper area's outer ring and holes on the page.
fn polygon_rings(frame: &PageFrame, polygon: &Polygon) -> Vec<Vec<Pt>> {
    let ring = |points: &[PointNm]| -> Vec<Pt> {
        points
            .iter()
            .map(|p| frame.to_pt(nm_to_mm(p.x), nm_to_mm(p.y)))
            .collect()
    };
    std::iter::once(ring(&polygon.outer))
        .chain(polygon.holes.iter().map(|h| ring(h)))
        .collect()
}

/// One placed drawing; `text` is a text drawing's string and size in mm.
fn draw_graphic(
    s: &mut PdfSurface<'_>,
    frame: &PageFrame,
    placed: &PlacedGraphic,
    rgb: Rgb,
    text: (&str, f64),
) {
    let mm = |p: PointNm| frame.to_pt(nm_to_mm(p.x), nm_to_mm(p.y));
    let width = frame.length_pt(nm_to_mm(placed.width));
    match &placed.shape {
        GraphicShape::Line { a, b } => stroke(s, &[mm(*a), mm(*b)], false, width, rgb),
        GraphicShape::Arc {
            center,
            radius,
            start_deg,
            sweep_deg,
        } => {
            let points = arc_points(*center, *radius, *start_deg, *sweep_deg);
            let points: Vec<Pt> = points.into_iter().map(mm).collect();
            stroke(s, &points, false, width, rgb);
        }
        GraphicShape::Circle { center, radius } => {
            let points: Vec<Pt> = arc_points(*center, *radius, 0.0, 360.0)
                .into_iter()
                .map(mm)
                .collect();
            if placed.filled {
                fill(s, &[points], rgb);
            } else {
                stroke(s, &points, true, width, rgb);
            }
        }
        GraphicShape::Polygon { points } => {
            let points: Vec<Pt> = points.iter().copied().map(mm).collect();
            if placed.filled {
                fill(s, &[points], rgb);
            } else {
                stroke(s, &points, true, width, rgb);
            }
        }
        GraphicShape::Text(placement) => {
            let at = placement.anchor;
            let (string, size) = text;
            label(
                s,
                frame,
                (nm_to_mm(at.x), nm_to_mm(at.y)),
                placement.rotation_deg,
                string,
                size,
                rgb,
            );
        }
    }
}

/// Points along an arc in the model's axes, about one every 10 degrees.
fn arc_points(center: PointNm, radius: i64, start_deg: f64, sweep_deg: f64) -> Vec<PointNm> {
    let steps = ((sweep_deg.abs() / 10.0).ceil() as usize).clamp(2, 72);
    (0..=steps)
        .map(|i| {
            let t = (start_deg + sweep_deg * i as f64 / steps as f64).to_radians();
            PointNm::new(
                center.x + (radius as f64 * t.cos()).round() as i64,
                center.y + (radius as f64 * t.sin()).round() as i64,
            )
        })
        .collect()
}

/// Every pad and via hole as an open (paper) disc.
fn drill_holes(s: &mut PdfSurface<'_>, board: &PcbBoard, frame: &PageFrame) {
    for fp in &board.footprints {
        for pad in &fp.pads {
            let Some(drill) = pad.drill.as_ref().filter(|d| d.diameter > 0.0) else {
                continue;
            };
            if let Ok(center) = pcb_geom::pad_world_center(fp, pad) {
                let at = (nm_to_mm(center.x), nm_to_mm(center.y));
                disc(s, frame, at, drill.diameter / 2.0, PAPER);
            }
        }
    }
    for via in board.vias.iter().filter(|v| v.drill > 0.0) {
        disc(
            s,
            frame,
            (via.position.x, via.position.y),
            via.drill / 2.0,
            PAPER,
        );
    }
}

fn disc(s: &mut PdfSurface<'_>, frame: &PageFrame, at: (f64, f64), radius_mm: f64, rgb: Rgb) {
    if !(radius_mm.is_finite() && radius_mm > 0.0) {
        return;
    }
    let ring: Vec<Pt> = (0..36)
        .map(|i| {
            let t = (i as f64 * 10.0).to_radians();
            frame.to_pt(at.0 + radius_mm * t.cos(), at.1 + radius_mm * t.sin())
        })
        .collect();
    fill(s, &[ring], rgb);
}

/// Fill `rings` as one even-odd area: an outline and its holes.
pub(crate) fn fill(s: &mut PdfSurface<'_>, rings: &[Vec<Pt>], rgb: Rgb) {
    let rings: Vec<&Vec<Pt>> = rings.iter().filter(|r| r.len() >= 3).collect();
    if rings.is_empty() {
        return;
    }
    s.set_fill_color(rgb.0, rgb.1, rgb.2);
    for ring in rings {
        path(s, ring, true);
    }
    s.raw_operator("f*\n");
}

pub(crate) fn stroke(s: &mut PdfSurface<'_>, points: &[Pt], closed: bool, width_pt: f32, rgb: Rgb) {
    if points.len() < 2 {
        return;
    }
    s.set_stroke_color(rgb.0, rgb.1, rgb.2);
    s.set_stroke_width(width_pt.max(MIN_LINE_PT));
    path(s, points, closed);
    s.raw_operator("S\n");
}

/// An open stroke that ends in `cap` (#2575): the page's round cap, or for
/// this stroke alone PDF's projecting square cap (Square, half the width
/// past each end) or butt cap (Flat).
fn stroke_capped(s: &mut PdfSurface<'_>, points: &[Pt], width_pt: f32, rgb: Rgb, cap: EndCap) {
    let style = match cap {
        EndCap::Round => None,
        EndCap::Square => Some("2 J\n"),
        EndCap::Flat => Some("0 J\n"),
    };
    if let Some(op) = style {
        s.raw_operator(op);
    }
    stroke(s, points, false, width_pt, rgb);
    if style.is_some() {
        s.raw_operator("1 J\n");
    }
}

fn path(s: &mut PdfSurface<'_>, points: &[Pt], closed: bool) {
    for (i, (x, y)) in points.iter().enumerate() {
        let op = if i == 0 { "m" } else { "l" };
        s.raw_operator(&format!("{x} {y} {op}\n"));
    }
    if closed {
        s.raw_operator("h\n");
    }
}

/// A footprint text, its line laid in the page font and justified on its
/// anchor as `pcb_geom` places it.
fn justified_label(
    s: &mut PdfSurface<'_>,
    frame: &PageFrame,
    text: &pcb_geom::FootprintText,
    rgb: Rgb,
) {
    let content = normalize_pdf_text(&text.content);
    let alias = best_alias_for_text(PdfFont::RobotoRegular.alias(), &content);
    let size_pt = frame.length_pt(text.size_mm);
    let pt_per_mm = frame.length_pt(1.0);
    if !(pt_per_mm.is_finite() && pt_per_mm > 0.0) {
        return;
    }
    let width_mm = f64::from(text_advance_pt(alias, &content, size_pt) / pt_per_mm);
    let Ok(centre) = pcb_geom::justified_centre(&text.placement, text.justify, width_mm) else {
        return;
    };
    label(
        s,
        frame,
        (nm_to_mm(centre.x), nm_to_mm(centre.y)),
        text.placement.rotation_deg,
        &text.content,
        text.size_mm,
        rgb,
    );
}

/// A text centred on `at` (model mm), `size_mm` high, turned by
/// `rotation_deg`. Too small to read, it is left out.
pub(crate) fn label(
    s: &mut PdfSurface<'_>,
    frame: &PageFrame,
    at: (f64, f64),
    rotation_deg: f64,
    text: &str,
    size_mm: f64,
    rgb: Rgb,
) {
    let size = frame.length_pt(size_mm);
    let text = normalize_pdf_text(text);
    if text.trim().is_empty() || !(size.is_finite() && size >= 1.0) {
        return;
    }
    let alias = best_alias_for_text(PdfFont::RobotoRegular.alias(), &text);
    // Model y runs down the page, so a turn reads the other way round
    // unless the page is mirrored as well.
    let turn = if frame.mirrored() {
        rotation_deg
    } else {
        -rotation_deg
    };
    let (sin, cos) = (
        turn.to_radians().sin() as f32,
        turn.to_radians().cos() as f32,
    );
    let half_w = text_advance_pt(alias, &text, size) / 2.0;
    let rise = size * 0.35;
    let (x, y) = frame.to_pt(at.0, at.1);
    let start = (x - half_w * cos + rise * sin, y - half_w * sin - rise * cos);
    s.set_fill_color(rgb.0, rgb.1, rgb.2);
    s.text_at_rotated(start.0, start.1, alias, size, &text, turn as f32);
}

/// What a page's title block says.
pub(crate) struct TitleBlock<'a> {
    pub title: &'a str,
    pub label: &'a str,
    /// Page mm per board mm.
    pub scale: f64,
    /// This page and the page count.
    pub page: (usize, usize),
}

/// The title block: a framed strip under the drawing with the board name,
/// the page's sets, the scale and the page number.
pub(crate) fn title_block(
    s: &mut PdfSurface<'_>,
    frame: &PageFrame,
    block: &TitleBlock<'_>,
    monochrome: bool,
) {
    let (page_w, _) = frame.page_pt();
    let margin = (MARGIN_MM * MM_TO_PT) as f32;
    let height = (TITLE_BLOCK_MM * MM_TO_PT) as f32;
    let (left, right) = (margin, page_w - margin);
    let (bottom, top) = (margin, margin + height);
    let line = if monochrome {
        BLACK
    } else {
        (0.25, 0.25, 0.25)
    };
    let rect = [(left, bottom), (right, bottom), (right, top), (left, top)];
    stroke(s, &rect, true, 0.6, line);
    s.set_fill_color(0.0, 0.0, 0.0);
    let bold = PdfFont::RobotoBold.alias();
    let regular = PdfFont::RobotoRegular.alias();
    let title = normalize_pdf_text(block.title);
    let label = normalize_pdf_text(block.label);
    let pad = 6.0;
    s.text_at(
        left + pad,
        top - 15.0,
        best_alias_for_text(bold, &title),
        11.0,
        &title,
    );
    s.text_at(
        left + pad,
        bottom + 9.0,
        best_alias_for_text(regular, &label),
        9.0,
        &label,
    );
    let scale = scale_text(block.scale);
    let page = format!("{} / {}", block.page.0, block.page.1);
    for (text, y) in [(scale, top - 15.0), (page, bottom + 9.0)] {
        let w = text_advance_pt(regular, &text, 9.0);
        s.text_at(right - pad - w, y, regular, 9.0, &text);
    }
}

/// `1:1`, `1:2.5` for a reduction, `2:1` for an enlargement.
pub(super) fn scale_text(scale: f64) -> String {
    let short = |v: f64| {
        let text = format!("{v:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if !(scale.is_finite() && scale > 0.0) {
        return "-".to_string();
    }
    if scale >= 1.0 {
        format!("{}:1", short(scale))
    } else {
        format!("1:{}", short(1.0 / scale))
    }
}
