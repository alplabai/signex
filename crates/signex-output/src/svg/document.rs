//! The `SvgRenderContext` public surface and document serializers.
//!
//! `from_sheet` composes a schematic page into the `SvgElement` list
//! (page fill, wires/buses/junctions, labels, notes, child sheets,
//! drawings, symbols); `rasterize_rgba*` renders that list to RGBA
//! pixels; [`SvgRenderContext::svg_document`] serializes it to an SVG string on demand.
//!
//! Extracted verbatim from the SVG exporter (`svg/mod.rs`); pure code
//! motion, zero behaviour change.

use super::drawings::push_placed_drawings;
use super::family::{project_alias_for_family, project_export_face};
use super::geometry::{circle_path, path_to_tiny_skia, rect_path};
use super::labels::{
    family_flag_width, halign_to_svg, label_colour, label_size_pt, label_text_place,
    port_flag_element, valign_to_svg,
};
use super::markers::{push_no_connect_x, push_no_erc_diamond};
use super::sheet_text::{sheet_text_alias, sheet_text_size};
use super::symbol_pictures::marks_follow_pictures;
use super::symbols::{
    push_symbol_body_fills, push_symbol_lib_graphics, push_symbol_pins, symbol_layer,
};
use super::text::face_em_pt;
use super::text::{PagePoints, TextStyle, draw_text_outline};
use super::*;
use crate::SheetSnapshot;
use crate::markup_escape::escape_markup;
use crate::pdf::layout::PageTransform;
use crate::pdf::optional_content::{LayerSpans, PdfLayer};
use crate::pdf::palette::SchematicPalette;
use crate::pdf::{ColourMode, PdfOptions};
use signex_types::schematic::field_effective_style;
use signex_types::schematic::{DrawingPlacement, LabelType};
use signex_types::variables::{Resolver, TextTable};
use std::fmt::Write as _;
use tiny_skia::{Color, FillRule, Paint, Pixmap, Stroke};

impl SvgRenderContext {
    pub fn from_sheet(
        sheet: &SheetSnapshot,
        opts: &PdfOptions,
        page_w_mm: f64,
        page_h_mm: f64,
        units_per_mm: f64,
        eval_inputs: Option<&SvgEvaluatorInputs<'_>>,
    ) -> Self {
        Self::from_sheet_layered(sheet, opts, page_w_mm, page_h_mm, units_per_mm, eval_inputs).0
    }

    /// [`Self::from_sheet`] plus the PDF layer each run of elements belongs
    /// to. Elements outside every span are in no layer.
    pub(crate) fn from_sheet_layered(
        sheet: &SheetSnapshot,
        opts: &PdfOptions,
        page_w_mm: f64,
        page_h_mm: f64,
        units_per_mm: f64,
        eval_inputs: Option<&SvgEvaluatorInputs<'_>>,
    ) -> (Self, LayerSpans) {
        let mut layers = LayerSpans::default();
        let width = (page_w_mm * units_per_mm) as f32;
        let height = (page_h_mm * units_per_mm) as f32;

        let xform = PageTransform::new(sheet, page_w_mm, page_h_mm, opts, units_per_mm);

        let mut elements = Vec::new();
        let mut unfinished_notes = 0;
        // A sheet with its own paper colour (#2034) fills the page with it,
        // except in Black & White: that prints black ink on white paper
        // whatever the sheet or theme (#1342), mapped against the theme paper.
        let sheet_paper = sheet
            .schematic
            .page
            .color
            .filter(|_| opts.colour_mode != ColourMode::BlackAndWhite);
        let palette = &SchematicPalette {
            paper: sheet_paper.map_or(opts.palette.paper, wire_style::rgb),
            ..opts.palette
        };

        // Page background — fill the whole MediaBox with the
        // schematic paper colour so the PDF page matches what the
        // user sees on the canvas. Light themes still hit white,
        // dark themes hit their paper tone instead of relying on
        // the reader's white default.
        elements.push(rect_path(
            0.0,
            0.0,
            width,
            height,
            SvgStyle {
                stroke_alpha: 1.0,
                stroke_rgb: None,
                fill_rgb: Some(palette.paper),
                stroke_width: 0.0,
            },
        ));

        // Always render the physical sheet boundary on top of the
        // page-fill so both preview and PDF clearly reference the
        // document page area.
        layers.mark(
            PdfLayer::TitleBlockAndBorder,
            elements.len()..elements.len() + 1,
        );
        elements.push(rect_path(
            0.5,
            0.5,
            (width - 1.0).max(1.0),
            (height - 1.0).max(1.0),
            SvgStyle {
                stroke_alpha: 1.0,
                stroke_rgb: Some(palette.sheet_border),
                fill_rgb: None,
                stroke_width: 1.0,
            },
        ));

        // A blanket's fill is opaque, so it goes under everything placed
        // behind the circuit, which still prints over it.
        super::directives::push_blanket_fills(
            &mut elements,
            &sheet.schematic,
            &xform,
            palette,
            opts,
        );
        push_placed_drawings(
            &mut elements,
            &sheet.schematic,
            DrawingPlacement::Behind,
            &xform,
            palette,
            &opts.schematic_defaults,
            &opts.images,
        );
        // A plain note's own box is at the back, under the circuit, as on
        // the canvas; its text and every rich note print above it, except
        // a rich note's see-through fill, which goes at the back too.
        let notes = if opts.include_notes {
            super::note_style::plan_notes(
                &sheet.schematic.text_notes,
                opts,
                &xform,
                palette,
                sheet.schematic.font_family.as_deref(),
                eval_inputs.and_then(|e| e.special_strings),
            )
        } else {
            Vec::new()
        };
        super::note_style::push_plain_note_boxes(
            &mut elements,
            &sheet.schematic.text_notes,
            &notes,
            &xform,
            opts,
            palette,
        );
        // The parts not fitted in the printed variant: in the Not-fitted
        // parts layer (#2610), and greyed and crossed out (#1294).
        let not_fitted = super::not_fitted::not_fitted_on_page(sheet, opts, eval_inputs);
        // Body fills sit under the wires but belong to their parts.
        push_symbol_body_fills(
            &mut elements,
            &sheet.schematic,
            &xform,
            palette,
            &not_fitted,
            &mut layers,
        );

        // Base primitives
        let wires_start = elements.len();
        for wire in &sheet.schematic.wires {
            let class = opts.net_class_styles.get(&wire.uuid);
            let stroke_mm = wire_style::wire_width_mm(wire, class, &opts.schematic_defaults);
            let start = (
                xform.x(wire.start.x) as f64,
                xform.px_y(wire.start.y) as f64,
            );
            let end = (xform.x(wire.end.x) as f64, xform.px_y(wire.end.y) as f64);
            let marks = wire_style::line_marks(
                start,
                end,
                opts.schematic_defaults
                    .wire_line(class.and_then(|style| style.line)),
                stroke_mm * xform.mm_to_unit,
            );
            let commands = marks
                .into_iter()
                .flat_map(|(a, b)| {
                    [
                        SvgPathCommand::MoveTo(pt(a.0 as f32, a.1 as f32)),
                        SvgPathCommand::LineTo(pt(b.0 as f32, b.1 as f32)),
                    ]
                })
                .collect();
            elements.push(SvgElement::Path {
                commands,
                style: SvgStyle {
                    stroke_alpha: wire_style::wire_alpha(
                        wire,
                        &sheet.schematic.net_colors,
                        &opts.net_class_styles,
                    ),
                    stroke_rgb: Some(wire_style::wire_rgb(
                        wire,
                        &sheet.schematic.net_colors,
                        &opts.net_class_styles,
                        palette.wire,
                    )),
                    fill_rgb: None,
                    stroke_width: (stroke_mm * xform.mm_to_unit) as f32,
                },
            });
        }

        for bus in &sheet.schematic.buses {
            elements.push(SvgElement::Path {
                commands: vec![
                    SvgPathCommand::MoveTo(pt(xform.x(bus.start.x), xform.px_y(bus.start.y))),
                    SvgPathCommand::LineTo(pt(xform.x(bus.end.x), xform.px_y(bus.end.y))),
                ],
                style: SvgStyle {
                    stroke_alpha: bus.color.map_or(1.0, |c| f32::from(c.a) / 255.0),
                    stroke_rgb: Some(bus.color.map_or(palette.bus, wire_style::rgb)),
                    fill_rgb: None,
                    stroke_width: (opts.schematic_defaults.bus_line_mm(bus.stroke_width)
                        * xform.mm_to_unit) as f32,
                },
            });
        }

        for entry in &sheet.schematic.bus_entries {
            elements.push(SvgElement::Path {
                commands: vec![
                    SvgPathCommand::MoveTo(pt(
                        xform.x(entry.position.x),
                        xform.px_y(entry.position.y),
                    )),
                    SvgPathCommand::LineTo(pt(
                        xform.x(entry.position.x + entry.size.0),
                        xform.px_y(entry.position.y + entry.size.1),
                    )),
                ],
                style: SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb: Some(palette.bus_entry),
                    fill_rgb: None,
                    stroke_width: (opts.schematic_defaults.wire_mm(0.0, None) * xform.mm_to_unit)
                        as f32,
                },
            });
        }
        layers.mark(PdfLayer::WiresAndBuses, wires_start..elements.len());
        let harness_start = elements.len();
        super::harness::push_harness(&mut elements, &sheet.schematic, &xform, palette, opts);
        layers.mark(PdfLayer::SignalHarnesses, harness_start..elements.len());
        // Directives go over the wires and under the dots, so a Tag or Glyph
        // plate never covers a stem's junction dot (DECISIONS 2026-11-21).
        super::directives::push_directives(&mut elements, &sheet.schematic, &xform, palette, opts);
        // Port flags go under the dots too: the flag's tint is opaque in an
        // export, so a junction dot at a port's anchor is printed after it
        // and stays whole, as it does on the canvas (#4060).
        let document_family = sheet.schematic.font_family.as_deref();
        let faces = &opts.project_faces;
        for label in &sheet.schematic.labels {
            let (_, measure_family, cut) = project_export_face(
                faces,
                (label.font_family.as_deref(), document_family),
                "F3",
                label.style.face(),
            );
            let flag_start = elements.len();
            elements.extend(port_flag_element(
                label,
                measure_family,
                &family_flag_width(measure_family, cut),
                &xform,
                palette,
            ));
            layers.mark(PdfLayer::NetLabelsAndPorts, flag_start..elements.len());
        }
        let junctions_start = elements.len();

        let from_wires = signex_types::schematic::junction_wire_colors(&sheet.schematic, |wire| {
            wire_style::wire_color(wire, &sheet.schematic.net_colors, &opts.net_class_styles)
        });
        for j in &sheet.schematic.junctions {
            // The canvas size, floor included (#2026).
            let radius =
                (opts.schematic_defaults.junction_radius_mm(j.diameter) * xform.mm_to_unit) as f32;
            let cx = xform.x(j.position.x);
            let cy = xform.px_y(j.position.y);
            let junction_rgb = wire_style::junction_rgb(
                j,
                &from_wires,
                &sheet.schematic.net_colors,
                &opts.net_class_styles,
                palette.junction,
            );
            elements.push(circle_path(
                cx,
                cy,
                radius,
                SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb: Some(junction_rgb),
                    fill_rgb: Some(junction_rgb),
                    stroke_width: 0.8,
                },
            ));
        }
        layers.mark(PdfLayer::WiresAndBuses, junctions_start..elements.len());

        if opts.include_no_connect_markers {
            for nc in &sheet.schematic.no_connects {
                push_no_connect_x(&mut elements, &xform, palette.no_connect, nc.position);
            }
        }
        if opts.include_no_erc_markers {
            for directive in &sheet.schematic.no_erc_directives {
                push_no_erc_diamond(
                    &mut elements,
                    &xform,
                    palette.no_connect,
                    directive.position,
                );
            }
        }

        for label in &sheet.schematic.labels {
            let (font_alias, measure_family, cut) = project_export_face(
                faces,
                (label.font_family.as_deref(), document_family),
                "F3",
                label.style.face(),
            );
            let size_pt = label_size_pt(label.font_size, xform.mm_to_unit, opts, font_alias);
            let flag_width = family_flag_width(measure_family, cut);
            let ((anchor_x, anchor_y), align, v_align, rot) =
                label_text_place(label, measure_family, &flag_width);
            let label_layer = if label.label_type == LabelType::Power {
                PdfLayer::PowerPorts
            } else {
                PdfLayer::NetLabelsAndPorts
            };
            let label_start = elements.len();
            layers.mark(label_layer, label_start..elements.len() + 1);
            elements.push(SvgElement::Text {
                x: xform.x(anchor_x),
                y: xform.px_y(anchor_y),
                font_alias,
                size_pt,
                align,
                v_align,
                rotation_deg: rot,
                fill_rgb: label_colour(label.label_type, palette),
                text: normalize_standard_text(&label.text),
            });
        }

        // Free-floating text annotations = Altium "Notes". Hidden
        // from the export when the user unchecks the Notes toggle (the plan
        // is then empty). A rich note draws as vector paths (#1114); one
        // that does not compile prints its source as a plain note does, and
        // one whose compile did not finish is counted (#3248).
        for (note, print) in sheet.schematic.text_notes.iter().zip(notes) {
            let (font_alias, text) = match print {
                super::note_style::NotePrint::Rich(rich) => {
                    elements.extend(rich.front);
                    continue;
                }
                super::note_style::NotePrint::Plain {
                    font_alias,
                    text,
                    unfinished,
                } => {
                    unfinished_notes += usize::from(unfinished);
                    (font_alias, text)
                }
            };
            let size_pt = label_size_pt(note.font_size, xform.mm_to_unit, opts, font_alias);
            elements.push(SvgElement::Text {
                x: xform.x(note.position.x),
                y: xform.px_y(note.position.y),
                font_alias,
                size_pt,
                align: halign_to_svg(note.justify_h),
                v_align: valign_to_svg(note.justify_v),
                rotation_deg: note.rotation as f32,
                fill_rgb: super::note_style::text_ink(note, palette.note_text),
                text,
            });
        }

        for child in &sheet.schematic.child_sheets {
            let x = xform.x(child.position.x);
            let y = xform.px_y(child.position.y);
            let w = (child.size.0 * xform.mm_to_unit) as f32;
            let h = (child.size.1 * xform.mm_to_unit) as f32;
            let outline = (opts.schematic_defaults.shape_stroke_mm(child.stroke_width)
                * xform.mm_to_unit) as f32;
            // A repeated sheet prints as a stack with a ×N pill (#1279).
            super::repeat_stack::push_repeat_stack(&mut elements, child, &xform, palette, outline);
            elements.push(rect_path(
                x,
                y,
                w,
                h,
                SvgStyle {
                    stroke_alpha: 1.0,
                    stroke_rgb: Some(palette.child_sheet_stroke),
                    fill_rgb: None,
                    stroke_width: outline,
                },
            ));
            let name_alias = sheet_text_alias(&child.name_font, document_family, "F1", opts);
            let name_size = sheet_text_size(&child.name_font, 8.5, name_alias, &xform, opts);
            if !child.name.is_empty() {
                elements.push(SvgElement::Text {
                    x: x + 4.0,
                    y: y + 12.0,
                    font_alias: name_alias,
                    size_pt: name_size,
                    align: SvgTextAlign::Left,
                    v_align: SvgTextVAlign::Top,
                    rotation_deg: 0.0,
                    fill_rgb: palette.child_sheet_text,
                    text: normalize_standard_text(&child.name),
                });
            }
            if !child.filename.is_empty() {
                let file_alias =
                    sheet_text_alias(&child.filename_font, document_family, "F1", opts);
                let file_size =
                    sheet_text_size(&child.filename_font, 7.5, file_alias, &xform, opts);
                elements.push(SvgElement::Text {
                    x: x + 4.0,
                    // A larger name pushes the file name down below it.
                    y: y + 22.0 + (name_size - 8.5).max(0.0),
                    font_alias: file_alias,
                    size_pt: file_size,
                    align: SvgTextAlign::Left,
                    v_align: SvgTextVAlign::Top,
                    rotation_deg: 0.0,
                    fill_rgb: palette.child_sheet_stroke,
                    text: normalize_standard_text(&child.filename),
                });
            }
            super::sheet_entries::push_sheet_entries(
                &mut elements,
                &sheet.schematic,
                child,
                &xform,
                palette,
                opts,
            );
        }

        // Full symbol body graphics from library definitions.
        // The value reads the sheet's parts, variables and special strings
        // through the one rule the canvas uses too (#1596, #1986).
        let global_refdes = eval_inputs.map(|e| TextTable(e.global_refdes));
        let value_scope = crate::ValueScope {
            symbols: &sheet.schematic.symbols,
            special: eval_inputs.and_then(|e| e.special_strings),
            signed: false,
            refdes: global_refdes.as_ref().map(|t| t as &dyn Resolver),
            cell: eval_inputs.map(|e| e.cell),
        };
        // The printed variant's own values (#2948), at this page's placement.
        let drawn_values = eval_inputs
            .and_then(|e| e.drawn_values)
            .and_then(|values| values.at(&sheet.placement));
        for sym in &sheet.schematic.symbols {
            let symbol_start = elements.len();
            let (symbol_vars, refdes_vars) = symbol_text_tables(sym);
            let part_table = TextTable(&symbol_vars);
            let local_refdes = TextTable(&refdes_vars);
            let refdes_table: &dyn Resolver = match &global_refdes {
                Some(table) => table as &dyn Resolver,
                None => &local_refdes,
            };
            let symbol_eval_ctx =
                symbol_eval_ctx(sym, &part_table, refdes_table, eval_inputs.map(|e| e.cell));

            let symbol_pin_nets = eval_inputs.and_then(|e| {
                e.net_name_by_symbol_pin
                    .get(&crate::expression::symbol_occurrence_key(
                        sym.uuid,
                        &sheet.placement,
                    ))
            });

            let lib = sheet.schematic.resolve_lib_symbol(sym);
            if let Some(lib) = lib.as_deref() {
                push_symbol_lib_graphics(
                    &mut elements,
                    sym,
                    Some(lib),
                    &xform,
                    palette,
                    &opts.schematic_defaults,
                    faces,
                );
                push_symbol_pins(
                    &mut elements,
                    sym,
                    lib,
                    &xform,
                    &symbol_eval_ctx,
                    symbol_pin_nets,
                    palette,
                );
            } else {
                // Fallback if library is missing.
                let half = super::not_fitted::MISSING_LIBRARY_BOX_HALF_MM;
                elements.push(rect_path(
                    xform.x(sym.position.x - half),
                    xform.px_y(sym.position.y - half),
                    (2.0 * half * xform.mm_to_unit) as f32,
                    (2.0 * half * xform.mm_to_unit) as f32,
                    SvgStyle {
                        stroke_alpha: 1.0,
                        stroke_rgb: Some(palette.symbol_stroke),
                        fill_rgb: None,
                        stroke_width: (opts.schematic_defaults.symbol_line_mm(0.0)
                            * xform.mm_to_unit) as f32,
                    },
                ));
            }
            // A not-fitted part in the project's style (#3393): Hidden draws
            // nothing of it, Outline a dashed box in place of its body.
            let look = not_fitted.look_of(sym);
            if let Some(look) = look {
                if !look.draws_body() {
                    elements.truncate(symbol_start);
                } else if look.greys() {
                    super::not_fitted::grey_elements(&mut elements[symbol_start..], palette.paper);
                }
                // A part with a picture takes its marks over the picture.
                if !marks_follow_pictures(&sheet.schematic, sym, look) {
                    super::not_fitted::push_not_fitted_marks(
                        &mut elements,
                        sym,
                        lib.as_deref(),
                        look,
                        &xform,
                        palette,
                        &opts.schematic_defaults,
                    );
                }
                if !look.draws_designator() {
                    continue;
                }
            }

            // Match canvas renderer parity:
            // - power-symbol references (#PWR...) are always hidden
            // - reference/value field visibility follows TextProp.hidden
            if !sym.reference.is_empty()
                && sym.draws_reference()
                && let Some(ref_text) = &sym.ref_text
                && !ref_text.hidden
            {
                let ref_style = field_effective_style(ref_text, sym);
                let ref_alias = project_alias_for_family(
                    faces,
                    (ref_text.font_family.as_deref(), document_family),
                    "F3",
                    ref_text.style.face(),
                );
                elements.push(SvgElement::Text {
                    x: xform.x(ref_text.position.x),
                    y: xform.px_y(ref_text.position.y),
                    font_alias: ref_alias,
                    size_pt: face_em_pt(
                        faces,
                        ref_alias,
                        signex_types::schematic::SCHEMATIC_TEXT_MM,
                        xform.mm_to_unit,
                    ),
                    align: halign_to_svg(ref_style.1),
                    v_align: valign_to_svg(ref_style.2),
                    rotation_deg: ref_style.0 as f32,
                    fill_rgb: palette.reference,
                    text: normalize_standard_text_with_ctx(&sym.reference, &symbol_eval_ctx),
                });
            }

            // A power port's text is fixed to the port (docs/DECISIONS.md).
            let drawn = crate::drawn_symbol(sym, drawn_values);
            if look.is_none_or(|look| look.draws_body())
                && !sym.value.is_empty()
                && let Some(val_text) = sheet.schematic.drawn_value_text(sym)
                && !val_text.hidden
            {
                let val_style = field_effective_style(&val_text, sym);
                let val_alias = project_alias_for_family(
                    faces,
                    (val_text.font_family.as_deref(), document_family),
                    "F1",
                    val_text.style.face(),
                );
                elements.push(SvgElement::Text {
                    x: xform.x(val_text.position.x),
                    y: xform.px_y(val_text.position.y),
                    font_alias: val_alias,
                    size_pt: face_em_pt(
                        faces,
                        val_alias,
                        signex_types::schematic::SCHEMATIC_TEXT_MM,
                        xform.mm_to_unit,
                    ),
                    align: halign_to_svg(val_style.1),
                    v_align: valign_to_svg(val_style.2),
                    rotation_deg: val_style.0 as f32,
                    fill_rgb: if sym.is_power {
                        palette.power_label
                    } else {
                        palette.value
                    },
                    text: crate::shown_value(&value_scope, &drawn).text,
                });
            }
            if look.is_none_or(|look| look.draws_body()) {
                let page = (&xform, palette.value, document_family, faces);
                // The variant's own parameter values, as its value (#4070).
                let drawn = crate::drawn_field_symbol(sym, drawn_values);
                super::field_texts::push_field_texts(&mut elements, &value_scope, &drawn, page);
            }
            layers.mark(
                symbol_layer(sym, &not_fitted.in_variant),
                symbol_start..elements.len(),
            );
        }

        push_placed_drawings(
            &mut elements,
            &sheet.schematic,
            DrawingPlacement::Above,
            &xform,
            palette,
            &opts.schematic_defaults,
            &opts.images,
        );
        // The pictures of the placed parts, above the circuit (#4373).
        super::symbol_pictures::push_symbol_pictures(
            &mut elements,
            &sheet.schematic,
            &xform,
            opts,
            &not_fitted,
            palette,
            &mut layers,
        );
        // Timing diagrams are always above the circuit (#3522, Q-S6).
        let timing_start = elements.len();
        let broken_timing =
            super::timing::push_timing_diagrams(&mut elements, sheet, &xform, palette, opts);
        layers.mark(PdfLayer::TimingDiagrams, timing_start..elements.len());

        (
            Self {
                width,
                height,
                elements,
                paper: palette.paper,
                unfinished_notes,
                broken_timing,
                project_faces: opts.project_faces.clone(),
            },
            layers,
        )
    }

    /// Serialize the elements to an SVG document string. Computed on
    /// demand: the PDF and raster paths never need it.
    pub fn svg_document(&self) -> String {
        encode_svg_document(self.width, self.height, &self.elements)
    }

    pub fn rasterize_rgba(&self, width: u32, height: u32) -> Option<Vec<u8>> {
        self.rasterize_rgba_with_colour_mode(width, height, ColourMode::Colour)
    }

    pub fn rasterize_rgba_with_colour_mode(
        &self,
        width: u32,
        height: u32,
        colour_mode: ColourMode,
    ) -> Option<Vec<u8>> {
        let (rgba, _) = self.rasterize_within(width, height, colour_mode, None)?;
        Some(rgba)
    }

    /// [`Self::rasterize_rgba_with_colour_mode`], its texts in project faces
    /// walking at most `points` outline points when given (#4480): the
    /// pixels, and how many texts were drawn in the bundled default past them.
    pub(crate) fn rasterize_within(
        &self,
        width: u32,
        height: u32,
        colour_mode: ColourMode,
        points: Option<usize>,
    ) -> Option<(Vec<u8>, usize)> {
        let mut points = points.map_or_else(PagePoints::default, PagePoints::within);
        let mut pixmap = Pixmap::new(width, height)?;
        pixmap.fill(Color::WHITE);

        for element in &self.elements {
            match element {
                SvgElement::Path { commands, style } => {
                    if let Some(path) = path_to_tiny_skia(commands) {
                        if let Some((r, g, b)) = style.fill_rgb {
                            let mut paint = Paint::default();
                            let (mr, mg, mb) = map_colour_mode((r, g, b), colour_mode, self.paper);
                            paint.set_color(rgb_to_color(mr, mg, mb));
                            pixmap.fill_path(
                                &path,
                                &paint,
                                FillRule::Winding,
                                Default::default(),
                                None,
                            );
                        }

                        if let Some((r, g, b)) = style.stroke_rgb {
                            let mut paint = Paint::default();
                            let (mr, mg, mb) = map_ink_mode((r, g, b), colour_mode, self.paper);
                            paint.set_color(rgb_to_color(mr, mg, mb));
                            paint.shader.apply_opacity(style.stroke_alpha);
                            let stroke = Stroke {
                                width: style.stroke_width.max(0.5),
                                ..Stroke::default()
                            };
                            pixmap.stroke_path(&path, &paint, &stroke, Default::default(), None);
                        }
                    }
                }
                SvgElement::Text {
                    x,
                    y,
                    align,
                    v_align,
                    rotation_deg,
                    size_pt,
                    fill_rgb,
                    text,
                    font_alias,
                } => {
                    let mapped_fill = map_ink_mode(*fill_rgb, colour_mode, self.paper);
                    let style = TextStyle {
                        x: *x,
                        y: *y,
                        size_pt: *size_pt,
                        align: *align,
                        v_align: *v_align,
                        rotation_deg: *rotation_deg,
                        fill_rgb: mapped_fill,
                        font_alias,
                    };
                    let faces = &self.project_faces;
                    draw_text_outline(&mut pixmap, &style, text, faces, &mut points);
                }
                SvgElement::Image {
                    x,
                    y,
                    width,
                    height,
                    turn,
                    opacity,
                    picture,
                } => super::images::draw_raster(
                    &mut pixmap,
                    picture,
                    (*x, *y, *width, *height),
                    *turn,
                    *opacity,
                ),
            }
        }

        Some((pixmap.data().to_vec(), points.fell_back))
    }
}

fn encode_svg_document(width: f32, height: f32, elements: &[SvgElement]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );

    for element in elements {
        match element {
            SvgElement::Path { commands, style } => {
                let d = to_svg_path_d(commands);
                let stroke = style
                    .stroke_rgb
                    .map(rgb_css)
                    .unwrap_or_else(|| "none".to_string());
                let fill = style
                    .fill_rgb
                    .map(rgb_css)
                    .unwrap_or_else(|| "none".to_string());
                let opacity = if style.stroke_alpha < 1.0 {
                    format!(" stroke-opacity=\"{}\"", style.stroke_alpha)
                } else {
                    String::new()
                };
                let _ = writeln!(
                    out,
                    "  <path d=\"{}\" stroke=\"{}\"{} fill=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"miter\" stroke-linecap=\"square\" />",
                    d, stroke, opacity, fill, style.stroke_width
                );
            }
            SvgElement::Image {
                x,
                y,
                width,
                height,
                turn,
                opacity,
                picture,
            } => {
                let _ = writeln!(
                    out,
                    "  {}",
                    super::images::image_tag(picture, (*x, *y, *width, *height), *turn, *opacity)
                );
            }
            SvgElement::Text {
                x,
                y,
                size_pt,
                align,
                v_align,
                rotation_deg,
                fill_rgb,
                text,
                ..
            } => {
                let anchor = match align {
                    SvgTextAlign::Left => "start",
                    SvgTextAlign::Center => "middle",
                    SvgTextAlign::Right => "end",
                };
                let baseline = match v_align {
                    SvgTextVAlign::Top => "hanging",
                    SvgTextVAlign::Center => "middle",
                    SvgTextVAlign::Bottom => "alphabetic",
                };
                let transform = if rotation_deg.abs() > 0.001 {
                    format!(" transform=\"rotate({} {} {})\"", rotation_deg, x, y)
                } else {
                    String::new()
                };
                let _ = writeln!(
                    out,
                    "  <text x=\"{x}\" y=\"{y}\" text-anchor=\"{anchor}\" dominant-baseline=\"{baseline}\"{transform} fill=\"{}\" font-size=\"{size_pt}\">{}</text>",
                    rgb_css(*fill_rgb),
                    escape_markup(text)
                );
            }
        }
    }

    out.push_str("</svg>\n");
    out
}

fn to_svg_path_d(commands: &[SvgPathCommand]) -> String {
    let mut out = String::new();
    for cmd in commands {
        match cmd {
            SvgPathCommand::MoveTo(p) => {
                let _ = write!(out, "M {} {} ", p.x, p.y);
            }
            SvgPathCommand::LineTo(p) => {
                let _ = write!(out, "L {} {} ", p.x, p.y);
            }
            SvgPathCommand::CubicTo(c1, c2, p) => {
                let _ = write!(
                    out,
                    "C {} {}, {} {}, {} {} ",
                    c1.x, c1.y, c2.x, c2.y, p.x, p.y
                );
            }
            SvgPathCommand::Close => {
                out.push_str("Z ");
            }
        }
    }
    out.trim().to_string()
}

fn rgb_css((r, g, b): (f32, f32, f32)) -> String {
    let to_u8 = |v: f32| -> u8 { (v.clamp(0.0, 1.0) * 255.0).round() as u8 };
    format!("rgb({},{},{})", to_u8(r), to_u8(g), to_u8(b))
}

#[cfg(test)]
#[path = "text_style_tests.rs"]
mod text_style_tests;
