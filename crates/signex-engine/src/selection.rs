use signex_types::schematic::{
    Bus, Junction, Label, NoConnect, NoErcDirective, Point, SCHEMATIC_PT_TO_MM, SCHEMATIC_TEXT_MM,
    SchDrawing, SelectedItem, SelectedKind, Symbol, TextNote, Wire, circumcircle,
};

use super::Engine;

/// Row keys of [`SelectionDetails::info`] that callers look up by name.
pub mod info_keys {
    /// A symbol's designator (`Symbol::reference`).
    pub const REFERENCE: &str = "Reference";
    /// The text of a text item; on a designator field, the designator.
    pub const TEXT: &str = "Text";
    /// Prefix of a placed symbol's pin rows: `Pin: <number>` carries
    /// `name \t electrical type \t hidden (Yes/No)`.
    pub const PIN_PREFIX: &str = "Pin: ";
    /// The pin the click that selected the symbol landed on (its key).
    pub const FOCUSED_PIN: &str = "Focused Pin";
    /// A text item's horizontal justification (`Left`, `Center`, `Right`).
    pub const JUSTIFY_H: &str = "Horizontal Justification";
    /// A text item's vertical justification (`Top`, `Center`, `Bottom`).
    pub const JUSTIFY_V: &str = "Vertical Justification";
    /// Prefix of the net a pin sits on, `Pin Net: <number>`; absent when open.
    pub const PIN_NET_PREFIX: &str = "Pin Net: ";
    /// The ERC rule ids a No-ERC directive silences, comma-separated; blank
    /// when it silences every rule (#1699).
    pub const NO_ERC_RULES: &str = "ERC Rules";
    /// Prefix of a pin's geometry row, `Pin Geometry: <number>`: the length
    /// in mm and the library rotation in whole degrees, tab-separated.
    pub const PIN_GEOMETRY_PREFIX: &str = "Pin Geometry: ";
    /// A text note's format word (`typst`, #1114); absent on a plain note.
    pub const NOTE_FORMAT: &str = "Note Format";
    /// A placed part's net-tie flag, `Yes`/`No`; absent on a power port.
    pub const NET_TIE: &str = "Net Tie";
    /// Prefix of a parameter whose text is shown on the sheet,
    /// `Param Shown: <name>` (#4070); absent while it is not.
    pub const PARAM_SHOWN_PREFIX: &str = "Param Shown: ";
    /// A text's stored bold and italic (#4394), as its TSV cell writes them
    /// (`bold`, `italic`, `bold italic`); absent on a plain text.
    pub const TEXT_STYLE: &str = "Text Style";
}

/// The [`info_keys::TEXT_STYLE`] row of a text in `style`, pushed only when
/// it is not plain.
pub(crate) fn push_text_style(
    info: &mut Vec<(String, String)>,
    style: signex_types::schematic::TextStyle,
) {
    if !style.is_plain() {
        info.push((info_keys::TEXT_STYLE.into(), style.cell().into()));
    }
}

// ---------------------------------------------------------------------------
// Selection data types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct ClipboardSelection {
    pub wires: Vec<Wire>,
    pub buses: Vec<Bus>,
    pub labels: Vec<Label>,
    pub symbols: Vec<Symbol>,
    pub junctions: Vec<Junction>,
    pub no_connects: Vec<NoConnect>,
    pub no_erc_directives: Vec<NoErcDirective>,
    /// Net Parameters, Differential Pair, Net Blanket and Compile Mask
    /// directives (#4359).
    pub directives: Vec<signex_types::schematic::SchDirective>,
    pub text_notes: Vec<TextNote>,
    /// Selected harness connectors (with their entries) and wires (#1280).
    pub harness: signex_types::schematic::SheetHarness,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectionAnchor {
    pub uuid: uuid::Uuid,
    pub kind: SelectedKind,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct SelectionDetails {
    pub selected_uuid: uuid::Uuid,
    pub selected_kind: SelectedKind,
    pub info: Vec<(String, String)>,
}

// ---------------------------------------------------------------------------
// impl Engine — selection queries
// ---------------------------------------------------------------------------

impl Engine {
    pub fn has_selected_items(&self, items: &[SelectedItem]) -> bool {
        items.iter().any(|item| self.contains_selected_item(item))
    }

    pub fn selection_is_single_symbol(&self, items: &[SelectedItem]) -> bool {
        matches!(items, [item] if item.kind == SelectedKind::Symbol
            && self.contains_selected_item(item))
    }

    pub fn collect_selection_clipboard(&self, items: &[SelectedItem]) -> ClipboardSelection {
        let mut clipboard = ClipboardSelection::default();
        let doc = &self.document;
        // One id index per collection, built on first use; the copies still
        // follow the selection's order.
        let wires = ById::new(&doc.wires, |w| w.uuid);
        let buses = ById::new(&doc.buses, |b| b.uuid);
        let labels = ById::new(&doc.labels, |l| l.uuid);
        let symbols = ById::new(&doc.symbols, |s| s.uuid);
        let junctions = ById::new(&doc.junctions, |j| j.uuid);
        let no_connects = ById::new(&doc.no_connects, |n| n.uuid);
        let no_erc_directives = ById::new(&doc.no_erc_directives, |d| d.uuid);
        let directives = ById::new(&doc.directives, |d| d.uuid());
        let text_notes = ById::new(&doc.text_notes, |t| t.uuid);

        for item in items {
            let Some(slot) = clipboard_slot(item.kind) else {
                continue;
            };
            let id = item.uuid;
            match slot {
                ClipboardSlot::Wire => clipboard.wires.extend(wires.cloned(id)),
                ClipboardSlot::Bus => clipboard.buses.extend(buses.cloned(id)),
                ClipboardSlot::Label => clipboard.labels.extend(labels.cloned(id)),
                ClipboardSlot::Symbol => clipboard.symbols.extend(symbols.cloned(id)),
                ClipboardSlot::Junction => clipboard.junctions.extend(junctions.cloned(id)),
                ClipboardSlot::NoConnect => clipboard.no_connects.extend(no_connects.cloned(id)),
                ClipboardSlot::NoErcDirective => clipboard
                    .no_erc_directives
                    .extend(no_erc_directives.cloned(id)),
                ClipboardSlot::Directive => clipboard.directives.extend(directives.cloned(id)),
                ClipboardSlot::TextNote => clipboard.text_notes.extend(text_notes.cloned(id)),
                // Gathered below in one pass, in sheet order.
                ClipboardSlot::Harness => {}
            }
        }

        clipboard.harness = crate::clipboard_harness::copied_harness(&self.document.harness, items);
        clipboard
    }

    pub fn selection_anchors(&self, items: &[SelectedItem]) -> Vec<SelectionAnchor> {
        let mut anchors = Vec::new();

        for item in items {
            let position = self
                .document
                .item_anchor(item)
                .or_else(|| self.document.harness.item_anchor(item));

            if let Some(Point { x, y }) = position {
                anchors.push(SelectionAnchor {
                    uuid: item.uuid,
                    kind: item.kind,
                    x,
                    y,
                });
            }
        }

        anchors
    }

    pub fn describe_single_selection(&self, items: &[SelectedItem]) -> Option<SelectionDetails> {
        let [item] = items else {
            return None;
        };

        let fill_type_label = |fill| match fill {
            signex_types::schematic::FillType::None => "None",
            signex_types::schematic::FillType::Outline => "Outline",
            signex_types::schematic::FillType::Background => "Background",
        };

        let mut info: Vec<(String, String)> = Vec::new();

        // A power port's text is part of the port: a stale field item
        // describes the port.
        let item = &self.document.selection_unit(*item);
        match item.kind {
            SelectedKind::Symbol => {
                let symbol = self.document.symbols.iter().find(|s| s.uuid == item.uuid)?;
                let type_label = if symbol.is_power {
                    "Power Port"
                } else {
                    "Symbol"
                };
                info.push(("Type".into(), type_label.into()));
                info.push((info_keys::REFERENCE.into(), symbol.reference.clone()));
                info.push(("Value".into(), symbol.value.clone()));
                if let Some(lib_sym) = self.document.body_of(symbol)
                    && !lib_sym.description.is_empty()
                {
                    info.push(("Description".into(), lib_sym.description.clone()));
                }
                info.push(("Library ID".into(), symbol.lib_id.clone()));
                info.push(("Footprint".into(), symbol.footprint.clone()));
                if !symbol.datasheet.is_empty() {
                    info.push(("Datasheet".into(), symbol.datasheet.clone()));
                }
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2} mm",
                        symbol.position.x,
                        self.document.page_y(symbol.position.y)
                    ),
                ));
                info.push(("Rotation".into(), format!("{:.0}\u{00b0}", symbol.rotation)));
                if symbol.mirror_x {
                    info.push(("Mirror".into(), "X".into()));
                }
                if symbol.mirror_y {
                    info.push(("Mirror".into(), "Y".into()));
                }
                if symbol.unit > 1 {
                    info.push(("Unit".into(), symbol.unit.to_string()));
                }
                info.push((
                    "Locked".into(),
                    if symbol.locked { "Yes" } else { "No" }.into(),
                ));
                info.push(("DNP".into(), if symbol.dnp { "Yes" } else { "No" }.into()));
                if symbol.is_power {
                    push_power_port_text_rows(symbol, &mut info);
                } else {
                    let tie = if symbol.net_tie { "Yes" } else { "No" };
                    info.push((info_keys::NET_TIE.into(), tie.into()));
                }
                let mut custom: Vec<(&String, &String)> = symbol.fields.iter().collect();
                custom.sort_by(|a, b| a.0.cmp(b.0));
                for (name, value) in custom {
                    info.push((format!("Param: {name}"), value.clone()));
                    if symbol.shows_field_text(name) {
                        let key = format!("{}{name}", info_keys::PARAM_SHOWN_PREFIX);
                        info.push((key, String::new()));
                    }
                }
                // One row per pin of the placed unit: `name \t type \t hidden`.
                if let Some(lib) = self.document.resolve_lib_symbol(symbol) {
                    for lp in signex_types::schematic::instance_pins(&lib, symbol) {
                        let pin = &lp.pin;
                        let key = if pin.number.is_empty() {
                            &pin.name
                        } else {
                            &pin.number
                        };
                        info.push((
                            format!("{}{key}", info_keys::PIN_PREFIX),
                            format!(
                                "{}\t{}\t{}",
                                pin.name,
                                pin.direction.label(),
                                if pin.visible { "No" } else { "Yes" }
                            ),
                        ));
                        let rotation = if pin.rotation.is_finite() {
                            (pin.rotation.rem_euclid(360.0).round() as i64) % 360
                        } else {
                            0
                        };
                        info.push((
                            format!("{}{key}", info_keys::PIN_GEOMETRY_PREFIX),
                            format!(
                                "{:.2}\t{rotation}",
                                if pin.length.is_finite() {
                                    pin.length
                                } else {
                                    0.0
                                }
                            ),
                        ));
                    }
                }
            }
            SelectedKind::Wire => {
                let wire = self.document.wires.iter().find(|w| w.uuid == item.uuid)?;
                let dx = wire.end.x - wire.start.x;
                let dy = wire.end.y - wire.start.y;
                let len = (dx * dx + dy * dy).sqrt();
                info.push(("Type".into(), "Wire".into()));
                info.push((
                    "Start".into(),
                    format!(
                        "{:.2}, {:.2}",
                        wire.start.x,
                        self.document.page_y(wire.start.y)
                    ),
                ));
                info.push((
                    "End".into(),
                    format!("{:.2}, {:.2}", wire.end.x, self.document.page_y(wire.end.y)),
                ));
                info.push(("Length".into(), format!("{:.2} mm", len)));
            }
            SelectedKind::Label => {
                let label = self.document.labels.iter().find(|l| l.uuid == item.uuid)?;
                info.push(("Type".into(), format!("{:?} Label", label.label_type)));
                info.push(("Text".into(), label.text.clone()));
                info.push(("Net Name".into(), label.text.clone()));
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2}",
                        label.position.x,
                        self.document.page_y(label.position.y)
                    ),
                ));
                info.push(("Rotation".into(), format!("{:.0}°", label.rotation)));
                info.push(("Text Size".into(), text_size_pt(label.font_size)));
                if let Some(family) = &label.font_family {
                    info.push(("Font Family".into(), family.clone()));
                }
                push_text_style(&mut info, label.style);
                info.push((
                    info_keys::JUSTIFY_H.into(),
                    h_align_label(label.justify).into(),
                ));
            }
            SelectedKind::Junction => {
                let junction = self
                    .document
                    .junctions
                    .iter()
                    .find(|j| j.uuid == item.uuid)?;
                info.push(("Type".into(), "Junction".into()));
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2}",
                        junction.position.x,
                        self.document.page_y(junction.position.y)
                    ),
                ));
            }
            SelectedKind::NoConnect => {
                let no_connect = self
                    .document
                    .no_connects
                    .iter()
                    .find(|nc| nc.uuid == item.uuid)?;
                info.push(("Type".into(), "No Connect".into()));
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2}",
                        no_connect.position.x,
                        self.document.page_y(no_connect.position.y)
                    ),
                ));
            }
            SelectedKind::NoErcDirective => {
                let directive = self
                    .document
                    .no_erc_directives
                    .iter()
                    .find(|d| d.uuid == item.uuid)?;
                info.push(("Type".into(), "No ERC Directive".into()));
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2}",
                        directive.position.x,
                        self.document.page_y(directive.position.y)
                    ),
                ));
                // The rules it silences; blank means every rule (#1699).
                let rules = directive.rules.join(", ");
                info.push((info_keys::NO_ERC_RULES.into(), rules));
            }
            SelectedKind::TextNote => {
                let text_note = self
                    .document
                    .text_notes
                    .iter()
                    .find(|t| t.uuid == item.uuid)?;
                info.push(("Type".into(), "Text Note".into()));
                info.push(("Text".into(), text_note.text.clone()));
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2}",
                        text_note.position.x,
                        self.document.page_y(text_note.position.y)
                    ),
                ));
                info.push(("Rotation".into(), format!("{:.0}°", text_note.rotation)));
                info.push(("Text Size".into(), text_size_pt(text_note.font_size)));
                if let Some(family) = &text_note.font_family {
                    info.push(("Font Family".into(), family.clone()));
                }
                push_text_style(&mut info, text_note.style);
                info.push((
                    info_keys::JUSTIFY_H.into(),
                    h_align_label(text_note.justify_h).into(),
                ));
                info.push((
                    info_keys::JUSTIFY_V.into(),
                    v_align_label(text_note.justify_v).into(),
                ));
                if !text_note.format.is_plain() {
                    let word = text_note.format.as_str();
                    info.push((info_keys::NOTE_FORMAT.into(), word.into()));
                }
            }
            SelectedKind::ChildSheet => {
                let child_sheet = self
                    .document
                    .child_sheets
                    .iter()
                    .find(|cs| cs.uuid == item.uuid)?;
                info.push(("Type".into(), "Hierarchical Sheet".into()));
                info.push(("Name".into(), child_sheet.name.clone()));
                info.push(("File".into(), child_sheet.filename.clone()));
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2}",
                        child_sheet.position.x,
                        self.document.page_y(child_sheet.position.y)
                    ),
                ));
                info.push((
                    "Size".into(),
                    format!("{:.1} x {:.1} mm", child_sheet.size.0, child_sheet.size.1),
                ));
            }
            SelectedKind::SheetPin => {
                let (sheet_name, sheet_file, sheet_pin) =
                    self.document.child_sheets.iter().find_map(|cs| {
                        cs.pins
                            .iter()
                            .find(|p| p.uuid == item.uuid)
                            .map(|p| (cs.name.clone(), cs.filename.clone(), p))
                    })?;
                info.push(("Type".into(), "Sheet Pin".into()));
                info.push(("Sheet".into(), sheet_name));
                info.push(("Sheet File".into(), sheet_file));
                info.push(("Name".into(), sheet_pin.name.clone()));
                info.push(("Direction".into(), sheet_pin.direction.clone()));
                // A harness-typed entry draws its type, not its name (#4436).
                if let Some(harness) = self.document.harness.entry_type(sheet_pin.uuid) {
                    info.push(("Harness Type".into(), harness.to_string()));
                }
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2}",
                        sheet_pin.position.x,
                        self.document.page_y(sheet_pin.position.y)
                    ),
                ));
                // The entry's font (#4400), each row only when it is set.
                if let Some(size) = sheet_pin.font.size {
                    info.push(("Text Size".into(), text_size_pt(size)));
                }
                if let Some(family) = &sheet_pin.font.family {
                    info.push(("Font Family".into(), family.clone()));
                }
                push_text_style(&mut info, sheet_pin.font.style);
            }
            SelectedKind::Bus => {
                let bus = self.document.buses.iter().find(|b| b.uuid == item.uuid)?;
                info.push(("Type".into(), "Bus".into()));
                info.push((
                    "Start".into(),
                    format!(
                        "{:.2}, {:.2}",
                        bus.start.x,
                        self.document.page_y(bus.start.y)
                    ),
                ));
                info.push((
                    "End".into(),
                    format!("{:.2}, {:.2}", bus.end.x, self.document.page_y(bus.end.y)),
                ));
            }
            SelectedKind::BusEntry => {
                info.push(("Type".into(), "Bus Entry".into()));
            }
            SelectedKind::Drawing => {
                let d = self
                    .document
                    .drawings
                    .iter()
                    .find(|d| d.uuid() == item.uuid)?;
                match d {
                    SchDrawing::Line {
                        start, end, width, ..
                    } => {
                        info.push(("Type".into(), "Line".into()));
                        info.push((
                            "Start".into(),
                            format!("{:.2}, {:.2}", start.x, self.document.page_y(start.y)),
                        ));
                        info.push((
                            "End".into(),
                            format!("{:.2}, {:.2}", end.x, self.document.page_y(end.y)),
                        ));
                        info.push(("Width".into(), format!("{width:.3}")));
                    }
                    SchDrawing::Rect {
                        start,
                        end,
                        width,
                        fill,
                        ..
                    } => {
                        info.push(("Type".into(), "Rectangle".into()));
                        let x0 = start.x.min(end.x);
                        let y0 = start.y.min(end.y);
                        let w = (end.x - start.x).abs();
                        let h = (end.y - start.y).abs();
                        let y0 = self.document.page_y(y0);
                        info.push(("Position".into(), format!("{x0:.2}, {y0:.2}")));
                        info.push(("Width".into(), format!("{w:.2}")));
                        info.push(("Height".into(), format!("{h:.2}")));
                        info.push(("Border".into(), format!("{width:.3}")));
                        info.push(("Fill".into(), fill_type_label(*fill).into()));
                    }
                    SchDrawing::Circle {
                        center,
                        radius,
                        width,
                        fill,
                        ..
                    } => {
                        info.push(("Type".into(), "Circle".into()));
                        info.push((
                            "Center".into(),
                            format!("{:.2}, {:.2}", center.x, self.document.page_y(center.y)),
                        ));
                        info.push(("Radius".into(), format!("{radius:.3}")));
                        info.push(("Border".into(), format!("{width:.3}")));
                        info.push(("Fill".into(), fill_type_label(*fill).into()));
                    }
                    SchDrawing::Arc {
                        start,
                        mid,
                        end,
                        width,
                        ..
                    } => {
                        info.push(("Type".into(), "Arc".into()));
                        if let Some((cx, cy, radius)) = circumcircle(*start, *mid, *end) {
                            let sa: f64 = (start.y - cy).atan2(start.x - cx);
                            let ea: f64 = (end.y - cy).atan2(end.x - cx);
                            let norm = |a: f64| -> f64 {
                                let mut t = a.to_degrees() % 360.0;
                                if t < 0.0 {
                                    t += 360.0;
                                }
                                t
                            };
                            let shown_cy = self.document.page_y(cy);
                            info.push(("Center".into(), format!("{cx:.2}, {shown_cy:.2}")));
                            info.push(("Radius".into(), format!("{radius:.3}")));
                            info.push(("Start Angle".into(), format!("{:.3}", norm(sa))));
                            info.push(("End Angle".into(), format!("{:.3}", norm(ea))));
                        } else {
                            info.push((
                                "Start".into(),
                                format!("{:.2}, {:.2}", start.x, self.document.page_y(start.y)),
                            ));
                            info.push((
                                "Mid".into(),
                                format!("{:.2}, {:.2}", mid.x, self.document.page_y(mid.y)),
                            ));
                            info.push((
                                "End".into(),
                                format!("{:.2}, {:.2}", end.x, self.document.page_y(end.y)),
                            ));
                        }
                        info.push(("Width".into(), format!("{width:.3}")));
                    }
                    SchDrawing::Polyline {
                        points,
                        width,
                        fill,
                        ..
                    } => {
                        info.push(("Type".into(), "Polygon".into()));
                        info.push(("Vertices".into(), format!("{}", points.len())));
                        info.push(("Border".into(), format!("{width:.3}")));
                        info.push(("Fill".into(), fill_type_label(*fill).into()));
                    }
                    SchDrawing::Bezier(b) => {
                        info.push(("Type".into(), "Bezier".into()));
                        info.push((
                            "Start".into(),
                            format!("{:.2}, {:.2}", b.start.x, self.document.page_y(b.start.y)),
                        ));
                        info.push((
                            "End".into(),
                            format!("{:.2}, {:.2}", b.end.x, self.document.page_y(b.end.y)),
                        ));
                        info.push(("Width".into(), format!("{:.3}", b.width)));
                    }
                    SchDrawing::Curve(c) => {
                        info.extend(crate::curve_info::rows(c, |y| self.document.page_y(y)));
                    }
                    SchDrawing::Dimension(dim) => {
                        info.push(("Type".into(), "Dimension".into()));
                        info.push(("Length".into(), format!("{:.3}", dim.measured_mm())));
                        info.push((info_keys::TEXT.into(), dim.label()));
                    }
                    SchDrawing::Table(t) => {
                        let (rows, columns) = t.size();
                        info.push(("Type".into(), "Table".into()));
                        info.push(("Rows".into(), rows.to_string()));
                        info.push(("Columns".into(), columns.to_string()));
                    }
                    SchDrawing::Image(i) => {
                        info.push(("Type".into(), "Image".into()));
                        info.push(("File".into(), i.file.clone()));
                        info.push(("Width".into(), format!("{:.3}", i.width)));
                        info.push(("Height".into(), format!("{:.3}", i.height)));
                    }
                    SchDrawing::TimingDiagram(t) => {
                        info.push(("Type".into(), "Timing Diagram".into()));
                        info.push(("Scale".into(), format!("{} %", t.scale_percent)));
                        let degrees = u16::from(t.rotation) * 90;
                        info.push(("Rotation".into(), format!("{degrees}°")));
                    }
                }
            }
            SelectedKind::SymbolRefField => {
                let symbol = self.document.symbols.iter().find(|s| s.uuid == item.uuid)?;
                let ref_text = symbol.ref_text.as_ref()?;
                info.push(("Type".into(), "Reference Field".into()));
                info.push((info_keys::TEXT.into(), symbol.reference.clone()));
                info.push((info_keys::REFERENCE.into(), symbol.reference.clone()));
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2} mm",
                        ref_text.position.x,
                        self.document.page_y(ref_text.position.y)
                    ),
                ));
                let effective_rot = (symbol.rotation + ref_text.rotation).rem_euclid(360.0);
                info.push(("Rotation".into(), format!("{effective_rot:.0}°")));
                info.push(("Text Size".into(), text_size_pt(ref_text.font_size)));
                if let Some(family) = &ref_text.font_family {
                    info.push(("Font Family".into(), family.clone()));
                }
                push_text_style(&mut info, ref_text.style);
                info.push((
                    info_keys::JUSTIFY_H.into(),
                    h_align_label(ref_text.justify_h).into(),
                ));
                info.push((
                    info_keys::JUSTIFY_V.into(),
                    v_align_label(ref_text.justify_v).into(),
                ));
                info.push((
                    "Visible".into(),
                    // A power port's designator is never drawn (#1799).
                    if ref_text.hidden || symbol.is_power {
                        "No"
                    } else {
                        "Yes"
                    }
                    .into(),
                ));
                info.push((
                    "Fields Autoplaced".into(),
                    if symbol.fields_autoplaced {
                        "Yes"
                    } else {
                        "No"
                    }
                    .into(),
                ));
            }
            SelectedKind::SymbolValField => {
                let symbol = self.document.symbols.iter().find(|s| s.uuid == item.uuid)?;
                let value_text = symbol.val_text.as_ref()?;
                info.push(("Type".into(), "Value Field".into()));
                info.push(("Text".into(), symbol.value.clone()));
                info.push(("Value".into(), symbol.value.clone()));
                info.push((
                    "Position".into(),
                    format!(
                        "{:.2}, {:.2} mm",
                        value_text.position.x,
                        self.document.page_y(value_text.position.y)
                    ),
                ));
                let effective_rot = (symbol.rotation + value_text.rotation).rem_euclid(360.0);
                info.push(("Rotation".into(), format!("{effective_rot:.0}°")));
                info.push(("Text Size".into(), text_size_pt(value_text.font_size)));
                if let Some(family) = &value_text.font_family {
                    info.push(("Font Family".into(), family.clone()));
                }
                push_text_style(&mut info, value_text.style);
                info.push((
                    info_keys::JUSTIFY_H.into(),
                    h_align_label(value_text.justify_h).into(),
                ));
                info.push((
                    info_keys::JUSTIFY_V.into(),
                    v_align_label(value_text.justify_v).into(),
                ));
                info.push((
                    "Visible".into(),
                    if value_text.hidden { "No" } else { "Yes" }.into(),
                ));
                info.push((
                    "Fields Autoplaced".into(),
                    if symbol.fields_autoplaced {
                        "Yes"
                    } else {
                        "No"
                    }
                    .into(),
                ));
            }
            SelectedKind::SymbolParamField => info.extend(self.param_text_info(item.uuid)?),
            SelectedKind::Directive => info.extend(self.directive_info(item.uuid)?),
            SelectedKind::HarnessConnector
            | SelectedKind::HarnessEntry
            | SelectedKind::HarnessWire => info.extend(self.harness_info(item)?),
        }

        // A symbol lists its own `Locked` row above; the other lockable kinds
        // list theirs here (#1573), for the Properties "Locked" checkbox.
        if let Some(locked) = self.item_locked(item) {
            info.push(("Locked".into(), if locked { "Yes" } else { "No" }.into()));
        }

        Some(SelectionDetails {
            selected_uuid: item.uuid,
            selected_kind: item.kind,
            info,
        })
    }
}

/// A horizontal justification as the Properties rows name it.
pub(crate) fn h_align_label(align: signex_types::schematic::HAlign) -> &'static str {
    match align {
        signex_types::schematic::HAlign::Left => "Left",
        signex_types::schematic::HAlign::Center => "Center",
        signex_types::schematic::HAlign::Right => "Right",
    }
}

/// A vertical justification as the Properties rows name it.
pub(crate) fn v_align_label(align: signex_types::schematic::VAlign) -> &'static str {
    match align {
        signex_types::schematic::VAlign::Top => "Top",
        signex_types::schematic::VAlign::Center => "Center",
        signex_types::schematic::VAlign::Bottom => "Bottom",
    }
}

/// A text height in mm as the whole points the Properties rows show.
pub(crate) fn text_size_pt(mm: f64) -> String {
    format!("{}", (mm.max(0.0) / SCHEMATIC_PT_TO_MM).round() as i32)
}

/// Mockup row 45: a power port's net-name text size and face, read as
/// `power_port_value_text` draws them (10 pt when no value text is stored).
fn push_power_port_text_rows(symbol: &Symbol, info: &mut Vec<(String, String)>) {
    let value_text = symbol.val_text.as_ref();
    let size_mm = value_text.map_or(SCHEMATIC_TEXT_MM, |t| t.font_size);
    info.push(("Text Size".into(), text_size_pt(size_mm)));
    if let Some(family) = value_text.and_then(|t| t.font_family.as_ref()) {
        info.push(("Font Family".into(), family.clone()));
    }
    // The name's bold and italic, for the port's Style row (#4394).
    if let Some(text) = value_text {
        push_text_style(info, text.style);
    }
}

// ---------------------------------------------------------------------------
// Cut = copy + delete, but the two must agree on what they carry
// ---------------------------------------------------------------------------

/// A sheet collection looked up by id, the index built on the first lookup.
/// A repeated id finds its first item, as a search in sheet order would.
struct ById<'a, T> {
    items: &'a [T],
    id_of: fn(&T) -> uuid::Uuid,
    index: std::cell::OnceCell<std::collections::HashMap<uuid::Uuid, &'a T>>,
}

impl<'a, T: Clone> ById<'a, T> {
    fn new(items: &'a [T], id_of: fn(&T) -> uuid::Uuid) -> Self {
        Self {
            items,
            id_of,
            index: std::cell::OnceCell::new(),
        }
    }

    /// A copy of the item with `id`, if the collection holds one.
    fn cloned(&self, id: uuid::Uuid) -> Option<T> {
        let index = self.index.get_or_init(|| {
            #[cfg(test)]
            crate::pass_counts::note(crate::pass_counts::Pass::ClipboardLookup);
            self.items
                .iter()
                .rev()
                .map(|item| ((self.id_of)(item), item))
                .collect()
        });
        index.get(&id).copied().cloned()
    }
}

/// Which `ClipboardSelection` field a kind is copied into by
/// `collect_selection_clipboard` (above). The match is exhaustive over
/// `SelectedKind` (no `_` arm), so a new variant is a compile error here
/// until it's classified — this is the one place that decides what
/// clipboard-based Copy/Cut/Paste can carry; `clipboard_can_carry` and
/// `collect_selection_clipboard` both derive from it instead of keeping
/// their own list.
enum ClipboardSlot {
    Wire,
    Bus,
    Label,
    Symbol,
    Junction,
    NoConnect,
    NoErcDirective,
    /// A Net Parameters, Differential Pair, Net Blanket or Compile Mask
    /// directive (#4359).
    Directive,
    TextNote,
    /// A harness connector (entries included) or harness wire; copied by
    /// `clipboard_harness::copied_harness` in one pass.
    Harness,
}

fn clipboard_slot(kind: SelectedKind) -> Option<ClipboardSlot> {
    match kind {
        SelectedKind::Wire => Some(ClipboardSlot::Wire),
        SelectedKind::Bus => Some(ClipboardSlot::Bus),
        SelectedKind::Label => Some(ClipboardSlot::Label),
        SelectedKind::Symbol => Some(ClipboardSlot::Symbol),
        SelectedKind::Junction => Some(ClipboardSlot::Junction),
        SelectedKind::NoConnect => Some(ClipboardSlot::NoConnect),
        SelectedKind::NoErcDirective => Some(ClipboardSlot::NoErcDirective),
        SelectedKind::Directive => Some(ClipboardSlot::Directive),
        SelectedKind::TextNote => Some(ClipboardSlot::TextNote),
        SelectedKind::HarnessConnector | SelectedKind::HarnessWire => Some(ClipboardSlot::Harness),
        // An entry lives in its connector's slot list; copy the connector.
        SelectedKind::HarnessEntry
        | SelectedKind::BusEntry
        | SelectedKind::SheetPin
        | SelectedKind::ChildSheet
        | SelectedKind::Drawing
        | SelectedKind::SymbolRefField
        | SelectedKind::SymbolValField
        | SelectedKind::SymbolParamField => None,
    }
}

fn clipboard_can_carry(kind: SelectedKind) -> bool {
    clipboard_slot(kind).is_some()
}

/// Splits a selection into the subset Cut can safely copy-then-delete and
/// the remainder it must leave untouched. Cut is copy + delete; a kind
/// `collect_selection_clipboard` can't carry (`ChildSheet`, `SheetPin`,
/// `Drawing`, `BusEntry`, …) would otherwise get deleted with nothing in
/// the clipboard to restore it — a silent destroy, not a no-op (#341:
/// sheet clipboard support itself is out of scope, but Cut must not desync
/// from what Copy can actually carry).
pub fn partition_cuttable(items: &[SelectedItem]) -> (Vec<SelectedItem>, Vec<SelectedItem>) {
    items
        .iter()
        .copied()
        .partition(|item| clipboard_can_carry(item.kind))
}

/// One kind a Copy left out of the selection, with how many of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeftOut {
    pub kind: SelectedKind,
    /// The kind as a Messages line names it.
    pub name: &'static str,
    pub count: usize,
}

impl Engine {
    /// What a Copy of `items` leaves out, by kind in the order first
    /// selected (#4359): every kind the clipboard does not carry
    /// ([`clipboard_slot`]). A symbol field travels with its symbol and a
    /// harness entry with its connector, so one counts only when its owner
    /// is not in `items`.
    #[must_use]
    pub fn left_out_of_copy(&self, items: &[SelectedItem]) -> Vec<LeftOut> {
        let has = |kind: SelectedKind, id: uuid::Uuid| {
            (items.iter()).any(|i| i.kind == kind && i.uuid == id)
        };
        let doc = self.document();
        let mut out: Vec<LeftOut> = Vec::new();
        for item in items.iter().filter(|i| !clipboard_can_carry(i.kind)) {
            let carried_by_owner = match item.kind {
                SelectedKind::SymbolRefField
                | SelectedKind::SymbolValField
                | SelectedKind::SymbolParamField => {
                    (doc.part_of_item(item)).is_some_and(|symbol| has(SelectedKind::Symbol, symbol))
                }
                SelectedKind::HarnessEntry => doc.harness.connectors.iter().any(|c| {
                    has(SelectedKind::HarnessConnector, c.uuid)
                        && c.entries.iter().any(|e| e.uuid == item.uuid)
                }),
                _ => false,
            };
            if carried_by_owner {
                continue;
            }
            match out.iter_mut().find(|l| l.kind == item.kind) {
                Some(left) => left.count += 1,
                None => out.push(LeftOut {
                    kind: item.kind,
                    name: left_out_name(item.kind),
                    count: 1,
                }),
            }
        }
        out
    }
}

/// A kind as the left-out line names it: a symbol field by its own name,
/// any other kind as [`crate::kind_label`] does.
fn left_out_name(kind: SelectedKind) -> &'static str {
    match kind {
        SelectedKind::SymbolRefField => "Designator text",
        SelectedKind::SymbolValField => "Value text",
        SelectedKind::SymbolParamField => "Parameter text",
        _ => crate::kind_label(kind),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_can_carry_matches_the_documented_ten_kinds() {
        // #465: `clipboard_can_carry` and `collect_selection_clipboard` both
        // derive from `clipboard_slot`'s single exhaustive match, so this
        // pins down which kinds that match currently classifies as
        // carryable rather than trusting two independently-maintained lists.
        let carryable: Vec<SelectedKind> = [
            SelectedKind::Symbol,
            SelectedKind::Wire,
            SelectedKind::Bus,
            SelectedKind::BusEntry,
            SelectedKind::Junction,
            SelectedKind::NoConnect,
            SelectedKind::NoErcDirective,
            SelectedKind::Label,
            SelectedKind::SheetPin,
            SelectedKind::TextNote,
            SelectedKind::ChildSheet,
            SelectedKind::Drawing,
            SelectedKind::Directive,
            SelectedKind::SymbolRefField,
            SelectedKind::SymbolValField,
            SelectedKind::HarnessConnector,
            SelectedKind::HarnessEntry,
            SelectedKind::HarnessWire,
        ]
        .into_iter()
        .filter(|k| clipboard_can_carry(*k))
        .collect();

        assert_eq!(
            carryable,
            vec![
                SelectedKind::Symbol,
                SelectedKind::Wire,
                SelectedKind::Bus,
                SelectedKind::Junction,
                SelectedKind::NoConnect,
                SelectedKind::NoErcDirective,
                SelectedKind::Label,
                SelectedKind::TextNote,
                // #4359: a sheet directive carries every field.
                SelectedKind::Directive,
                // #1280: a connector carries its entries.
                SelectedKind::HarnessConnector,
                SelectedKind::HarnessWire,
            ]
        );
    }

    /// #4359: a Copy names what it leaves out, a field without its symbol
    /// and an entry without its connector included.
    #[test]
    fn a_copy_counts_what_it_leaves_out_and_not_what_an_owner_carries() {
        use signex_types::schematic::{
            HarnessConnector, HarnessEntry, SchematicSheet, SheetHarness,
        };
        let id = |n: u128| uuid::Uuid::from_u128(0x4359_2000 + n);
        let connector = |uuid, entry| HarnessConnector {
            uuid,
            harness_type: "UART".into(),
            position: Point::new(0.0, 0.0),
            width: 5.08,
            entry_pitch: 2.54,
            rotation: 0.0,
            entries: vec![HarnessEntry {
                uuid: entry,
                name: "TX".into(),
            }],
            locked: false,
        };
        let sheet = SchematicSheet {
            symbols: vec![
                Symbol {
                    uuid: id(1),
                    ..Symbol::default()
                },
                Symbol {
                    uuid: id(2),
                    ..Symbol::default()
                },
            ],
            harness: SheetHarness {
                connectors: vec![connector(id(3), id(4)), connector(id(5), id(6))],
                ..Default::default()
            },
            ..Default::default()
        };
        let engine = Engine::new(sheet).expect("engine");
        let items = [
            SelectedItem::new(id(7), SelectedKind::BusEntry),
            SelectedItem::new(id(1), SelectedKind::SymbolRefField),
            SelectedItem::new(id(2), SelectedKind::Symbol),
            SelectedItem::new(id(2), SelectedKind::SymbolValField),
            SelectedItem::new(id(4), SelectedKind::HarnessEntry),
            SelectedItem::new(id(5), SelectedKind::HarnessConnector),
            SelectedItem::new(id(6), SelectedKind::HarnessEntry),
            SelectedItem::new(id(8), SelectedKind::BusEntry),
            SelectedItem::new(id(9), SelectedKind::Wire),
        ];
        let left: Vec<(SelectedKind, &str, usize)> = (engine.left_out_of_copy(&items).iter())
            .map(|l| (l.kind, l.name, l.count))
            .collect();
        assert_eq!(
            left,
            [
                (SelectedKind::BusEntry, "Bus entry", 2),
                (SelectedKind::SymbolRefField, "Designator text", 1),
                (SelectedKind::HarnessEntry, "Harness entry", 1),
            ]
        );
        let carried = [SelectedItem::new(id(9), SelectedKind::Wire)];
        assert!(engine.left_out_of_copy(&carried).is_empty());
    }

    #[test]
    fn sheet_pin_direction_is_shown_without_debug_quoting() {
        use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet, SheetPin};
        let pin_uuid = uuid::Uuid::now_v7();
        let sheet = SchematicSheet {
            child_sheets: vec![ChildSheet {
                uuid: uuid::Uuid::now_v7(),
                name: "Child".into(),
                filename: "child.snxsch".into(),
                position: Point::new(0.0, 0.0),
                size: (10.0, 10.0),
                stroke_width: 0.0,
                fill: FillType::None,
                stroke_color: None,
                fill_color: None,
                fields_autoplaced: false,
                pins: vec![SheetPin {
                    uuid: pin_uuid,
                    name: "IN".into(),
                    direction: "input".into(),
                    position: Point::new(0.0, 5.0),
                    rotation: 0.0,
                    auto_generated: false,
                    user_moved: false,
                    font: Default::default(),
                }],
                instances: Vec::new(),
                library_sheet: None,
                name_font: Default::default(),
                filename_font: Default::default(),
            }],
            ..Default::default()
        };
        let mut typed = sheet.clone();
        let engine = Engine::new(sheet).expect("engine");
        let details = engine
            .describe_single_selection(&[SelectedItem::new(pin_uuid, SelectedKind::SheetPin)])
            .expect("details");
        let row = |info: &[(String, String)], key: &str| {
            (info.iter().find(|(k, _)| k == key)).map(|(_, v)| v.clone())
        };
        assert_eq!(row(&details.info, "Direction").as_deref(), Some("input"));
        assert_eq!(row(&details.info, "Harness Type"), None);

        // #4436: a harness-typed entry names its type, which Properties
        // reads to say the entry's font is not drawn on the canvas.
        typed.harness.entry_types.insert(pin_uuid, "SPI_BUS".into());
        let engine = Engine::new(typed).expect("engine");
        let details = engine
            .describe_single_selection(&[SelectedItem::new(pin_uuid, SelectedKind::SheetPin)])
            .expect("details");
        assert_eq!(
            row(&details.info, "Harness Type").as_deref(),
            Some("SPI_BUS")
        );
    }

    /// #3145: a part says whether it is a net tie; a power port never does.
    #[test]
    fn a_part_reports_its_net_tie_flag_and_a_power_port_none() {
        use signex_types::schematic::{SchematicSheet, Symbol};
        let (tie, port) = (uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
        let sheet = SchematicSheet {
            symbols: vec![
                Symbol {
                    uuid: tie,
                    net_tie: true,
                    ..Symbol::default()
                },
                Symbol {
                    uuid: port,
                    is_power: true,
                    ..Symbol::default()
                },
            ],
            ..Default::default()
        };
        let engine = Engine::new(sheet).expect("engine");
        let net_tie = |id| {
            let details = engine
                .describe_single_selection(&[SelectedItem::new(id, SelectedKind::Symbol)])
                .expect("details");
            details
                .info
                .into_iter()
                .find(|(k, _)| k == info_keys::NET_TIE)
                .map(|(_, v)| v)
        };
        assert_eq!(net_tie(tie).as_deref(), Some("Yes"));
        assert_eq!(net_tie(port), None);
    }

    /// #2024 - the justification rows carry the keys the properties panel
    /// reads (`info_keys`), for a label and a text note alike.
    #[test]
    fn left_justified_text_reports_left_under_the_shared_key() {
        use signex_types::schematic::{HAlign, Point, SchematicSheet, TextNote, VAlign};
        let id = uuid::Uuid::now_v7();
        let note = TextNote {
            uuid: id,
            text: "n".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: HAlign::Left,
            justify_v: VAlign::Top,
            locked: false,
            format: Default::default(),
            rich: Default::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        };
        let engine = Engine::new(SchematicSheet {
            text_notes: vec![note],
            ..Default::default()
        })
        .expect("engine");
        let details = engine
            .describe_single_selection(&[SelectedItem::new(id, SelectedKind::TextNote)])
            .expect("details");
        let get = |key: &str| {
            details
                .info
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get(info_keys::JUSTIFY_H), Some("Left"));
        assert_eq!(get(info_keys::JUSTIFY_V), Some("Top"));
    }

    /// #4394 - a styled text names its style under the shared key, as its
    /// TSV cell writes it; a plain one has no such row.
    #[test]
    fn a_styled_text_names_its_style_and_a_plain_one_none() {
        use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, TextStyle};
        let (plain, styled) = (uuid::Uuid::now_v7(), uuid::Uuid::now_v7());
        let mut bold = Label::with_id(styled, "B", Point::new(10.0, 0.0), LabelType::Net);
        bold.style = TextStyle {
            bold: true,
            italic: true,
        };
        let engine = Engine::new(SchematicSheet {
            labels: vec![
                Label::with_id(plain, "A", Point::new(0.0, 0.0), LabelType::Net),
                bold,
            ],
            ..Default::default()
        })
        .expect("engine");
        let style_row = |id| {
            let details = engine
                .describe_single_selection(&[SelectedItem::new(id, SelectedKind::Label)])
                .expect("details");
            (details.info.into_iter())
                .find(|(k, _)| k == info_keys::TEXT_STYLE)
                .map(|(_, v)| v)
        };
        assert_eq!(style_row(styled).as_deref(), Some("bold italic"));
        assert_eq!(style_row(plain), None);
    }

    fn power_port_rows(
        val_text: Option<signex_types::schematic::TextProp>,
    ) -> Vec<(String, String)> {
        let id = uuid::Uuid::now_v7();
        let port = Symbol {
            uuid: id,
            lib_id: "power:bar".into(),
            value: "+3V3".into(),
            is_power: true,
            val_text,
            ..Symbol::default()
        };
        let engine = Engine::new(signex_types::schematic::SchematicSheet {
            symbols: vec![port],
            ..Default::default()
        })
        .expect("engine");
        engine
            .describe_single_selection(&[SelectedItem::new(id, SelectedKind::Symbol)])
            .expect("details")
            .info
    }

    /// Mockup row 45: a power port reports its net-name text's size in
    /// points and its own font family, the rows a net label reports.
    #[test]
    fn a_power_port_reports_its_text_size_and_font_family() {
        use signex_types::schematic::{HAlign, TextProp, VAlign};
        let rows = power_port_rows(Some(TextProp {
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            font_size: 14.0 * SCHEMATIC_PT_TO_MM,
            font_family: Some("Iosevka".into()),
            style: Default::default(),
            justify_h: HAlign::Center,
            justify_v: VAlign::Bottom,
            hidden: false,
        }));
        let get = |key: &str| rows.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        assert_eq!(get("Text Size"), Some("14"));
        assert_eq!(get("Font Family"), Some("Iosevka"));
    }

    /// A power port with no stored value text draws it at the schematic
    /// text size and inherits the sheet's family, so it reports that size
    /// and no family of its own.
    #[test]
    fn a_power_port_without_value_text_reports_the_drawn_default() {
        let rows = power_port_rows(None);
        let get = |key: &str| rows.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        assert_eq!(get("Text Size"), Some("10"));
        assert_eq!(get("Font Family"), None);
    }
}
