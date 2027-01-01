//! What renaming a label or a power port does to the nets of its sheet
//! (#4068). `set_object_text` from operands refuses a rename that joins or
//! splits nets unless `allow_merge=true`, as a placement is refused; the
//! Object List's edit is a person's and is applied, with a Messages warning.
//! Rules: `docs/CLI.md`, "Editing placed objects".

use serde_json::{Value, json};
use signex_engine::TextTarget;
use signex_net::RenameRegroup;

use crate::app::Signex;
use crate::app::state::placement_checks::sheet_after;

impl Signex {
    /// How setting `target` to `value` on the sheet the edit targets joins
    /// or splits its nets; `None` when the text names no net (a designator,
    /// a part's value, a note) or the rename regroups nothing.
    pub(crate) fn rename_regroup(&self, target: TextTarget, value: &str) -> Option<RenameRegroup> {
        rename_regroup(self, target, value)
    }

    /// The Messages warning a person's rename (the Object List) gets when it
    /// joins or splits nets, worked out before the edit; `None` when it
    /// regroups nothing.
    pub(crate) fn rename_regroup_warning(&self, target: TextTarget, value: &str) -> Option<String> {
        rename_regroup_warning(self, target, value)
    }
}

fn rename_regroup_warning(app: &Signex, target: TextTarget, value: &str) -> Option<String> {
    let regroup = rename_regroup(app, target, value)?;
    Some(format!(
        "Object List: the {} is renamed to {value} alone, and the rename changes the nets: {}",
        object_word(target),
        regroup_text(&regroup)
    ))
}

fn rename_regroup(app: &Signex, target: TextTarget, value: &str) -> Option<RenameRegroup> {
    let before = app.document_state.edit_engine()?.document();
    let names_a_net = match target {
        TextTarget::Label(_) => true,
        TextTarget::SymbolValue(id) => before.symbols.iter().any(|s| s.uuid == id && s.is_power),
        TextTarget::SymbolReference(_)
        | TextTarget::TextNote(_)
        | TextTarget::SheetName(_)
        | TextTarget::SheetFileName(_)
        | TextTarget::SheetEntry(_) => false,
    };
    if !names_a_net {
        return None;
    }
    let command = signex_engine::Command::UpdateText {
        target,
        value: value.to_string(),
    };
    let after = sheet_after(before, &[command]).ok()?;
    Some(signex_net::rename_regroup(before, &after)).filter(|r| !r.is_empty())
}

/// What the renamed object is, for the sentences.
fn object_word(target: TextTarget) -> &'static str {
    match target {
        TextTarget::SymbolValue(_) => "power port",
        _ => "label",
    }
}

/// One net by its names: `{GND}`, `{GND, PGND}`, or `an unnamed net`.
fn net(names: &[String]) -> String {
    if names.is_empty() {
        "an unnamed net".to_string()
    } else {
        format!("{{{}}}", names.join(", "))
    }
}

fn nets(sets: &[Vec<String>]) -> String {
    let named: Vec<String> = sets.iter().map(|s| net(s)).collect();
    named.join(" and ")
}

/// What the rename does, as `join the nets {GND} and {X}` or `split the net
/// {GND} into {AGND} and {GND}`.
fn regroup_text(regroup: &RenameRegroup) -> String {
    let joins = regroup
        .joined
        .iter()
        .map(|sets| format!("join the nets {}", nets(sets)));
    let splits = regroup
        .split
        .iter()
        .map(|(was, parts)| format!("split the net {} into {}", net(was), nets(parts)));
    joins.chain(splits).collect::<Vec<_>>().join(", and ")
}

/// Why an operand rename is refused without `allow_merge`, in the wording
/// of a placement's refusal.
pub(super) fn regroup_refusal(target: TextTarget, value: &str, regroup: &RenameRegroup) -> String {
    format!(
        "renaming the {} to {value} would {}; pass allow_merge=true to merge on purpose \
         (see docs/CLI.md, \"Why allow_merge\")",
        object_word(target),
        regroup_text(regroup)
    )
}

/// The regroup in an answer: `{"joined": [[names], ..], "split": [{"net":
/// [names], "into": [[names], ..]}]}`.
pub(super) fn regroup_json(regroup: &RenameRegroup) -> Value {
    let split: Vec<Value> = regroup
        .split
        .iter()
        .map(|(was, parts)| json!({ "net": was, "into": parts }))
        .collect();
    json!({ "joined": regroup.joined, "split": split })
}
