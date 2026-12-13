//! Rule: PinTypeConflict.
//!
//! Every net whose pins the pin connection matrix ([`crate::pin_matrix`])
//! marks as conflicting yields ONE finding, at the severity of the worst
//! conflicting cell; the other conflicting pairs are counted in its message,
//! the first ten named, so a net of N outputs is one finding, not N(N-1)/2.
//! `Off` cells emit nothing.
//! A power flag (`PWR_FLAG`) is exempt from the `PowerOutput` x `PowerOutput`
//! pair.
//!
//! Pins of the same symbol never conflict with each other.
//!
//! The finding is located at the first pin of the worst pair, with `primary`
//! and `peer` set to the two owning symbols — the same two-object shape
//! `duplicate_ref_designator` uses. How the 14 `PinDirection` variants fold
//! onto the matrix's six axes is documented on [`PinAxis::of`].

use signex_types::schematic::SelectedKind;

use crate::context::{ErcContext, ErcNet, ErcNetPin};
use crate::diagnostic::Diagnostic;
use crate::pin_matrix::{PinAxis, PinMatrix};
use crate::{RuleKind, Severity, sel};

pub(crate) fn pin_type_conflict(ctx: &ErcContext, matrix: &PinMatrix, out: &mut Vec<Diagnostic>) {
    let first_new = out.len();
    for net in &ctx.nets {
        conflicts_on_net(ctx, net, matrix, out);
    }
    // Nets come out of a hash map; order this rule's findings by where they
    // are so two runs over the same sheet report identically.
    out[first_new..].sort_by(|a, b| {
        a.location
            .x
            .total_cmp(&b.location.x)
            .then(a.location.y.total_cmp(&b.location.y))
            .then_with(|| a.message.cmp(&b.message))
    });
}

/// One conflicting pair of pins on a net, with the matrix cell's verdict.
#[derive(Clone, Copy)]
struct PinPair<'a> {
    a: &'a ErcNetPin,
    axis_a: PinAxis,
    b: &'a ErcNetPin,
    axis_b: PinAxis,
    severity: Severity,
}

/// Lower is worse: Error, then Warning, then Info.
fn badness(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
        Severity::Off => 3,
    }
}

/// A power flag declares "this rail is driven"; it does not drive it, so its
/// `PowerOutput` pin meeting another `PowerOutput` pin (a regulator output, or
/// another flag on the same rail) is the flag doing its job, not two drivers
/// fighting. Only a flag is exempt: an ordinary power port (a VCC symbol) on
/// the net does not excuse two real drivers. Flags do not join nets by value
/// (see `signex_net::is_power_flag`).
fn is_power_flag_pair(p: &PinPair<'_>) -> bool {
    p.axis_a == PinAxis::PowerOut
        && p.axis_b == PinAxis::PowerOut
        && (p.a.is_power_flag || p.b.is_power_flag)
}

fn conflicts_on_net(ctx: &ErcContext, net: &ErcNet, matrix: &PinMatrix, out: &mut Vec<Diagnostic>) {
    let rule_id = crate::RuleId::builtin(RuleKind::PinTypeConflict);
    let rule = rule_id.as_str();
    // At most one of the first eleven pairs will be the primary.
    let mut sample = Vec::new();
    let mut count = 0_u64;
    let mut worst: Option<(u64, PinPair<'_>)> = None;
    // Canonical pin order (symbol uuid, anchor): which pin of a pair is the
    // primary, and which pair wins a tie, never depend on document order.
    let mut pins: Vec<&ErcNetPin> = net.pins.iter().collect();
    pins.sort_by_cached_key(|p| (p.symbol, p.anchor()));
    // Each pin's matrix axis, read once; `None` for a pin that takes no part.
    // A No-ERC directive (for this rule) on a pin tip silences that pin's
    // pairs only. The merged finding sits on one pin, so the engine's
    // positional suppression would otherwise drop (or keep) the whole net.
    let axes: Vec<Option<PinAxis>> = (pins.iter())
        .map(|p| {
            if ctx.has_no_erc_directive_at(&p.position, rule) {
                None
            } else {
                PinAxis::of(p.direction)
            }
        })
        .collect();
    for (i, a) in pins.iter().copied().enumerate() {
        let Some(axis_a) = axes[i] else {
            continue;
        };
        for (b, axis_b) in pins.iter().copied().zip(axes.iter().copied()).skip(i + 1) {
            // Two pins of one part sharing a net (an LDO's paired VOUT pins,
            // a buck converter's several SW pins) are one driver, not two.
            // Keyed on (symbol, occurrence): two placements of one sheet file
            // are two parts. ERC nets are still per sheet with a root
            // occurrence, so this only differs once nets span placements.
            if a.symbol == b.symbol && a.occurrence == b.occurrence {
                continue;
            }
            let Some(axis_b) = axis_b else {
                continue;
            };
            let severity = matrix.pair_severity(axis_a, axis_b);
            if severity == Severity::Off {
                continue;
            }
            let pair = PinPair {
                a,
                axis_a,
                b,
                axis_b,
                severity,
            };
            if !is_power_flag_pair(&pair) {
                if sample.len() <= MAX_LISTED_PAIRS {
                    sample.push(pair);
                }
                if worst
                    .as_ref()
                    .is_none_or(|(_, current)| badness(severity) < badness(current.severity))
                {
                    worst = Some((count, pair));
                }
                count += 1;
            }
        }
    }
    if let Some((index, pair)) = worst {
        if index < sample.len() as u64 {
            sample.remove(index as usize);
        }
        out.push(conflict(net, &pair, &sample, count - 1));
    }
}

fn conflict(net: &ErcNet, worst: &PinPair<'_>, sample: &[PinPair<'_>], others: u64) -> Diagnostic {
    let on_net = if net.name.is_empty() {
        String::new()
    } else {
        format!(" on net '{}'", net.name)
    };
    let mut message = format!(
        "{} pin of {} conflicts with {} pin of {}{on_net}",
        worst.axis_a.label(),
        display_reference(worst.a),
        worst.axis_b.label(),
        display_reference(worst.b),
    );
    if others > 0 {
        message.push_str(&format!(
            "; {} more conflicting pair(s): {}",
            others,
            other_pairs(sample, others),
        ));
    }
    Diagnostic::new(RuleKind::PinTypeConflict, message, worst.a.position)
        .with_severity(worst.severity)
        .with_primary(sel(worst.a.symbol, SelectedKind::Symbol))
        .with_peer(sel(worst.b.symbol, SelectedKind::Symbol))
        .at_pin_number(format!("{}/{}", worst.a.anchor(), worst.b.anchor()))
        .about_net(crate::NetFinding::from_net(net))
}

/// How many of a net's other conflicting pairs the message names; the rest
/// are only counted, so a net of many drivers keeps a readable message.
const MAX_LISTED_PAIRS: usize = 10;

fn other_pairs(sample: &[PinPair<'_>], others: u64) -> String {
    let mut listed = sample
        .iter()
        .take(MAX_LISTED_PAIRS)
        .map(|p| {
            format!(
                "{} {} / {} {}",
                display_reference(p.a),
                p.axis_a.label(),
                display_reference(p.b),
                p.axis_b.label()
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    if others > MAX_LISTED_PAIRS as u64 {
        listed.push_str(&format!(", and {} more", others - MAX_LISTED_PAIRS as u64));
    }
    listed
}

fn display_reference(pin: &ErcNetPin) -> &str {
    if pin.reference.is_empty() {
        "(unnamed)"
    } else {
        &pin.reference
    }
}

#[cfg(test)]
mod tests {
    use signex_types::schematic::{InstancePath, PinDirection, Point, SchematicSheet};
    use uuid::Uuid;

    use super::*;

    fn pin(symbol: Uuid, occurrence: InstancePath) -> ErcNetPin {
        ErcNetPin {
            symbol,
            occurrence,
            reference: "U1".into(),
            number: "1".into(),
            position: Point::new(0.0, 0.0),
            local_pos: Point::new(0.0, 0.0),
            direction: PinDirection::Output,
            is_power_flag: false,
        }
    }

    fn net_of(pins: Vec<ErcNetPin>) -> ErcNet {
        ErcNet {
            name: "X".into(),
            names: vec!["X".into()],
            class: String::new(),
            pin_types: pins.iter().map(|p| p.direction).collect(),
            pins,
            has_driver: false,
            has_pullup: false,
        }
    }

    fn findings(net: &ErcNet) -> usize {
        let ctx = ErcContext::from_snapshot(&SchematicSheet::default());
        let mut out = Vec::new();
        conflicts_on_net(&ctx, net, &PinMatrix::baseline(), &mut out);
        out.len()
    }

    #[test]
    fn outputs_of_two_placements_of_one_symbol_conflict() {
        let sym = Uuid::from_u128(7);
        let a = InstancePath::from_chain(vec![Uuid::from_u128(1)]);
        let b = InstancePath::from_chain(vec![Uuid::from_u128(2)]);
        assert_eq!(findings(&net_of(vec![pin(sym, a), pin(sym, b)])), 1);
    }

    /// A net of many outputs lists ten of the other pairs and says how many
    /// it left out, so the message stays readable.
    #[test]
    fn a_large_net_lists_a_capped_number_of_pairs() {
        let pins: Vec<ErcNetPin> = (0..30u128)
            .map(|i| pin(Uuid::from_u128(i + 1), InstancePath::default()))
            .collect();
        let ctx = ErcContext::from_snapshot(&SchematicSheet::default());
        let mut out = Vec::new();
        conflicts_on_net(&ctx, &net_of(pins), &PinMatrix::baseline(), &mut out);

        // 30 outputs make 435 pairs: the worst, then 434 others.
        let message = &out[0].message;
        assert_eq!(message.matches(" / ").count(), 10, "{message}");
        assert!(
            message.contains("; 434 more conflicting pair(s): "),
            "{message}"
        );
        assert!(message.ends_with(", and 424 more"), "{message}");
    }

    #[test]
    fn pins_of_one_placement_never_conflict() {
        let sym = Uuid::from_u128(7);
        let a = InstancePath::from_chain(vec![Uuid::from_u128(1)]);
        assert_eq!(findings(&net_of(vec![pin(sym, a.clone()), pin(sym, a)])), 0);
    }

    #[test]
    fn audit_conflict_counts() {
        let ctx = ErcContext::from_snapshot(&SchematicSheet::default());
        for n in [16usize, 128, 512, 1024] {
            let pins = (1..=n)
                .map(|i| pin(Uuid::from_u128(i as u128), InstancePath::default()))
                .collect();
            let net = net_of(pins);
            let mut out = Vec::new();
            conflicts_on_net(&ctx, &net, &PinMatrix::baseline(), &mut out);
            let count = n * (n - 1) / 2;
            assert_eq!(out.len(), 1);
            assert!(
                out[0]
                    .message
                    .contains(&format!("; {} more conflicting", count - 1))
            );
            assert_eq!(out[0].message.matches(" / ").count(), 10);
        }
    }

    #[test]
    fn audit_worst_pair_after_display_limit() {
        let ctx = ErcContext::from_snapshot(&SchematicSheet::default());
        let mut pins = (1..=18u128)
            .map(|i| {
                let mut p = pin(Uuid::from_u128(i), InstancePath::default());
                p.reference = format!("U{i}");
                p.number = i.to_string();
                if i <= 16 {
                    p.direction = PinDirection::Input;
                }
                p
            })
            .collect::<Vec<_>>();
        let matrix = PinMatrix::with_overrides(&std::collections::HashMap::from([
            ((0, 0), Severity::Warning),
            ((0, 1), Severity::Off),
            ((1, 1), Severity::Error),
        ]));
        for _ in 0..2 {
            let mut out = Vec::new();
            conflicts_on_net(&ctx, &net_of(pins.clone()), &matrix, &mut out);
            assert_eq!(out.len(), 1);
            assert_eq!(out[0].severity, Severity::Error);
            let symbol = |id| Some(sel(Uuid::from_u128(id), SelectedKind::Symbol));
            assert_eq!(out[0].primary, symbol(17));
            assert_eq!(out[0].peer, symbol(18));
            assert_eq!(out[0].anchor_pin.as_deref(), Some("17@0,0/18@0,0"));
            let examples = (2..=11)
                .map(|i| format!("U1 Input / U{i} Input"))
                .collect::<Vec<_>>()
                .join(", ");
            assert_eq!(
                out[0].message,
                format!(
                    "Output pin of U17 conflicts with Output pin of U18 on net 'X'; 120 more conflicting pair(s): {examples}, and 110 more"
                )
            );
            pins.reverse();
        }
    }

    /// Four outputs on one net: every pair is an error.
    fn four_outputs() -> ErcNet {
        net_of(
            (1..=4u128)
                .map(|i| {
                    let mut p = pin(Uuid::from_u128(i), InstancePath::default());
                    p.reference = format!("U{i}");
                    p.number = i.to_string();
                    p
                })
                .collect(),
        )
    }

    fn conflicts(net: &ErcNet) -> Vec<Diagnostic> {
        let ctx = ErcContext::from_snapshot(&SchematicSheet::default());
        let mut out = Vec::new();
        conflicts_on_net(&ctx, net, &PinMatrix::baseline(), &mut out);
        out
    }

    /// The worst pair heads the message and is not listed again among the
    /// other pairs, also when it falls inside the listed sample (#3914).
    #[test]
    fn the_worst_pair_is_not_listed_again_among_the_other_pairs() {
        let out = conflicts(&four_outputs());
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].message,
            "Output pin of U1 conflicts with Output pin of U2 on net 'X'; 5 more conflicting pair(s): \
             U1 Output / U3 Output, U1 Output / U4 Output, U2 Output / U3 Output, \
             U2 Output / U4 Output, U3 Output / U4 Output"
        );
    }

    /// Of several pairs equally bad, the first in canonical order is the
    /// worst pair (#3914).
    #[test]
    fn a_tie_keeps_the_first_worst_pair() {
        let out = conflicts(&four_outputs());
        let symbol = |id| Some(sel(Uuid::from_u128(id), SelectedKind::Symbol));
        assert_eq!(out[0].primary, symbol(1));
        assert_eq!(out[0].peer, symbol(2));
        assert_eq!(out[0].anchor_pin.as_deref(), Some("1@0,0/2@0,0"));
    }
}
