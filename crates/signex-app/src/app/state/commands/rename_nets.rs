//! What renaming a label or a power port does to the nets of its sheet
//! (#4068). `set_object_text` from operands refuses a rename that joins or
//! splits nets unless `allow_merge=true`, as a placement is refused; the
//! Object List's edit is a person's and is applied, with a Messages warning.
//! When the renamed net can reach another sheet, the command also judges the
//! project by its pins (`signex_net::project_net_regroups`), through the
//! project read the placements use. Rules: `docs/CLI.md`, "Editing placed
//! objects".

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::TextTarget;
use signex_net::{NetRegroups, RenameRegroup, SheetKey};
use signex_types::project::ChannelNaming;
use signex_types::schematic::{LabelType, SchematicSheet};

use crate::app::state::DocumentState;
use crate::app::state::placement_checks::sheet_after;
use crate::app::state::project_names::judged_on_project;

/// The Messages warning a person's rename (the Object List) gets when it
/// joins or splits the nets of `sheet`, worked out before the edit; `None`
/// when it regroups nothing.
pub(crate) fn object_list_warning(
    sheet: &SchematicSheet,
    target: TextTarget,
    value: &str,
) -> Option<String> {
    let regroup = rename_regroup(sheet, target, value)?;
    Some(format!(
        "Object List: the {} is renamed to {value} alone, and the rename changes the nets: {}",
        object_word(target),
        regroup_text(&regroup)
    ))
}

/// How setting `target` to `value` joins or splits the nets of the sheet
/// `before`; `None` when the text names no net (a designator, a part's
/// value, a note) or the rename regroups nothing.
pub(super) fn rename_regroup(
    before: &SchematicSheet,
    target: TextTarget,
    value: &str,
) -> Option<RenameRegroup> {
    if !names_a_net(before, target) {
        return None;
    }
    let after = renamed(before, target, value).ok()?;
    Some(signex_net::rename_regroup(before, &after)).filter(|r| !r.is_empty())
}

/// Whether the text `target` of `sheet` names a net: a label's, or a power
/// port's value.
fn names_a_net(sheet: &SchematicSheet, target: TextTarget) -> bool {
    match target {
        TextTarget::Label(_) => true,
        TextTarget::SymbolValue(id) => sheet.symbols.iter().any(|s| s.uuid == id && s.is_power),
        TextTarget::SymbolReference(_)
        | TextTarget::TextNote(_)
        | TextTarget::SheetName(_)
        | TextTarget::SheetFileName(_)
        | TextTarget::SheetEntry(_) => false,
    }
}

/// `sheet` with `target` set to `value`, on a copy.
fn renamed(
    sheet: &SchematicSheet,
    target: TextTarget,
    value: &str,
) -> Result<SchematicSheet, String> {
    let command = signex_engine::Command::UpdateText {
        target,
        value: value.to_string(),
    };
    sheet_after(sheet, &[command])
}

/// How a rename joins or splits the nets of the project, by their pins.
pub(super) struct ProjectRegroup {
    /// Each net by its netlist name, in the shape of the sheet's check.
    pub(super) regroup: RenameRegroup,
    /// The file names of the sheets the regrouped nets sit on, sorted.
    pub(super) sheets: Vec<String>,
}

/// How setting `target` of the sheet at `sheet` (now `before`) to `value`
/// joins or splits the nets of its project (#4068). `None` for a loose sheet,
/// a net that reaches no other sheet before or after the rename, or a rename
/// that regroups nothing. A project that cannot be read completely is
/// refused, unless `allow_merge`.
pub(super) fn project_rename_regroup(
    docs: &DocumentState,
    sheet: &Path,
    before: &SchematicSheet,
    target: TextTarget,
    value: &str,
    allow_merge: bool,
) -> Result<Option<ProjectRegroup>, String> {
    if !names_a_net(before, target) || docs.document_project(sheet).is_none() {
        return Ok(None);
    }
    let after = renamed(before, target, value)?;
    if !may_reach_other_sheets(before, &after, target) {
        return Ok(None);
    }
    let judged = judged_on_project(docs, sheet, &after, allow_merge, "rename it", |edit| {
        let default = ChannelNaming::default();
        let naming = edit.naming.unwrap_or(&default);
        let regroups = signex_net::project_net_regroups(&edit.before, &edit.after, naming);
        project_regroup(&regroups, edit.paths)
    })?;
    Ok(judged.filter(|project| !project.regroup.is_empty()))
}

/// Whether the net `target` names can reach another sheet before or after
/// the rename: a power port's always can; a label's when it is not a local
/// net label or its net or bus reaches a sheet pin, a port or a power port.
fn may_reach_other_sheets(
    before: &SchematicSheet,
    after: &SchematicSheet,
    target: TextTarget,
) -> bool {
    let TextTarget::Label(id) = target else {
        return true;
    };
    let Some(label) = before.labels.iter().find(|l| l.uuid == id) else {
        return false;
    };
    let at = label.position;
    let reaches = |sheet: &SchematicSheet| {
        signex_net::net_reaches_other_sheets(sheet, at)
            || signex_net::bus_reaches_other_sheets(sheet, at)
    };
    label.label_type != LabelType::Net || reaches(before) || reaches(after)
}

/// `regroups` as one net per netlist name, with the file names of the sheets
/// the nets sit on.
fn project_regroup(regroups: &NetRegroups, paths: &HashMap<SheetKey, PathBuf>) -> ProjectRegroup {
    let net = |name: &str| -> Vec<String> {
        if name.is_empty() {
            Vec::new()
        } else {
            vec![name.to_string()]
        }
    };
    let sheet_name = |key: &SheetKey| {
        (paths.get(key).and_then(|path| path.file_name())).map_or_else(
            || key.as_str().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    };
    let mut sheets = BTreeSet::new();
    let mut regroup = RenameRegroup::default();
    for join in &regroups.joins {
        sheets.extend(join.sheets.iter().map(sheet_name));
        let mut nets: Vec<Vec<String>> = join.from.iter().map(|name| net(name.as_str())).collect();
        nets.sort();
        regroup.joined.push(nets);
    }
    for split in &regroups.splits {
        let members = split.into.iter().flat_map(|part| &part.members);
        sheets.extend(members.map(|m| sheet_name(&m.sheet)));
        let mut parts: Vec<Vec<String>> = split
            .into
            .iter()
            .map(|part| net(part.name.as_str()))
            .collect();
        parts.sort();
        regroup.split.push((net(split.from.as_str()), parts));
    }
    // Two placements of one sheet regroup alike.
    regroup.joined.sort();
    regroup.joined.dedup();
    regroup.split.sort();
    regroup.split.dedup();
    ProjectRegroup {
        regroup,
        sheets: sheets.into_iter().collect(),
    }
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

/// [`regroup_refusal`] for the nets of the project, naming their sheets.
pub(super) fn project_regroup_refusal(
    target: TextTarget,
    value: &str,
    project: &ProjectRegroup,
) -> String {
    format!(
        "renaming the {} to {value} would {} of the project, on the sheets {}; pass \
         allow_merge=true to merge on purpose (see docs/CLI.md, \"Why allow_merge\")",
        object_word(target),
        regroup_text(&project.regroup),
        project.sheets.join(", ")
    )
}

/// [`regroup_json`] for the nets of the project, with `"sheets"`: the file
/// names of the sheets they sit on.
pub(super) fn project_regroup_json(project: &ProjectRegroup) -> Value {
    let mut out = regroup_json(&project.regroup);
    out["sheets"] = json!(project.sheets);
    out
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
