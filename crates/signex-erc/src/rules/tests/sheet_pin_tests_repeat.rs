//! #2963: a `Repeat(<net>)` sheet entry names the child's port `<net>` only
//! on a repeated sheet symbol; on a plain one it is a name like any other.

use super::*;
use crate::context::{ErcChildSheet, ErcSheetPin};
use crate::diagnostic::Diagnostic;

/// `symbol` places `child.snxsch` with the entry `Repeat(VOUT)`; the child
/// has the hierarchical label `VOUT`.
fn parent_of(symbol: &str) -> ErcContext {
    let mut child = ctx(
        vec![],
        vec![],
        vec![hier_label("VOUT", pt(1.0, 1.0))],
        vec![],
    );
    child.key = Some(signex_net::SheetKey::new("child"));
    let mut parent = ctx(vec![], vec![], vec![], vec![]);
    parent.child_sheets = vec![ErcChildSheet {
        uuid: Uuid::now_v7(),
        name: symbol.into(),
        filename: "child.snxsch".into(),
        position: pt(0.0, 0.0),
        pins: vec![ErcSheetPin {
            uuid: Uuid::now_v7(),
            name: "Repeat(VOUT)".into(),
            position: pt(0.0, 0.0),
            direction: String::new(),
            connected: false,
        }],
    }];
    parent
        .children
        .insert("child.snxsch".into(), std::sync::Arc::new(child));
    parent
}

fn hier_findings(c: &ErcContext) -> Vec<Diagnostic> {
    crate::engine::run_all(c)
        .into_iter()
        .filter(|d| d.rule_kind == RuleKind::BadHierSheetPin)
        .collect()
}

#[test]
fn a_repeat_entry_on_a_plain_sheet_symbol_matches_no_port() {
    let hits = hier_findings(&parent_of("U1"));
    let unmatched: Vec<_> = hits
        .iter()
        .filter(|d| d.message.contains("has no matching hierarchical label"))
        .collect();
    assert_eq!(unmatched.len(), 1, "{hits:?}");
    assert!(unmatched[0].message.contains("'Repeat(VOUT)'"));
}

#[test]
fn a_repeat_entry_on_a_channel_occurrence_matches_its_port() {
    let hits = hier_findings(&parent_of("Repeat(CH, 1, 2)"));
    assert!(hits.is_empty(), "{hits:?}");
}
