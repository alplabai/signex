//! Rule: UnnamedLabel (#3665). A label whose text is empty or only
//! whitespace has blank text: the same test connectivity uses
//! (`net_label_name`, #3676), so such a label names no net and joins nothing.
//! One finding per label, at its anchor; it needs no layout, so it also runs
//! where none was measured.

use signex_types::schematic::{LabelType, SelectedKind, net_label_name};

use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

pub(crate) fn unnamed_label(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    for label in ctx
        .labels
        .iter()
        .filter(|l| net_label_name(&l.text).is_none())
    {
        let kind = match label.label_type {
            LabelType::Net => "Net",
            LabelType::Global => "Global",
            LabelType::Hierarchical => "Hierarchical",
            LabelType::Power => "Power",
        };
        let at = label.position;
        let message = format!(
            "{kind} label at ({:.3}, {:.3}) mm has blank text",
            at.x, at.y
        );
        out.push(
            Diagnostic::new(RuleKind::UnnamedLabel, message, at)
                .with_primary(sel(label.uuid, SelectedKind::Label)),
        );
    }
}
