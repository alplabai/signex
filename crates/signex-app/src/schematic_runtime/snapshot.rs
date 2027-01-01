use super::*;

pub fn build_renderer_snapshot(
    snapshot: &SchematicRenderSnapshot,
    transform: &ScreenTransform,
    colors: &CanvasColors,
    bounds: Rectangle,
    focus_set: Option<&FocusSet>,
    overrides: SceneOverrides<'_>,
) -> RendererSnapshot {
    let mut wires = Vec::new();
    let mut wire_line_styles = HashMap::new();
    let mut junctions = Vec::with_capacity(snapshot.junctions.len());
    let mut arcs = Vec::new();
    let mut polygons = Vec::new();
    let mut top_polygons = Vec::new();
    let mut labels = Vec::new();
    let mut reference_value_texts = Vec::new();
    let mut parameter_texts = Vec::new();
    let mut pin_texts = Vec::new();
    let document_family = snapshot.font_family.as_deref();

    for wire in &snapshot.wires {
        let p0 = transform.world_to_screen((wire.start.x, wire.start.y));
        let p1 = transform.world_to_screen((wire.end.x, wire.end.y));
        if !line_visible(p0, p1, bounds) {
            continue;
        }

        let class = overrides
            .wire_styling
            .and_then(|styling| styling.class_styles.get(&wire.uuid));
        let base_color = wire_color(overrides.wire_styling, wire)
            .as_ref()
            .map(to_iced)
            .unwrap_or_else(|| to_iced(&colors.wire));
        let color = focus_color(base_color, focus_set, wire.uuid);
        wires.push(WireInput {
            id: renderer_id(wire.uuid),
            p0: [wire.start.x as f32, wire.start.y as f32],
            p1: [wire.end.x as f32, wire.end.y as f32],
            width_mm: drawn_wire_width_mm(wire, class, &overrides.defaults) as f32,
            explicit_color: Some(to_rgba(color)),
        });
        let line = overrides.defaults.wire_line(class.and_then(|c| c.line));
        if line != NetLineStyle::Solid {
            wire_line_styles.insert(renderer_id(wire.uuid), line);
        }
    }

    for bus in &snapshot.buses {
        let p0 = transform.world_to_screen((bus.start.x, bus.start.y));
        let p1 = transform.world_to_screen((bus.end.x, bus.end.y));
        if !line_visible(p0, p1, bounds) {
            continue;
        }

        let base_color = bus
            .color
            .as_ref()
            .map(to_iced)
            .unwrap_or_else(|| to_iced(&colors.bus));
        wires.push(WireInput {
            id: renderer_id(bus.uuid),
            p0: [bus.start.x as f32, bus.start.y as f32],
            p1: [bus.end.x as f32, bus.end.y as f32],
            width_mm: overrides.defaults.bus_line_mm(bus.stroke_width) as f32,
            explicit_color: Some(to_rgba(focus_color(base_color, focus_set, bus.uuid))),
        });
    }

    // A bus entry is the wire-side stub that meets a bus: wire colour, wire
    // weight, from its bus end (`position`) to `position + size`.
    for entry in &snapshot.bus_entries {
        let end = entry.end();
        let p0 = transform.world_to_screen((entry.position.x, entry.position.y));
        let p1 = transform.world_to_screen((end.x, end.y));
        if !line_visible(p0, p1, bounds) {
            continue;
        }

        wires.push(WireInput {
            id: renderer_id(entry.uuid),
            p0: [entry.position.x as f32, entry.position.y as f32],
            p1: [end.x as f32, end.y as f32],
            width_mm: overrides.defaults.wire_mm(0.0, None) as f32,
            explicit_color: Some(to_rgba(focus_color(
                to_iced(&colors.wire),
                focus_set,
                entry.uuid,
            ))),
        });
    }

    for no_connect in &snapshot.no_connects {
        let center = transform.world_to_screen((no_connect.position.x, no_connect.position.y));
        if !point_visible(center, bounds, 10.0) {
            continue;
        }

        let color = focus_color(to_iced(&colors.body), focus_set, no_connect.uuid);
        let len_mm = signex_types::schematic::SCHEMATIC_RENDER_NO_CONNECT_HALF_LEN_MM.max(
            screen_px_to_world_mm(
                signex_types::schematic::SCHEMATIC_RENDER_NO_CONNECT_MIN_HALF_LEN_PX,
                transform.scale,
            ),
        );
        let width_mm = signex_types::schematic::SCHEMATIC_NO_CONNECT_STROKE_MM as f32;
        let (cx, cy) = (no_connect.position.x as f32, no_connect.position.y as f32);
        let len = len_mm as f32;
        wires.push(WireInput {
            id: renderer_id(no_connect.uuid),
            p0: [cx - len, cy - len],
            p1: [cx + len, cy + len],
            width_mm,
            explicit_color: Some(to_rgba(color)),
        });
        wires.push(WireInput {
            id: renderer_id(no_connect.uuid).saturating_add(1),
            p0: [cx - len, cy + len],
            p1: [cx + len, cy - len],
            width_mm,
            explicit_color: Some(to_rgba(color)),
        });
    }

    // No-ERC directive: a diamond outline in the `no_connect` theme token,
    // so it never reads as the no-connect X (which uses the body colour).
    for directive in &snapshot.no_erc_directives {
        let center = transform.world_to_screen((directive.position.x, directive.position.y));
        if !point_visible(center, bounds, 10.0) {
            continue;
        }

        let color = focus_color(to_iced(&colors.no_connect), focus_set, directive.uuid);
        let half = signex_types::schematic::SCHEMATIC_RENDER_NO_CONNECT_HALF_LEN_MM.max(
            screen_px_to_world_mm(
                signex_types::schematic::SCHEMATIC_RENDER_NO_CONNECT_MIN_HALF_LEN_PX,
                transform.scale,
            ),
        ) as f32;
        let width_mm = signex_types::schematic::SCHEMATIC_NO_CONNECT_STROKE_MM as f32;
        let (cx, cy) = (directive.position.x as f32, directive.position.y as f32);
        let corners = [
            [cx, cy - half],
            [cx + half, cy],
            [cx, cy + half],
            [cx - half, cy],
        ];
        for (i, p0) in corners.iter().enumerate() {
            wires.push(WireInput {
                id: renderer_id(directive.uuid).saturating_add(i as u64),
                p0: *p0,
                p1: corners[(i + 1) % corners.len()],
                width_mm,
                explicit_color: Some(to_rgba(color)),
            });
        }
    }
    harness::push(
        snapshot,
        transform,
        colors,
        bounds,
        focus_set,
        harness::HarnessOut {
            wires: &mut wires,
            polygons: &mut polygons,
            texts: &mut labels,
        },
    );
    // A pair's Tag names its half from the net it sits on (#3397): the map
    // is computed once per revision in update, never here.
    directives::push(
        snapshot,
        transform,
        colors,
        bounds,
        focus_set,
        overrides.directive_nets,
        directives::DirectiveOut {
            wires: &mut wires,
            line_styles: &mut wire_line_styles,
            polygons: &mut polygons,
            top_polygons: &mut top_polygons,
            texts: &mut parameter_texts,
        },
    );

    // A dot takes the colour most of its wires share, else its own rule.
    let from_wires = signex_types::schematic::junction_wire_colors(snapshot, |wire| {
        wire_color(overrides.wire_styling, wire)
    });
    for junction in &snapshot.junctions {
        let center = transform.world_to_screen((junction.position.x, junction.position.y));
        if !point_visible(center, bounds, 6.0) {
            continue;
        }

        junctions.push(JunctionInput {
            center: [junction.position.x as f32, junction.position.y as f32],
            radius_mm: overrides.defaults.junction_radius_mm(junction.diameter) as f32,
            color: to_rgba(focus_color(
                (from_wires.get(&junction.uuid).copied())
                    .or_else(|| junction_color(overrides.wire_styling, junction.uuid))
                    .as_ref()
                    .map(to_iced)
                    .unwrap_or_else(|| to_iced(&colors.junction)),
                focus_set,
                junction.uuid,
            )),
        });
    }
    // A stem's dot stays on top of a Tag or Glyph plate.
    directives::push_dots_over_plates(&junctions, &mut top_polygons);

    for symbol in &snapshot.symbols {
        let (primitives, bbox) = symbol::symbol_geometry(snapshot, symbol, &overrides.defaults);
        let min = transform.world_to_screen((bbox.min_x, bbox.min_y));
        let max = transform.world_to_screen((bbox.max_x, bbox.max_y));
        let rect_min = iced::Point::new(min.x.min(max.x), min.y.min(max.y));
        let size = iced::Size::new((max.x - min.x).abs(), (max.y - min.y).abs());
        if !rect_visible(rect_min, size, bounds) {
            continue;
        }

        // A power port draws body, pin and Value in the theme's power colour
        // (#2091); the reference stays body-coloured.
        let stroke_color = focus_color(to_iced(&colors.body), focus_set, symbol.uuid);
        let (body_rgb, pin_rgb, value_rgb) = if symbol.is_power {
            (&colors.power, &colors.power, &colors.power)
        } else {
            (&colors.body, &colors.pin, &colors.value)
        };
        // A part that is not fitted draws in the project's style (#3393; by
        // default greyed under a cross, #1294); its designator and value
        // keep their colours.
        let not_fitted = overrides
            .not_fitted
            .is_some_and(|set| set.contains(&symbol.uuid))
            .then_some(overrides.not_fitted_style);
        if not_fitted.is_some_and(|look| !look.draws_designator()) {
            continue;
        }
        let draws_body = not_fitted.is_none_or(|look| look.draws_body());
        let paper = to_iced(&colors.paper);
        let ink = |color: Color| {
            if not_fitted.is_some_and(|look| look.greys()) {
                symbol::not_fitted_ink(color, paper)
            } else {
                color
            }
        };
        let style = symbol::SymbolStyle {
            id: renderer_id(symbol.uuid),
            stroke: ink(focus_color(to_iced(body_rgb), focus_set, symbol.uuid)),
            fill: ink(focus_color(
                to_iced(&colors.body_fill),
                focus_set,
                symbol.uuid,
            )),
            pin: ink(focus_color(to_iced(pin_rgb), focus_set, symbol.uuid)),
            missing: ink(focus_color(
                to_iced(&colors.no_connect),
                focus_set,
                symbol.uuid,
            )),
            scale: transform.scale,
            family: resolve_family(None, document_family),
            defaults: overrides.defaults,
        };
        // "Fill symbol bodies": the theme tint or the user's colour, `None`
        // when the preference is off.
        if let Some(tint) = colors.body_tint.filter(|_| draws_body) {
            symbol::push_body_fills(
                &signex_types::schematic::default_body_fill_shapes(
                    snapshot.body_of(symbol),
                    symbol,
                ),
                ink(focus_color(to_iced(&tint), focus_set, symbol.uuid)),
                &mut polygons,
            );
        }
        let mut sink = symbol::SymbolSink {
            wires: &mut wires,
            arcs: &mut arcs,
            polygons: &mut polygons,
            texts: &mut parameter_texts,
        };
        if primitives.is_empty() {
            symbol::push_fallback_box(&bbox, &symbol.lib_id, &style, &mut sink);
        } else {
            if draws_body {
                symbol::push_primitives(&primitives, &style, &mut sink);
            }
            if let Some(look) = not_fitted {
                // The cross and the NF badge are in the theme's error ink
                // (decision of 2026-11-25), as SVG and PDF draw them.
                let inks = not_fitted_marks::MarkInks {
                    error: focus_color(to_iced(&colors.erc_error), focus_set, symbol.uuid),
                    outline: symbol::not_fitted_ink(
                        focus_color(to_iced(body_rgb), focus_set, symbol.uuid),
                        paper,
                    ),
                    delta: focus_color(
                        overrides
                            .variant_value_ink
                            .unwrap_or_else(|| to_iced(value_rgb)),
                        focus_set,
                        symbol.uuid,
                    ),
                };
                not_fitted_marks::push_marks(
                    snapshot.body_of(symbol),
                    symbol,
                    look,
                    &inks,
                    &style,
                    &mut sink,
                    &mut wire_line_styles,
                );
            }
        }
        if draws_body {
            pin_texts.extend(symbol::pin_text_inputs(
                snapshot.body_of(symbol),
                symbol,
                &symbol::PinTextStyle {
                    name: style.pin,
                    number: ink(focus_color(
                        to_iced(&colors.reference),
                        focus_set,
                        symbol.uuid,
                    )),
                    family: style.family.clone(),
                },
            ));
        }

        // A value the active variant gives the part draws in the chrome
        // accent (mockup row 209, #3140), on the CPU replay and the GPU path
        // alike.
        let value_ink = overrides
            .variant_value_ink
            .filter(|_| super::drawn_value::is_variant_value(symbol, overrides.variant_values))
            .unwrap_or_else(|| to_iced(value_rgb));
        let value_color = focus_color(value_ink, focus_set, symbol.uuid);
        let reference = overrides
            .designators
            .and_then(|d| d.get(&symbol.uuid))
            .unwrap_or(&symbol.reference);
        let reference =
            signex_types::designator::display_reference(overrides.designator_standard, reference);
        if !reference.is_empty()
            && let Some(text) = field_text_input(
                symbol,
                &reference,
                symbol.ref_text.as_ref(),
                FieldSlot::Reference,
                to_rgba(stroke_color),
                document_family,
            )
        {
            reference_value_texts.push(text);
        }
        // The value shows its special strings resolved and an `=` expression
        // evaluated; the stored value, which the editor shows, keeps the
        // source (#1596, #1986).
        let value = super::drawn_value::drawn_value(
            &snapshot.symbols,
            symbol,
            overrides.special_strings,
            overrides.designator_standard,
            overrides.variant_values,
        );
        if draws_body
            && !symbol.value.is_empty()
            && let Some(text) = field_text_input(
                symbol,
                &value,
                snapshot.drawn_value_text(symbol).as_deref(),
                FieldSlot::Value,
                to_rgba(value_color),
                document_family,
            )
        {
            reference_value_texts.push(text);
        }
        // Shown parameter texts read as the value does (#4070).
        if draws_body {
            let color = to_rgba(focus_color(to_iced(value_rgb), focus_set, symbol.uuid));
            let words = |field: &signex_types::schematic::SymbolFieldText| {
                super::drawn_value::drawn_field_text(
                    &snapshot.symbols,
                    symbol,
                    field,
                    overrides.special_strings,
                    overrides.designator_standard,
                    overrides.variant_values,
                )
            };
            reference_value_texts.extend(parameter_text_inputs(
                symbol,
                words,
                color,
                document_family,
            ));
        }
    }

    for sheet in &snapshot.child_sheets {
        let x0 = sheet.position.x;
        let y0 = sheet.position.y;
        let x1 = sheet.position.x + sheet.size.0;
        let y1 = sheet.position.y + sheet.size.1;
        let min = transform.world_to_screen((x0, y0));
        let max = transform.world_to_screen((x1, y1));
        let rect_min = iced::Point::new(min.x.min(max.x), min.y.min(max.y));
        let size = iced::Size::new((max.x - min.x).abs(), (max.y - min.y).abs());
        if !rect_visible(rect_min, size, bounds) {
            continue;
        }

        let color = focus_color(to_iced(&colors.global_label), focus_set, sheet.uuid);
        let min_x = x0.min(x1) as f32;
        let min_y = y0.min(y1) as f32;
        let max_x = x0.max(x1) as f32;
        let max_y = y0.max(y1) as f32;
        // A repeated sheet draws as a stack with a ×N pill (#1279).
        let accent = focus_color(to_iced(&colors.selection), focus_set, sheet.uuid);
        let is_repeated = super::repeat_stack::push_repeat_stack(
            sheet,
            &super::repeat_stack::StackLook {
                outline: to_rgba(color),
                accent: to_rgba(accent),
                badge_ink: to_rgba(to_iced(&colors.paper)),
                stroke_mm: overrides.defaults.shape_stroke_mm(sheet.stroke_width) as f32,
                family: resolve_family(None, document_family),
            },
            &mut polygons,
            &mut parameter_texts,
        );
        polygons.push(PolygonInput {
            vertices: vec![
                [min_x, min_y],
                [max_x, min_y],
                [max_x, max_y],
                [min_x, max_y],
            ],
            fill_color: [0.0, 0.0, 0.0, 0.0],
            stroke_color: Some(to_rgba(color)),
            stroke_width_mm: overrides.defaults.shape_stroke_mm(sheet.stroke_width) as f32,
        });

        parameter_texts.push(TextInput {
            content: sheet.name.clone(),
            position: [
                min_x + screen_px_to_world_mm(6.0, transform.scale) as f32,
                min_y + screen_px_to_world_mm(6.0, transform.scale) as f32,
            ],
            size_mm: sheet.name_font.size.map_or(1.05, |mm| mm as f32),
            color: to_rgba(if is_repeated { accent } else { color }),
            bold: sheet.name_font.style.bold,
            italic: sheet.name_font.style.italic,
            family: resolve_family(sheet.name_font.family.as_deref(), document_family),
            rotation_rad: 0.0,
            h_align: HAlign::Left,
            v_align: VAlign::Top,
        });

        for pin in &sheet.pins {
            // A plain entry is a tab with its name, as on paper (#4073); a
            // harness-typed one is drawn by `harness::push`.
            if snapshot.harness.entry_type(pin.uuid).is_none() {
                let shape = signex_types::schematic::sheet_entry_shape(sheet, pin);
                let ink = to_rgba(focus_color(color, focus_set, pin.uuid));
                polygons.push(PolygonInput {
                    vertices: shape
                        .outline
                        .iter()
                        .map(|p| [p.x as f32, p.y as f32])
                        .collect(),
                    fill_color: [0.0, 0.0, 0.0, 0.0],
                    stroke_color: Some(ink),
                    stroke_width_mm: signex_types::schematic::SCHEMATIC_LABEL_MARKER_STROKE_MM
                        as f32,
                });
                parameter_texts.push(TextInput {
                    content: pin.name.clone(),
                    position: [shape.name_at.x as f32, shape.name_at.y as f32],
                    size_mm: pin
                        .font
                        .size
                        .unwrap_or(signex_types::schematic::SCHEMATIC_TEXT_MM)
                        as f32,
                    color: ink,
                    bold: pin.font.style.bold,
                    italic: pin.font.style.italic,
                    family: resolve_family(pin.font.family.as_deref(), document_family),
                    rotation_rad: shape.name_rotation_deg.to_radians() as f32,
                    h_align: shape.name_h_align,
                    v_align: VAlign::Center,
                });
                continue;
            }
            junctions.push(JunctionInput {
                center: [pin.position.x as f32, pin.position.y as f32],
                radius_mm: screen_px_to_world_mm(
                    signex_types::schematic::SCHEMATIC_RENDER_CHILD_SHEET_PIN_RADIUS_PX,
                    transform.scale,
                ) as f32,
                color: to_rgba(Color { a: 0.3, ..color }),
            });
        }
    }

    let mut drawings = Vec::with_capacity(snapshot.drawings.len());
    let mut drawings_front = Vec::new();
    let power_nets = drawings::power_nets_if_tables(snapshot);
    for drawing in &snapshot.drawings {
        let bbox = drawing_aabb(drawing);
        let min = transform.world_to_screen((bbox.min_x, bbox.min_y));
        let max = transform.world_to_screen((bbox.max_x, bbox.max_y));
        let rect_min = iced::Point::new(min.x.min(max.x), min.y.min(max.y));
        let size = iced::Size::new((max.x - min.x).abs(), (max.y - min.y).abs());
        if !rect_visible(rect_min, size, bounds) {
            continue;
        }
        let out = match snapshot.drawing_placement(drawing.uuid()) {
            DrawingPlacement::Behind => &mut drawings,
            DrawingPlacement::Above => &mut drawings_front,
        };
        drawings::push_drawing(
            drawing,
            colors,
            focus_set,
            transform.scale,
            &overrides.defaults,
            out,
        );
        drawings::push_drawing_texts(
            drawing,
            colors,
            focus_set,
            &power_nets,
            &mut parameter_texts,
        );
    }

    for label in &snapshot.labels {
        let screen = transform.world_to_screen((label.position.x, label.position.y));
        if !text_anchor_visible(
            screen,
            bounds,
            22.0,
            &label_aabb_with(Some(WidthSources::of(snapshot)), label, document_family),
            transform.scale,
        ) {
            continue;
        }

        let color = focus_color(label_color(label, colors), focus_set, label.uuid);
        let (polygon, text) = label::label_draw_inputs(
            Some(WidthSources::of(snapshot)),
            label,
            color,
            label::flag_fill(colors),
            document_family,
        );
        polygons.extend(polygon);
        labels.push(text);
    }

    for note in &snapshot.text_notes {
        let pos = transform.world_to_screen((note.position.x, note.position.y));
        let content = note_style::drawn_note_text(overrides.special_strings, &note.text);
        // A plain note is boxed on the text it draws, as the export boxes it.
        let aabb = rich_note::rich_note_aabb(note, overrides.rich_notes).unwrap_or_else(|| {
            note_aabb_with(
                Some(WidthSources::of(snapshot)),
                note,
                &content,
                document_family,
            )
        });
        if !text_anchor_visible(pos, bounds, 28.0, &aabb, transform.scale) {
            continue;
        }

        // The note's own colours, else the theme's (#4368).
        let inks = note_style::note_inks(note, colors, focus_set);
        let color = note_style::text_color(note, colors, focus_set);
        // A compiled rich note draws as vector paths above the circuit
        // (#1114); one with no drawing yet shows its source as text.
        if note.format == signex_types::schematic::TextNoteFormat::Typst
            && rich_note::push_rich_note(
                note,
                overrides.rich_notes.and_then(|r| r.get(note.uuid)),
                inks,
                &overrides.defaults,
                &mut drawings_front,
            )
        {
            continue;
        }
        drawings.extend(note_style::plain_note_box(
            note,
            &aabb,
            &inks,
            &overrides.defaults,
        ));
        parameter_texts.push(text::note_text_input(
            note,
            content.into_owned(),
            color,
            document_family,
        ));
    }

    RendererSnapshot {
        wires,
        junctions,
        arcs,
        polygons,
        top_polygons,
        labels,
        pin_texts,
        reference_value_texts,
        parameter_texts,
        overlays: OverlayInputs::default(),
        erc_markers: Vec::new(),
        drawings,
        drawings_front,
        wire_color_overrides: HashMap::new(),
        wire_line_styles,
    }
}

#[derive(Clone, Copy)]
pub(super) enum FieldSlot {
    Reference,
    Value,
}

/// Text for a symbol's reference/value field. The stored `TextProp` is the
/// single source (draw and hit-test both read it); the fixed offsets below
/// apply only to symbols that carry no `TextProp`. A hidden field draws
/// nothing.
pub(super) fn field_text_input(
    symbol: &Symbol,
    content: &str,
    prop: Option<&TextProp>,
    slot: FieldSlot,
    color: [f32; 4],
    document_family: Option<&str>,
) -> Option<TextInput> {
    // A power port is a net name, not a part: its designator is never drawn,
    // as in the SVG/PDF export (#1771).
    if !symbol.draws_reference() && matches!(slot, FieldSlot::Reference) {
        return None;
    }
    if let Some(prop) = prop {
        if prop.hidden {
            return None;
        }
        // Rotation/justification are stored relative to the symbol; resolve
        // them exactly as the SVG exporter does.
        let (rot_deg, h_align, v_align) = field_effective_style(prop, symbol);
        return Some(TextInput {
            content: content.to_owned(),
            position: [prop.position.x as f32, prop.position.y as f32],
            size_mm: prop.font_size as f32,
            color,
            bold: prop.style.bold,
            italic: prop.style.italic,
            family: resolve_family(prop.font_family.as_deref(), document_family),
            rotation_rad: rot_deg.to_radians() as f32,
            h_align,
            v_align,
        });
    }
    let (dy, v_align) = match slot {
        FieldSlot::Reference => (-3.5, VAlign::Bottom),
        FieldSlot::Value => (3.6, VAlign::Top),
    };
    Some(TextInput {
        content: content.to_owned(),
        position: [symbol.position.x as f32, (symbol.position.y + dy) as f32],
        size_mm: 1.05,
        color,
        bold: false,
        italic: false,
        family: resolve_family(None, document_family),
        rotation_rad: symbol.rotation.to_radians() as f32,
        h_align: HAlign::Center,
        v_align,
    })
}

/// Texts of `symbol`'s parameters (#4070): each at its stored point, size,
/// font and style, resolved as the value's field is and as the export
/// prints it; `words` gives the drawn text, `None` for one that draws none.
pub(super) fn parameter_text_inputs<'s>(
    symbol: &'s Symbol,
    words: impl Fn(&signex_types::schematic::SymbolFieldText) -> Option<String> + 's,
    color: [f32; 4],
    document_family: Option<&'s str>,
) -> impl Iterator<Item = TextInput> + 's {
    symbol.field_texts.iter().filter_map(move |field| {
        let content = words(field)?;
        let prop = &field.text;
        let (rot_deg, h_align, v_align) = field_effective_style(prop, symbol);
        Some(TextInput {
            content,
            position: [prop.position.x as f32, prop.position.y as f32],
            size_mm: prop.font_size as f32,
            color,
            bold: prop.style.bold,
            italic: prop.style.italic,
            family: resolve_family(prop.font_family.as_deref(), document_family),
            rotation_rad: rot_deg.to_radians() as f32,
            h_align,
            v_align,
        })
    })
}

/// Stroke of an arc pushed by [`push_arc`].
pub(super) struct ArcStroke {
    pub id: u64,
    pub width_mm: f32,
    pub color: [f32; 4],
}

/// Where the arc from `start` through `mid` to `end` lies; `None` when the
/// points are collinear and it degenerates to two straight segments.
pub(super) struct ArcGeometry {
    pub center: [f32; 2],
    pub radius_mm: f32,
    pub start_angle_rad: f32,
    pub end_angle_rad: f32,
}

pub(super) fn arc_geometry([start, mid, end]: [Point; 3], scale: f32) -> Option<ArcGeometry> {
    let (cx, cy, r) = circumcircle(start, mid, end)?;
    let a0 = (start.y - cy).atan2(start.x - cx);
    let am = (mid.y - cy).atan2(mid.x - cx);
    let a1 = (end.y - cy).atan2(end.x - cx);
    let (start_angle, end_angle) = if arc_sweeps_through_mid(a0, am, a1) {
        (a0, a1)
    } else {
        (a1, a0)
    };
    Some(ArcGeometry {
        center: [cx as f32, cy as f32],
        radius_mm: r.max(screen_px_to_world_mm(
            signex_types::schematic::SCHEMATIC_RENDER_DRAWING_MIN_ARC_RADIUS_PX,
            scale,
        )) as f32,
        start_angle_rad: start_angle as f32,
        end_angle_rad: end_angle as f32,
    })
}

/// Push the arc from `start` through `mid` to `end`; collinear points fall
/// back to the two straight segments.
pub(super) fn push_arc(
    points @ [start, mid, end]: [Point; 3],
    stroke: ArcStroke,
    scale: f32,
    arcs: &mut Vec<ArcInput>,
    wires: &mut Vec<WireInput>,
) {
    let Some(geometry) = arc_geometry(points, scale) else {
        for (i, (p0, p1)) in [(start, mid), (mid, end)].into_iter().enumerate() {
            wires.push(WireInput {
                id: stroke.id.saturating_add(i as u64),
                p0: [p0.x as f32, p0.y as f32],
                p1: [p1.x as f32, p1.y as f32],
                width_mm: stroke.width_mm,
                explicit_color: Some(stroke.color),
            });
        }
        return;
    };
    arcs.push(ArcInput {
        center: geometry.center,
        radius_mm: geometry.radius_mm,
        start_angle_rad: geometry.start_angle_rad,
        end_angle_rad: geometry.end_angle_rad,
        width_mm: stroke.width_mm,
        color: stroke.color,
    });
}
