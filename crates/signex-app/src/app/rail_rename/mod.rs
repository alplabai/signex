//! Renaming a power port renames its rail (mockup row 45): everything the
//! netlist joins to the rail by name changes in one undo group, so no name is
//! left behind to split the net (#4071). That is every power port, power label
//! and Port (global label) of the name on the project's sheets, and the local
//! net labels of the name on a sheet that has one of those. Names are matched
//! by the netlist's join key. A local label on a sheet without one is that
//! sheet's own net and keeps its name, as does a sheet entry. Rule:
//! `docs/NET_NAMING.md`, "Renaming a rail".
//!
//! A sheet of a loose document is the whole rail and changes at once. In a
//! project the closed sheets are read off the UI thread and stated again, then
//! `write_sheets_as_group` changes every sheet in one `update`, all or nothing.
//! The read waits until the project is of one state, and starts again when a
//! branch switch or a reload came before the write, at most 30 seconds in all.
//! A closed sheet is left unsaved in a tabless engine; nothing is written to
//! disk. A sheet that cannot be read refuses the rename, because it may hold a
//! part of the rail. After the write, `nets` compares the project's nets off
//! the UI thread and warns when the rename joined or split any.

mod apply;
mod nets;
#[cfg(test)]
mod tests;

pub(crate) use nets::start_rail_net_checks;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use signex_engine::{Command, TextTarget};
use signex_i18n::{MessageId, Translatable, ids};
use signex_types::schematic::{LabelType, SchematicSheet, net_join_key, same_net_name};

use crate::app::Message;
use crate::app::command::queries::ReadHold;
pub(crate) use crate::app::core::rail_rename::{RailCheck, RailRead, RailRename};
use crate::app::project_sheets::{ProjectSheetPlan, fold_key};
use crate::app::sheet_write::SheetWriteRefusal;

/// Reads a rename may start before it gives up on sheets that keep changing.
const MAX_READS: u8 = 3;

/// What finished off the UI thread for the running rename.
#[derive(Debug, Clone)]
pub enum RailRenameMsg {
    /// The project's sheets were read, in the state `hold` is of.
    Read {
        job: u64,
        hold: ReadHold,
        result: Result<Arc<RailRead>, String>,
    },
    /// The closed sheets holding the rail were stated again.
    DiskChecked {
        job: u64,
        hold: ReadHold,
        result: Result<Vec<PathBuf>, String>,
    },
    /// The nets before and after a finished rename were compared.
    NetsCompared(Arc<RailNets>),
}

/// What a finished rename did to the project's nets.
#[derive(Debug)]
pub struct RailNets {
    rename: RailRename,
    /// Sheets the comparison could not read.
    missing: Vec<String>,
    /// The file name of each sheet compared.
    sheet_names: HashMap<signex_net::SheetKey, String>,
    regroups: Result<signex_net::NetRegroups, String>,
}

impl From<RailRenameMsg> for Message {
    fn from(msg: RailRenameMsg) -> Self {
        Self::Edit(crate::app::EditMsg::RailRename(msg))
    }
}

/// Why a rename changed nothing.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RailProblem {
    /// Its project did not come to one state in time (#4445), in these words.
    Unsettled(Translatable),
    EmptyName,
    PortGone,
    Stale,
    ReadFailed(String),
    Unreadable(PathBuf),
    Shared(PathBuf),
    Busy(PathBuf),
    ReadOnly(PathBuf),
    NotLoaded(PathBuf),
    NotChanged(PathBuf),
}

impl From<SheetWriteRefusal> for RailProblem {
    fn from(refusal: SheetWriteRefusal) -> Self {
        match refusal {
            SheetWriteRefusal::Busy(path) => Self::Busy(path),
            SheetWriteRefusal::ReadOnly(path) => Self::ReadOnly(path),
            SheetWriteRefusal::NotLoaded(path) => Self::NotLoaded(path),
            SheetWriteRefusal::NotChanged(path) => Self::NotChanged(path),
        }
    }
}

impl RailProblem {
    /// The reason, for the end of the refusal.
    fn why(&self) -> Translatable {
        let shown = |path: &PathBuf| path.display().to_string();
        let (id, path): (MessageId, String) = match self {
            Self::Unsettled(why) => return why.clone(),
            Self::EmptyName => (ids::PROPERTIES_RAIL_WHY_EMPTY, String::new()),
            Self::PortGone => (ids::PROPERTIES_RAIL_WHY_PORT_GONE, String::new()),
            Self::Stale => (ids::PROPERTIES_RAIL_WHY_STALE, String::new()),
            Self::ReadFailed(why) => (ids::PROPERTIES_RAIL_WHY_READ_FAILED, why.clone()),
            Self::Unreadable(p) => (ids::PROPERTIES_RAIL_WHY_UNREADABLE, shown(p)),
            Self::Shared(p) => (ids::PROPERTIES_RAIL_WHY_SHARED, shown(p)),
            Self::Busy(p) => (ids::PROPERTIES_RAIL_WHY_BUSY, shown(p)),
            Self::ReadOnly(p) => (ids::PROPERTIES_RAIL_WHY_READ_ONLY, shown(p)),
            Self::NotLoaded(p) => (ids::PROPERTIES_RAIL_WHY_NOT_LOADED, shown(p)),
            Self::NotChanged(p) => (ids::PROPERTIES_RAIL_WHY_NOT_CHANGED, shown(p)),
        };
        Translatable::new(id).arg("path", path)
    }
}

/// The edits that rename the rail `old` on `sheet`: its power ports and the
/// labels that join them by name (`signex_net::label_joins_by_name`). A power
/// flag names no net, so it is not part of a rail. A port that names no net now
/// (under a Compile Mask, or only touching another port) still changes, as the
/// port typed on must.
pub(crate) fn rail_commands(sheet: &SchematicSheet, old: &str, new: &str) -> Vec<Command> {
    // A blank name is no net: equal blanks are not one rail.
    if net_join_key(old).is_none() {
        return Vec::new();
    }
    let locals_join = local_labels_join(sheet, old);
    let ports = (sheet.symbols.iter())
        .filter(|s| {
            s.is_power && !signex_net::is_power_flag(&s.lib_id) && same_net_name(&s.value, old)
        })
        .map(|s| TextTarget::SymbolValue(s.uuid));
    let labels = (sheet.labels.iter())
        .filter(|l| same_net_name(&l.text, old) && signex_net::label_joins_by_name(l.label_type))
        .filter(|l| locals_join || l.label_type != LabelType::Net)
        .map(|l| TextTarget::Label(l.uuid));
    ports
        .chain(labels)
        .map(|target| Command::UpdateText {
            target,
            value: new.to_string(),
        })
        .collect()
}

/// Whether the local net labels `rail` of `sheet` are on the rail: the sheet,
/// read with its Compile Masks applied as the netlist reads it, has a
/// name-carrying power port, a power label or a Port of that name. Without
/// one they are the sheet's own net. Worked out only when there is one.
fn local_labels_join(sheet: &SchematicSheet, rail: &str) -> bool {
    (sheet.labels.iter()).any(|l| l.label_type == LabelType::Net && same_net_name(&l.text, rail))
        && signex_net::names_net_globally(&signex_net::compile_masked(sheet), rail)
}

/// Whether `sheet` holds a part of the rail `old`. A Port alone does: it joins
/// the rail from any sheet.
fn holds_rail(sheet: &SchematicSheet, old: &str) -> bool {
    !rail_commands(sheet, old, old).is_empty()
}

/// The disk half: the project's sheets, copies of the closed ones holding the
/// rail with the stamps they were read at, and what the net check needs.
fn read_rail(plan: &ProjectSheetPlan, open: &HashSet<PathBuf>, old: &str) -> RailRead {
    let fold = plan.fold();
    let held: HashMap<String, &PathBuf> = open.iter().map(|p| (fold_key(p, fold), p)).collect();
    let (set, mut read_stamps) = plan.assemble_stamped_by_fold();
    let absent = set.absent.iter().map(|path| nets::file_name(path));
    let refused = set.refused.iter().map(|child| child.reference.clone());
    let mut read = RailRead {
        unreadable: set.unreadable,
        pages_outside: set.pages_outside_the_hierarchy,
        missing: absent.chain(refused).collect(),
        ..RailRead::default()
    };
    for (path, sheet) in set.sheets {
        // The engine's spelling: the walk has the sheet symbol's.
        if let Some(held_path) = held.get(&fold_key(&path, fold)) {
            read.open.push((*held_path).clone());
            read.listed.insert((*held_path).clone(), path);
        } else if holds_rail(&sheet, old) {
            let stamp = read_stamps.remove(&path).flatten();
            read.stamps.insert(path.clone(), stamp);
            read.loaded.insert(path, sheet);
        } else {
            read.others.insert(path, sheet);
        }
    }
    read
}
