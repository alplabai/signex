//! Board and footprint text as Gerber strokes (#2368): designators and
//! comments, a footprint's text drawings, board strings and text frame
//! lines, each written in the board stroke font (`pcb_geom::text_strokes`)
//! on the image of its layer, placed as the canvas places it.

use pcb_geom::{GeomError, GraphicShape, PointNm, TextPlacement, mm_to_nm};
use signex_types::pcb::{Footprint, PCB_DEFAULT_TEXT_SIZE_MM, PcbBoard};
use signex_types::schematic::HAlign;

use super::collect::{Images, board_drawing_function, graphic_function};
use super::frame::FabFrame;
use super::layers::{CopperStack, FabLayer};
use super::marks::{Attributes, Function, Mark, Step};
use super::net_names::NetNames;
use super::notes::{DrawnCopperItem, Tally};

/// One text to write.
struct Line<'a> {
    content: &'a str,
    at: TextPlacement,
    size_mm: f64,
    justify: HAlign,
    /// The longest the line may be, mm: a text frame line is condensed to
    /// its box.
    room_mm: Option<f64>,
    /// A board string or text frame line (#2883), a footprint's text
    /// drawing (#2912) or its designator or comment (#4383): conductor on
    /// copper.
    conducts: bool,
    /// The net its conductor is on: a footprint text's own pad's (#2912).
    net: Option<String>,
}

/// Every text of `board` on a fabrication layer, as strokes on its image.
/// A text the geometry refuses is tallied as skipped.
pub(crate) fn texts(
    images: &mut Images,
    (board, names): (&PcbBoard, &NetNames),
    stack: &CopperStack,
    frame: FabFrame,
    tally: &mut Tally,
) {
    for footprint in &board.footprints {
        // A footprint that cannot be placed was tallied with its drawings.
        if pcb_geom::Placement::of_footprint(footprint).is_err() {
            continue;
        }
        footprint_field_texts(images, footprint, stack, frame, tally);
        footprint_text_drawings(images, names, footprint, stack, frame, tally);
    }
    for graphic in &board.graphics {
        let Some(layer) = FabLayer::of_token(&graphic.layer) else {
            continue;
        };
        // A copper text frame the conversion refuses was left out whole,
        // and named, with its box.
        if matches!(layer, FabLayer::Copper(_)) && pcb_geom::board_graphic_copper(graphic).is_err()
        {
            continue;
        }
        let size_mm = pcb_geom::text_frame_size_mm(graphic);
        // Corners the geometry refuses give no lines: the box was counted
        // as skipped.
        let lines = pcb_geom::text_frame_lines(graphic).unwrap_or_default();
        for frame_line in &lines {
            let line = Line {
                content: &frame_line.text,
                at: frame_line.placement,
                size_mm,
                justify: HAlign::Center,
                room_mm: Some(frame_line.width_mm),
                conducts: true,
                net: None,
            };
            write(images, Some(layer), &line, frame, tally);
        }
    }
    for text in &board.texts {
        let Some(layer) = FabLayer::of_token(&text.layer) else {
            continue;
        };
        if let FabLayer::Copper(copper) = layer
            && let Err(fault) = pcb_geom::board_text_copper(text)
        {
            let item = DrawnCopperItem::Text { id: text.uuid };
            tally.skip_drawn_copper(item, (copper, stack.order()), fault);
            continue;
        }
        // TrueType glyphs and an inverted box are regions (#4383); stroke
        // text is written as before. The regions go out dark and with no
        // holes: texts are written last, and a hole is clear polarity,
        // which would erase whatever ink was drawn under it.
        match pcb_geom::board_text_ink(text) {
            Ok(pcb_geom::BoardTextInk::Filled(areas)) => {
                put_regions(images, layer, areas, frame);
                continue;
            }
            Ok(pcb_geom::BoardTextInk::Strokes { .. }) => {}
            Err(_) => {
                tally.skipped += 1;
                continue;
            }
        }
        match pcb_geom::board_text_placement(text) {
            Ok(at) => {
                let line = Line {
                    content: &text.text,
                    at,
                    size_mm: size_or_default(text.font_size),
                    justify: HAlign::Center,
                    room_mm: None,
                    conducts: true,
                    net: None,
                };
                write(images, Some(layer), &line, frame, tally);
            }
            Err(_) => tally.skipped += 1,
        }
    }
}

/// A footprint's shown designator and comment, on the image of each one's
/// layer. On copper one is conductor of no net, as a board string is and as
/// the design rule check reads it (`pcb_geom::footprint_text_copper`); one
/// that gives no copper is left out whole and named.
fn footprint_field_texts(
    images: &mut Images,
    footprint: &Footprint,
    stack: &CopperStack,
    frame: FabFrame,
    tally: &mut Tally,
) {
    for text in pcb_geom::shown_footprint_texts(footprint) {
        let Ok(text) = text else {
            tally.skipped += 1;
            continue;
        };
        if let Some(FabLayer::Copper(copper)) = FabLayer::of(text.layer)
            && let Err(fault) = pcb_geom::footprint_text_copper(&text)
        {
            let item = DrawnCopperItem::FootprintText {
                footprint: footprint.uuid,
                field: text.field,
            };
            tally.skip_drawn_copper(item, (copper, stack.order()), fault);
            continue;
        }
        // TrueType glyphs and an inverted box are regions, as a board
        // string's (#4383); stroke text is written as before.
        match text.ink() {
            Ok(pcb_geom::BoardTextInk::Filled(areas)) => {
                if let Some(layer) = FabLayer::of(text.layer) {
                    put_regions(images, layer, areas, frame);
                }
                continue;
            }
            Ok(pcb_geom::BoardTextInk::Strokes { .. }) => {}
            Err(_) => {
                tally.skipped += 1;
                continue;
            }
        }
        let line = Line {
            content: &text.content,
            at: text.placement,
            size_mm: text.size_mm,
            justify: text.justify,
            room_mm: None,
            conducts: true,
            net: None,
        };
        write(images, FabLayer::of(text.layer), &line, frame, tally);
    }
}

/// A footprint's text drawings, on the image of each one's layer. On
/// copper a text is conductor of the net of the own pad it touches
/// (#2912), as the design rule check reads it; one that gives no copper is
/// left out whole.
fn footprint_text_drawings(
    images: &mut Images,
    names: &NetNames,
    footprint: &Footprint,
    stack: &CopperStack,
    frame: FabFrame,
    tally: &mut Tally,
) {
    let copper = pcb_geom::footprint_copper_drawings(footprint);
    let graphics = footprint.graphics.iter().enumerate();
    for (index, graphic) in graphics.filter(|(_, g)| g.graphic_type == "text") {
        let Some(layer) = FabLayer::of_token(&graphic.layer) else {
            continue;
        };
        let net = match layer {
            FabLayer::Copper(on) => match copper.iter().find(|d| d.index == index) {
                Some(drawing) => names.get(drawing.net),
                None => {
                    tally.skip_footprint_copper((footprint, index), (on, stack.order()));
                    continue;
                }
            },
            _ => None,
        };
        match pcb_geom::footprint_graphic_placement(footprint, graphic) {
            Ok(Some(placed)) => {
                if let GraphicShape::Text(at) = placed.shape {
                    let line = Line {
                        content: &graphic.text,
                        at,
                        size_mm: size_or_default(graphic.font_size),
                        justify: HAlign::Center,
                        room_mm: None,
                        conducts: true,
                        net,
                    };
                    write(images, Some(layer), &line, frame, tally);
                }
            }
            Ok(None) => {}
            Err(_) => tally.skipped += 1,
        }
    }
}

/// Put a text's filled `areas` on `layer`'s image as dark regions cut into
/// hole-free pieces: texts are written last, and a hole is clear polarity,
/// which would erase whatever ink was drawn under it.
fn put_regions(
    images: &mut Images,
    layer: FabLayer,
    areas: Vec<pcb_geom::Polygon>,
    frame: FabFrame,
) {
    let pieces = pcb_geom::hole_free_pieces(&areas);
    let marks = pieces.into_iter().map(|piece| Mark::Region {
        outline: piece.outer.into_iter().map(|p| frame.point(p)).collect(),
        holes: Vec::new(),
        attributes: Attributes::default(),
    });
    images.entry(layer).or_default().extend(marks);
}

fn size_or_default(size: f64) -> f64 {
    if size.is_finite() && size > 0.0 {
        size
    } else {
        PCB_DEFAULT_TEXT_SIZE_MM
    }
}

/// Write `line` on `layer`'s image, unless the layer has none or the text
/// is blank.
fn write(
    images: &mut Images,
    layer: Option<FabLayer>,
    line: &Line<'_>,
    frame: FabFrame,
    tally: &mut Tally,
) {
    let Some(layer) = layer else {
        return;
    };
    if line.content.trim().is_empty() {
        return;
    }
    match marks(line, layer, frame) {
        Ok(marks) => images.entry(layer).or_default().extend(marks),
        Err(_) => tally.skipped += 1,
    }
}

fn marks(line: &Line<'_>, layer: FabLayer, frame: FabFrame) -> Result<Vec<Mark>, GeomError> {
    let pen = pcb_geom::text_stroke_width_mm(line.size_mm);
    let width = mm_to_nm(pen, "text.pen")?.abs();
    let strokes = match line.room_mm {
        Some(room) => {
            pcb_geom::text_strokes_within(line.content, &line.at, line.size_mm, line.justify, room)?
        }
        None => pcb_geom::text_strokes(line.content, &line.at, line.size_mm, line.justify)?,
    };
    let function = if line.conducts {
        board_drawing_function(layer)
    } else {
        graphic_function(layer)
    };
    let attributes = Attributes::net(line.net.clone());
    Ok(strokes
        .into_iter()
        .filter_map(|points| stroke(&points, width, (function, &attributes), frame))
        .collect())
}

/// One polyline as a stroke; a lone point is a dot, a stroke of no length.
fn stroke(
    points: &[PointNm],
    width: i64,
    (function, attributes): (Function, &Attributes),
    frame: FabFrame,
) -> Option<Mark> {
    let (&first, rest) = points.split_first()?;
    let start = frame.point(first);
    let steps = if rest.is_empty() {
        vec![Step::Line(start)]
    } else {
        rest.iter().map(|&p| Step::Line(frame.point(p))).collect()
    };
    Some(Mark::Stroke {
        width,
        function,
        start,
        steps,
        attributes: attributes.clone(),
    })
}
