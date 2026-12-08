//! The typed cells of the Layout page's sheet rule (#3666, mockup row m233):
//! the minimum spacing and each keepout's name, place and size, kept as
//! typed and folded into the draft with the edits the commands make. A
//! value the rules cannot take stays in its cell, drawn refused, and keeps
//! Apply from storing.

use signex_types::project::{Keepout, LayoutRules, SheetRuleScope};

use super::state::{KeepoutField, LayoutPage, SheetCell};

/// Whether `text` is a value the cell can take: a name that is not blank,
/// a finite place, a size above 0, a spacing above 0 or nothing.
pub(crate) fn cell_takes(cell: SheetCell, text: &str) -> bool {
    let text = text.trim();
    let number = text.parse::<f64>().ok().filter(|v| v.is_finite());
    match cell {
        SheetCell::Spacing => text.is_empty() || number.is_some_and(|v| v > 0.0),
        SheetCell::Keepout(_, KeepoutField::Name) => !text.is_empty(),
        SheetCell::Keepout(_, KeepoutField::X | KeepoutField::Y) => number.is_some(),
        SheetCell::Keepout(_, KeepoutField::W | KeepoutField::H) => number.is_some_and(|v| v > 0.0),
    }
}

/// `value` as a cell shows it: up to two decimals, no trailing zeros.
pub(crate) fn mm_text(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_string()
}

/// The text a cell of the shown rule holds: as typed, else the draft's.
pub(crate) fn cell_text(page: &LayoutPage, cell: SheetCell) -> String {
    if let Some(typed) = page.cells.get(&cell) {
        return typed.clone();
    }
    let rule = page
        .draft
        .sheet
        .iter()
        .find(|rule| rule.applies == page.scope);
    match cell {
        SheetCell::Spacing => rule
            .and_then(|rule| rule.min_spacing_mm)
            .map(mm_text)
            .unwrap_or_default(),
        SheetCell::Keepout(index, field) => rule
            .and_then(|rule| rule.keepouts.get(index))
            .map(|keepout| match field {
                KeepoutField::Name => keepout.name.clone(),
                KeepoutField::X => mm_text(keepout.x),
                KeepoutField::Y => mm_text(keepout.y),
                KeepoutField::W => mm_text(keepout.w),
                KeepoutField::H => mm_text(keepout.h),
            })
            .unwrap_or_default(),
    }
}

/// Fold the typed cells of the shown rule into the draft. Answers the
/// cells it could not take, which stay typed; the rest are folded.
pub(crate) fn fold_cells(page: &mut LayoutPage) -> Vec<SheetCell> {
    let scope = page.scope.clone();
    let mut refused = Vec::new();
    let cells: Vec<(SheetCell, String)> = page
        .cells
        .iter()
        .map(|(cell, text)| (*cell, text.clone()))
        .collect();
    for (cell, text) in cells {
        if !cell_takes(cell, &text) || !fold_one(&mut page.draft, &scope, cell, text.trim()) {
            refused.push(cell);
        }
    }
    refused
}

/// One taken cell into the draft; false when the rules refuse it (a
/// keepout name the rule already has).
fn fold_one(draft: &mut LayoutRules, scope: &SheetRuleScope, cell: SheetCell, text: &str) -> bool {
    let number = || text.parse::<f64>().unwrap_or_default();
    let SheetCell::Keepout(index, field) = cell else {
        let spacing = (!text.is_empty()).then(number);
        return draft.set_min_spacing(scope, spacing).is_ok();
    };
    let Some(rule) = draft.sheet.iter_mut().find(|rule| rule.applies == *scope) else {
        return false;
    };
    let taken = |name: &str| {
        (rule.keepouts.iter().enumerate()).any(|(at, keepout)| at != index && keepout.name == name)
    };
    if field == KeepoutField::Name && taken(text) {
        return false;
    }
    let Some(keepout) = rule.keepouts.get_mut(index) else {
        return false;
    };
    match field {
        KeepoutField::Name => keepout.name = text.to_string(),
        KeepoutField::X => keepout.x = number(),
        KeepoutField::Y => keepout.y = number(),
        KeepoutField::W => keepout.w = number(),
        KeepoutField::H => keepout.h = number(),
    }
    true
}

/// The first "Keepout N" (in `named`'s words) the `scope` rule does not
/// have yet.
pub(crate) fn next_keepout_name(
    rules: &LayoutRules,
    scope: &SheetRuleScope,
    named: impl Fn(usize) -> String,
) -> String {
    let keepouts: &[Keepout] = rules
        .sheet
        .iter()
        .find(|rule| rule.applies == *scope)
        .map_or(&[], |rule| rule.keepouts.as_slice());
    (1..)
        .map(&named)
        .find(|name| keepouts.iter().all(|k| &k.name != name))
        .unwrap_or_default()
}
