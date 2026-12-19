//! What a rename did to the project's nets (#4071): the new name can be in
//! use already, which joins two nets, and a sheet entry or bus member can keep
//! the old one, which splits the net. The rename goes through either way and
//! Messages says so. Judged on the netlist before and after the write
//! (`signex_net::project_net_regroups`), on a worker, once per rename. Rule:
//! `docs/NET_NAMING.md`, "Renaming a rail".

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_i18n::{I18n, ids, t};
use signex_net::{NetMember, NetMemberKind, NetRegroups, ProjectGraph, assemble};
use signex_types::schematic::{LabelType, SchematicSheet, same_net_name};

use super::{RailCheck, RailNets, RailRead, RailRename, RailRenameMsg};
use crate::app::path_op_jobs::run_blocking;
use crate::app::project_sheets::{project_graph_quiet, resolve_netlist_root_for, sheet_key_with};
use crate::app::saved_channel_naming::SavedChannelNaming;
use crate::app::state::project_case::fold_of;
use crate::app::{Message, Signex};

/// The file name of `path`, or the path itself when it has none.
pub(super) fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// The whole of a loose sheet's rename: that sheet. The sheets it places are
/// not read, so they are missing from the net check.
pub(super) fn loose_read(app: &Signex, sheet: &Path) -> RailRead {
    let engine = app.document_state.engines.get(sheet);
    let placed: BTreeSet<String> = (engine.into_iter())
        .flat_map(|e| &e.document().child_sheets)
        .map(|child| child.filename.clone())
        .collect();
    RailRead {
        open: vec![sheet.to_path_buf()],
        listed: HashMap::from([(sheet.to_path_buf(), sheet.to_path_buf())]),
        missing: placed.into_iter().collect(),
        ..RailRead::default()
    }
}

/// The check of a rename about to be written: the project as `read`, its open
/// sheets as they are now.
pub(super) fn check_before(app: &Signex, rename: &RailRename, read: &Arc<RailRead>) -> RailCheck {
    let docs = &app.document_state;
    let project = docs.document_project(&rename.sheet);
    let before = (read.listed.iter())
        .filter_map(|(held, listed)| {
            let engine = docs.engines.get(held)?;
            Some((listed.clone(), engine.document().clone()))
        })
        .collect();
    let base = match project {
        Some(project) => Some(project.dir().to_path_buf()),
        None => rename.sheet.parent().map(Path::to_path_buf),
    };
    let naming = project.and_then(|p| SavedChannelNaming::of(&p.data).readable().cloned());
    RailCheck {
        rename: rename.clone(),
        read: Arc::clone(read),
        before,
        after: HashMap::new(),
        root: resolve_netlist_root_for(docs, &rename.sheet),
        base,
        fold: fold_of(project),
        naming: naming.unwrap_or_default(),
    }
}

/// Queue `check` with the sheets of `edited`, now written.
pub(super) fn queue_check(app: &mut Signex, mut check: RailCheck, edited: &BTreeMap<PathBuf, ()>) {
    let docs = &app.document_state;
    for path in edited.keys() {
        let held = app.resolve_held_spelling(path.clone());
        let listed = check.read.listed.get(path).unwrap_or(path).clone();
        if let Some(engine) = docs.engines.get(&held) {
            check.after.insert(listed, engine.document().clone());
        }
    }
    app.document_state.queue_rail_check(check);
}

/// Compare the nets of every rename that finished since the last message. Run
/// by the update loop, like `start_rail_rename`.
pub(crate) fn start_rail_net_checks(app: &mut Signex) -> Task<Message> {
    let checks = app.document_state.take_rail_checks();
    Task::batch(checks.into_iter().map(|check| {
        let rename = check.rename.clone();
        Task::perform(run_blocking(move || compare(check)), move |result| {
            let nets = result.unwrap_or_else(|why| RailNets {
                rename,
                missing: Vec::new(),
                sheet_names: HashMap::new(),
                regroups: Err(why),
            });
            Message::from(RailRenameMsg::NetsCompared(Arc::new(nets)))
        })
    }))
}

/// The worker half: the two stitches of `check`, compared.
fn compare(check: RailCheck) -> RailNets {
    let read = &check.read;
    let mut sheets: HashMap<PathBuf, SchematicSheet> = (read.loaded.iter())
        .chain(&read.others)
        .map(|(path, sheet)| (path.clone(), sheet.clone()))
        .collect();
    sheets.extend(check.before);
    let base = check.base.as_deref();
    let graph_of = |sheets: &HashMap<PathBuf, SchematicSheet>| {
        project_graph_quiet(sheets, base, Some(&check.root), check.fold)
    };
    let before = graph_of(&sheets);
    sheets.extend(check.after);
    let after = graph_of(&sheets);

    let root = sheet_key_with(&check.root, base, check.fold);
    let mut missing = read.missing.clone();
    if missing.is_empty() && !before.sheets.contains_key(&root) {
        missing.push(file_name(&check.root));
    }
    let roots = assemble::project_roots(root, &read.pages_outside, &before, base, check.fold);
    let regroups = signex_net::project_net_regroups(
        &ProjectGraph {
            sheets: &before.sheets,
            resolved: &before.resolved,
            roots: &roots,
        },
        &ProjectGraph {
            sheets: &after.sheets,
            resolved: &after.resolved,
            roots: &roots,
        },
        &check.naming,
    );
    RailNets {
        rename: check.rename,
        missing,
        sheet_names: (after.paths.iter())
            .map(|(key, path)| (key.clone(), file_name(path)))
            .collect(),
        regroups: Ok(regroups),
    }
}

/// Write what the comparison found in Messages; nothing for a plain rename.
pub(super) fn say_nets(app: &Signex, nets: &RailNets) {
    for warning in warnings(&app.ui_state.i18n, nets) {
        crate::diagnostics::log_worded_warning(warning);
    }
}

fn warnings(i18n: &I18n, nets: &RailNets) -> Vec<String> {
    let (old, new) = (nets.rename.old.as_str(), nets.rename.new.as_str());
    let mut out = Vec::new();
    match &nets.regroups {
        Ok(regroups) => {
            out.extend(joined(i18n, &nets.rename, regroups));
            out.extend(split(i18n, nets, regroups));
        }
        Err(why) => out.push(
            t!(i18n, ids::PROPERTIES_RAIL_NETS_UNCHECKED,
                "old" => old, "new" => new, "why" => why.as_str())
            .into_string(),
        ),
    }
    if !nets.missing.is_empty() {
        let sheets = nets.missing.join(", ");
        out.push(
            t!(i18n, ids::PROPERTIES_RAIL_NETS_SHEETS_MISSING,
                "old" => old, "new" => new, "sheets" => sheets.as_str())
            .into_string(),
        );
    }
    out
}

/// The warning for the nets that are one net now: each group's old names.
fn joined(i18n: &I18n, rename: &RailRename, regroups: &NetRegroups) -> Option<String> {
    let groups: BTreeSet<String> = (regroups.joins.iter())
        .map(|join| join.from.join(", "))
        .collect();
    (!groups.is_empty()).then(|| {
        let nets = groups.into_iter().collect::<Vec<_>>().join("; ");
        t!(i18n, ids::PROPERTIES_RAIL_JOINED_NETS,
            "old" => rename.old.as_str(),
            "new" => rename.new.as_str(),
            "nets" => nets.as_str())
        .into_string()
    })
}

/// The warning for the nets that came apart, with the labels and sheet pins
/// on them that still have the old name.
fn split(i18n: &I18n, check: &RailNets, regroups: &NetRegroups) -> Option<String> {
    if regroups.splits.is_empty() {
        return None;
    }
    let (old, new) = (check.rename.old.as_str(), check.rename.new.as_str());
    let (mut nets, mut left) = (BTreeSet::new(), BTreeSet::new());
    for split in &regroups.splits {
        let into: Vec<&str> = split.into.iter().map(|net| net.name.as_str()).collect();
        nets.insert(
            t!(i18n, ids::PROPERTIES_RAIL_SPLIT_NET,
                "net" => split.from.as_str(),
                "nets" => into.join(", ").as_str())
            .into_string(),
        );
        let members = split.into.iter().flat_map(|net| &net.members);
        left.extend(members.filter_map(|m| left_behind(i18n, check, m)));
    }
    let nets = nets.into_iter().collect::<Vec<_>>().join("; ");
    let left = left.into_iter().collect::<Vec<_>>().join(", ");
    let text = if left.is_empty() {
        t!(i18n, ids::PROPERTIES_RAIL_SPLIT_NETS,
            "old" => old, "new" => new, "nets" => nets.as_str())
    } else {
        t!(i18n, ids::PROPERTIES_RAIL_SPLIT_NETS_LEFT,
            "old" => old, "new" => new, "nets" => nets.as_str(), "left" => left.as_str())
    };
    Some(text.into_string())
}

/// `member` as the warning names it, when it still has the rail's old name.
fn left_behind(i18n: &I18n, check: &RailNets, member: &NetMember) -> Option<String> {
    let id = match member.kind {
        NetMemberKind::SheetPin { .. } => ids::PROPERTIES_RAIL_LEFT_SHEET_PIN,
        NetMemberKind::Label(LabelType::Hierarchical) => ids::PROPERTIES_RAIL_LEFT_SHEET_ENTRY,
        NetMemberKind::Label(_) => ids::PROPERTIES_RAIL_LEFT_LABEL,
        _ => return None,
    };
    let sheet = (check.sheet_names.get(&member.sheet))
        .map_or_else(|| member.sheet.as_str(), String::as_str);
    same_net_name(&member.text, &check.rename.old)
        .then(|| t!(i18n, id, "name" => member.text.trim(), "sheet" => sheet).into_string())
}
