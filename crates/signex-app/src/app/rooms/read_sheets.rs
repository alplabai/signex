//! What the read behind Create Rooms from Sheets found (#2457): the sheets
//! that get a room, and the sheets that could not be read, each with whether
//! the rooms need it. Rules: `docs/PCB_ROOMS.md`, "Create Rooms from Sheets".

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use signex_engine::pcb::rooms::SheetMembers;
use signex_types::schematic::SchematicSheet;

use crate::app::design_read::DesignGraph;
use crate::app::document_ids::NotReadable;
use crate::app::project_sheets::{
    KeptOut, ProjectSheetPlan, ProjectSheetSet, lexically_normalize, resolve_child_reference_quiet,
};
use crate::app::state::commands::rooms_from_sheets::{RoomSheets, UnreadSheet, UnreadWhy};
use crate::app::state::scope::path_key_with;
use crate::app::unread_sheets::{self, UnreadReason};
use crate::headless::MAX_FILE_BYTES;

/// How much the asker is told of a sheet that could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Told {
    /// Why, in full: a person.
    InFull,
    /// The cause as a fixed word: a headless run and an agent. Two causes
    /// share `refused`, so those are said as to a person ([`said_to_all`]).
    Cause,
}

/// Blocking: the sheets placed directly under a top sheet, each with every
/// placement in design order; a sheet placed twice is one entry with two
/// placements. None while a sheet the rooms need is unread. The same read
/// for every asker: one in the project folder `project_dir` and within the
/// size limit ([`ProjectSheetPlan::assemble_inside`]); only the words differ.
pub(super) fn read(
    plan: &ProjectSheetPlan,
    project_dir: &Path,
    told: Told,
) -> Result<RoomSheets, String> {
    let (set, kept_out) = plan.assemble_inside(project_dir);
    let unread = unread_sheets(&set, &kept_out, told);
    if unread.iter().any(|sheet| sheet.needed) {
        return Ok(RoomSheets {
            placed: Vec::new(),
            unread,
        });
    }
    let design = DesignGraph::read(&set, project_dir)?;
    let mut placed: Vec<SheetMembers> = Vec::new();
    for (placement, _, file) in design.placed() {
        if placement.chain().len() != 1 {
            continue;
        }
        let text = |p: Option<&OsStr>| {
            p.map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let (name, file) = (text(file.file_stem()), text(file.file_name()));
        match placed.iter_mut().find(|s| s.file == file) {
            Some(sheet) => sheet.placements.push(placement),
            None => placed.push(SheetMembers {
                name,
                file,
                placements: vec![placement],
            }),
        }
    }
    Ok(RoomSheets { placed, unread })
}

/// `unread` as a command answer lists it: `{"path", "reason"}`, and `size`
/// and `limit` for one refused for its size.
pub(super) fn answered(unread: &UnreadSheet) -> serde_json::Value {
    let as_read = || PathBuf::from(&unread.sheet);
    let (path, reason) = match &unread.why {
        UnreadWhy::Missing => (as_read(), UnreadReason::Missing),
        UnreadWhy::Unreadable { cause, .. } => (as_read(), *cause),
        UnreadWhy::OutsideFolder { parent } => {
            let folder = Path::new(parent).parent().unwrap_or(Path::new(""));
            let path = lexically_normalize(&folder.join(&unread.sheet));
            (path, UnreadReason::OutsideProject)
        }
    };
    unread_sheets::UnreadSheet::new(path, reason).to_json()
}

/// Whether [`in_full`] is said to every asker: the word `refused` alone does
/// not say why, and the sentence quotes neither the file nor the system.
fn said_to_all(why: &NotReadable) -> bool {
    matches!(why, NotReadable::Outside(_) | NotReadable::NotAFile(_))
}

/// Why a file may not be read, for a person. It follows the sheet's name.
fn in_full(why: &NotReadable) -> String {
    match why {
        NotReadable::NoFolder(why) => {
            format!("could not be read (the project folder cannot be read: {why})")
        }
        NotReadable::Unresolved(_) => "could not be read (it could not be looked at)".to_string(),
        NotReadable::NotThere(_) => "is not there".to_string(),
        NotReadable::Outside(_) => {
            "is outside the project folder, or is a link out of it, so it is not read".to_string()
        }
        NotReadable::NotAFile(_) => "could not be read (not a regular file)".to_string(),
        NotReadable::TooLarge { bytes, .. } => {
            format!("could not be read ({bytes} bytes, the limit is {MAX_FILE_BYTES} bytes)")
        }
    }
}

/// The sheets of the project that the read behind `set` could not take;
/// `kept_out` are those it was not allowed to read, each with why.
fn unread_sheets(set: &ProjectSheetSet, kept_out: &KeptOut, told: Told) -> Vec<UnreadSheet> {
    let levels = Levels::of(set);
    let shown = |path: &Path| path.display().to_string();
    let missing = set.absent.iter().map(|path| UnreadSheet {
        sheet: shown(path),
        why: UnreadWhy::Missing,
        needed: levels.needs(path),
    });
    let unreadable = set.unreadable.iter().map(|(path, readers_text)| {
        let refusal = kept_out.get(path);
        let in_words = told == Told::InFull || refusal.is_some_and(said_to_all);
        let (cause, detail) = match refusal {
            Some(why) => (UnreadReason::of_refusal(why), in_full(why)),
            None => {
                let cause = set.unreadable_causes.get(path).copied();
                (UnreadReason::of_cause(cause), readers_text.clone())
            }
        };
        UnreadSheet {
            sheet: shown(path),
            why: UnreadWhy::Unreadable {
                cause,
                detail: in_words.then_some(detail),
            },
            needed: levels.needs(path),
        }
    });
    let outside = set.refused.iter().map(|refused| UnreadSheet {
        sheet: refused.reference.clone(),
        why: UnreadWhy::OutsideFolder {
            parent: shown(&refused.parent),
        },
        needed: levels.needs_a_child_of(&refused.parent),
    });
    missing.chain(unreadable).chain(outside).collect()
}

/// Where the sheets of a set stand, by path key. A top sheet is the root, or
/// a page the project lists that the root does not reach: the sheets placed
/// directly under one get a room.
struct Levels<'a> {
    set: &'a ProjectSheetSet,
    top: HashSet<String>,
    /// Placed directly under a top sheet that gives rooms.
    under_top: HashSet<String>,
    /// For each sheet reached from a top sheet, read or not: the other top
    /// sheets that give rooms, the root included. Not read, it may place one
    /// of them, whose sheets are then a level deeper and get no room
    /// (`signex_net`'s `order_roots`, which does not pin the root).
    other_tops: HashMap<String, HashSet<String>>,
}

impl<'a> Levels<'a> {
    fn of(set: &'a ProjectSheetSet) -> Self {
        let key = |path: &Path| path_key_with(path, set.fold);
        let children: HashMap<String, Vec<String>> = (set.sheets.iter())
            .map(|(path, sheet)| (key(path), children_of(set, path, sheet)))
            .collect();
        let placed_by = |sheet: &String| children.get(sheet).cloned().unwrap_or_default();

        let reached_from = |sheet: &String| {
            let mut reached: HashSet<String> = HashSet::new();
            let mut next = placed_by(sheet);
            while let Some(sheet) = next.pop() {
                if reached.insert(sheet.clone()) {
                    next.extend(placed_by(&sheet));
                }
            }
            reached
        };

        let root: Vec<String> = set.root.iter().map(|path| key(path)).collect();
        let under_root: HashSet<String> = root.iter().flat_map(reached_from).collect();
        // A page not read is listed here also when a sheet places it.
        let pages: Vec<String> = (set.pages_outside_the_hierarchy.iter())
            .map(|path| key(path))
            .filter(|page| !root.contains(page) && !under_root.contains(page))
            .collect();
        let top: HashSet<String> = root.into_iter().chain(pages).collect();
        let below: HashMap<&String, HashSet<String>> = (top.iter())
            .map(|sheet| (sheet, reached_from(sheet)))
            .collect();
        let is_below =
            |sheet: &String, other: &String| other != sheet && below[other].contains(sheet);
        // Below a top sheet that none reaches: walked as its child, always.
        // Pages that only place each other stay, for one of them is a top.
        let gives_none = |sheet: &String| {
            let mut first = top.iter().filter(|t| !top.iter().any(|o| is_below(t, o)));
            first.any(|other| is_below(sheet, other))
        };
        let giving: Vec<&String> = (top.iter())
            .filter(|sheet| !placed_by(sheet).is_empty() && !gives_none(sheet))
            .collect();
        let under_top = (giving.iter()).flat_map(|sheet| placed_by(sheet)).collect();
        let mut other_tops: HashMap<String, HashSet<String>> = HashMap::new();
        for (sheet, reached) in below {
            let others: Vec<&String> = (giving.iter().copied())
                .filter(|top| *top != sheet)
                .collect();
            for deeper in reached {
                let known = other_tops.entry(deeper).or_default();
                known.extend(others.iter().copied().cloned());
            }
        }
        Self {
            set,
            top,
            under_top,
            other_tops,
        }
    }

    /// Whether the rooms need the unread sheet at `path`: a top sheet or one
    /// directly under it. Further down only when it may place another top
    /// sheet, which then lies in or below its folder, as does all it reaches
    /// (`resolve_child_reference`); else the rooms are proved the same
    /// without it, as the plan reads the board and the placements directly
    /// under a top sheet only (`docs/PCB_ROOMS.md`, "Create Rooms from
    /// Sheets").
    fn needs(&self, path: &Path) -> bool {
        let key = path_key_with(path, self.set.fold);
        // Both are path keys, so letter case follows the volume.
        let folder = Path::new(&key).parent().unwrap_or(Path::new(""));
        self.top.contains(&key)
            || self.under_top.contains(&key)
            || (self.other_tops_of(&key)).any(|top| Path::new(top).starts_with(folder))
    }

    /// [`Self::needs`] for a sheet `parent` places from outside its folder,
    /// so the folder of `parent` says nothing of what it may place.
    fn needs_a_child_of(&self, parent: &Path) -> bool {
        let key = path_key_with(parent, self.set.fold);
        // Under a top sheet it would get a room itself: needed with no other
        // top sheet there.
        self.top.contains(&key) || self.other_tops_of(&key).next().is_some()
    }

    fn other_tops_of(&self, key: &str) -> impl Iterator<Item = &String> {
        self.other_tops.get(key).into_iter().flatten()
    }
}

/// The path keys of the sheets that `sheet`, read from `path`, places.
fn children_of(set: &ProjectSheetSet, path: &Path, sheet: &SchematicSheet) -> Vec<String> {
    let folder = path.parent().unwrap_or(Path::new(""));
    (sheet.child_sheets.iter())
        .filter_map(|child| resolve_child_reference_quiet(folder, &child.filename).ok())
        .map(|child| path_key_with(&child, set.fold))
        .collect()
}
