//! A `DocumentPatch` must name every collection its command changed.
//!
//! The app's render cache copies only the collections a patch reports, so a
//! patch that is too narrow draws stale geometry that hit-testing disagrees
//! with. For every `Command` kind (and each selection kind for the
//! selection commands), the collections that differ between the document
//! before and after must be a subset of the returned patch, and the same
//! must hold for the undo and redo that replay it.

use crate::test_support::test_sheet;
use crate::{
    AnnotateMode, Command, CommandKind, DocumentPatch, Engine, MirrorAxis, ReorderDirection,
    SymbolTextField, TextTarget,
};
use signex_types::schematic::LinkStamp;
use signex_types::schematic::{
    AnnotateOrder, BodyStyle, Bus, BusEntry, ChildSheet, FillType, HAlign, Junction, Label,
    LabelType, LibPin, LibSymbol, NoConnect, NoErcDirective, Pin, PinDirection, PinShapeStyle,
    Point, SchDirective, SchDrawing, SchematicSheet, SelectedItem, SelectedKind, SheetPin,
    StrokeColor, Symbol, SymbolTransform, TextNote, TextProp, VAlign, Wire,
};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Deterministic id: `group` names the collection, `n` the element in it.
fn uid(group: u128, n: u128) -> Uuid {
    Uuid::from_u128(group * 100 + n)
}

const SYMBOL: u128 = 1;
const WIRE: u128 = 2;
const JUNCTION: u128 = 3;
const LABEL: u128 = 4;
const TEXT_NOTE: u128 = 5;
const BUS: u128 = 6;
const BUS_ENTRY: u128 = 7;
const NO_CONNECT: u128 = 8;
const NO_ERC: u128 = 9;
const CHILD: u128 = 10;
const SHEET_PIN: u128 = 11;
const DRAWING: u128 = 12;
const DIRECTIVE: u128 = 13;
const HARNESS_CONNECTOR: u128 = 20;
const HARNESS_ENTRY: u128 = 21;
const HARNESS_WIRE: u128 = 22;
const NEW: u128 = 90;

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn lib_symbol(id: &str, description: &str) -> LibSymbol {
    LibSymbol {
        id: id.to_string(),
        reference: "U".into(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: description.to_string(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: Vec::new(),
        // One pin per body, away from everything, so replacing the symbol is
        // not refused as removing a unit; both bodies share the tip so switching
        // body never disturbs a wire.
        pins: [(1, -200.0), (2, -200.0)]
            .into_iter()
            .map(|(body_style, at)| LibPin {
                unit: 1,
                body_style,
                pin: Pin {
                    direction: PinDirection::Passive,
                    shape_style: PinShapeStyle::Plain,
                    inside_mark: None,
                    position: pt(at, at),
                    rotation: 0.0,
                    length: 2.54,
                    name: "1".into(),
                    number: "1".into(),
                    visible: true,
                    name_visible: true,
                    number_visible: true,
                },
            })
            .collect(),
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.0,
    }
}

fn text_prop(n: u128, y: f64) -> TextProp {
    TextProp {
        position: pt(10.0 * n as f64, y),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        hidden: false,
    }
}

fn symbol(n: u128) -> Symbol {
    Symbol {
        uuid: uid(SYMBOL, n),
        lib_id: "L:S".into(),
        reference: "U?".into(),
        unit: 1,
        position: pt(10.0 * n as f64, 10.0),
        ref_text: Some(text_prop(n, 12.0)),
        val_text: Some(text_prop(n, 14.0)),
        ..Default::default()
    }
}

fn wire(n: u128) -> Wire {
    Wire {
        uuid: uid(WIRE, n),
        start: pt(0.0, 20.0 * n as f64),
        end: pt(5.0, 20.0 * n as f64),
        ..Default::default()
    }
}

fn label(n: u128) -> Label {
    Label {
        uuid: uid(LABEL, n),
        ..Label::new(format!("NET{n}"), pt(30.0, 5.0 * n as f64), LabelType::Net)
    }
}

fn text_note(n: u128) -> TextNote {
    TextNote {
        uuid: uid(TEXT_NOTE, n),
        text: format!("note {n}"),
        position: pt(40.0, 5.0 * n as f64),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn child_sheet(n: u128) -> ChildSheet {
    ChildSheet {
        uuid: uid(CHILD, n),
        name: format!("Child{n}"),
        filename: format!("c{n}.snxsch"),
        position: pt(50.0, 30.0 * n as f64),
        size: (20.0, 20.0),
        stroke_width: 0.12,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![SheetPin {
            uuid: uid(SHEET_PIN, n),
            name: "PIN".into(),
            direction: "input".into(),
            position: pt(50.0, 30.0 * n as f64 + 2.0),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
            font: Default::default(),
        }],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

fn drawing(n: u128, end_x: f64) -> SchDrawing {
    SchDrawing::Line {
        uuid: uid(DRAWING, n),
        start: pt(60.0, 5.0 * n as f64),
        end: pt(end_x, 5.0 * n as f64),
        width: 0.2,
        stroke_color: None,
        locked: false,
    }
}

fn blanket(n: u128, class: &str) -> SchDirective {
    SchDirective::Blanket {
        uuid: uid(DIRECTIVE, n),
        start: pt(130.0, 5.0 * n as f64),
        end: pt(140.0, 5.0 * n as f64 + 3.0),
        net_class: Some(class.to_string()),
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: signex_types::schematic::BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: None,
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    }
}

/// Harness connector `n` with entries `uid(HARNESS_ENTRY, n)` and
/// `uid(HARNESS_ENTRY, n + 10)` (#1280).
fn harness_connector(n: u128) -> signex_types::schematic::HarnessConnector {
    signex_types::schematic::HarnessConnector {
        uuid: uid(HARNESS_CONNECTOR, n),
        harness_type: "SPI_BUS".into(),
        position: pt(150.0, 20.0 * n as f64),
        width: 10.16,
        entry_pitch: 2.54,
        rotation: 0.0,
        entries: [(n, "SCK"), (n + 10, "MOSI")]
            .into_iter()
            .map(|(k, name)| signex_types::schematic::HarnessEntry {
                uuid: uid(HARNESS_ENTRY, k),
                name: name.into(),
            })
            .collect(),
        locked: false,
    }
}

fn harness_wire(n: u128) -> signex_types::schematic::HarnessWire {
    signex_types::schematic::HarnessWire {
        uuid: uid(HARNESS_WIRE, n),
        start: pt(170.0, 20.0 * n as f64),
        end: pt(180.0, 20.0 * n as f64),
        locked: false,
    }
}

/// World tip of symbol `n`'s only pin.
fn pin_tip(n: u128) -> Point {
    SymbolTransform::from_symbol(&symbol(n)).apply(pt(-200.0, -200.0))
}

/// Wires that make rubber-banding do something: one ends on symbol 1's pin
/// and one on child sheet 1's pin, so `keep_wires` moves them; symbol 2's
/// pin has a wire too, and a foreign wire ends where a move of (2.54, 2.54)
/// would put that pin, which the net guard has to answer with a plain move.
fn connected_pins(s: &mut SchematicSheet) {
    let tip = pin_tip(1);
    s.wires.push(Wire {
        uuid: uid(WIRE, 3),
        start: pt(tip.x - 5.0, tip.y),
        end: tip,
        ..Default::default()
    });
    s.wires.push(Wire {
        uuid: uid(WIRE, 4),
        start: pt(40.0, 32.0),
        end: pt(50.0, 32.0),
        ..Default::default()
    });
    let tip2 = pin_tip(2);
    s.wires.push(Wire {
        uuid: uid(WIRE, 5),
        start: pt(tip2.x - 5.0, tip2.y),
        end: tip2,
        ..Default::default()
    });
    s.wires.push(Wire {
        uuid: uid(WIRE, 6),
        start: pt(tip2.x + 2.54, tip2.y + 2.54),
        end: pt(tip2.x + 2.54, tip2.y + 12.54),
        ..Default::default()
    });
    // A name on the foreign wire makes landing on it a visible net change.
    let mut foreign = label(3);
    foreign.position = pt(tip2.x + 2.54, tip2.y + 12.54);
    s.labels.push(foreign);
}

/// Two elements of every drawn collection, so reorders have something to do.
fn fixture() -> SchematicSheet {
    let mut s = test_sheet();
    s.lib_symbols.insert("L:S".into(), lib_symbol("L:S", "old"));
    s.title_block.insert("title".into(), "T".into());
    for n in 1..=2 {
        s.symbols.push(symbol(n));
        s.wires.push(wire(n));
        s.junctions.push(Junction {
            uuid: uid(JUNCTION, n),
            position: pt(70.0, 5.0 * n as f64),
            ..Default::default()
        });
        s.labels.push(label(n));
        s.text_notes.push(text_note(n));
        s.buses.push(Bus {
            uuid: uid(BUS, n),
            start: pt(80.0, 5.0 * n as f64),
            end: pt(90.0, 5.0 * n as f64),
            ..Default::default()
        });
        s.bus_entries.push(BusEntry {
            uuid: uid(BUS_ENTRY, n),
            position: pt(100.0, 5.0 * n as f64),
            size: (2.5, 2.5),
        });
        s.no_connects.push(NoConnect {
            uuid: uid(NO_CONNECT, n),
            position: pt(110.0, 5.0 * n as f64),
        });
        s.no_erc_directives.push(NoErcDirective {
            uuid: uid(NO_ERC, n),
            position: pt(120.0, 5.0 * n as f64),
            rules: Vec::new(),
        });
        s.child_sheets.push(child_sheet(n));
        s.drawings.push(drawing(n, 65.0));
        s.directives.push(blanket(n, "Power"));
        s.harness.connectors.push(harness_connector(n));
        s.harness.wires.push(harness_wire(n));
    }
    connected_pins(&mut s);
    // Deleting either member drops it from the union in the same step (mockup row 158).
    s.unions.push(signex_types::schematic::SchUnion {
        uuid: uid(UNION, 1),
        name: "Input filter".into(),
        tags: vec!["emc".into()],
        members: vec![uid(TEXT_NOTE, 1), uid(LABEL, 1)],
        locked: false,
    });
    // One parameter for the update and remove samples to act on.
    s.net_parameters.insert(
        "VCC".into(),
        vec![signex_types::schematic::NetParameter {
            name: "Z0".into(),
            value: "50".into(),
        }],
    );
    s
}

/// Id group of the fixture's union.
const UNION: u128 = 14;

/// The patch bits for the collections that differ between `a` and `b`.
/// Destructuring every field forces a decision when `SchematicSheet` grows.
fn changed_collections(a: &SchematicSheet, b: &SchematicSheet) -> DocumentPatch {
    fn differ<T: std::fmt::Debug>(x: &T, y: &T) -> bool {
        format!("{x:?}") != format!("{y:?}")
    }
    fn sorted<V>(m: &std::collections::HashMap<String, V>) -> BTreeMap<&String, &V> {
        m.iter().collect()
    }
    fn sorted_by_id<V>(m: &std::collections::HashMap<Uuid, V>) -> BTreeMap<&Uuid, &V> {
        m.iter().collect()
    }
    let SchematicSheet {
        uuid: _,
        // Not drawn, so no collection to refresh.
        version: _,
        generator: _,
        generator_version: _,
        unknown: _,
        typst_release: _,
        // Derived measurement cache, not document state.
        text_widths: _,
        text_extents: _,
        net_colors,
        net_parameters,
        drawing_placements,
        paper_size,
        font_family,
        root_sheet_page,
        grid_mm,
        symbols,
        wires,
        junctions,
        labels,
        child_sheets,
        no_connects,
        text_notes,
        buses,
        bus_entries,
        drawings,
        no_erc_directives,
        directives,
        harness,
        unions,
        title_block,
        variables,
        lib_symbols,
        frame,
        page,
        page_template,
    } = a;
    let mut patch = DocumentPatch::NONE;
    let mut flag = |changed: bool, bit: DocumentPatch| {
        if changed {
            patch |= bit;
        }
    };
    flag(differ(symbols, &b.symbols), DocumentPatch::SYMBOLS);
    flag(differ(wires, &b.wires), DocumentPatch::WIRES);
    flag(differ(junctions, &b.junctions), DocumentPatch::JUNCTIONS);
    flag(differ(labels, &b.labels), DocumentPatch::LABELS);
    flag(
        differ(child_sheets, &b.child_sheets),
        DocumentPatch::CHILD_SHEETS,
    );
    flag(
        differ(no_connects, &b.no_connects),
        DocumentPatch::NO_CONNECTS,
    );
    flag(differ(text_notes, &b.text_notes), DocumentPatch::TEXT_NOTES);
    flag(differ(buses, &b.buses), DocumentPatch::BUSES);
    flag(
        differ(bus_entries, &b.bus_entries),
        DocumentPatch::BUS_ENTRIES,
    );
    flag(
        differ(drawings, &b.drawings) || differ(drawing_placements, &b.drawing_placements),
        DocumentPatch::DRAWINGS,
    );
    flag(
        differ(no_erc_directives, &b.no_erc_directives),
        DocumentPatch::NO_ERC_DIRECTIVES,
    );
    flag(differ(directives, &b.directives), DocumentPatch::DIRECTIVES);
    flag(differ(harness, &b.harness), DocumentPatch::HARNESS);
    flag(differ(unions, &b.unions), DocumentPatch::UNIONS);
    flag(
        differ(&sorted(lib_symbols), &sorted(&b.lib_symbols)),
        DocumentPatch::LIB_SYMBOLS,
    );
    flag(
        differ(font_family, &b.font_family),
        DocumentPatch::FONT_FAMILY,
    );
    flag(
        differ(&sorted_by_id(net_colors), &sorted_by_id(&b.net_colors)),
        DocumentPatch::NET_COLORS,
    );
    flag(
        differ(net_parameters, &b.net_parameters),
        DocumentPatch::NET_PARAMETERS,
    );
    flag(
        differ(paper_size, &b.paper_size)
            || differ(root_sheet_page, &b.root_sheet_page)
            || differ(grid_mm, &b.grid_mm)
            || differ(&sorted(title_block), &sorted(&b.title_block))
            || differ(variables, &b.variables)
            || differ(page, &b.page)
            || differ(page_template, &b.page_template)
            || differ(frame, &b.frame),
        DocumentPatch::PAPER,
    );
    patch
}

fn assert_covers(
    what: &str,
    patch: DocumentPatch,
    before: &SchematicSheet,
    after: &SchematicSheet,
) {
    let diff = changed_collections(before, after);
    assert!(
        patch.contains(diff),
        "{what}: patch {patch:?} is narrower than the collections that changed ({diff:?})"
    );
}

const ALL_KINDS: [CommandKind; 88] = [
    CommandKind::SetRunEnd,
    CommandKind::UpdateTextNoteProps,
    CommandKind::ReplaceDocument,
    CommandKind::MoveSelection,
    CommandKind::RotateSelection,
    CommandKind::MirrorSelection,
    CommandKind::TransformSelection,
    CommandKind::DeleteSelection,
    CommandKind::UpdateText,
    CommandKind::UpdateLabelProps,
    CommandKind::SetSymbolRotation,
    CommandKind::SetSymbolLocked,
    CommandKind::SetItemLocked,
    CommandKind::SetSymbolDnp,
    CommandKind::SetSymbolFlag,
    CommandKind::SetWireWidth,
    CommandKind::SetWireColor,
    CommandKind::SetBusWidth,
    CommandKind::SetBusColor,
    CommandKind::SetSymbolBodyStyle,
    CommandKind::UpdateSymbolTextSize,
    CommandKind::UpdateSymbolLibId,
    CommandKind::UpdateSymbolFootprint,
    CommandKind::SetSymbolFootprintBinding,
    CommandKind::UpdateSymbolFields,
    CommandKind::PlaceWireSegment,
    CommandKind::BreakWire,
    CommandKind::MoveWireEnd,
    CommandKind::PlaceWireSegmentAsIs,
    CommandKind::PlaceBus,
    CommandKind::PlaceLabel,
    CommandKind::PlaceSymbol,
    CommandKind::RegisterLibSymbol,
    CommandKind::ReplaceLibSymbol,
    CommandKind::ChangeComponent,
    CommandKind::PlaceChildSheet,
    CommandKind::PlaceSheetPin,
    CommandKind::PlaceJunction,
    CommandKind::PlaceNoConnect,
    CommandKind::PlaceNoErcDirective,
    CommandKind::PlaceBusEntry,
    CommandKind::PlaceTextNote,
    CommandKind::PlaceSchDrawing,
    CommandKind::UpdateSchDrawing,
    CommandKind::UpdateChildSheetStyle,
    CommandKind::AnnotateAll,
    CommandKind::MoveSymbolAbsolute,
    CommandKind::ReorderObjects,
    CommandKind::ReconcileChildSheetPins,
    CommandKind::ApplyLibrarySheetPorts,
    CommandKind::RenameChildSheetFile,
    CommandKind::ModifyChildSheet,
    CommandKind::SetChildSheetInstances,
    CommandKind::ResizeChildSheet,
    CommandKind::SetChildSheetBounds,
    CommandKind::SetPaperSize,
    CommandKind::SetSheetFrame,
    CommandKind::SetSheetColor,
    CommandKind::SetPageOrigin,
    CommandKind::SetPageFormat,
    CommandKind::ApplyPageTemplate,
    CommandKind::SetTitleBlockField,
    CommandKind::SetSheetVariable,
    CommandKind::SetTextFontFamily,
    CommandKind::SetTextStyle,
    CommandKind::SetSheetTextSize,
    CommandKind::SetSymbolDesignatorIn,
    CommandKind::SetDocumentFontFamily,
    CommandKind::SetNetColors,
    CommandKind::ArrangeDrawings,
    CommandKind::SetDrawingPlacement,
    CommandKind::PlaceDirective,
    CommandKind::UpdateDirective,
    CommandKind::SetNoErcRules,
    CommandKind::AutoplaceFields,
    CommandKind::MoveEach,
    CommandKind::PlaceHarnessConnector,
    CommandKind::UpdateHarnessConnector,
    CommandKind::PlaceHarnessEntry,
    CommandKind::PlaceHarnessWire,
    CommandKind::SetHarnessEntryType,
    CommandKind::CreateUnion,
    CommandKind::UpdateUnion,
    CommandKind::SetUnionMembers,
    CommandKind::BreakUnion,
    CommandKind::AddNetParameter,
    CommandKind::UpdateNetParameter,
    CommandKind::RemoveNetParameter,
];

/// Adding a `CommandKind` breaks this match: add a sample below and list the
/// kind in `ALL_KINDS`.
#[allow(dead_code)]
fn every_kind_is_listed(kind: CommandKind) {
    match kind {
        CommandKind::ReplaceDocument
        | CommandKind::MoveSelection
        | CommandKind::RotateSelection
        | CommandKind::MirrorSelection
        | CommandKind::TransformSelection
        | CommandKind::DeleteSelection
        | CommandKind::UpdateText
        | CommandKind::UpdateLabelProps
        | CommandKind::SetSymbolRotation
        | CommandKind::SetSymbolLocked
        | CommandKind::SetItemLocked
        | CommandKind::SetSymbolDnp
        | CommandKind::SetSymbolFlag
        | CommandKind::SetWireWidth
        | CommandKind::SetWireColor
        | CommandKind::SetBusWidth
        | CommandKind::SetBusColor
        | CommandKind::SetSymbolBodyStyle
        | CommandKind::UpdateSymbolTextSize
        | CommandKind::UpdateSymbolLibId
        | CommandKind::UpdateSymbolFootprint
        | CommandKind::SetSymbolFootprintBinding
        | CommandKind::UpdateSymbolFields
        | CommandKind::PlaceWireSegment
        | CommandKind::BreakWire
        | CommandKind::MoveWireEnd
        | CommandKind::SetRunEnd
        | CommandKind::UpdateTextNoteProps
        | CommandKind::PlaceWireSegmentAsIs
        | CommandKind::PlaceBus
        | CommandKind::PlaceLabel
        | CommandKind::PlaceSymbol
        | CommandKind::RegisterLibSymbol
        | CommandKind::ReplaceLibSymbol
        | CommandKind::ChangeComponent
        | CommandKind::PlaceChildSheet
        | CommandKind::PlaceSheetPin
        | CommandKind::PlaceJunction
        | CommandKind::PlaceNoConnect
        | CommandKind::PlaceNoErcDirective
        | CommandKind::PlaceBusEntry
        | CommandKind::PlaceTextNote
        | CommandKind::PlaceSchDrawing
        | CommandKind::UpdateSchDrawing
        | CommandKind::UpdateChildSheetStyle
        | CommandKind::AnnotateAll
        | CommandKind::MoveSymbolAbsolute
        | CommandKind::ReorderObjects
        | CommandKind::ReconcileChildSheetPins
        | CommandKind::ApplyLibrarySheetPorts
        | CommandKind::RenameChildSheetFile
        | CommandKind::ModifyChildSheet
        | CommandKind::SetChildSheetInstances
        | CommandKind::ResizeChildSheet
        | CommandKind::SetChildSheetBounds
        | CommandKind::SetPaperSize
        | CommandKind::SetSheetFrame
        | CommandKind::SetSheetColor
        | CommandKind::SetPageOrigin
        | CommandKind::SetPageFormat
        | CommandKind::ApplyPageTemplate
        | CommandKind::SetTitleBlockField
        | CommandKind::SetSheetVariable
        | CommandKind::SetTextFontFamily
        | CommandKind::SetTextStyle
        | CommandKind::SetSheetTextSize
        | CommandKind::SetSymbolDesignatorIn
        | CommandKind::SetDocumentFontFamily
        | CommandKind::SetNetColors
        | CommandKind::ArrangeDrawings
        | CommandKind::SetDrawingPlacement
        | CommandKind::PlaceDirective
        | CommandKind::UpdateDirective
        | CommandKind::SetNoErcRules
        | CommandKind::AutoplaceFields
        | CommandKind::MoveEach
        | CommandKind::PlaceHarnessConnector
        | CommandKind::UpdateHarnessConnector
        | CommandKind::PlaceHarnessEntry
        | CommandKind::PlaceHarnessWire
        | CommandKind::SetHarnessEntryType
        | CommandKind::CreateUnion
        | CommandKind::UpdateUnion
        | CommandKind::SetUnionMembers
        | CommandKind::BreakUnion
        | CommandKind::AddNetParameter
        | CommandKind::UpdateNetParameter
        | CommandKind::RemoveNetParameter => {}
    }
}

/// `(selected kind, id group)` for each selectable thing in the fixture.
const SELECTABLE: [(SelectedKind, u128); 18] = [
    (SelectedKind::Symbol, SYMBOL),
    (SelectedKind::SymbolRefField, SYMBOL),
    (SelectedKind::SymbolValField, SYMBOL),
    (SelectedKind::Wire, WIRE),
    (SelectedKind::Bus, BUS),
    (SelectedKind::BusEntry, BUS_ENTRY),
    (SelectedKind::Junction, JUNCTION),
    (SelectedKind::NoConnect, NO_CONNECT),
    (SelectedKind::NoErcDirective, NO_ERC),
    (SelectedKind::Label, LABEL),
    (SelectedKind::SheetPin, SHEET_PIN),
    (SelectedKind::TextNote, TEXT_NOTE),
    (SelectedKind::ChildSheet, CHILD),
    (SelectedKind::Drawing, DRAWING),
    (SelectedKind::Directive, DIRECTIVE),
    (SelectedKind::HarnessConnector, HARNESS_CONNECTOR),
    (SelectedKind::HarnessEntry, HARNESS_ENTRY),
    (SelectedKind::HarnessWire, HARNESS_WIRE),
];

fn samples() -> Vec<(String, Command)> {
    let mut out: Vec<(String, Command)> = Vec::new();
    let mut add = |name: &str, cmd: Command| out.push((name.to_string(), cmd));

    for (kind, group) in SELECTABLE {
        let item = SelectedItem::new(uid(group, 1), kind);
        add(
            &format!("MoveSelection {kind:?}"),
            Command::MoveSelection {
                items: vec![item],
                dx: 2.54,
                dy: 2.54,
                keep_wires: false,
                wiring: signex_types::corner::DragWiringMode::Auto,
            },
        );
        add(
            &format!("MoveSelection keep_wires {kind:?}"),
            Command::MoveSelection {
                items: vec![item],
                dx: 2.54,
                dy: 2.54,
                keep_wires: true,
                wiring: signex_types::corner::DragWiringMode::Auto,
            },
        );
        add(
            &format!("MoveEach keep_wires {kind:?}"),
            Command::MoveEach {
                moves: vec![(item, 2.54, -2.54)],
                keep_wires: true,
                wiring: signex_types::corner::DragWiringMode::Auto,
            },
        );
        add(
            &format!("RotateSelection {kind:?}"),
            Command::RotateSelection {
                items: vec![item],
                angle_degrees: 90.0,
                keep_wires: false,
            },
        );
        add(
            &format!("RotateSelection keep_wires {kind:?}"),
            Command::RotateSelection {
                items: vec![item],
                angle_degrees: 90.0,
                keep_wires: true,
            },
        );
        add(
            &format!("MirrorSelection {kind:?}"),
            Command::MirrorSelection {
                items: vec![item],
                axis: MirrorAxis::Horizontal,
                keep_wires: false,
            },
        );
        add(
            &format!("MirrorSelection keep_wires {kind:?}"),
            Command::MirrorSelection {
                items: vec![item],
                axis: MirrorAxis::Horizontal,
                keep_wires: true,
            },
        );
        if !matches!(
            kind,
            SelectedKind::SymbolRefField
                | SelectedKind::SymbolValField
                | SelectedKind::SheetPin
                | SelectedKind::ChildSheet
        ) {
            add(
                &format!("TransformSelection {kind:?}"),
                Command::TransformSelection {
                    items: vec![item],
                    centre: signex_types::schematic::Point::new(3.0, 4.0),
                    transform: crate::SelectionTransform::RotateClockwise,
                    keep_wires: false,
                },
            );
            add(
                &format!("TransformSelection keep_wires {kind:?}"),
                Command::TransformSelection {
                    items: vec![item],
                    centre: signex_types::schematic::Point::new(3.0, 4.0),
                    transform: crate::SelectionTransform::RotateClockwise,
                    keep_wires: true,
                },
            );
        }
        add(
            &format!("DeleteSelection {kind:?}"),
            Command::DeleteSelection { items: vec![item] },
        );
        add(
            &format!("ReorderObjects {kind:?}"),
            Command::ReorderObjects {
                items: vec![item],
                direction: ReorderDirection::ToFront,
            },
        );
    }

    // The guard's plain-move fallback: symbol 2's pin would land on a foreign
    // wire end, so the pass answers with a plain move and a notice.
    add(
        "MoveSelection keep_wires guard fallback",
        Command::MoveSelection {
            items: vec![SelectedItem::new(uid(SYMBOL, 2), SelectedKind::Symbol)],
            dx: 2.54,
            dy: 2.54,
            keep_wires: true,
            wiring: signex_types::corner::DragWiringMode::Auto,
        },
    );
    add(
        "MoveEach keep_wires two symbols",
        Command::MoveEach {
            moves: vec![
                (
                    SelectedItem::new(uid(SYMBOL, 1), SelectedKind::Symbol),
                    2.54,
                    0.0,
                ),
                (
                    SelectedItem::new(uid(SYMBOL, 2), SelectedKind::Symbol),
                    0.0,
                    2.54,
                ),
            ],
            keep_wires: true,
            wiring: signex_types::corner::DragWiringMode::Auto,
        },
    );

    let mut doc = fixture();
    doc.wires.push(wire(NEW));
    doc.paper_size = "A3".into();
    add(
        "ReplaceDocument",
        Command::ReplaceDocument {
            document: Box::new(doc),
        },
    );

    for (name, target) in [
        ("Label", TextTarget::Label(uid(LABEL, 1))),
        ("TextNote", TextTarget::TextNote(uid(TEXT_NOTE, 1))),
        (
            "SymbolReference",
            TextTarget::SymbolReference(uid(SYMBOL, 1)),
        ),
        ("SymbolValue", TextTarget::SymbolValue(uid(SYMBOL, 1))),
    ] {
        add(
            &format!("UpdateText {name}"),
            Command::UpdateText {
                target,
                value: "changed".into(),
            },
        );
    }
    add(
        "UpdateLabelProps",
        Command::UpdateLabelProps {
            label_id: uid(LABEL, 1),
            font_size_mm: Some(2.0),
            justify: Some(HAlign::Right),
            rotation_degrees: Some(90.0),
        },
    );
    let sym = uid(SYMBOL, 1);
    add(
        "SetSymbolRotation",
        Command::SetSymbolRotation {
            symbol_id: sym,
            rotation_degrees: 90.0,
        },
    );
    add(
        "SetSymbolLocked",
        Command::SetSymbolLocked {
            symbol_id: sym,
            locked: true,
        },
    );
    for (kind, id) in [
        (SelectedKind::Wire, uid(WIRE, 1)),
        (SelectedKind::Label, uid(LABEL, 1)),
        (SelectedKind::TextNote, uid(TEXT_NOTE, 1)),
    ] {
        add(
            &format!("SetItemLocked {kind:?}"),
            Command::SetItemLocked {
                item: SelectedItem::new(id, kind),
                locked: true,
            },
        );
    }
    add(
        "SetSymbolDnp",
        Command::SetSymbolDnp {
            symbol_id: sym,
            dnp: true,
        },
    );
    add(
        "SetSymbolFlag",
        Command::SetSymbolFlag {
            symbol_id: sym,
            flag: crate::SymbolFlag::OnBoard,
            value: false,
        },
    );
    add(
        "SetWireColor",
        Command::SetWireColor {
            wire_id: uid(WIRE, 1),
            color: Some(signex_types::theme::Color::new(255, 0, 0, 255)),
        },
    );
    add(
        "SetWireWidth",
        Command::SetWireWidth {
            wire_id: uid(WIRE, 1),
            width_mm: 0.5,
        },
    );
    add(
        "SetBusColor",
        Command::SetBusColor {
            bus_id: uid(BUS, 1),
            color: Some(signex_types::theme::Color::new(255, 0, 0, 255)),
        },
    );
    add(
        "SetBusWidth",
        Command::SetBusWidth {
            bus_id: uid(BUS, 1),
            width_mm: 0.5,
        },
    );
    add(
        "SetSymbolBodyStyle",
        Command::SetSymbolBodyStyle {
            symbol_id: sym,
            body_style: BodyStyle::Alternate,
        },
    );
    for field in [SymbolTextField::Reference, SymbolTextField::Value] {
        add(
            &format!("UpdateSymbolTextSize {field:?}"),
            Command::UpdateSymbolTextSize {
                symbol_id: sym,
                field,
                font_size_mm: 2.0,
            },
        );
    }
    add(
        "UpdateSymbolLibId",
        Command::UpdateSymbolLibId {
            body_ref: String::new(),
            symbol_id: sym,
            lib_id: "L:T".into(),
        },
    );
    add(
        "UpdateSymbolFootprint",
        Command::UpdateSymbolFootprint {
            symbol_id: sym,
            footprint: "FP:0603".into(),
        },
    );
    add(
        "SetSymbolFootprintBinding",
        Command::SetSymbolFootprintBinding {
            symbol_id: sym,
            footprint: "FP:0402".into(),
            binding: Some("FP:0402".into()),
        },
    );
    add(
        "UpdateSymbolFields",
        Command::UpdateSymbolFields {
            symbol_id: sym,
            reference: "U9".into(),
            value: "10k".into(),
            footprint: "FP:0603".into(),
        },
    );
    add(
        "SetSymbolField",
        Command::SetSymbolField {
            symbol_id: sym,
            key: "MPN".into(),
            value: "X1".into(),
        },
    );
    add(
        "RemoveSymbolField",
        Command::RemoveSymbolField {
            symbol_id: sym,
            key: "MPN".into(),
        },
    );
    add(
        "PlaceWireSegment",
        Command::PlaceWireSegment { wire: wire(NEW) },
    );
    add(
        "PlaceWireSegmentAsIs",
        Command::PlaceWireSegmentAsIs { wire: wire(NEW) },
    );
    add(
        "BreakWire",
        Command::BreakWire {
            wire: uid(WIRE, 1),
            at: pt(2.5, 20.0),
            new_wire: uuid::Uuid::now_v7(),
        },
    );
    for keep_wires in [false, true] {
        add(
            &format!("MoveWireEnd keep_wires {keep_wires}"),
            Command::MoveWireEnd {
                wire: uid(WIRE, 1),
                start: false,
                to: pt(7.5, 20.0),
                keep_wires,
            },
        );
    }
    add(
        "SetRunEnd wire start",
        Command::SetRunEnd {
            run: SelectedItem::new(uid(WIRE, 1), SelectedKind::Wire),
            start: true,
            to: pt(3.0, 27.0),
        },
    );
    add(
        "SetRunEnd bus end",
        Command::SetRunEnd {
            run: SelectedItem::new(uid(BUS, 1), SelectedKind::Bus),
            start: false,
            to: pt(95.0, 12.0),
        },
    );
    add(
        "UpdateTextNoteProps",
        Command::UpdateTextNoteProps {
            note_id: uid(TEXT_NOTE, 1),
            props: Box::new(crate::TextNoteProps {
                justify_h: Some(HAlign::Right),
                rotation_degrees: Some(90.0),
                font_size_mm: Some(2.0),
                ..Default::default()
            }),
        },
    );
    add(
        "PlaceBus",
        Command::PlaceBus {
            bus: Bus {
                uuid: uid(BUS, NEW),
                start: pt(0.0, 200.0),
                end: pt(9.0, 200.0),
                ..Default::default()
            },
        },
    );
    add("PlaceLabel", Command::PlaceLabel { label: label(NEW) });
    add(
        "PlaceSymbol",
        Command::PlaceSymbol {
            symbol: symbol(NEW),
        },
    );
    add(
        "RegisterLibSymbol",
        Command::RegisterLibSymbol {
            lib_symbol: lib_symbol("L:NEW", "new"),
        },
    );
    add(
        "ReplaceLibSymbol",
        Command::ReplaceLibSymbol {
            only: None,
            lib_symbol: lib_symbol("L:S", "new"),
            library_versions: vec![(sym, LinkStamp::version("2"))],
        },
    );
    add(
        "ChangeComponent",
        Command::ChangeComponent {
            symbol_id: sym,
            replacement: crate::ComponentReplacement {
                lib_symbol: lib_symbol("L:NEW", "new"),
                library_id: Some(uid(SYMBOL, 7)),
                row_id: Some(uid(SYMBOL, 8)),
                library_version: "2".into(),
                stamp: None,
                value: "NEW-MPN".into(),
                footprint: String::new(),
                datasheet: String::new(),
                fields: Vec::new(),
                pin_map: None,
            },
        },
    );
    add(
        "PlaceChildSheet",
        Command::PlaceChildSheet {
            child_sheet: child_sheet(NEW),
        },
    );
    add(
        "PlaceSheetPin",
        Command::PlaceSheetPin {
            sheet_id: uid(CHILD, 1),
            pin: SheetPin {
                uuid: uid(SHEET_PIN, NEW),
                name: "NEWPIN".into(),
                direction: "output".into(),
                position: pt(70.0, 40.0),
                rotation: 180.0,
                auto_generated: false,
                user_moved: false,
                font: Default::default(),
            },
        },
    );
    add(
        "PlaceJunction",
        Command::PlaceJunction {
            junction: Junction {
                uuid: uid(JUNCTION, NEW),
                position: pt(3.0, 3.0),
                ..Default::default()
            },
        },
    );
    add(
        "PlaceNoConnect",
        Command::PlaceNoConnect {
            no_connect: NoConnect {
                uuid: uid(NO_CONNECT, NEW),
                position: pt(4.0, 4.0),
            },
        },
    );
    add(
        "PlaceNoErcDirective",
        Command::PlaceNoErcDirective {
            directive: NoErcDirective::new(uid(NO_ERC, NEW), pt(5.0, 5.0)),
        },
    );
    add(
        "PlaceBusEntry",
        Command::PlaceBusEntry {
            bus_entry: BusEntry {
                uuid: uid(BUS_ENTRY, NEW),
                position: pt(6.0, 6.0),
                size: (2.5, 2.5),
            },
        },
    );
    add(
        "PlaceTextNote",
        Command::PlaceTextNote {
            text_note: text_note(NEW),
        },
    );
    add(
        "PlaceSchDrawing",
        Command::PlaceSchDrawing {
            drawing: drawing(NEW, 70.0),
        },
    );
    add(
        "UpdateSchDrawing",
        Command::UpdateSchDrawing {
            drawing: drawing(1, 99.0),
        },
    );
    add(
        "UpdateChildSheetStyle",
        Command::UpdateChildSheetStyle {
            sheet_id: uid(CHILD, 1),
            stroke_width: Some(0.5),
            stroke_color: Some(Some(StrokeColor {
                r: 1,
                g: 2,
                b: 3,
                a: 255,
            })),
            fill_color: None,
        },
    );
    for mode in [
        AnnotateMode::Incremental,
        AnnotateMode::ResetAndRenumber,
        AnnotateMode::ResetOnly,
    ] {
        add(
            &format!("AnnotateAll {mode:?}"),
            Command::AnnotateAll {
                mode,
                order: AnnotateOrder::default(),
            },
        );
    }
    add(
        "MoveSymbolAbsolute",
        Command::MoveSymbolAbsolute {
            symbol_id: sym,
            x: 33.0,
            y: 44.0,
        },
    );
    add(
        "ReconcileChildSheetPins",
        Command::ReconcileChildSheetPins {
            child_filename: "c1.snxsch".into(),
            ports: vec![crate::SheetPort {
                name: "SDA".into(),
                direction: "input".into(),
            }],
            renames: None,
        },
    );
    add(
        "ApplyLibrarySheetPorts",
        Command::ApplyLibrarySheetPorts {
            sheet_id: uid(CHILD, 1),
            ports: vec![crate::SheetPort {
                name: "SCL".into(),
                direction: "output".into(),
            }],
        },
    );
    add(
        "RenameChildSheetFile",
        Command::RenameChildSheetFile {
            from: "c1.snxsch".into(),
            to: "renamed.snxsch".into(),
        },
    );
    add(
        "ModifyChildSheet",
        Command::ModifyChildSheet {
            sheet_id: uid(CHILD, 1),
            name: Some("Renamed".into()),
            filename: Some("renamed.snxsch".into()),
        },
    );
    add(
        "SetChildSheetInstances",
        Command::SetChildSheetInstances {
            sheet_id: uid(CHILD, 1),
            instances: vec![signex_types::schematic::SheetInstance {
                project: "p".into(),
                path: "/".into(),
                page: "3".into(),
            }],
        },
    );
    add(
        "ResizeChildSheet",
        Command::ResizeChildSheet {
            sheet_id: uid(CHILD, 1),
            size: (20.0, 30.0),
        },
    );
    add(
        "SetChildSheetBounds",
        Command::SetChildSheetBounds {
            sheet_id: uid(CHILD, 1),
            position: pt(50.0, 26.0),
            size: (20.0, 24.0),
        },
    );
    add(
        "SetPaperSize",
        Command::SetPaperSize {
            paper_size: "A3".into(),
        },
    );
    add(
        "SetSheetFrame",
        Command::SetSheetFrame {
            settings: signex_types::schematic::SheetFrameSettings {
                show_border: false,
                show_title_block: false,
                horizontal_zones: 4,
                vertical_zones: 3,
            },
        },
    );
    add(
        "SetSheetColor",
        Command::SetSheetColor {
            color: Some(signex_types::theme::Color::new(0xd0, 0xd0, 0xd0, 0xff)),
        },
    );
    add(
        "SetPageOrigin",
        Command::SetPageOrigin {
            origin: signex_types::schematic::PageOrigin::UpperLeft,
        },
    );
    add(
        "SetPageFormat",
        Command::SetPageFormat {
            format: signex_types::schematic::PageFormatMode::Custom,
        },
    );
    add(
        "ApplyPageTemplate",
        Command::ApplyPageTemplate {
            template: Some("iso-a3".into()),
            format: signex_types::schematic::PageFormatMode::Template,
            paper_size: "A3".into(),
            frame: signex_types::schematic::SheetFrameSettings {
                show_border: true,
                show_title_block: true,
                horizontal_zones: 8,
                vertical_zones: 6,
            },
        },
    );
    add(
        "SetTitleBlockField",
        Command::SetTitleBlockField {
            key: "drawn_by".into(),
            value: "A. Engineer".into(),
        },
    );
    add(
        "SetSheetVariable",
        Command::SetSheetVariable {
            name: "VCC".into(),
            value: Some("= 3.3V".into()),
        },
    );
    add(
        "SetSymbolDesignatorIn",
        Command::SetSymbolDesignatorIn {
            symbol: uid(SYMBOL, 1),
            placement: signex_types::schematic::InstancePath::from_chain(vec![uid(CHILD, 1)]),
            reference: "R101".into(),
        },
    );
    add(
        "SetTextFontFamily",
        Command::SetTextFontFamily {
            target: crate::TextTarget::Label(uid(LABEL, 1)),
            font_family: Some("Fira Mono".into()),
        },
    );
    add(
        "SetSheetTextSize",
        Command::SetSheetTextSize {
            target: crate::TextTarget::SheetName(uid(CHILD, 1)),
            size: Some(2.0),
        },
    );
    add(
        "SetTextStyle",
        Command::SetTextStyle {
            target: crate::TextTarget::Label(uid(LABEL, 1)),
            style: signex_types::schematic::TextStyle {
                bold: true,
                italic: false,
            },
        },
    );
    add(
        "ArrangeDrawings",
        Command::ArrangeDrawings {
            ids: vec![uid(DRAWING, 1)],
            arrange: crate::DrawingArrange::ToFront,
        },
    );
    add(
        "SetDrawingPlacement",
        Command::SetDrawingPlacement {
            ids: vec![uid(DRAWING, 1)],
            placement: signex_types::schematic::DrawingPlacement::Above,
        },
    );
    add(
        "PlaceDirective",
        Command::PlaceDirective {
            directive: blanket(NEW, "Power"),
        },
    );
    add(
        "UpdateDirective",
        Command::UpdateDirective {
            directive: blanket(1, "HighSpeed"),
        },
    );
    add(
        "SetNoErcRules",
        Command::SetNoErcRules {
            id: uid(NO_ERC, 1),
            rules: vec!["builtin::unused_pin".into()],
        },
    );
    add(
        "SetDocumentFontFamily",
        Command::SetDocumentFontFamily {
            font_family: Some("Fira Mono".into()),
        },
    );
    add(
        "AutoplaceFields",
        Command::AutoplaceFields {
            symbol_ids: vec![uid(SYMBOL, 1)],
        },
    );
    add(
        "PlaceHarnessConnector",
        Command::PlaceHarnessConnector {
            connector: signex_types::schematic::HarnessConnector {
                uuid: uid(HARNESS_CONNECTOR, NEW),
                entries: Vec::new(),
                ..harness_connector(3)
            },
        },
    );
    add(
        "UpdateHarnessConnector",
        Command::UpdateHarnessConnector {
            uuid: uid(HARNESS_CONNECTOR, 1),
            connector: signex_types::schematic::HarnessConnector {
                width: 12.7,
                ..harness_connector(1)
            },
        },
    );
    add(
        "PlaceHarnessEntry",
        Command::PlaceHarnessEntry {
            connector_id: uid(HARNESS_CONNECTOR, 1),
            entry: signex_types::schematic::HarnessEntry {
                uuid: uid(HARNESS_ENTRY, NEW),
                name: "CS".into(),
            },
            index: 1,
        },
    );
    add(
        "PlaceHarnessWire",
        Command::PlaceHarnessWire {
            wire: harness_wire(NEW),
        },
    );
    add(
        "SetHarnessEntryType",
        Command::SetHarnessEntryType {
            sheet_pin_id: uid(SHEET_PIN, 1),
            harness_type: Some("SPI_BUS".into()),
        },
    );
    add(
        "SetNetColors",
        Command::SetNetColors {
            colors: [(
                uid(WIRE, 1),
                signex_types::theme::Color::new(255, 0, 0, 255),
            )]
            .into_iter()
            .collect(),
        },
    );
    add(
        "CreateUnion",
        Command::CreateUnion {
            union: signex_types::schematic::SchUnion {
                uuid: uid(NEW, 30),
                name: "Divider".into(),
                tags: Vec::new(),
                members: vec![uid(LABEL, 2), uid(TEXT_NOTE, 2)],
                locked: false,
            },
        },
    );
    add(
        "UpdateUnion",
        Command::UpdateUnion {
            uuid: uid(UNION, 1),
            name: "Input filter".into(),
            tags: vec!["emc".into()],
            locked: true,
        },
    );
    add(
        "SetUnionMembers",
        Command::SetUnionMembers {
            uuid: uid(UNION, 1),
            members: vec![uid(TEXT_NOTE, 1)],
        },
    );
    add(
        "BreakUnion",
        Command::BreakUnion {
            uuid: uid(UNION, 1),
        },
    );
    add(
        "AddNetParameter",
        Command::AddNetParameter {
            net: "VCC".into(),
            name: "Tol".into(),
            value: "5%".into(),
        },
    );
    add(
        "UpdateNetParameter",
        Command::UpdateNetParameter {
            net: "VCC".into(),
            name: "Z0".into(),
            new_name: None,
            value: Some("75".into()),
        },
    );
    add(
        "RemoveNetParameter",
        Command::RemoveNetParameter {
            net: "VCC".into(),
            name: "Z0".into(),
        },
    );
    out
}

#[test]
fn every_command_patch_covers_the_collections_it_changed() {
    let mut exercised: Vec<CommandKind> = Vec::new();
    for (name, cmd) in samples() {
        let kind = cmd.kind();
        let mut engine = Engine::new(fixture()).unwrap();
        let before = engine.document().clone();
        // A refused command rolls back; there is nothing to compare.
        let Ok(result) = engine.execute(cmd) else {
            continue;
        };
        let patch = result
            .patch_pair
            .map_or(DocumentPatch::NONE, |p| p.document);
        assert_covers(&name, patch, &before, engine.document());
        if !result.changed {
            continue;
        }
        exercised.push(kind);

        let after = engine.document().clone();
        let undo = engine.undo().unwrap().expect("an edit was recorded");
        assert_covers(
            &format!("{name} (undo)"),
            undo.document,
            &after,
            engine.document(),
        );
        let undone = engine.document().clone();
        let redo = engine.redo().unwrap().expect("an undone edit");
        assert_covers(
            &format!("{name} (redo)"),
            redo.document,
            &undone,
            engine.document(),
        );
    }
    for kind in ALL_KINDS {
        assert!(
            exercised.contains(&kind),
            "no sample for {kind:?} changed the fixture; fix or add a sample"
        );
    }
}

#[test]
fn a_batch_patch_covers_every_collection_its_commands_changed() {
    let mut engine = Engine::new(fixture()).unwrap();
    let before = engine.document().clone();
    let result = engine
        .execute_batch([
            Command::PlaceWireSegment { wire: wire(NEW) },
            Command::PlaceLabel { label: label(NEW) },
            Command::SetPaperSize {
                paper_size: "A3".into(),
            },
        ])
        .unwrap();
    let patch = result
        .patch_pair
        .map_or(DocumentPatch::NONE, |p| p.document);
    assert_covers("batch", patch, &before, engine.document());
}

/// The rubber-band samples above are only worth their name if `keep_wires`
/// changes the result for the kinds that carry pins.
#[test]
fn keep_wires_edits_wires_for_the_kinds_that_carry_pins() {
    for (kind, group) in [
        (SelectedKind::Symbol, SYMBOL),
        (SelectedKind::ChildSheet, CHILD),
        (SelectedKind::SheetPin, SHEET_PIN),
    ] {
        let item = SelectedItem::new(uid(group, 1), kind);
        let run = |keep_wires: bool| {
            let mut engine = Engine::new(fixture()).expect("engine");
            engine
                .execute(Command::MoveSelection {
                    items: vec![item],
                    dx: 2.54,
                    dy: 2.54,
                    keep_wires,
                    wiring: signex_types::corner::DragWiringMode::Auto,
                })
                .expect("move");
            format!("{:?}", engine.document().wires)
        };
        assert_ne!(
            run(true),
            run(false),
            "{kind:?}: rubber-banding left the wires exactly as a plain move does"
        );
    }
}

/// Symbol 2 moved by (2.54, 2.54) with keep wires.
fn move_symbol_2(sheet: SchematicSheet) -> (Engine, crate::CommandResult) {
    let mut engine = Engine::new(sheet).expect("engine");
    let done = engine
        .execute(Command::MoveSelection {
            items: vec![SelectedItem::new(uid(SYMBOL, 2), SelectedKind::Symbol)],
            dx: 2.54,
            dy: 2.54,
            keep_wires: true,
            wiring: signex_types::corner::DragWiringMode::Auto,
        })
        .expect("move");
    (engine, done)
}

/// The fixture with the foreign wire moved off symbol 2's landing point: a
/// wire of NET3 with its ends on both L routes and on both new paths its
/// pin could take, and nothing where the pin lands. Every route crosses
/// NET3, so the pin is left as a plain move, on no net.
fn fallback_fixture() -> SchematicSheet {
    let mut s = fixture();
    let tip = pin_tip(2);
    s.wires.retain(|w| w.uuid != uid(WIRE, 6));
    s.wires.push(Wire {
        uuid: uid(WIRE, 6),
        start: pt(tip.x + 1.0, tip.y),
        end: pt(tip.x + 1.0, tip.y + 2.54),
        ..Default::default()
    });
    for label in &mut s.labels {
        if label.uuid == uid(LABEL, 3) {
            label.position = pt(tip.x + 1.0, tip.y + 2.54);
        }
    }
    s
}

#[test]
fn the_fallback_sample_really_falls_back_with_a_notice() {
    let (mut engine, done) = move_symbol_2(fallback_fixture());
    assert!(done.changed);
    let notices = engine.take_warnings();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(
        notices[0].pins_not_kept().iter().any(|p| p == "U? pin 1"),
        "{notices:?}"
    );
}

/// On the fixture itself the plain fallback would put symbol 2's pin on the
/// end of the foreign wire, joining NET3 through it, so the move is refused
/// and changes nothing (Caner, 2026-11-27, #3198).
#[test]
fn the_fallback_sample_onto_a_wire_end_is_refused() {
    // One sheet for both sides: a fresh fixture mints a fresh schematic id.
    let sheet = fixture();
    let text = Engine::new(sheet.clone())
        .expect("engine")
        .serialize()
        .expect("serialize");
    let (mut engine, done) = move_symbol_2(sheet);
    assert!(!done.changed);
    assert_eq!(engine.serialize().expect("serialize"), text);
    assert!(!engine.can_undo());
    assert!(engine.take_warnings().is_empty());
    let notices = engine.take_notices();
    assert!(
        (notices.iter()).any(|n| matches!(
            n,
            crate::EngineNotice::MoveRefused { pin, .. } if pin == "U? pin 1"
        )),
        "{notices:?}"
    );
}
