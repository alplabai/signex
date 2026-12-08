//! Rule: UnnamedLabel (#3665). A label whose text is empty or only
//! whitespace has blank text. The finding says only that: two whitespace-only
//! global labels still join in the netlist (#3676). One finding per label, at
//! its anchor; it needs no layout, so it also runs where none was measured.

use signex_types::schematic::{LabelType, SelectedKind};

use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

pub(crate) fn unnamed_label(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    for label in ctx.labels.iter().filter(|l| l.text.trim().is_empty()) {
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
