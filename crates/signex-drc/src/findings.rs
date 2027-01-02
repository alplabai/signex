//! DRC findings in the shared check shape (`signex_types::check`, #2199,
//! decisions 6817821301 and 6818011610): the rule id (`builtin::<kind>` or a
//! written rule's `user::<name>`), its severity from the resolved rule
//! model, DRC's own facts in `evidence`, and a key that names the same
//! finding in every run. See `docs/CLI.md`, "Checks on demand".

use std::collections::BTreeMap;

use pcb_geom::{FailedFill, GeomError, ItemRef, NM_PER_MM, PointNm, Rejected, copper_layers};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use signex_i18n_ids::{MessageId, MessageRenderer, Translatable, ids};
use signex_types::check::{CheckReport, CoverageGap, Finding, UNCLASSIFIED_GAP, WaivedFinding};
use signex_types::format::pcb_layer_token;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::PcbLayer;
use signex_types::pcb_origin::BoardOrigin;

use crate::drawings::skipped_drawing_warning;
use crate::notes;
use crate::waiver::{WaiverState, hash_identity, short_hex, waiver_json, waiver_key, waiver_state};
use crate::{
    DrcReport, DrcRules, SkippedKeepout, StaleStockLand, UnbuildablePad, Violation, ViolationKind,
};

/// The id a report names its check by.
pub const DRC_CHECK: &str = "drc";

/// `report`, a run over `pcb`, the board file `board`, as a check report.
/// `net_names` names the board's nets by number. The warnings are
/// `warnings`, then what the rule text and the setup said, then one per item
/// the run could not check (keepouts, then items), the run's own rendered
/// by `i18n` (#3675); a remark is not a warning, and the cautions are also
/// in `cautions` ([`NoteLevel`], #3919). Each warning that is not a caution
/// is also a typed gap (`gaps`, #4141). `rule_set` gets the clearance the
/// run used.
/// The board's own waivers (`options.drc_waivers`, #2307) move a waived
/// finding to `waived`; a lapsed one stays a finding and its waiver goes to
/// `lapsed`. A finding of a rule switched off is not listed, and its waiver
/// is neither.
pub fn check_report<R: MessageRenderer + ?Sized>(
    report: &DrcReport,
    pcb: &PcbBoard,
    net_names: &BTreeMap<u32, String>,
    board: &str,
    warnings: Vec<String>,
    rule_set: Map<String, Value>,
    i18n: &R,
) -> CheckReport {
    let waivers = &pcb.options.drc_waivers;
    let mut findings = Vec::new();
    let mut waived = Vec::new();
    let mut lapsed: Vec<Value> = Vec::new();
    for v in &report.violations {
        let Some(finding) = finding(report, v, pcb, net_names, board) else {
            continue;
        };
        match waiver_state(waivers, v, pcb) {
            WaiverState::Waived(w) => waived.push(WaivedFinding {
                finding,
                waiver: waiver_json(w),
            }),
            WaiverState::Lapsed(w) => {
                let json = waiver_json(w);
                if !lapsed.contains(&json) {
                    lapsed.push(json);
                }
                findings.push(finding);
            }
            WaiverState::Open => findings.push(finding),
        }
    }
    // Remarks are info, not warnings; cautions are warnings Validate lists
    // without failing (#3919).
    let said = run_notes_by_level(report);
    let rendered = |wanted: fn(NoteLevel) -> bool| -> Vec<String> {
        (said.iter())
            .filter(|(level, _)| wanted(*level))
            .map(|(_, note)| note.render(i18n))
            .collect()
    };
    let cautions = rendered(|level| level == NoteLevel::Caution);
    let unclassified = (warnings.iter()).map(|warning| CoverageGap {
        code: UNCLASSIFIED_GAP.to_string(),
        message: warning.clone(),
    });
    let gaps = unclassified
        .chain(
            (said.iter())
                .filter(|(level, _)| *level == NoteLevel::Incomplete)
                .map(|(_, note)| coverage_gap(note, i18n)),
        )
        .collect();
    let warnings = warnings
        .into_iter()
        .chain(rendered(|level| level != NoteLevel::Remark))
        .collect();
    let mut rule_set = rule_set;
    rule_set.insert("clearance_nm".into(), json!(report.rules.clearance));
    rule_set.insert("from_default".into(), json!(report.rules.from_default));
    CheckReport::new(DRC_CHECK, findings, waived, lapsed, warnings)
        .with_cautions(cautions)
        .with_gaps(gaps)
        .with_rule_set(Value::Object(rule_set))
}

/// `note`, one the run could not check, as a gap: coded by its catalog id.
fn coverage_gap<R: MessageRenderer + ?Sized>(note: &Translatable, i18n: &R) -> CoverageGap {
    let code = note.id().map_or(UNCLASSIFIED_GAP, MessageId::as_str);
    CoverageGap {
        code: code.to_string(),
        message: note.render(i18n),
    }
}

/// What `report`'s run says beside its findings, in Run DRC's order:
/// [`rule_notes`], then each keepout and each item it could not check,
/// then each footprint copper drawing left out (#2912), then the
/// board-edge check when it was skipped (#3764), then each pour whose fill
/// could not be computed (#4013), then each pad whose shape cannot be built
/// (#4288), then each unknown layer name with its items (#4341), then each
/// length-group member whose via barrels could not be measured (#4381
/// review), then each footprint that still has a mirrored stock land
/// (#4244). The remarks included:
/// `signex-batch`'s Validate says the same notes (#3675).
pub fn run_notes(report: &DrcReport) -> Vec<Translatable> {
    (run_notes_by_level(report).into_iter())
        .map(|(_, note)| note)
        .collect()
}

/// [`run_notes`], each with its [`NoteLevel`]: what the run could not
/// check is incomplete; a mirrored stock land is a caution.
pub fn run_notes_by_level(report: &DrcReport) -> Vec<(NoteLevel, Translatable)> {
    let incomplete = |note| (NoteLevel::Incomplete, note);
    let mut out = rule_notes(&report.rules);
    out.extend(
        (report.skipped_keepouts.iter())
            .map(skipped_keepout_warning)
            .map(incomplete),
    );
    out.extend(report.skipped.iter().map(skipped_warning).map(incomplete));
    out.extend(
        (report.skipped_drawings.iter())
            .map(skipped_drawing_warning)
            .map(incomplete),
    );
    out.extend(
        (report.edge_unchecked.as_ref())
            .map(edge_skipped_warning)
            .map(incomplete),
    );
    out.extend(
        (report.failed_fills.iter())
            .map(failed_fill_warning)
            .map(incomplete),
    );
    out.extend(
        (report.unbuildable_pads.iter())
            .map(unbuildable_pad_warning)
            .map(incomplete),
    );
    out.extend(
        (report.unbuildable_openings.iter())
            .map(unbuildable_opening_warning)
            .map(incomplete),
    );
    out.extend(
        crate::unknown_layer_notes(&report.unknown_layers)
            .into_iter()
            .map(incomplete),
    );
    out.extend(
        (report.unmeasured_lengths.iter())
            .map(crate::unmeasured_member_warning)
            .map(incomplete),
    );
    out.extend(pending_strings_warning(report).into_iter().map(incomplete));
    out.extend(
        (report.mask_strings.iter())
            .map(crate::mask_string_warning)
            .map(incomplete),
    );
    out.extend(
        (report.stale_stock_lands.iter())
            .map(stale_stock_land_caution)
            .map(|note| (NoteLevel::Caution, note)),
    );
    out.extend(
        (report.source_fills.iter())
            .map(source_fill_caution)
            .map(|note| (NoteLevel::Caution, note)),
    );
    out
}

/// The note on TrueType strings whose glyphs were not worked out (#4383);
/// shared with Run DRC's Messages.
pub fn pending_strings_warning(report: &DrcReport) -> Option<Translatable> {
    let count = report.pending_strings;
    (count > 0).then(|| notes::strings_not_checked(count))
}

/// Whether `report`'s run checked everything it says: no
/// [`NoteLevel::Incomplete`] note in [`run_notes_by_level`] (a rule gap, a
/// clearance taken from the default, a keepout, item or drawing skipped,
/// the board edge, a fill, a pad or a length member's via barrels not
/// checked). The answer `check_drc`'s `incomplete` gives (#4313 review);
/// `fix_drc`'s `complete` reads it too.
pub fn run_is_complete(report: &DrcReport) -> bool {
    !(run_notes_by_level(report).iter()).any(|(level, _)| *level == NoteLevel::Incomplete)
}

/// A footprint that still has a stock land drawn mirrored before 0.0.2
/// (#4244); shared with Run DRC's Messages.
pub fn stale_stock_land_caution(stale: &StaleStockLand) -> Translatable {
    notes::stale_stock_land(&stale.designator, stale.land)
}

/// A pour that still holds the fill its source file stored (#4540); shared
/// with Run DRC's Messages.
pub fn source_fill_caution(pour: &uuid::Uuid) -> Translatable {
    notes::source_fill(&pour.to_string())
}

/// A pad whose shape cannot be built (#4288); shared with Run DRC's
/// Messages.
pub fn unbuildable_pad_warning(pad: &UnbuildablePad) -> Translatable {
    notes::pad_not_checked(crate::unbuildable_pad_item(pad, None))
}

/// A mask or paste opening that cannot be built (#4335); shared with Run
/// DRC's Messages.
pub fn unbuildable_opening_warning(opening: &crate::UnbuildableOpening) -> Translatable {
    notes::opening_not_built(crate::unbuildable_opening_item(opening, None))
}

/// A pour whose fill could not be computed (#4013); shared with Run DRC's
/// Messages.
pub fn failed_fill_warning(failed: &FailedFill) -> Translatable {
    notes::pour_not_filled(&failed.zone.to_string(), failed.why.as_str())
}

/// The board-edge check skipped for an outline point that did not convert
/// (#3764); shared with Run DRC's Messages.
pub fn edge_skipped_warning(error: &GeomError) -> Translatable {
    notes::edge_not_checked(&error.to_string())
}

/// `v` as a finding; `None` when its rule is switched off.
fn finding(
    report: &DrcReport,
    v: &Violation,
    pcb: &PcbBoard,
    net_names: &BTreeMap<u32, String>,
    board: &str,
) -> Option<Finding> {
    let severity = report.severity_of(v)?;
    let (a, b) = (net_name(net_names, v.nets.0), net_name(net_names, v.nets.1));
    let message = worded(Some(pcb), v, net_names, "");
    let mut evidence = evidence(&report.rules, v, &a, &b, pcb.options.origin);
    if matches!(
        v.kind,
        ViolationKind::ComponentHeight | ViolationKind::BodyClearance
    ) && let Value::Object(map) = &mut evidence
    {
        let names = crate::bodies::designators(pcb, v);
        map.insert("designators".into(), json!(names));
    }
    // A length finding names its group, and the member it is about (#4365).
    if let (Some(subject), Value::Object(map)) = (&v.length_group, &mut evidence) {
        let group = (pcb.options.length_groups.iter()).find(|g| g.uuid == subject.group);
        let name = group.map(|g| g.name.as_str());
        map.insert("length_group".into(), json!(name));
        if let Some(member) = &subject.member {
            map.insert("member".into(), json!(member));
        }
    }
    Some(Finding {
        rule: rule_of(v).to_string(),
        severity,
        key: key(v, board, &message),
        message,
        evidence,
        items: v.items.iter().map(item_id).collect(),
        sheet: board.to_string(),
    })
}

pub(crate) fn rule_of(v: &Violation) -> &str {
    v.rule.as_deref().unwrap_or(v.kind.rule_id())
}

/// A net by its name, `net <n>` when it has none: one wording for Run
/// DRC's Messages lines and the check report (#2334).
pub fn net_name(net_names: &BTreeMap<u32, String>, net: u32) -> String {
    net_names
        .get(&net)
        .cloned()
        .unwrap_or_else(|| format!("net {net}"))
}

/// What broke: one wording for Run DRC's Messages lines and the check
/// report (#2334).
pub fn describe(v: &Violation) -> String {
    match v.kind {
        ViolationKind::Clearance => format!(
            "clearance {} mm, needs {} mm",
            mm(v.measured_nm),
            mm(v.required_nm)
        ),
        ViolationKind::Short => "short".to_string(),
        ViolationKind::Unconnected => {
            format!("link of {} mm not routed", mm(v.measured_nm))
        }
        ViolationKind::Keepout => "inside a keepout that forbids it".to_string(),
        ViolationKind::TrackWidth => size_text("track width", v),
        ViolationKind::ViaDiameter => size_text("via diameter", v),
        ViolationKind::ViaDrill => size_text("via drill", v),
        ViolationKind::HoleSize => size_text("hole", v),
        ViolationKind::AnnularRing => size_text("annular ring", v),
        ViolationKind::HoleToHole => gap_text("hole to hole", v),
        ViolationKind::EdgeClearance => gap_text("board edge clearance", v),
        ViolationKind::ViaInPad if v.measured_nm == 0 => "via in a pad".to_string(),
        ViolationKind::ViaInPad => gap_text("via to pad", v),
        ViolationKind::SilkToPad => gap_text("silkscreen to pad", v),
        ViolationKind::SilkToSilk => gap_text("silkscreen to silkscreen", v),
        ViolationKind::MaskSliver => size_text("solder mask sliver", v),
        ViolationKind::MaskExpansion => size_text("solder mask expansion", v),
        ViolationKind::PasteExpansion => size_text("paste expansion", v),
        ViolationKind::CourtyardOverlap if v.measured_nm == 0 => "courtyards overlap".to_string(),
        ViolationKind::CourtyardOverlap => gap_text("courtyard gap", v),
        // With the board at hand, `rooms::describe_on` names the part and
        // the room.
        ViolationKind::PartOutsideRoom => {
            format!("part {} mm outside its room", mm(v.measured_nm))
        }
        // With the board at hand, `bodies::describe_on` names the parts.
        ViolationKind::ComponentHeight => size_text("component height", v),
        ViolationKind::BodyClearance if v.measured_nm == 0 => "3D bodies touch".to_string(),
        ViolationKind::BodyClearance => gap_text("3D body clearance", v),
        ViolationKind::PocketOverlap => "pocket overlaps another cutout or pocket".to_string(),
        ViolationKind::PocketCopper => "pocket cuts copper on its face".to_string(),
        // With the board at hand, `outside_board::describe_on` names the part.
        // At 0 no corner is out: only an edge crosses a notch.
        ViolationKind::PartOutsideBoard if v.measured_nm == 0 => {
            "part crosses the board outline".to_string()
        }
        ViolationKind::PartOutsideBoard => {
            format!("part {} mm outside the board outline", mm(v.measured_nm))
        }
        // With the board at hand, `length_groups::describe_on` names the
        // group and the member, and says unrouted from missing.
        ViolationKind::MatchedLengthUnrouted => {
            "length-matched net has no routed length".to_string()
        }
        ViolationKind::MatchedLength => format!(
            "matched length {} mm, target {} mm",
            mm(v.measured_nm),
            mm(v.required_nm)
        ),
        ViolationKind::MatchedLengthSkew => format!(
            "matched length spread {} mm, needs at most {} mm",
            mm(v.measured_nm),
            mm(v.required_nm)
        ),
    }
}

/// A gap under its minimum: `<what> 0.1 mm, needs 0.2 mm`.
fn gap_text(what: &str, v: &Violation) -> String {
    format!(
        "{what} {} mm, needs {} mm",
        mm(v.measured_nm),
        mm(v.required_nm)
    )
}

/// What broke and what it involves, followed by `rule`: a part outside its
/// room names the part and the room (#2457, #3058), a height or 3D
/// clearance finding its parts (#2939), a part outside the board the part,
/// a courtyard finding its two parts and the overlap (#4116), a length
/// finding its group and members (#4365), any other finding its two nets.
/// Without `pcb` every finding is named by its nets.
fn worded(
    pcb: Option<&PcbBoard>,
    v: &Violation,
    net_names: &BTreeMap<u32, String>,
    rule: &str,
) -> String {
    pcb.and_then(|pcb| {
        crate::rooms::describe_on(pcb, v)
            .or_else(|| crate::bodies::describe_on(pcb, v))
            .or_else(|| crate::outside_board::describe_on(pcb, v))
            .or_else(|| crate::courtyard::describe_on(pcb, v))
            .or_else(|| crate::length_groups::describe_on(pcb, v))
    })
    .map(|named| format!("{named}{rule}"))
    .unwrap_or_else(|| {
        format!(
            "{}{rule}, {} / {}",
            describe(v),
            net_name(net_names, v.nets.0),
            net_name(net_names, v.nets.1)
        )
    })
}

/// Run DRC's Messages line for `v`, a finding on `pcb`: what broke, the
/// written rule, the nets (or the part and its room) and where, as
/// `DRC: <describe> (<rule>), <a> / <b> at (x, y) mm`. The place is in the
/// edit frame, as the status bar shows the cursor (#4104): from `pcb`'s
/// origin, else the model's zero, with Y up.
pub fn messages_line(
    v: &Violation,
    pcb: Option<&PcbBoard>,
    net_names: &BTreeMap<u32, String>,
) -> String {
    // A length finding names its skew's source itself, "(rule <name>)".
    let rule = (v.rule.as_ref())
        .filter(|_| v.length_group.is_none())
        .map_or_else(String::new, |id| format!(" ({id})"));
    let origin = pcb.map_or_else(BoardOrigin::default, |pcb| pcb.options.origin);
    let (x, y) = edit_frame_nm(v.at, origin);
    format!(
        "DRC: {} at ({}, {}) mm",
        worded(pcb, v, net_names, &rule),
        mm(x),
        mm(y)
    )
}

/// The stored point `at` in the edit frame, in nm: from `origin`, Y up
/// (#4104). Counted in whole nm, so a round place reads round whatever the
/// origin.
pub fn edit_frame_nm(at: PointNm, origin: BoardOrigin) -> (i64, i64) {
    let nm = |mm: f64| (mm * NM_PER_MM as f64).round() as i64;
    let (ox, oy) = (nm(origin.at.x), nm(origin.at.y));
    (at.x.saturating_sub(ox), oy.saturating_sub(at.y))
}

fn size_text(what: &str, v: &Violation) -> String {
    let bound = if v.measured_nm < v.required_nm {
        "at least"
    } else {
        "at most"
    };
    format!(
        "{what} {} mm, needs {bound} {} mm",
        mm(v.measured_nm),
        mm(v.required_nm)
    )
}

/// `nm` in mm, divided so a round value reads round (`0.2`, not the
/// `0.19999999999999998` a multiplication by 1e-6 gives).
pub fn mm(nm: i64) -> f64 {
    nm as f64 / NM_PER_MM as f64
}

/// The stored point `at` as `[x, y]` mm in the edit frame: from `origin`,
/// Y up, as `check_drc`, `show_drc_violation`, `filter_drc_results` and
/// `fix_drc` answer a finding's place.
pub fn edit_frame_mm(at: PointNm, origin: BoardOrigin) -> [f64; 2] {
    let shown = origin.to_user(Point::new(mm(at.x), mm(at.y)));
    [shown.x, shown.y]
}

/// What DRC knows beyond the shared fields; `at` in mm in the edit frame
/// (from `origin`, Y up), as a command client places parts.
fn evidence(rules: &DrcRules, v: &Violation, a: &str, b: &str, origin: BoardOrigin) -> Value {
    let layers: Vec<String> = copper_layers(v.layers)
        .into_iter()
        .map(|layer| pcb_layer_token(PcbLayer::Copper(layer)))
        .collect();
    let mut out = Map::new();
    out.insert("nets".into(), json!([a, b]));
    out.insert("layers".into(), json!(layers));
    out.insert("at".into(), json!(edit_frame_mm(v.at, origin)));
    out.insert("measured_nm".into(), json!(v.measured_nm));
    out.insert("required_nm".into(), json!(v.required_nm));
    // What `waive_drc_violation id=` takes (#2307).
    out.insert("waiver_key".into(), json!(waiver_key(v)));
    if let Some(keepout) = v.keepout {
        out.insert("keepout".into(), json!(keepout.to_string()));
    }
    if let Some(source) = rule_source(rules, v) {
        out.insert("rule_source".into(), json!(source));
    }
    Value::Object(out)
}

/// Where a limit came from: a written rule, a net class, the board setup or
/// the default clearance; `None` for a kind that has no limit.
fn rule_source(rules: &DrcRules, v: &Violation) -> Option<&'static str> {
    if v.rule.is_some() {
        return Some("written");
    }
    if v.kind != ViolationKind::Clearance {
        return None;
    }
    Some(if v.required_nm > rules.clearance {
        "net_class"
    } else if rules.from_default {
        "default"
    } else {
        "board_setup"
    })
}

/// An item's id: its uuid, or `<footprint>/<pad>` for a pad (a pad's own
/// uuid repeats across placements of one footprint), and
/// `<footprint>/graphic/<n>` for a footprint's copper drawing (#2912), its
/// n-th drawing counted from 0.
pub fn item_id(item: &ItemRef) -> String {
    match item {
        ItemRef::Pad { footprint, pad } => format!("{footprint}/{pad}"),
        ItemRef::Track(id)
        | ItemRef::Via(id)
        | ItemRef::Footprint(id)
        | ItemRef::Zone { zone: id, .. }
        | ItemRef::Text(id)
        | ItemRef::Arc(id)
        | ItemRef::FreePad(id)
        | ItemRef::Dimension(id)
        | ItemRef::Graphic { graphic: id, .. }
        | ItemRef::Room(id) => id.to_string(),
        ItemRef::FootprintText { footprint, field } => format!("{footprint}/{}", field.id()),
        ItemRef::FootprintGraphic { footprint, index } => format!("{footprint}/graphic/{index}"),
        // Ends in the `text=` operand of `set_footprint_text` (#4582).
        ItemRef::FreeText { footprint, index } => {
            format!("{footprint}/{}", pcb_geom::free_text_name(*index))
        }
    }
}

pub(crate) fn item_label(item: &ItemRef) -> String {
    let kind = match item {
        ItemRef::Pad { .. } | ItemRef::FreePad(_) => "pad",
        ItemRef::Track(_) => "track",
        ItemRef::Via(_) => "via",
        ItemRef::Footprint(_) => "footprint",
        ItemRef::Zone { .. } => "area",
        ItemRef::Text(_) => "string",
        ItemRef::Arc(_) => "arc",
        ItemRef::Dimension(_) => "dimension",
        ItemRef::Graphic { .. } => "drawing",
        ItemRef::FootprintText { .. } => "text",
        ItemRef::Room(_) => "room",
        ItemRef::FootprintGraphic { .. } => "footprint drawing",
        ItemRef::FreeText { .. } => "footprint text",
    };
    format!("{kind} {}", item_id(item))
}

/// The board file (the document entry's own path: the tab's path when open,
/// the project folder joined with `pcb_file` when closed), the rule (and,
/// for a written rule, the kind), the items and the keepout: not the nets,
/// layers, position or gap, so moving an item keeps the key. A length
/// finding is keyed by its group and member (#4365). A finding that names
/// no object (an unconnected link with no pad at either end) is keyed by
/// its `message` instead, as ERC keys one.
fn key(v: &Violation, board: &str, message: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(board.as_bytes());
    hasher.update(b"\n");
    hash_identity(&mut hasher, v);
    if v.items.is_empty() && v.keepout.is_none() && v.length_group.is_none() {
        hasher.update(b"\nmessage:");
        hasher.update(message.as_bytes());
    }
    short_hex(hasher)
}

/// What a DRC note means for Validate (#3919), decided here once so the
/// app and `signex-batch` agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteLevel {
    /// The check did not cover the design (an unreadable rules source, a
    /// rule not applied, a class that does not exist, an unrecognised
    /// entry, a skipped item, any other note): an error.
    Incomplete,
    /// A warning about the rules chosen (a rule that lowers a class or the
    /// setup clearance, one below the fab floor), or a footprint that still
    /// has a stock land drawn mirrored before 0.0.2 (#4244): listed, not an
    /// error.
    Caution,
    /// Information (a rule scoped to a net the board lacks, or to a class
    /// with no net on it): Messages info only, never in `warnings`.
    Remark,
}

/// The notes of [`DrcRules::notes`] that warn about the rules chosen, and
/// the rule language's warnings that leave nothing unchecked (a clearance
/// over 10 mm on an applied rule, a disabled rule's warning).
const CAUTIONS: [MessageId; 4] = [
    ids::DRC_NOTE_LOWERS_CLASS,
    ids::DRC_NOTE_LOWERS_SETUP,
    ids::DRC_NOTE_BELOW_FAB_FLOOR,
    ids::DRC_DSL_CAUTION,
];

/// The level of `note`, one of [`DrcRules::notes`]: a caution by its
/// catalog id, any other note incomplete.
fn written_note_level(note: &Translatable) -> NoteLevel {
    match note.id() {
        Some(id) if CAUTIONS.contains(&id) => NoteLevel::Caution,
        _ => NoteLevel::Incomplete,
    }
}

/// What Run DRC says in Messages about the rules ([`crate::notes`]), each
/// with its [`NoteLevel`], in its order: unrecognised entries, the rule
/// text's notes, its remarks, what was not applied, and a clearance taken
/// from the default.
pub fn rule_notes(rules: &DrcRules) -> Vec<(NoteLevel, Translatable)> {
    let incomplete = |note| (NoteLevel::Incomplete, note);
    let mut out: Vec<(NoteLevel, Translatable)> = (rules.severities.unrecognised.iter())
        .map(|entry| incomplete(notes::unrecognised_entry(entry)))
        .collect();
    out.extend((rules.notes.iter()).map(|note| (written_note_level(note), note.clone())));
    out.extend((rules.remarks.iter()).map(|remark| (NoteLevel::Remark, remark.clone())));
    if rules.texts_not_applied > 0 {
        out.push(incomplete(notes::rule_text_not_applied()));
    }
    if rules.rules_not_applied > 0 {
        out.push(incomplete(notes::rules_not_applied(
            rules.rules_not_applied,
        )));
    }
    out.extend(default_clearance_note(rules).map(incomplete));
    out
}

/// How many of [`rule_notes`] are incomplete notes a caller does not count
/// on its own (#4303): unrecognised severity entries, and the rule text's
/// incomplete notes other than a skipped rule's and an unparsed text's
/// line and the warning of a rule not applied, which
/// [`DrcRules::rules_not_applied`] and [`DrcRules::texts_not_applied`]
/// count. Those left are a rule set limit this version does not know, a
/// known board-wide limit in a rule set (#4305), a rule set limit a class
/// pair use does not apply (#4310), an applied rule's warning (a zero
/// limit), a class a rule names that does not exist and a 3D model that
/// could not be read. Cautions are not counted (a clearance over 10 mm,
/// a disabled rule's warning), nor the default clearance note: it has its
/// own notice.
pub fn rule_notes_not_checked(rules: &DrcRules) -> usize {
    let counted = [
        ids::DRC_DSL_RULE_SKIPPED,
        ids::DRC_DSL_TEXT_NOT_APPLIED,
        ids::DRC_DSL_WARNING_NOT_APPLIED,
    ];
    let notes = (rules.notes.iter())
        .filter(|note| note.id().is_none_or(|id| !counted.contains(&id)))
        .filter(|note| written_note_level(note) == NoteLevel::Incomplete)
        .count();
    rules.severities.unrecognised.len() + notes
}

/// What the rules ask that a run with `rules` did not check (#4303): the
/// written rules not applied, one for a rule text not parsed, and
/// [`rule_notes_not_checked`]. The one answer to "did the rules leave a
/// gap?" (ADR-0006): Run DRC's Messages and `fix_drc` read it, the panel
/// its parts through [`rule_gap_count`]; a run with any is shown clean
/// nowhere and complete nowhere.
pub fn rule_gaps(rules: &DrcRules) -> usize {
    rule_gap_count(
        rules.rules_not_applied,
        rules.texts_not_applied > 0,
        rule_notes_not_checked(rules),
    )
}

/// [`rule_gaps`] from its parts, for a caller that keeps them apart (the
/// DRC panel says each in its own notice).
pub fn rule_gap_count(rules_not_applied: usize, text_unparsed: bool, notes: usize) -> usize {
    rules_not_applied + usize::from(text_unparsed) + notes
}

/// The [`rule_notes`] that are warnings (incomplete or cautions), in their
/// order; the remarks are info and left out (#3919).
pub fn rule_warnings(rules: &DrcRules) -> Vec<Translatable> {
    (rule_notes(rules).into_iter())
        .filter(|(level, _)| *level != NoteLevel::Remark)
        .map(|(_, note)| note)
        .collect()
}

/// The note that the clearance came from the default, `None` when the
/// board sets one; shared with Run DRC's Messages (#2334).
pub fn default_clearance_note(rules: &DrcRules) -> Option<Translatable> {
    if !rules.from_default {
        return None;
    }
    let value = mm(rules.clearance);
    Some(notes::default_clearance(
        value,
        rules.sets_written_clearance(),
    ))
}

/// A keepout the run did not check: its boundary did not convert (#2300),
/// or it keeps nothing out (#4355); shared with Run DRC's Messages.
pub fn skipped_keepout_warning(skipped: &SkippedKeepout) -> Translatable {
    let keepout = skipped.keepout.to_string();
    match skipped.reason {
        crate::KeepoutGap::Geometry(error) => {
            notes::keepout_not_checked(&keepout, &error.to_string())
        }
        crate::KeepoutGap::KeepsNothing => notes::keepout_keeps_nothing(&keepout),
    }
}

/// An item (a track, via, pad or footprint body) that did not convert;
/// shared with Run DRC's Messages.
pub fn skipped_warning(rejected: &Rejected) -> Translatable {
    notes::item_not_checked(&item_label(&rejected.item), &rejected.error.to_string())
}
