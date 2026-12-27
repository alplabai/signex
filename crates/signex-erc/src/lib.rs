//! Electrical Rules Check. Runs on a [`SchematicSheet`] and returns a
//! list of [`Violation`]s. Internally the sheet is projected into an
//! [`ErcContext`] first, so rule logic stays independent from renderer internals.
//!
//! # Architecture
//!
//! ```text
//! SchematicSheet
//!        ↓  (projection)
//!    ErcContext
//!        ↓  (engine::run_all)
//!  Vec<Diagnostic>
//!        ↓  (From<Diagnostic>)
//!  Vec<Violation>   ← public API
//! ```
//!
//! The projection reads `signex_types::SchematicSheet` directly and derives
//! connectivity through `signex_net::SheetConnectivity`.

use serde::{Deserialize, Serialize};
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind};

pub mod check;
pub mod context;
pub mod diagnostic;
#[cfg(test)]
mod directive_tests;
pub mod engine;
#[cfg(test)]
#[cfg(test)]
mod fixtures;
mod group;
mod harness_snapshot;
mod hierarchy;
mod images;
pub mod layout;
#[cfg(test)]
mod layout_fixtures;
pub mod live;
pub mod missing_images;
mod net_finding;
mod net_policy;
mod overrides;
pub mod pin_matrix;
#[cfg(test)]
mod policy_fixtures;
mod project_class_conflicts;
mod project_global_harness_ports;
#[cfg(test)]
mod project_global_harness_ports_tests;
#[cfg(test)]
mod project_harness_fixtures;
mod project_local_labels;
mod project_names;
pub mod project_rules;
pub mod project_run;
mod project_units;
pub mod report_facts;
pub mod rule;
pub mod rule_source;
#[cfg(test)]
mod rule_source_tests;
mod rules;
mod timing;
#[cfg(test)]
mod timing_tests;
pub mod waivers;

pub use context::ErcContext;
pub use diagnostic::{Diagnostic, LocationSpace};
pub use group::RuleGroup;
pub use hierarchy::HierarchyMemo;
pub use images::ErcImage;
pub use layout::{BorderObject, LayoutText, SheetLayout};
pub use net_finding::{NetFinding, NetFindingPin};
pub use net_policy::project_net_policies;
pub use overrides::apply_overrides;
pub use pin_matrix::{ErcConfig, PinAxis, PinMatrix};
pub use project_class_conflicts::{ProjectClassFindings, project_net_class_conflicts_named};
pub use project_global_harness_ports::project_global_harness_ports;
pub use project_local_labels::project_local_labels_off_global_nets;
pub use project_names::{
    ProjectNetNames, project_net_multiple_names, project_net_multiple_names_named,
};
pub use project_run::{ProjectErcInput, ProjectErcReport, run_project};
pub use project_units::project_units_not_placed;
pub use rule::{AnalysisScope, Applicability, RuleDefinition, RuleId, RuleTarget};
pub use rules::{PortOnPin, power_ports_on_pins};
pub use timing::{ErcTiming, ErcTimingDiagram, ErcTimingLane};

/// What kind of violation this is. Stable identifier that maps to a severity
/// in the user's configuration. Ordered by the Altium ERC matrix conventions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RuleKind {
    /// A pin has no connected wire, no NC, and no matching pin on another part.
    UnusedPin,
    /// Two symbols share the same non-blank reference designator.
    DuplicateRefDesignator,
    /// A hierarchical port / label has no connected wire or bus segment.
    HierPortDisconnected,
    /// A wire endpoint dangles — no matching pin, junction, label, or port.
    DanglingWire,
    /// A net name appears on incompatible label types (e.g. a local label and
    /// a global label both carrying different nets).
    NetLabelConflict,
    /// A label sits in free space — neither on a wire endpoint nor a pin.
    OrphanLabel,
    /// A bus segment connects two buses whose bit-widths differ.
    BusBitWidthMismatch,
    /// A sheet symbol's port pin doesn't match a label/port on the child sheet.
    BadHierSheetPin,
    /// A net containing a power pin lacks a power flag (PWR_FLAG).
    MissingPowerFlag,
    /// Two power ports with incompatible nets are shorted together.
    PowerPortShort,
    /// A symbol sits outside the active sheet's page boundary.
    SymbolOutsideSheet,
    /// A label sits where two or more wires cross with no junction. The
    /// netlist anchors it to exactly one of them by a deterministic tiebreak
    /// (issue #402) — a defensible runtime answer, but not one the user can
    /// predict from the geometry, so it is surfaced rather than assumed.
    AmbiguousLabelAnchor,
    /// Two pins whose electrical types the pin connection matrix forbids
    /// (two outputs, an output on a power rail, a driven no-connect, ...) share
    /// a net. Severity per pair comes from the matrix, not from this rule.
    PinTypeConflict,
    /// Pins of two different symbols sit on the same point with no wire,
    /// junction, label or no-connect there. Pin-to-pin contact is not a
    /// connection (ADR-0002 D5.1), so the netlist keeps them apart; this rule
    /// tells the user to add the wire.
    PinsTouchNotConnected,
    /// A wire fed through a bus entry carries no member label, so it joins no
    /// member net of the bus.
    BusEntryUnlabeled,
    /// The member label on a bus entry wire is not one of the signals the bus
    /// carries (a typo such as `D33` on `D[0..7]`).
    BusMemberNotInBus,
    /// A bus has no valid bus-name label, or a label on it is a malformed bus
    /// name.
    BusUnnamed,
    /// Two names on one bus run carry different signals (`D[0..7]` and
    /// `D[8..15]`), so the run has no single member set.
    BusNameConflict,
    /// A label that reads as a bus name (`D[0..7]`) sits on a wire, not a bus,
    /// so it names an ordinary net.
    BusLabelOnWire,
    /// One net carries two or more different names (labels, power ports). The
    /// netlist shows the winner of the naming rule in `docs/NET_NAMING.md`;
    /// the rest stay aliases. Nets `NetLabelConflict` reports are left to it.
    NetMultipleNames,
    /// A local net label shares its name with a local net label on another
    /// sheet and no Port or power name joins them. Net labels never cross
    /// sheets (ADR-0002 D8), so these are separate nets.
    LocalLabelNameOnOtherSheets,
    /// A local net label whose name is a power port, power label or Port on
    /// another sheet, while its own sheet has none of them: by the stitched
    /// project netlist it is not on that net (#4051). Project-wide only.
    LocalLabelMissesGlobalNet,
    /// A part placed on the board has no footprint assigned.
    PartWithoutFootprint,
    /// A part has an empty value.
    PartWithoutValue,
    /// A part carries no manufacturer part number field.
    PartWithoutMpn,
    /// A non-power part whose library body is not on the sheet: its pins are
    /// not known, so they get no pin checks and join no net.
    PartWithoutLibraryBody,
    /// A part's designator is empty or still unannotated (`R?`).
    UnannotatedDesignator,
    /// A net connects exactly one pin and goes nowhere else.
    SinglePinNet,
    /// A net with input pins has no pin that can drive it.
    NetWithNoDriver,
    /// A power input pin sits on a net with no power source: no power output
    /// pin, power port or power flag.
    PowerInputNotDriven,
    /// A multi-unit part has units that are placed on no sheet.
    UnitsNotPlaced,
    /// A pin or wire endpoint is off the 1.27 mm (50 mil) connection grid.
    OffGrid,
    /// A net carries labels and wires but no pin.
    LabelsOnlyNet,
    /// A sheet symbol's pin joins nothing: no wire, label, junction,
    /// No-Connect, power-port tip, bus end or other sheet symbol's pin is on
    /// it (the contacts the netlist applies), so the child's port of that
    /// name floats.
    SheetPinUnconnected,
    /// Two or more sheet pins set to `output` drive one net.
    SheetPinDirectionConflict,
    /// A `Repeat(<net>)` entry on a repeated sheet symbol meets no bus, or a
    /// bus with fewer members than the symbol has channels (#1279).
    RepeatEntryNeedsBus,
    /// A harness connector entry its type's definition does not list, or an
    /// entry the far side of the harness carries and this side lacks, so one
    /// signal would not connect (#1280).
    HarnessEntryMismatch,
    /// Connectors or sheet entries of two harness types share one harness
    /// (#1280).
    HarnessTypeConflict,
    /// A Global harness port with no connector and no typed sheet entry on
    /// its harness: it joins nothing (#4374).
    HarnessPortUnjoined,
    /// A Global harness port joined by name with other Global harness ports
    /// of the project, across sheets, placements or bundles of one sheet;
    /// listed for one release
    /// since such ports did not join before (#4374).
    HarnessPortJoined,
    /// Two directives (Net Parameters, Net Blanket) give one net different
    /// net classes; the net takes the class of the higher-ranked one (#2656).
    NetClassConflict,
    /// One half of a differential pair (`USB_D_P`, or a net a pair
    /// directive marks) whose partner net is not on the sheet (#2951).
    DiffPairPartnerMissing,
    /// An image on the sheet names a file that is gone, refused or holds
    /// other content than the image placed (#1116).
    ImageFileMissing,
    /// A named lane of a timing diagram stands for no net: none matches,
    /// or several match ignoring case and none is bound (#3522).
    TimingLaneUnmatched,
    /// A timing lane's binding was made when the lane had another name; it
    /// is kept, not moved (#3522).
    TimingLaneBindingStale,
    /// Two symbol bodies overlap as drawn (#3665).
    PartOverlap,
    /// A label's or a part field's text overlaps a symbol body or another
    /// label's or part field's text, as drawn (#3665).
    TextOverlap,
    /// A symbol body, a wire or a label lies outside the frame's inner
    /// border, even partly (#3665).
    ObjectOutsideBorder,
    /// A symbol body, a wire, a label or a part field's text overlaps the
    /// title block (#3665).
    TitleBlockCollision,
    /// A label whose text is empty or only whitespace (#3665).
    UnnamedLabel,
    /// A net whose policy is Direct is drawn on one sheet as more than one
    /// wire tree, joined only by name (#3666).
    NetPolicyDirect,
    /// A pin of a net whose policy is Label has no label of the net on its
    /// own wire tree (#3666).
    NetPolicyLabel,
    /// A pin of a net whose policy is Power is reached by a wire or a label,
    /// not by a power port on its own wire tree (#3666).
    NetPolicyPower,
    /// A net whose policy is Port reaches a sheet by a global name, not
    /// through a sheet port (#3666).
    NetPolicyPort,
    /// Two part bodies closer than the sheet rule's least spacing (#3666).
    SheetMinSpacing,
    /// A symbol body in a keepout of the sheet rule (#3666).
    SheetKeepout,
}

impl RuleKind {
    /// Human-readable rule name for the Messages panel and preferences UI.
    pub fn label(self) -> &'static str {
        match self {
            RuleKind::UnusedPin => "Unused pin",
            RuleKind::DuplicateRefDesignator => "Duplicate reference designator",
            RuleKind::HierPortDisconnected => "Hierarchical port disconnected",
            RuleKind::DanglingWire => "Dangling wire endpoint",
            RuleKind::NetLabelConflict => "Net label conflict",
            RuleKind::OrphanLabel => "Orphan label",
            RuleKind::BusBitWidthMismatch => "Bus bit-width mismatch",
            RuleKind::BadHierSheetPin => "Bad hierarchical sheet pin",
            RuleKind::MissingPowerFlag => "Missing power flag",
            RuleKind::PowerPortShort => "Power port short",
            RuleKind::SymbolOutsideSheet => "Symbol outside sheet boundary",
            RuleKind::AmbiguousLabelAnchor => "Ambiguous label anchor",
            RuleKind::PinTypeConflict => "Pin type conflict",
            RuleKind::PinsTouchNotConnected => "Pins touch but are not connected",
            RuleKind::BusEntryUnlabeled => "Bus entry without a member label",
            RuleKind::BusMemberNotInBus => "Label is not a member of its bus",
            RuleKind::BusUnnamed => "Bus name missing or invalid",
            RuleKind::BusNameConflict => "Bus names disagree",
            RuleKind::BusLabelOnWire => "Bus label on a wire",
            RuleKind::NetMultipleNames => "Net has multiple names",
            RuleKind::LocalLabelNameOnOtherSheets => "Local label name on other sheets",
            RuleKind::LocalLabelMissesGlobalNet => "Local label misses its global net",
            RuleKind::PartWithoutFootprint => "Part without footprint",
            RuleKind::PartWithoutValue => "Part without value",
            RuleKind::PartWithoutMpn => "Part without MPN",
            RuleKind::PartWithoutLibraryBody => "Part without library body",
            RuleKind::UnannotatedDesignator => "Unannotated designator",
            RuleKind::SinglePinNet => "Single-pin net",
            RuleKind::NetWithNoDriver => "Net with no driver",
            RuleKind::PowerInputNotDriven => "Power input not driven",
            RuleKind::UnitsNotPlaced => "Part units not placed",
            RuleKind::OffGrid => "Off-grid pin or wire",
            RuleKind::LabelsOnlyNet => "Net carries only labels",
            RuleKind::SheetPinUnconnected => "Sheet pin not connected",
            RuleKind::SheetPinDirectionConflict => "Sheet pin direction conflict",
            RuleKind::RepeatEntryNeedsBus => "Repeat entry needs a bus",
            RuleKind::HarnessEntryMismatch => "Harness entry mismatch",
            RuleKind::HarnessTypeConflict => "Harness type conflict",
            RuleKind::HarnessPortUnjoined => "Harness port joins nothing",
            RuleKind::HarnessPortJoined => "Harness port joined by name",
            RuleKind::NetClassConflict => "Net class conflict",
            RuleKind::DiffPairPartnerMissing => "Differential pair partner missing",
            RuleKind::ImageFileMissing => "Image file missing",
            RuleKind::TimingLaneUnmatched => "Timing lane matches no net",
            RuleKind::TimingLaneBindingStale => "Timing lane binding is stale",
            RuleKind::PartOverlap => "Parts overlap",
            RuleKind::TextOverlap => "Text overlaps",
            RuleKind::ObjectOutsideBorder => "Object outside the sheet border",
            RuleKind::TitleBlockCollision => "Object over the title block",
            RuleKind::UnnamedLabel => "Label without a name",
            RuleKind::NetPolicyDirect => "Net not drawn as one wire tree",
            RuleKind::NetPolicyLabel => "Pin without its net label",
            RuleKind::NetPolicyPower => "Pin not on a power port",
            RuleKind::NetPolicyPort => "Net crosses sheets without a sheet port",
            RuleKind::SheetMinSpacing => "Parts closer than the sheet spacing",
            RuleKind::SheetKeepout => "Part in a sheet keepout",
        }
    }

    /// `true` for a rule whose findings carry their own per-finding severity
    /// from another table (the pin connection matrix), so its row can only be
    /// switched on or off: a row-level severity would flatten every cell's
    /// verdict. [`apply_overrides`] honours only `Off` for such a rule.
    pub fn is_on_off_only(self) -> bool {
        matches!(self, RuleKind::PinTypeConflict)
    }

    /// The override to store when the user picks `chosen` on this rule's row:
    /// verbatim, except an [`RuleKind::is_on_off_only`] rule keeps only the
    /// on/off choice (any "on" level becomes the rule's default severity).
    pub fn normalize_override(self, chosen: Severity) -> Severity {
        if self.is_on_off_only() && chosen != Severity::Off {
            self.default_severity()
        } else {
            chosen
        }
    }

    /// Every built-in rule, in the order the ERC dialog lists them.
    pub const ALL: [RuleKind; 56] = [
        RuleKind::UnusedPin,
        RuleKind::DuplicateRefDesignator,
        RuleKind::HierPortDisconnected,
        RuleKind::DanglingWire,
        RuleKind::NetLabelConflict,
        RuleKind::OrphanLabel,
        RuleKind::BusBitWidthMismatch,
        RuleKind::BadHierSheetPin,
        RuleKind::MissingPowerFlag,
        RuleKind::PowerPortShort,
        RuleKind::SymbolOutsideSheet,
        RuleKind::AmbiguousLabelAnchor,
        RuleKind::PinTypeConflict,
        RuleKind::PinsTouchNotConnected,
        RuleKind::BusEntryUnlabeled,
        RuleKind::BusMemberNotInBus,
        RuleKind::BusUnnamed,
        RuleKind::BusNameConflict,
        RuleKind::BusLabelOnWire,
        RuleKind::NetMultipleNames,
        RuleKind::LocalLabelNameOnOtherSheets,
        RuleKind::LocalLabelMissesGlobalNet,
        RuleKind::PartWithoutFootprint,
        RuleKind::PartWithoutValue,
        RuleKind::PartWithoutMpn,
        RuleKind::PartWithoutLibraryBody,
        RuleKind::UnannotatedDesignator,
        RuleKind::SinglePinNet,
        RuleKind::NetWithNoDriver,
        RuleKind::PowerInputNotDriven,
        RuleKind::UnitsNotPlaced,
        RuleKind::OffGrid,
        RuleKind::LabelsOnlyNet,
        RuleKind::SheetPinUnconnected,
        RuleKind::SheetPinDirectionConflict,
        RuleKind::RepeatEntryNeedsBus,
        RuleKind::HarnessEntryMismatch,
        RuleKind::HarnessTypeConflict,
        RuleKind::HarnessPortUnjoined,
        RuleKind::HarnessPortJoined,
        RuleKind::NetClassConflict,
        RuleKind::DiffPairPartnerMissing,
        RuleKind::ImageFileMissing,
        RuleKind::TimingLaneUnmatched,
        RuleKind::TimingLaneBindingStale,
        RuleKind::PartOverlap,
        RuleKind::TextOverlap,
        RuleKind::ObjectOutsideBorder,
        RuleKind::TitleBlockCollision,
        RuleKind::UnnamedLabel,
        RuleKind::NetPolicyDirect,
        RuleKind::NetPolicyLabel,
        RuleKind::NetPolicyPower,
        RuleKind::NetPolicyPort,
        RuleKind::SheetMinSpacing,
        RuleKind::SheetKeepout,
    ];

    /// The one source of truth for a rule's severity: [`Diagnostic::new`]
    /// stamps it on every diagnostic and the ERC dialog highlights it.
    /// `BadHierSheetPin` is the sole rule that grades individual findings
    /// below this level. Users override per rule via
    /// the app's machine rule set (`MachineRules::severity`); see
    /// [`apply_overrides`]. The
    /// completeness rules (#1286) default low so existing projects are not
    /// flooded: see `docs/ERC_RULES.md`, "Completeness rules".
    pub fn default_severity(self) -> Severity {
        match self {
            RuleKind::DuplicateRefDesignator
            | RuleKind::PartWithoutLibraryBody
            | RuleKind::RepeatEntryNeedsBus
            | RuleKind::BusBitWidthMismatch
            | RuleKind::BadHierSheetPin
            | RuleKind::PowerPortShort
            | RuleKind::PinTypeConflict => Severity::Error,
            RuleKind::UnusedPin
            | RuleKind::HierPortDisconnected
            | RuleKind::DanglingWire
            | RuleKind::NetLabelConflict
            | RuleKind::OrphanLabel
            | RuleKind::AmbiguousLabelAnchor
            | RuleKind::PinsTouchNotConnected
            | RuleKind::BusEntryUnlabeled
            | RuleKind::BusMemberNotInBus
            | RuleKind::BusUnnamed
            | RuleKind::BusNameConflict
            | RuleKind::BusLabelOnWire
            | RuleKind::LocalLabelNameOnOtherSheets
            | RuleKind::LocalLabelMissesGlobalNet
            | RuleKind::UnannotatedDesignator
            | RuleKind::SinglePinNet
            | RuleKind::NetWithNoDriver
            | RuleKind::PowerInputNotDriven
            | RuleKind::UnitsNotPlaced
            | RuleKind::LabelsOnlyNet
            | RuleKind::SheetPinUnconnected
            | RuleKind::SheetPinDirectionConflict
            | RuleKind::HarnessEntryMismatch
            | RuleKind::HarnessTypeConflict
            | RuleKind::HarnessPortUnjoined
            | RuleKind::NetClassConflict
            | RuleKind::DiffPairPartnerMissing
            | RuleKind::ImageFileMissing
            // The layout rules (#3665) warn, so no existing project starts
            // failing a CI gate on `--fail-on error`.
            | RuleKind::PartOverlap
            | RuleKind::TextOverlap
            | RuleKind::ObjectOutsideBorder
            | RuleKind::TitleBlockCollision
            | RuleKind::UnnamedLabel
            // The layout policy rules (#3666) warn too, and check nothing
            // until the project sets a policy or a sheet rule.
            | RuleKind::NetPolicyDirect
            | RuleKind::NetPolicyLabel
            | RuleKind::NetPolicyPower
            | RuleKind::NetPolicyPort
            | RuleKind::SheetMinSpacing
            | RuleKind::SheetKeepout => Severity::Warning,
            RuleKind::NetMultipleNames | RuleKind::HarnessPortJoined => Severity::Info,
            RuleKind::TimingLaneUnmatched | RuleKind::TimingLaneBindingStale => Severity::Info,
            RuleKind::MissingPowerFlag | RuleKind::SymbolOutsideSheet => Severity::Info,
            RuleKind::PartWithoutFootprint | RuleKind::PartWithoutValue | RuleKind::OffGrid => {
                Severity::Info
            }
            RuleKind::PartWithoutMpn => Severity::Off,
        }
    }
}

/// Severity level — maps to colours and sort order in the Messages panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Severity {
    Error,
    Warning,
    Info,
    /// Rule is disabled — emit nothing.
    Off,
}

/// A concrete violation emitted by a rule run. `location` is in world-space
/// mm; the app uses it to centre the canvas when the user clicks the message.
#[derive(Debug, Clone)]
pub struct Violation {
    /// Which rule fired. Authoritative for identity: built-ins are
    /// `builtin::<slug>`, DSL rules `user::<name>`.
    pub rule_id: RuleId,
    /// Built-in kind this violation is filed under. For a DSL violation it is
    /// only the compiler's placeholder (see `fallback_kind` in
    /// `signex-erc-dsl`) — nothing may read it to decide labels, overrides or
    /// quick fixes; use [`Violation::builtin_kind`] instead.
    pub rule: RuleKind,
    pub severity: Severity,
    pub message: String,
    pub location: Point,
    /// Coordinate space of `location`. Only [`LocationSpace::ThisSheet`] may
    /// be drawn or panned to on the sheet the violation is filed under.
    pub location_space: LocationSpace,
    /// For [`LocationSpace::ChildSheet`]: the `ChildSheet.filename` of the
    /// sheet that owns `location`.
    pub child_sheet: Option<String>,
    /// For [`LocationSpace::ChildSheet`]: the resolved identity of the sheet
    /// that owns `location`, when the finding carries one. Stable across the
    /// ancestors that all report the same finding.
    pub owner_sheet: Option<signex_net::SheetKey>,
    /// The primary object the violation refers to.
    pub primary: Option<SelectedItem>,
    /// Optional peer — the "other" object in two-object rules.
    pub peer: Option<SelectedItem>,
    /// For a net-level finding: the net it is about. Such a finding is
    /// waived per net, never by a No-ERC directive on one of its pins.
    pub net: Option<NetFinding>,
    /// Number of the pin a pin-anchored finding sits on (see
    /// [`Diagnostic::anchor_pin`]).
    pub anchor_pin: Option<String>,
    /// Which of a rule's distinct findings on the same objects this is (see
    /// [`Diagnostic::tag`]).
    pub tag: Option<String>,
    /// The key a per-finding waiver matches (#1285). Filled by the caller
    /// that knows the sheet the finding is filed under
    /// ([`waivers::violation::stamp_keys`]); `None` until then, or when the
    /// finding names no object on that sheet.
    pub waiver_key: Option<waivers::violation::WaiverKey>,
}

impl Violation {
    /// A violation with no `primary` / `peer` object attached. For a `user::`
    /// rule `rule` is only a placeholder; `rule_id` carries identity.
    pub fn new(
        rule_id: RuleId,
        rule: RuleKind,
        severity: Severity,
        message: impl Into<String>,
        location: Point,
    ) -> Self {
        Self {
            rule_id,
            rule,
            severity,
            message: message.into(),
            location,
            location_space: LocationSpace::ThisSheet,
            child_sheet: None,
            owner_sheet: None,
            primary: None,
            peer: None,
            net: None,
            anchor_pin: None,
            tag: None,
            waiver_key: None,
        }
    }

    /// Re-file this violation under the child sheet that owns its location:
    /// the point is now in that sheet's own coordinates.
    pub fn into_child_sheet_space(mut self) -> Self {
        self.location_space = LocationSpace::ThisSheet;
        self.child_sheet = None;
        self.owner_sheet = None;
        self
    }

    /// The built-in rule that produced this violation, or `None` for a DSL
    /// (`user::`) rule.
    pub fn builtin_kind(&self) -> Option<RuleKind> {
        self.rule_id.builtin_kind()
    }

    /// Name for the Messages panel: the built-in's label, or a DSL rule's own
    /// id.
    pub fn display_name(&self) -> String {
        match self.builtin_kind() {
            Some(kind) => kind.label().to_string(),
            None => self.rule_id.to_string(),
        }
    }
}

/// Run every enabled rule against the snapshot with the baseline pin
/// connection matrix. Returns a flat list of violations in rule order.
pub fn run(snapshot: &SchematicSheet) -> Vec<Violation> {
    run_with_config(snapshot, &ErcConfig::default())
}

/// [`run`] with an explicit [`ErcConfig`] (the user's pin-matrix overrides).
pub fn run_with_config(snapshot: &SchematicSheet, config: &ErcConfig) -> Vec<Violation> {
    let ctx = ErcContext::from_snapshot(snapshot);
    into_violations(engine::run_all_with_config(&ctx, config))
}

/// Run built-in ERC rules plus caller-provided DSL evaluator functions.
pub fn run_with_dsl(snapshot: &SchematicSheet, dsl_rules: &[engine::EvalFn]) -> Vec<Violation> {
    let ctx = ErcContext::from_snapshot(snapshot);
    into_violations(engine::run_all_with_dsl(&ctx, dsl_rules))
}

/// The per-parent `ChildSheet.filename -> SheetKey` submaps, outer-keyed by
/// the parent's `SheetKey`: the shape of `signex_net::ProjectGraph::resolved`.
pub type SheetResolutions = std::collections::HashMap<
    signex_net::SheetKey,
    std::collections::HashMap<String, signex_net::SheetKey>,
>;

/// Run ERC for a schematic in the context of a whole project. Cross-sheet
/// rules consult `resolutions` ([`SheetResolutions`]), resolved through the
/// shared `sheets` table, recursively, so grandchildren are seen too.
/// `own_key` is `snapshot`'s key; pass `None` (or empty `resolutions`) for
/// top-only runs.
///
/// Per-parent submaps, not one project-wide filename map, are what stop two
/// parents in different directories that reference a child by the same
/// filename string from resolving to the wrong file (#466), and keep this in
/// step with `signex_net::build_project_netlist`.
pub fn run_with_project(
    snapshot: &SchematicSheet,
    own_key: Option<&signex_net::SheetKey>,
    resolutions: &SheetResolutions,
    sheets: &std::collections::HashMap<signex_net::SheetKey, SchematicSheet>,
) -> Vec<Violation> {
    let ctx = ErcContext::from_snapshot_with_children(snapshot, own_key, resolutions, sheets);
    into_violations(engine::run_all(&ctx))
}

/// Project-scoped ERC for one sheet, sharing child contexts with every other
/// sheet run through the same `memo` so each sheet is projected once per ERC
/// run however many parents reach it (#998). Built-in rules plus `dsl_rules`
/// (pass `&[]` for none). `memo` must only ever be used with one
/// `resolutions` / `sheets` pair.
pub fn run_with_project_memoised(
    snapshot: &SchematicSheet,
    own_key: Option<&signex_net::SheetKey>,
    resolutions: &SheetResolutions,
    sheets: &std::collections::HashMap<signex_net::SheetKey, SchematicSheet>,
    dsl_rules: &[engine::EvalFn],
    config: &ErcConfig,
    memo: &mut HierarchyMemo,
) -> Vec<Violation> {
    let ctx = memo.context_for(snapshot, own_key, resolutions, sheets);
    into_violations(engine::run_all_with_dsl_and_config(&ctx, dsl_rules, config))
}

fn into_violations(diagnostics: Vec<Diagnostic>) -> Vec<Violation> {
    diagnostics.into_iter().map(Violation::from).collect()
}

/// Helper for rules to build a [`SelectedItem`] when they only have a uuid.
pub(crate) fn sel(uuid: uuid::Uuid, kind: SelectedKind) -> SelectedItem {
    SelectedItem::new(uuid, kind)
}
