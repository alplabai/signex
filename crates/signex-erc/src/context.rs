//! Parser-independent ERC context. Built by projecting a
//! [`SchematicSheet`] once; all rule functions read from here so
//! they stay independent from renderer internals.

use std::collections::HashMap;
use std::sync::Arc;

use signex_net::{ConnectedPoints, HarnessEntryJoins, SheetConnectivity, best_net_name_of, pt_key};
use signex_types::schematic::{InstancePath, SchematicSheet};
use signex_types::schematic::{
    LabelType, PinDirection, Point, net_label_name, no_erc_rules_suppress, pin_tips,
};
use uuid::Uuid;

pub use crate::harness_snapshot::ErcHarness;

// ---------------------------------------------------------------------------
// Paper size
// ---------------------------------------------------------------------------

/// Sheet extent in millimetres, resolved from the sheet's `paper_size` token
/// through the same [`SheetSize`](signex_types::schematic::SheetSize) parser
/// the canvas uses, so Letter / Legal / Tabloid / B5 / custom sizes and
/// portrait orientation are honoured instead of collapsing to A4.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaperSize {
    width_mm: f64,
    height_mm: f64,
}

impl PaperSize {
    pub const A4: PaperSize = PaperSize {
        width_mm: 297.0,
        height_mm: 210.0,
    };

    /// Returns `(width_mm, height_mm)` in the sheet's own orientation.
    pub fn dimensions_mm(self) -> (f64, f64) {
        (self.width_mm, self.height_mm)
    }

    /// Resolve a stored paper-size token; an unrecognised one is A4
    /// landscape, matching what the canvas draws for it.
    fn parse(s: &str) -> Self {
        let (size, orientation) = signex_types::schematic::SheetSize::parse(s);
        let (width_mm, height_mm) = size.dimensions_mm(orientation);
        PaperSize {
            width_mm,
            height_mm,
        }
    }
}

// ---------------------------------------------------------------------------
// ErcPin
// ---------------------------------------------------------------------------

/// A single pin instance in world-space, ready for rule evaluation.
#[derive(Debug, Clone)]
pub struct ErcPin {
    pub world_pos: Point,
    /// The pin's tip in the symbol's own (library) coordinates: stable when
    /// the part moves, and distinct for two pins sharing a number or name.
    pub local_pos: Point,
    /// Pin number (falls back to the name when the library pin has none) —
    /// the `pin` half of a `designator.pin` label in diagnostics.
    pub number: String,
    pub electrical_type: PinDirection,
    /// `false` for `Unclassified` and `DoNotConnect` pin types — those may be
    /// left unconnected by design. DSL: `pin.required == true`.
    pub required: bool,
    /// `true` if a wire endpoint, junction, label, or no-connect marker
    /// sits at this pin's world-space tip. DSL: `pin.connected == false`.
    pub connected: bool,
}

// ---------------------------------------------------------------------------
// ErcSymbol
// ---------------------------------------------------------------------------

/// A placed component instance. Its `pins` are already transformed to
/// world-space coordinates (rotation + mirror applied during projection).
#[derive(Debug, Clone)]
pub struct ErcSymbol {
    pub uuid: Uuid,
    pub reference: String,
    /// Designators the symbol's instance entries give its placements (#829),
    /// empty when it has none and every placement shows `reference`.
    pub instance_designators: Vec<String>,
    /// Library symbol id; with `reference` and `unit` it decides which
    /// instances are units of one part.
    pub lib_id: String,
    /// Unit number of this instance within its part.
    pub unit: u32,
    pub value: String,
    /// Assigned footprint; empty when none.
    pub footprint: String,
    /// `false` for a part that is not placed on the board (no footprint due).
    pub on_board: bool,
    /// Units the library symbol defines ([`LibSymbol::unit_count`], at least
    /// 1); 0 for a part with no library body, whose units are not known.
    ///
    /// [`LibSymbol::unit_count`]: signex_types::schematic::LibSymbol::unit_count
    pub unit_count: u32,
    pub position: Point,
    pub is_power: bool,
    /// World-space pin instances with connectivity pre-computed.
    pub pins: Vec<ErcPin>,
    /// Component attributes / fields (from symbol properties).
    /// DSL: `component.attr("class")`.
    pub attrs: HashMap<String, String>,
}

/// A pin's anchor for a waiver identity: `<number>@<x>,<y>`, the tip in the
/// symbol's own coordinates in `pt_key` units, so two pins that share a
/// number (or, unnumbered, a name) stay apart and moving the part changes
/// nothing.
pub fn pin_anchor(number: &str, local: &Point) -> String {
    let (x, y) = pt_key(local);
    format!("{number}@{x},{y}")
}

impl ErcPin {
    /// See [`pin_anchor`].
    pub fn anchor(&self) -> String {
        pin_anchor(&self.number, &self.local_pos)
    }
}

impl ErcNetPin {
    /// See [`pin_anchor`].
    pub fn anchor(&self) -> String {
        pin_anchor(&self.number, &self.local_pos)
    }
}

impl ErcSymbol {
    /// Whether the sheet holds this symbol's library body.
    pub fn has_library_body(&self) -> bool {
        self.unit_count > 0
    }

    /// Whether this is a power port that names its net: a non-blank value
    /// and not a power flag, which marks a rail without naming it.
    pub fn names_net(&self) -> bool {
        self.is_power
            && net_label_name(&self.value).is_some()
            && !signex_net::is_power_flag(&self.lib_id)
    }

    /// The designator of each placement of this symbol, see
    /// [`placement_designators`].
    pub fn placement_designators(&self) -> Vec<&str> {
        if self.instance_designators.is_empty() {
            vec![self.reference.as_str()]
        } else {
            self.instance_designators
                .iter()
                .map(String::as_str)
                .collect()
        }
    }
}

/// True when one of the No-ERC `directives` (position and rule list) sits at
/// `p` and silences `rule_id`, compared in the 1 µm key space (`pt_key`). The
/// one test the per-sheet context and the project-wide passes use.
pub(crate) fn no_erc_directive_at<'a>(
    directives: impl IntoIterator<Item = (&'a Point, &'a [String])>,
    p: &Point,
    rule_id: &str,
) -> bool {
    let k = pt_key(p);
    directives
        .into_iter()
        .any(|(at, rules)| pt_key(at) == k && no_erc_rules_suppress(rules, rule_id))
}

/// The designator of each placement of `symbol`: its instance entries'
/// designators (#829, the ones `designator_in` resolves to), or `reference`
/// when it has none. A sheet's run does not know which placements exist, so
/// a symbol with entries is judged by those.
pub fn placement_designators(symbol: &signex_types::schematic::Symbol) -> Vec<&str> {
    let entries: Vec<&str> = symbol.valid_instance_entries().map(|(_, r)| r).collect();
    if entries.is_empty() {
        vec![symbol.reference.as_str()]
    } else {
        entries
    }
}

// ---------------------------------------------------------------------------
// Wire / Bus / Label / Junction / NoConnect / BusEntry / ChildSheet
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct ErcWire {
    pub uuid: Uuid,
    pub start: Point,
    pub end: Point,
}

#[derive(Debug, Clone, Copy)]
pub struct ErcBus {
    pub uuid: Uuid,
    pub start: Point,
    pub end: Point,
}

#[derive(Debug, Clone)]
pub struct ErcLabel {
    pub uuid: Uuid,
    pub text: String,
    pub position: Point,
    pub label_type: LabelType,
}

impl ErcLabel {
    /// The sheet-port name this label exposes, via the shared
    /// `signex_types` predicate + normaliser (see `Label::port_name`).
    pub fn port_name(&self) -> Option<&str> {
        signex_types::schematic::sheet_port_name(self.label_type, &self.text)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ErcJunction {
    pub position: Point,
}

#[derive(Debug, Clone, Copy)]
pub struct ErcNoConnect {
    pub position: Point,
}

/// A No-ERC directive: suppresses the diagnostics of its rules located at its
/// point; no rules means every rule (#1699).
#[derive(Debug, Clone)]
pub struct ErcNoErcDirective {
    pub position: Point,
    /// ERC rule ids it silences; empty silences every rule.
    pub rules: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct ErcBusEntry {
    pub uuid: Uuid,
    pub position: Point,
    /// Stub extent: it runs from `position` to `position + size`.
    pub size: (f64, f64),
}

#[derive(Debug, Clone)]
pub struct ErcChildSheet {
    pub uuid: Uuid,
    pub name: String,
    pub filename: String,
    pub position: Point,
    pub pins: Vec<ErcSheetPin>,
}

#[derive(Debug, Clone)]
pub struct ErcSheetPin {
    pub uuid: Uuid,
    pub name: String,
    pub position: Point,
    /// `SheetPin::direction` as stored (`input`, `output`, `bidirectional`, ...).
    pub direction: String,
    /// The pin joins something besides itself, per
    /// `signex_net::SheetPinContacts` (wire end or interior, label,
    /// junction, no-connect, power-port tip, another sheet symbol's pin).
    pub connected: bool,
}

// ---------------------------------------------------------------------------
// ErcNet  (derived — not directly from the snapshot)
// ---------------------------------------------------------------------------

/// A pin on an [`ErcNet`], with enough identity to point a diagnostic at it.
#[derive(Debug, Clone)]
pub struct ErcNetPin {
    /// The symbol that owns the pin.
    pub symbol: Uuid,
    /// The sheet occurrence the pin sits on (empty for a root page): two
    /// placements of one sheet file carry the same `symbol` uuid, and are
    /// still two parts.
    pub occurrence: InstancePath,
    /// That symbol's reference designator, for messages.
    pub reference: String,
    /// The pin's number (or name when it has none): the `pin` half of
    /// `reference.pin`.
    pub number: String,
    /// World-space position of the pin tip.
    pub position: Point,
    /// The tip in the symbol's own coordinates (see [`ErcPin::local_pos`]).
    pub local_pos: Point,
    pub direction: PinDirection,
    /// `true` when the owning symbol is a power flag (`PWR_FLAG`), not an
    /// ordinary power port. A flag declares a rail driven without naming it,
    /// so its pin says nothing about two real drivers sharing the rail.
    pub is_power_flag: bool,
}

/// A logical net: the set of pins and labels connected by wires/junctions.
/// Derived during projection via union-find over wire endpoints.
#[derive(Debug, Clone)]
pub struct ErcNet {
    /// Net name from the highest-priority label on this net (empty = unnamed).
    pub name: String,
    /// Every distinct name on this net (labels and power-port values), sorted,
    /// including the winner in `name`. DSL: `net.names` (any-match), so a rule
    /// keyed on an alias still fires when another name wins.
    pub names: Vec<String>,
    /// First word of `name` before `_`, lowercased. E.g. `"i2c"` from
    /// `"I2C_SDA"`. Equals the full lowercased name when no `_` is present.
    /// DSL: `net.class == "i2c"`.
    pub class: String,
    /// Electrical types of every pin on this net. DSL: `has_pin_kind(...)`.
    /// Always the `direction` of each entry of [`ErcNet::pins`], in order.
    pub pin_types: Vec<PinDirection>,
    /// The same pins with the symbol and position that make a finding on one
    /// of them locatable.
    pub pins: Vec<ErcNetPin>,
    /// `true` if any pin is Output / PowerOutput / ThreeStatable /
    /// OpenDrainLow / OpenDrainHigh. DSL: `has_driver()`.
    pub has_driver: bool,
    /// `true` if any pin is Passive (rough pull-up heuristic).
    /// DSL: `has_pullup()`.
    pub has_pullup: bool,
}

// ---------------------------------------------------------------------------
// ErcContext
// ---------------------------------------------------------------------------

/// Normalised, render-independent view of a schematic sheet for ERC purposes.
/// Built once per run via [`ErcContext::from_snapshot`]; all rules read from it.
#[derive(Debug, Clone)]
pub struct ErcContext {
    pub paper_size: PaperSize,
    pub symbols: Vec<ErcSymbol>,
    pub wires: Vec<ErcWire>,
    pub buses: Vec<ErcBus>,
    pub labels: Vec<ErcLabel>,
    pub junctions: Vec<ErcJunction>,
    pub no_connects: Vec<ErcNoConnect>,
    pub no_erc_directives: Vec<ErcNoErcDirective>,
    /// The sheet's Blankets and Compile Masks (#2420): a finding inside a
    /// mask, or inside a Blanket that excludes its rule, is dropped.
    pub directives: Vec<signex_types::schematic::SchDirective>,
    pub bus_entries: Vec<ErcBusEntry>,
    pub child_sheets: Vec<ErcChildSheet>,
    /// Logical net summaries for the DSL, projected off the shared
    /// [`SheetConnectivity`] derivation (see `summarize_nets`).
    pub nets: Vec<ErcNet>,
    /// Child sheet contexts keyed by filename. Only populated when built via
    /// [`from_snapshot_with_children`].
    pub children: HashMap<String, Arc<ErcContext>>,
    /// This sheet's project key, when built by [`from_snapshot_with_children`].
    /// Lets cross-sheet rules count a file once however many parents
    /// reference it.
    pub key: Option<signex_net::SheetKey>,
    /// The sheet's signal harnesses (#1280).
    pub harness: ErcHarness,
    /// Nets the sheet's directives give different classes (#2656), from the
    /// one ranking the netlist uses (`signex_net::net_class_conflicts`).
    pub class_conflicts: Vec<signex_net::NetClassConflict>,
    /// Differential pair halves whose partner net is not on the sheet
    /// (#2951), from `signex_net::lone_pair_members`.
    pub lone_pairs: Vec<signex_net::LonePairMember>,
    /// The sheet's images (#1116).
    pub images: Vec<crate::images::ErcImage>,
    /// The sheet's timing diagrams and the net names their lanes may
    /// link to (#3522).
    pub timing: crate::timing::ErcTiming,
    /// Bodies, text boxes and frame as drawn (#3665); empty unless given.
    pub layout: crate::layout::SheetLayout,
}

impl ErcContext {
    /// True when a No-ERC directive that silences `rule_id` sits at `p`,
    /// compared in the 1 µm key space (`pt_key`) like every other point test in
    /// this crate.
    pub fn has_no_erc_directive_at(&self, p: &Point, rule_id: &str) -> bool {
        no_erc_directive_at(
            self.no_erc_directives
                .iter()
                .map(|d| (&d.position, d.rules.as_slice())),
            p,
            rule_id,
        )
    }

    pub fn from_snapshot(snapshot: &SchematicSheet) -> Self {
        Self::project(snapshot, HashMap::new())
    }

    /// Build a context whose `children` are filled recursively from the
    /// project's per-parent resolution table: `resolutions[parent_key]` is
    /// that sheet's own `cs.filename -> SheetKey` submap (the shape of
    /// `signex_net::ProjectGraph::resolved`), looked up against the shared
    /// `sheets` table. `own_key` is this sheet's key (`None` for a sheet with
    /// no place in the project, which then has no children). Per-parent
    /// submaps, not one project-wide filename map, keep this in step with
    /// `signex_net::build_project_netlist` when two parents in different
    /// directories reference a child by the same filename string (#466).
    ///
    /// A child that is already an ancestor (a reference cycle) is still
    /// attached, so a direct-child lookup finds it, but is not expanded
    /// further — that is what bounds the recursion. A sheet reached through
    /// several paths is projected once (see `HierarchyMemo`).
    pub fn from_snapshot_with_children(
        snapshot: &SchematicSheet,
        own_key: Option<&signex_net::SheetKey>,
        resolutions: &HashMap<signex_net::SheetKey, HashMap<String, signex_net::SheetKey>>,
        sheets: &HashMap<signex_net::SheetKey, SchematicSheet>,
    ) -> Self {
        crate::hierarchy::HierarchyMemo::new().context_for(snapshot, own_key, resolutions, sheets)
    }

    pub(crate) fn project(
        snapshot: &SchematicSheet,
        children: HashMap<String, Arc<ErcContext>>,
    ) -> Self {
        // A Compile Mask takes what it covers out of ERC (#2420).
        let compiled = signex_net::compile_masked(snapshot);
        let snapshot: &SchematicSheet = &compiled;
        // --- Step 1: geometry primitives (no symbols yet) -----------------
        let wires: Vec<ErcWire> = snapshot
            .wires
            .iter()
            .map(|w| ErcWire {
                uuid: w.uuid,
                start: w.start,
                end: w.end,
            })
            .collect();

        let buses: Vec<ErcBus> = snapshot
            .buses
            .iter()
            .map(|b| ErcBus {
                uuid: b.uuid,
                start: b.start,
                end: b.end,
            })
            .collect();

        let labels: Vec<ErcLabel> = snapshot
            .labels
            .iter()
            .map(|l| ErcLabel {
                uuid: l.uuid,
                text: l.text.clone(),
                position: l.position,
                label_type: l.label_type,
            })
            .collect();

        let junctions: Vec<ErcJunction> = snapshot
            .junctions
            .iter()
            .map(|j| ErcJunction {
                position: j.position,
            })
            .collect();

        let no_connects: Vec<ErcNoConnect> = snapshot
            .no_connects
            .iter()
            .map(|nc| ErcNoConnect {
                position: nc.position,
            })
            .collect();

        let no_erc_directives: Vec<ErcNoErcDirective> = snapshot
            .no_erc_directives
            .iter()
            .map(|d| ErcNoErcDirective {
                position: d.position,
                rules: d.rules.clone(),
            })
            .collect();

        let bus_entries: Vec<ErcBusEntry> = snapshot
            .bus_entries
            .iter()
            .map(|be| ErcBusEntry {
                uuid: be.uuid,
                size: be.size,
                position: be.position,
            })
            .collect();

        let mut child_sheets: Vec<ErcChildSheet> = snapshot
            .child_sheets
            .iter()
            .map(|cs| ErcChildSheet {
                uuid: cs.uuid,
                name: cs.name.clone(),
                filename: cs.filename.clone(),
                position: cs.position,
                pins: cs
                    .pins
                    .iter()
                    .map(|p| ErcSheetPin {
                        uuid: p.uuid,
                        name: p.name.clone(),
                        position: p.position,
                        direction: p.direction.clone(),
                        connected: false,
                    })
                    .collect(),
            })
            .collect();

        // A part's value as ERC reads it: an `=` value evaluated on its sheet
        // (#1986); a power port's net name never is.
        let sheet_variables = signex_types::variables::TextTable(&snapshot.variables);
        let variables: [&dyn signex_types::variables::Resolver; 1] = [&sheet_variables];

        // --- Step 2: symbols with pre-computed pin connectivity -----------
        // Pins are projected first, then gated below. Pin-to-pin contact is not
        // a connection (ADR-0002 D5.1); the `PinsTouchNotConnected` rule
        // reports it instead.
        let mut symbols: Vec<ErcSymbol> = snapshot
            .symbols
            .iter()
            .map(|sym| project_symbol(snapshot, sym, &variables))
            .collect();

        let gate = connection_gate(&wires, &junctions, &labels, &no_connects);
        for pin in symbols.iter_mut().flat_map(|s| s.pins.iter_mut()) {
            pin.connected = gate.contains(&pin.world_pos);
        }

        // The netlist's own answer to "what does a sheet pin join".
        let contacts = signex_net::SheetPinContacts::of_sheet(snapshot);
        for pin in child_sheets.iter_mut().flat_map(|c| c.pins.iter_mut()) {
            pin.connected = contacts.joins_pin_at(pin.position.x, pin.position.y);
        }

        // --- Step 3: derive logical nets ----------------------------------
        let harness = ErcHarness::from_sheet(snapshot);
        let nets = summarize_nets(&wires, &labels, &junctions, &symbols, &harness.entry_joins);

        ErcContext {
            paper_size: PaperSize::parse(&snapshot.paper_size),
            symbols,
            wires,
            buses,
            labels,
            junctions,
            no_connects,
            no_erc_directives,
            directives: snapshot
                .directives
                .iter()
                .filter(|d| d.region().is_some())
                .cloned()
                .collect(),
            bus_entries,
            child_sheets,
            nets,
            children,
            key: None,
            harness,
            class_conflicts: class_conflicts(snapshot),
            lone_pairs: signex_net::lone_pair_members(snapshot),
            images: [
                crate::images::ErcImage::of_sheet(&snapshot.drawings),
                crate::images::ErcImage::of_parts(snapshot),
            ]
            .concat(),
            timing: crate::timing::ErcTiming::of_sheet(snapshot),
            layout: crate::layout::SheetLayout::default(),
        }
    }
}

/// The class conflicts of `sheet`'s directives; the netlist is built only
/// when two directives set a class, the least a conflict needs.
fn class_conflicts(sheet: &SchematicSheet) -> Vec<signex_net::NetClassConflict> {
    let classing = sheet
        .directives
        .iter()
        .filter(|d| d.net_class().is_some())
        .count();
    if classing < 2 {
        return Vec::new();
    }
    signex_net::net_class_conflicts(sheet, &signex_net::build_netlist(sheet))
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// The one shared gate (`signex_net::ConnectedPoints`): the anchors that
/// connect a pin at its tip, the same definition `build_netlist` uses to
/// decide which pins are terminals.
pub(crate) fn connection_gate(
    wires: &[ErcWire],
    junctions: &[ErcJunction],
    labels: &[ErcLabel],
    no_connects: &[ErcNoConnect],
) -> ConnectedPoints {
    let mut gate = ConnectedPoints::new();
    gate.add_anchors(wires.iter().flat_map(|w| [w.start, w.end]));
    gate.add_anchors(junctions.iter().map(|j| j.position));
    gate.add_anchors(labels.iter().map(|l| l.position));
    gate.add_anchors(no_connects.iter().map(|nc| nc.position));
    gate
}

/// One placed symbol as the rules read it. A part with no library body keeps
/// its fields but has no pins and a `unit_count` of 0: neither is known, and
/// `PartWithoutLibraryBody` reports it.
fn project_symbol(
    snapshot: &SchematicSheet,
    sym: &signex_types::schematic::Symbol,
    variables: &[&dyn signex_types::variables::Resolver],
) -> ErcSymbol {
    let lib_sym = snapshot.resolve_lib_symbol(sym);
    let lib = lib_sym.as_deref();
    let pins: Vec<ErcPin> = lib.map_or_else(Vec::new, |lib| {
        pin_tips(lib, sym)
            .map(|(lp, world)| ErcPin {
                world_pos: Point::new(world.x, world.y),
                local_pos: lp.pin.position,
                number: if lp.pin.number.is_empty() {
                    lp.pin.name.clone()
                } else {
                    lp.pin.number.clone()
                },
                electrical_type: lp.pin.direction,
                required: !matches!(
                    lp.pin.direction,
                    PinDirection::Unclassified | PinDirection::DoNotConnect
                ),
                connected: false,
            })
            .collect()
    });
    ErcSymbol {
        uuid: sym.uuid,
        reference: sym.reference.clone(),
        instance_designators: sym
            .valid_instance_entries()
            .map(|(_, r)| r.to_string())
            .collect(),
        lib_id: sym.lib_id.clone(),
        unit: sym.unit,
        value: signex_types::part_fields::evaluated_value(&snapshot.symbols, sym, variables, false),
        footprint: sym.footprint.clone(),
        on_board: sym.on_board,
        unit_count: lib.map_or(0, |lib| lib.unit_count()),
        position: sym.position,
        is_power: sym.is_power,
        pins,
        attrs: sym.fields.clone(),
    }
}

// ---------------------------------------------------------------------------
// Net summaries for the DSL
// ---------------------------------------------------------------------------

/// The sheet's net membership as `build_netlist` derives it, plus the
/// power-port pins `(position, value)` that name nets. Every root must be read
/// only after this returns: a union can re-point a class representative.
///
/// Layers, in order: the physical [`SheetConnectivity`] (wire-endpoint union +
/// junction T-merge); the logical same-name label merge, which also anchors a
/// label dropped mid-span to its wire (issues #396, #404); then power-port
/// symbols, which are implicit global name carriers (issue #675); last the
/// harness joins `harness` (#1280, #4374). Shared by [`summarize_nets`] and
/// the rule run's `SheetNets`, so neither re-derives it.
pub(crate) fn merged_connectivity<'a>(
    wires: &[ErcWire],
    labels: &[ErcLabel],
    junctions: &[ErcJunction],
    symbols: &'a [ErcSymbol],
    harness: &HarnessEntryJoins,
) -> (SheetConnectivity, Vec<(Point, &'a str)>) {
    let mut conn = label_merged_connectivity(wires, labels, junctions);
    let power_pins = merge_power_ports(&mut conn, wires, labels, junctions, symbols);
    conn.join_harness_entries(harness);
    (conn, power_pins)
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many label-merged connectivities this thread built.
    pub(crate) static LABEL_MERGES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The first two layers of [`merged_connectivity`]: wires and junctions, then
/// the same-name label merge. It anchors every label, so a plain `root_of`
/// reads a label's final net.
pub(crate) fn label_merged_connectivity(
    wires: &[ErcWire],
    labels: &[ErcLabel],
    junctions: &[ErcJunction],
) -> SheetConnectivity {
    #[cfg(test)]
    LABEL_MERGES.with(|n| n.set(n.get() + 1));
    let segments: Vec<(Point, Point)> = wires.iter().map(|w| (w.start, w.end)).collect();
    let junction_pts: Vec<Point> = junctions.iter().map(|j| j.position).collect();
    let mut conn = SheetConnectivity::from_segments(&segments, &junction_pts);
    conn.merge_named_labels(
        labels
            .iter()
            .map(|l| (l.position, l.label_type, l.text.as_str())),
        &segments,
    );
    conn
}

/// The last layer of [`merged_connectivity`]: join `conn`, the
/// [`label_merged_connectivity`] of the same sheet, by power-port name, and
/// return the power-port pins `(position, value)` that name nets.
pub(crate) fn merge_power_ports<'a>(
    conn: &mut SheetConnectivity,
    wires: &[ErcWire],
    labels: &[ErcLabel],
    junctions: &[ErcJunction],
    symbols: &'a [ErcSymbol],
) -> Vec<(Point, &'a str)> {
    let segments: Vec<(Point, Point)> = wires.iter().map(|w| (w.start, w.end)).collect();
    let junction_pts: Vec<Point> = junctions.iter().map(|j| j.position).collect();
    let power_pins: Vec<(Point, &str)> = symbols
        .iter()
        .filter(|s| s.names_net())
        .flat_map(|s| s.pins.iter().map(|p| (p.world_pos, s.value.as_str())))
        .collect();
    conn.merge_power_ports(
        power_pins.iter().copied(),
        labels
            .iter()
            .map(|l| (l.position, l.label_type, l.text.as_str())),
        &segments,
        &junction_pts,
    );
    power_pins
}

/// Summarise each geometric net into the flat [`ErcNet`] the ERC DSL reads:
/// its highest-priority label name, a coarse class, and the electrical types of
/// the pins on it.
///
/// Connectivity is **not** derived here — it comes from the shared
/// [`SheetConnectivity`]: the physical wire-endpoint union plus junction
/// T-merge, *and* the logical same-name label merge on top
/// ([`SheetConnectivity::merge_named_labels`]), then the power-port and
/// harness joins. All are the ones `build_netlist` applies, so ERC and the
/// netlist agree on membership by construction instead of ERC hand-rolling a
/// second, thinner union-find.
fn summarize_nets(
    wires: &[ErcWire],
    labels: &[ErcLabel],
    junctions: &[ErcJunction],
    symbols: &[ErcSymbol],
    harness: &HarnessEntryJoins,
) -> Vec<ErcNet> {
    let (mut conn, power_pins) = merged_connectivity(wires, labels, junctions, symbols, harness);

    // Group labels by net root.
    let mut net_labels: HashMap<(i64, i64), Vec<&ErcLabel>> = HashMap::new();
    for lbl in labels {
        let root = conn.root_of(&lbl.position);
        net_labels.entry(root).or_default().push(lbl);
    }

    // Group connected (non-no-connect) pins by net root.
    // No-connect pins are skipped — they're isolated by design.
    let mut net_pins: HashMap<(i64, i64), Vec<ErcNetPin>> = HashMap::new();
    for sym in symbols {
        for pin in &sym.pins {
            // Only wire- or label-connected pins belong to a logical net.
            if !pin.connected {
                continue;
            }
            // Skip pins that are exclusively covered by a no-connect marker.
            // We can't distinguish nc-only from wire-connected here without
            // re-probing, so we include everything that's "connected" — the
            // no-connect case creates a small singleton net that harms nothing.
            let root = conn.root_of(&pin.world_pos);
            net_pins.entry(root).or_default().push(ErcNetPin {
                symbol: sym.uuid,
                occurrence: InstancePath::root(),
                reference: sym.reference.clone(),
                number: pin.number.clone(),
                position: pin.world_pos,
                local_pos: pin.local_pos,
                direction: pin.electrical_type,
                is_power_flag: sym.is_power && signex_net::is_power_flag(&sym.lib_id),
            });
        }
    }

    // Power-port values by net root: they name the net like a `Power` label.
    let mut net_power: HashMap<(i64, i64), Vec<&str>> = HashMap::new();
    for (pos, value) in &power_pins {
        net_power.entry(conn.root_of(pos)).or_default().push(*value);
    }

    // All unique roots that have at least one label OR pin.
    let mut all_roots: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    all_roots.extend(net_labels.keys().copied());
    all_roots.extend(net_pins.keys().copied());

    const DRIVING: &[PinDirection] = &[
        PinDirection::Output,
        PinDirection::PowerOutput,
        PinDirection::ThreeStatable,
        PinDirection::OpenDrainLow,
        PinDirection::OpenDrainHigh,
    ];

    let mut all_roots: Vec<(i64, i64)> = all_roots.into_iter().collect();
    all_roots.sort_unstable();
    all_roots
        .into_iter()
        .map(|root| {
            let lbls = net_labels.get(&root).map(Vec::as_slice).unwrap_or(&[]);
            let pins = net_pins.get(&root).map(Vec::as_slice).unwrap_or(&[]);

            // Highest-priority name — the netlist's own rule, shared.
            let power_values = net_power.get(&root).map(Vec::as_slice).unwrap_or(&[]);
            let name = best_net_name_of(
                lbls.iter().map(|l| (l.label_type, l.text.as_str())),
                power_values,
            )
            .map(|(_, text)| text)
            .unwrap_or_default();

            let mut names: Vec<String> = lbls
                .iter()
                .map(|l| l.text.as_str())
                .chain(power_values.iter().copied())
                .filter(|t| net_label_name(t).is_some())
                .map(str::to_string)
                .collect();
            names.sort();
            names.dedup();

            let class = name
                .find('_')
                .map(|i| name[..i].to_ascii_lowercase())
                .unwrap_or_else(|| name.to_ascii_lowercase());

            let pin_types: Vec<PinDirection> = pins.iter().map(|p| p.direction).collect();
            let has_driver = pin_types.iter().any(|t| DRIVING.contains(t));
            let has_pullup = pin_types.contains(&PinDirection::Passive);

            ErcNet {
                name,
                names,
                class,
                pin_types,
                pins: pins.to_vec(),
                has_driver,
                has_pullup,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    /// These sheets draw no harness.
    fn no_harness() -> HarnessEntryJoins {
        HarnessEntryJoins::default()
    }

    fn wire(a: Point, b: Point) -> ErcWire {
        ErcWire {
            uuid: Uuid::nil(),
            start: a,
            end: b,
        }
    }

    fn pin(pos: Point, dir: PinDirection) -> ErcPin {
        ErcPin {
            world_pos: pos,
            local_pos: pos,
            number: "1".into(),
            electrical_type: dir,
            required: true,
            connected: true,
        }
    }

    fn symbol(pins: Vec<ErcPin>) -> ErcSymbol {
        ErcSymbol {
            uuid: Uuid::nil(),
            reference: "U1".into(),
            instance_designators: Vec::new(),
            lib_id: String::new(),
            unit: 1,
            value: String::new(),
            footprint: String::new(),
            on_board: true,
            unit_count: 1,
            position: pt(0.0, 0.0),
            is_power: false,
            pins,
            attrs: HashMap::new(),
        }
    }

    #[test]
    fn pt_key_buckets_at_one_micron() {
        // #113 item 1: the ERC point key is a 1 um round, so 0.4 um folds into
        // the origin bucket while 0.6 um and a full 1 um do not.
        assert_eq!(pt_key(&pt(0.0004, 0.0)), pt_key(&pt(0.0, 0.0)));
        assert_ne!(pt_key(&pt(0.0006, 0.0)), pt_key(&pt(0.0, 0.0)));
        assert_ne!(pt_key(&pt(0.0, 0.001)), pt_key(&pt(0.0, 0.0)));
    }

    #[test]
    fn junction_gates_connectivity_but_off_points_do_not() {
        // D5.3: a pin tapping a wire mid-span where a junction sits is
        // connected. D5.4: buses no longer gate, so a point that is only on a
        // bus (off every wire/junction/label) is not connected — no phantom net
        // or spurious unconnected-pin warning.
        let mut gate = ConnectedPoints::new();
        gate.add_anchors([pt(0.0, 0.0), pt(10.0, 0.0)]);
        gate.add_anchors([pt(5.0, 0.0)]);
        assert!(
            gate.contains(&pt(5.0, 0.0)),
            "pin on a mid-wire junction is connected"
        );
        assert!(
            gate.contains(&pt(0.0, 0.0)),
            "pin on a wire endpoint is connected"
        );
        assert!(
            !gate.contains(&pt(7.0, 3.0)),
            "a point off every wire/junction/label is not connected"
        );
    }

    #[test]
    fn t_junction_merges_wire_ending_on_another_wires_interior() {
        // Horizontal wire (0,0)-(10,0); a vertical wire (5,0)-(5,5)
        // ends on its interior; a junction dot sits at (5,0). A pin at
        // each far end must land on ONE net once the junction connects
        // the two wires. Regression for issue #107.
        let wires = vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(5.0, 0.0), pt(5.0, 5.0)),
        ];
        let junctions = vec![ErcJunction {
            position: pt(5.0, 0.0),
        }];
        let syms = vec![symbol(vec![
            pin(pt(0.0, 0.0), PinDirection::Output),
            pin(pt(5.0, 5.0), PinDirection::Input),
        ])];

        let nets = summarize_nets(&wires, &[], &junctions, &syms, &no_harness());
        assert_eq!(
            nets.len(),
            1,
            "a T-junction must merge both wires into one net"
        );
        assert_eq!(
            nets[0].pin_types.len(),
            2,
            "both pins belong to the merged net"
        );
    }

    #[test]
    fn t_intersection_without_junction_stays_two_nets() {
        // Same geometry, no junction dot: the connection is not
        // asserted, so the wires remain two separate nets. Documents
        // that the junction is what drives a T-connection.
        let wires = vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(5.0, 0.0), pt(5.0, 5.0)),
        ];
        let syms = vec![symbol(vec![
            pin(pt(0.0, 0.0), PinDirection::Output),
            pin(pt(5.0, 5.0), PinDirection::Input),
        ])];

        let nets = summarize_nets(&wires, &[], &[], &syms, &no_harness());
        assert_eq!(
            nets.len(),
            2,
            "without a junction the T is two separate nets"
        );
    }

    fn label(pos: Point, text: &str, label_type: LabelType) -> ErcLabel {
        ErcLabel {
            uuid: Uuid::nil(),
            text: text.into(),
            position: pos,
            label_type,
        }
    }

    #[test]
    fn mid_wire_label_names_the_net_the_dsl_reads() {
        // Regression for issue #396: a Net label dropped on a wire's INTERIOR
        // (5,0), not on either endpoint. `build_netlist` anchors it via
        // `point_on_segment`, so the netlist calls this net "SDA"; an
        // unanchored `root_of` instead handed the label a singleton root and
        // the ErcNet the DSL reads came back unnamed — every DSL rule keyed on
        // `net.name` / `net.class` then disagreed with the netlist (#388).
        let wires = vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))];
        let labels = vec![label(pt(5.0, 0.0), "SDA", LabelType::Net)];
        let syms = vec![symbol(vec![
            pin(pt(0.0, 0.0), PinDirection::Output),
            pin(pt(10.0, 0.0), PinDirection::Input),
        ])];

        let nets = summarize_nets(&wires, &labels, &[], &syms, &no_harness());
        assert_eq!(nets.len(), 1, "one wire with two pins is one net");
        assert_eq!(
            nets[0].name, "SDA",
            "a mid-span label must name the net the DSL sees"
        );
        assert_eq!(
            nets[0].class, "sda",
            "class derives from the anchored name, not an empty one"
        );
    }

    #[test]
    fn endpoint_label_still_names_its_net() {
        // The anchoring pass must not regress the ordinary case: a label
        // sitting exactly on a wire endpoint is already in the wire's class,
        // so anchoring is a no-op union and the name still lands.
        let wires = vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))];
        let labels = vec![label(pt(0.0, 0.0), "VBUS", LabelType::Global)];
        let syms = vec![symbol(vec![
            pin(pt(0.0, 0.0), PinDirection::PowerOutput),
            pin(pt(10.0, 0.0), PinDirection::Input),
        ])];

        let nets = summarize_nets(&wires, &labels, &[], &syms, &no_harness());
        assert_eq!(nets.len(), 1);
        assert_eq!(nets[0].name, "VBUS");
        assert!(nets[0].has_driver, "PowerOutput drives the net");
    }

    #[test]
    fn label_off_every_wire_does_not_join_a_net() {
        // Anchoring must not be a licence to attach any label anywhere: a
        // label at (7,3) lies off the wire, so it stays its own root and
        // never names the wire's net. Anchoring ERC more leniently than
        // `build_netlist` would be its own #388.
        let wires = vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))];
        let labels = vec![label(pt(7.0, 3.0), "STRAY", LabelType::Net)];
        let syms = vec![symbol(vec![
            pin(pt(0.0, 0.0), PinDirection::Output),
            pin(pt(10.0, 0.0), PinDirection::Input),
        ])];

        let nets = summarize_nets(&wires, &labels, &[], &syms, &no_harness());
        let wire_net = nets
            .iter()
            .find(|n| n.pin_types.len() == 2)
            .expect("the wire's own net still exists");
        assert_eq!(
            wire_net.name, "",
            "an off-wire label must not name the wire's net"
        );
    }

    #[test]
    fn same_name_labels_merge_disjoint_wires_into_one_net() {
        // Regression for #404. Two unconnected wires, a `Net` label `VCC` on
        // each: `merged_sheet_parent` merges them by name, so `build_netlist`
        // sees ONE net holding both pins. `summarize_nets` used to group
        // geometrically only and handed the DSL two `VCC` fragments — a rule
        // like `net.name == "VCC" && !has_driver()` then false-fired on the
        // fragment whose driver sat on the other wire.
        let wires = vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(50.0, 0.0), pt(60.0, 0.0)),
        ];
        let labels = vec![
            label(pt(5.0, 0.0), "VCC", LabelType::Net),
            label(pt(55.0, 0.0), "VCC", LabelType::Net),
        ];
        let syms = vec![symbol(vec![
            pin(pt(0.0, 0.0), PinDirection::Output), // driver on wire A
            pin(pt(60.0, 0.0), PinDirection::Input), // sink on wire B
        ])];

        let nets = summarize_nets(&wires, &labels, &[], &syms, &no_harness());
        assert_eq!(nets.len(), 1, "same-name Net labels merge the two wires");
        assert_eq!(nets[0].name, "VCC");
        assert_eq!(
            nets[0].pin_types.len(),
            2,
            "both pins land on the merged net"
        );
        assert!(nets[0].has_driver, "the driver on the far wire counts");
    }

    #[test]
    fn differently_named_labels_do_not_merge() {
        // Negative guard: the merge keys on the label TEXT, so it can never
        // become a blanket join of every labelled wire.
        let wires = vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(50.0, 0.0), pt(60.0, 0.0)),
        ];
        let labels = vec![
            label(pt(5.0, 0.0), "VCC", LabelType::Net),
            label(pt(55.0, 0.0), "VBAT", LabelType::Net),
        ];
        let syms = vec![symbol(vec![
            pin(pt(0.0, 0.0), PinDirection::Output),
            pin(pt(60.0, 0.0), PinDirection::Input),
        ])];

        let nets = summarize_nets(&wires, &labels, &[], &syms, &no_harness());
        assert_eq!(nets.len(), 2, "different names stay two nets");
    }

    #[test]
    fn same_name_hierarchical_labels_do_not_merge() {
        // `Hierarchical` binds to a parent sheet's pins, not to same-name
        // peers, so it is excluded from the name merge — mirroring the
        // `signex-net` side (`build/tests.rs`) on the ERC side.
        let wires = vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(50.0, 0.0), pt(60.0, 0.0)),
        ];
        let labels = vec![
            label(pt(5.0, 0.0), "BUS_A", LabelType::Hierarchical),
            label(pt(55.0, 0.0), "BUS_A", LabelType::Hierarchical),
        ];
        let syms = vec![symbol(vec![
            pin(pt(0.0, 0.0), PinDirection::Output),
            pin(pt(60.0, 0.0), PinDirection::Input),
        ])];

        let nets = summarize_nets(&wires, &labels, &[], &syms, &no_harness());
        assert_eq!(
            nets.len(),
            2,
            "hierarchical labels do not join same-name peers on one sheet"
        );
    }

    #[test]
    fn a_merged_net_takes_the_highest_priority_label_name() {
        // The user-visible consequence of merging, mirroring signex-net's
        // `label_names_the_net_by_priority` on the ERC side: the merge changes
        // the NAME the DSL sees, not just the net count. Two wires joined by a
        // shared Global `SYS` also carry a Net label `VCC` each; the merged net
        // is named `SYS` (Global outranks Net), so a DSL rule keyed on
        // `net.name == "VCC"` stops matching ENTIRELY rather than matching once
        // instead of twice.
        let wires = vec![
            wire(pt(0.0, 0.0), pt(10.0, 0.0)),
            wire(pt(50.0, 0.0), pt(60.0, 0.0)),
        ];
        let labels = vec![
            label(pt(0.0, 0.0), "VCC", LabelType::Net),
            label(pt(10.0, 0.0), "SYS", LabelType::Global),
            label(pt(50.0, 0.0), "VCC", LabelType::Net),
            label(pt(60.0, 0.0), "SYS", LabelType::Global),
        ];
        let syms = vec![symbol(vec![pin(pt(0.0, 0.0), PinDirection::Output)])];

        let nets = summarize_nets(&wires, &labels, &[], &syms, &no_harness());
        assert_eq!(nets.len(), 1, "the shared Global joins both wires");
        assert_eq!(
            nets[0].name, "SYS",
            "Global outranks Net when naming the merged net"
        );
    }

    #[test]
    fn net_names_lists_the_winner_and_every_alias() {
        // `+3V3` (Power) wins, but the Net label alias stays readable so a
        // rule keyed on `I2C_PWR` can still find the net.
        let wires = vec![wire(pt(0.0, 0.0), pt(10.0, 0.0))];
        let labels = vec![
            label(pt(0.0, 0.0), "I2C_PWR", LabelType::Net),
            label(pt(10.0, 0.0), "+3V3", LabelType::Power),
        ];
        let syms = vec![symbol(vec![pin(pt(0.0, 0.0), PinDirection::Output)])];

        let nets = summarize_nets(&wires, &labels, &[], &syms, &no_harness());
        assert_eq!(nets[0].name, "+3V3");
        assert_eq!(nets[0].names, ["+3V3", "I2C_PWR"]);
    }

    #[test]
    fn paper_size_resolves_every_app_sheet_size() {
        let dims = |t: &str| PaperSize::parse(t).dimensions_mm();
        assert_eq!(dims("A4"), (297.0, 210.0));
        assert_eq!(dims("A5"), (210.0, 148.0));
        assert_eq!(dims("Tabloid"), (431.8, 279.4));
        assert_eq!(dims("Legal"), (355.6, 215.9));
        assert_eq!(dims("Bogus"), (297.0, 210.0));
        assert_eq!(dims("A4 portrait"), (210.0, 297.0));
        assert_eq!(dims("Custom 300x200"), (300.0, 200.0));
    }

    #[test]
    fn named_sizes_beyond_a4_use_their_own_extent() {
        assert_eq!(PaperSize::parse("A3").dimensions_mm(), (420.0, 297.0));
        let (w, h) = PaperSize::parse("Letter").dimensions_mm();
        assert!(
            (w - 279.4).abs() < 0.1 && (h - 215.9).abs() < 0.1,
            "{w}x{h}"
        );
        assert_ne!(
            PaperSize::parse("Tabloid").dimensions_mm(),
            PaperSize::A4.dimensions_mm()
        );
    }
}
