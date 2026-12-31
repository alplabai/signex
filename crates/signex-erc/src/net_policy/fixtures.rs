//! Sheets drawn for the net policy checks (#3666): one-pin parts whose pin
//! tip is their anchor, power ports, wires, labels and sheet symbols, and a
//! run of the project pass over them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_net::assemble::{project_graph, project_roots, sheet_key_with};
use signex_types::net_class::NetClass;
use signex_types::path_key::CaseFold;
use signex_types::project::{ChannelNaming, NetPolicies, NetPolicy};
use signex_types::schematic::{
    ChildSheet, FillType, Label, LabelType, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle,
    Point, SchematicSheet, SheetPin, Symbol, Wire,
};
use uuid::Uuid;

use crate::Violation;

const FOLD: CaseFold = CaseFold::PRESERVE;

pub(crate) fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A sheet being drawn; every object gets the next uuid of `seed`.
pub(crate) struct Draw {
    pub sheet: SchematicSheet,
    seed: u128,
}

impl Draw {
    pub(crate) fn new(seed: u128) -> Self {
        Self {
            sheet: SchematicSheet {
                paper_size: "A4".into(),
                ..Default::default()
            },
            seed: seed << 16,
        }
    }

    fn id(&mut self) -> Uuid {
        self.seed += 1;
        Uuid::from_u128(self.seed)
    }

    /// A part `reference` with one pin, number 1, whose tip is `at`.
    pub(crate) fn part(&mut self, reference: &str, at: Point) -> Uuid {
        self.lib("P");
        let uuid = self.id();
        self.sheet.symbols.push(Symbol {
            uuid,
            lib_id: "P".into(),
            reference: reference.into(),
            value: "p".into(),
            position: at,
            ..Default::default()
        });
        uuid
    }

    /// A power port naming `net`, its pin tip at `at`.
    pub(crate) fn port(&mut self, net: &str, at: Point) -> Uuid {
        self.lib("PWR");
        let uuid = self.id();
        let reference = format!("#PWR{:02}", self.sheet.symbols.len() + 1);
        self.sheet.symbols.push(Symbol {
            uuid,
            lib_id: "PWR".into(),
            reference,
            value: net.into(),
            position: at,
            is_power: true,
            ..Default::default()
        });
        uuid
    }

    pub(crate) fn wire(&mut self, a: Point, b: Point) -> Uuid {
        let uuid = self.id();
        self.sheet.wires.push(Wire {
            uuid,
            start: a,
            end: b,
            ..Default::default()
        });
        uuid
    }

    pub(crate) fn label(&mut self, text: &str, at: Point, kind: LabelType) -> Uuid {
        let uuid = self.id();
        self.sheet.labels.push(Label::with_id(uuid, text, at, kind));
        uuid
    }

    /// A sheet symbol placing `filename`, with a sheet pin per `(name, at)`.
    pub(crate) fn child(&mut self, filename: &str, pins: &[(&str, Point)]) -> Uuid {
        let uuid = self.id();
        let pins = pins
            .iter()
            .map(|(name, at)| SheetPin {
                uuid: self.id(),
                name: (*name).into(),
                direction: String::new(),
                position: *at,
                rotation: 0.0,
                auto_generated: false,
                user_moved: false,
                font: Default::default(),
            })
            .collect();
        self.sheet.child_sheets.push(ChildSheet {
            uuid,
            name: "child".into(),
            filename: filename.into(),
            position: pt(200.0, 100.0),
            size: (20.0, 20.0),
            stroke_width: 0.0,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins,
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        });
        uuid
    }

    fn lib(&mut self, id: &str) {
        let direction = if id == "PWR" {
            PinDirection::PowerInput
        } else {
            PinDirection::Passive
        };
        self.sheet
            .lib_symbols
            .entry(id.into())
            .or_insert_with(|| LibSymbol {
                id: id.into(),
                reference: String::new(),
                value: String::new(),
                footprint: String::new(),
                datasheet: String::new(),
                description: String::new(),
                keywords: String::new(),
                fp_filters: String::new(),
                in_bom: true,
                on_board: true,
                in_pos_files: true,
                duplicate_pin_numbers_are_jumpers: false,
                graphics: Vec::new(),
                pins: vec![LibPin {
                    unit: 0,
                    body_style: 1,
                    pin: Pin {
                        direction,
                        shape_style: PinShapeStyle::Plain,
                        inside_mark: None,
                        position: pt(0.0, 0.0),
                        rotation: 0.0,
                        length: 0.0,
                        name: String::new(),
                        number: "1".into(),
                        visible: true,
                        name_visible: true,
                        number_visible: true,
                    },
                }],
                show_pin_numbers: true,
                show_pin_names: true,
                pin_name_offset: 0.0,
            });
    }
}

/// Policies with one entry per `(net, policy)`.
pub(crate) fn nets(entries: &[(&str, NetPolicy)]) -> NetPolicies {
    let mut policies = NetPolicies::default();
    for (net, policy) in entries {
        policies.nets.insert((*net).into(), *policy);
    }
    policies
}

pub(crate) fn dir() -> PathBuf {
    Path::new("/proj").to_path_buf()
}

/// The project pass over `sheets` (file name, sheet), the first the root:
/// each finding with the key of the sheet it is filed under.
pub(crate) fn run(
    sheets: Vec<(&str, SchematicSheet)>,
    policies: &NetPolicies,
    classes: &[NetClass],
) -> Vec<(String, Violation)> {
    let dir = dir();
    let root = dir.join(sheets[0].0);
    let sheets: HashMap<PathBuf, SchematicSheet> = sheets
        .into_iter()
        .map(|(name, sheet)| (dir.join(name), sheet))
        .collect();
    let graph = project_graph(&sheets, Some(&dir), Some(&root), FOLD, |_| {});
    let roots = project_roots(
        sheet_key_with(&root, Some(&dir), FOLD),
        &[],
        &graph,
        Some(&dir),
        FOLD,
    );
    let project = signex_net::ProjectGraph {
        sheets: &graph.sheets,
        resolved: &graph.resolved,
        roots: &roots,
    };
    super::project_net_policies(&project, &ChannelNaming::default(), policies, classes)
        .into_iter()
        .map(|(key, v)| (key.as_str().to_string(), v))
        .collect()
}

/// A project that breaks the policy `kind` checks once, with its policies.
pub(crate) fn seeded(kind: crate::RuleKind) -> (Vec<(&'static str, SchematicSheet)>, NetPolicies) {
    use crate::RuleKind;
    let mut root = Draw::new(0x3666);
    let mut sheets = Vec::new();
    let policy = match kind {
        RuleKind::NetPolicyDirect => {
            root.part("R1", pt(0.0, 0.0));
            root.wire(pt(0.0, 0.0), pt(10.0, 0.0));
            root.label("N", pt(10.0, 0.0), LabelType::Net);
            root.part("R2", pt(50.0, 0.0));
            root.wire(pt(50.0, 0.0), pt(60.0, 0.0));
            root.label("N", pt(60.0, 0.0), LabelType::Net);
            NetPolicy::Direct
        }
        RuleKind::NetPolicyLabel => {
            root.part("R1", pt(0.0, 0.0));
            root.part("R2", pt(20.0, 0.0));
            root.wire(pt(0.0, 0.0), pt(20.0, 0.0));
            root.label("N", pt(10.0, 0.0), LabelType::Net);
            NetPolicy::Label
        }
        RuleKind::NetPolicyPower => {
            root.part("R1", pt(0.0, 0.0));
            root.part("R2", pt(20.0, 0.0));
            root.wire(pt(0.0, 0.0), pt(20.0, 0.0));
            root.wire(pt(0.0, 0.0), pt(0.0, -5.0));
            root.port("N", pt(0.0, -5.0));
            NetPolicy::Power
        }
        RuleKind::NetPolicyPort => {
            root.part("R1", pt(0.0, 0.0));
            root.label("N", pt(0.0, 0.0), LabelType::Global);
            root.child("child.snxsch", &[]);
            let mut child = Draw::new(0x3667);
            child.part("R2", pt(0.0, 0.0));
            child.label("N", pt(0.0, 0.0), LabelType::Global);
            sheets.push(("child.snxsch", child.sheet));
            NetPolicy::Port
        }
        _ => unreachable!("{kind:?} is not a net policy rule"),
    };
    sheets.insert(0, ("root.snxsch", root.sheet));
    (sheets, nets(&[("N", policy)]))
}
