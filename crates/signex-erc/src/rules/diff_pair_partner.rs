//! Rule: DiffPairPartnerMissing (#2951).
//!
//! A differential pair needs both nets. The halves come from
//! `signex_net::lone_pair_members`: the present half of a pair a directive
//! marks, and a net named as a positive half (`USB_D_P`, `USB_DP`, `CLK+`)
//! whose negative partner is not on the sheet (`USB_DP` is quiet with
//! either `USB_DN` or `USB_DM`). One finding per net, at the
//! label that names it (so a Blanket or No-ERC there silences it, and the
//! finding is waivable by that label), else at the directive.

use signex_types::schematic::SelectedKind;

use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

pub(crate) fn diff_pair_partner_missing(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    for lone in &ctx.lone_pairs {
        let partner = partner_text(lone);
        let message = match lone.directive {
            Some(_) => format!(
                "Net {} is in differential pair {} by a directive, but its partner {} is not on \
                 this sheet",
                lone.net, lone.pair, partner
            ),
            None => format!(
                "Net {} is named as the positive half of differential pair {}, but its partner \
                 {} is not on this sheet",
                lone.net, lone.pair, partner
            ),
        };
        let diagnostic = match (lone.label, lone.directive) {
            (Some((label, at)), _) => {
                Diagnostic::new(RuleKind::DiffPairPartnerMissing, message, at)
                    .with_primary(sel(label, SelectedKind::Label))
            }
            (None, Some((directive, at))) => {
                Diagnostic::new(RuleKind::DiffPairPartnerMissing, message, at)
                    .with_primary(sel(directive, SelectedKind::Directive))
            }
            (None, None) => continue,
        };
        out.push(diagnostic.tagged(format!("pair:{}", lone.pair)));
    }
}

/// Every name the missing partner may have, `USB_DN or USB_DM` for a lone
/// `USB_DP`; the single partner when the list is empty.
fn partner_text(lone: &signex_net::LonePairMember) -> String {
    if lone.partners.is_empty() {
        lone.partner.clone()
    } else {
        lone.partners.join(" or ")
    }
}

#[cfg(test)]
#[path = "tests/diff_pair_partner_tests.rs"]
mod tests;
