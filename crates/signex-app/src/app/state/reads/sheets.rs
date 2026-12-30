//! What one query knows of a project's sheets: which open ones it may take,
//! and what the reads of the others landed as. An open sheet always counts as
//! it is held; a landed one only while its file is not open.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_net::assemble::assemble_sheets;
use signex_types::path_key::CaseFold;
use signex_types::project::ProjectLibSymbols;
use signex_types::schematic::SchematicSheet;

use super::Wanted;
use crate::app::core::project::paths::{path_key_with, project_pages, project_root_sheet_path};
use crate::app::project_bodies::body_table_path;
use crate::app::state::{DocumentState, LoadedProject};
use crate::app::unread_sheets::UnreadReason;

/// The sheets of an answer by path key.
pub(super) type TakenSheets = HashMap<String, TakenSheet>;

/// One sheet of an answer.
pub(super) enum TakenSheet {
    /// As it is held or was read.
    Whole(Arc<SchematicSheet>),
    /// Read, but its symbol bodies were nowhere: unread for the answer, while
    /// the sheets it places still count.
    WithoutBodies(Arc<SchematicSheet>),
    Unread(UnreadReason),
}

/// What one query probed and read so far. Keys are `path_key_with(path,
/// fold)`, as in the walk, so one file under two spellings is read once.
#[derive(Debug)]
pub(crate) struct SheetReads {
    fold: CaseFold,
    landed: HashMap<String, Landed>,
    /// The symbol bodies of a project file; `None` when it gave none.
    bodies: HashMap<String, Option<Arc<ProjectLibSymbols>>>,
    /// The open sheets asked about, and whether the caller may take each.
    probed: HashMap<String, bool>,
}

/// What the read of one sheet landed as.
#[derive(Debug, Clone)]
enum Landed {
    Sheet(Arc<SchematicSheet>),
    /// Parsed; its symbol bodies are in the project file named here.
    WaitsForBodies(Arc<SchematicSheet>, PathBuf),
    /// Parsed; its symbol bodies are nowhere.
    WithoutBodies(Arc<SchematicSheet>),
    Unread(UnreadReason),
}

/// What there is at a path the walk reaches.
enum Found<'a> {
    Sheet(&'a SchematicSheet),
    WaitsForBodies(&'a SchematicSheet, &'a Path),
    Unread,
    /// Open, and not asked about yet.
    Unprobed,
    /// Not open and not read yet.
    Unknown,
}

/// What a walk over the sheets known so far met.
#[derive(Default)]
struct Walked {
    unprobed: Vec<PathBuf>,
    wanted: Vec<Wanted>,
    /// The path of every sheet it reached.
    reached: Vec<PathBuf>,
}

/// The sheet the walk of `project` starts from: its declared root, else its
/// first page.
pub(super) fn first_sheet(project: &LoadedProject) -> Option<PathBuf> {
    project_root_sheet_path(project).or_else(|| project_pages(Some(project)).into_iter().next())
}

/// The open sheets `project` owns, reached by a walk or not.
pub(super) fn owned_open_sheets(docs: &DocumentState, project: &LoadedProject) -> Vec<PathBuf> {
    let is_owned = |path: &&PathBuf| {
        docs.document_project(path)
            .is_some_and(|owner| owner.id == project.id)
    };
    docs.engines.keys().filter(is_owned).cloned().collect()
}

impl SheetReads {
    /// Nothing probed or read yet, under the project's key rules `fold`.
    pub(crate) fn new(fold: CaseFold) -> Self {
        Self {
            fold,
            landed: HashMap::new(),
            bodies: HashMap::new(),
            probed: HashMap::new(),
        }
    }

    /// Whether nothing was probed or read yet.
    pub(crate) fn is_empty(&self) -> bool {
        self.landed.is_empty() && self.bodies.is_empty() && self.probed.is_empty()
    }

    pub(crate) fn fold(&self) -> CaseFold {
        self.fold
    }

    pub(super) fn key(&self, path: &Path) -> String {
        path_key_with(path, self.fold)
    }

    /// The open sheets of `project` that were not asked about yet.
    pub(crate) fn unprobed(&self, docs: &DocumentState, project: &LoadedProject) -> Vec<PathBuf> {
        let owned = owned_open_sheets(docs, project);
        let mut unprobed = self.walk(docs, project).unprobed;
        unprobed.extend(owned);
        unprobed.retain(|path| !self.probed.contains_key(&self.key(path)));
        unprobed.sort();
        unprobed.dedup();
        unprobed
    }

    /// Whether the caller may take each of these open sheets.
    pub(crate) fn note_probed(&mut self, probed: impl IntoIterator<Item = (PathBuf, bool)>) {
        for (path, may_take) in probed {
            self.probed.insert(self.key(&path), may_take);
        }
    }

    /// What is still to be read before every sheet of `project` is known,
    /// sorted by path.
    pub(super) fn wanted(&self, docs: &DocumentState, project: &LoadedProject) -> Vec<Wanted> {
        let mut wanted = self.walk(docs, project).wanted;
        wanted.sort_by(|a, b| a.path().cmp(b.path()));
        // Several sheets may name one project file.
        let mut seen = HashSet::new();
        wanted.retain(|wanted| seen.insert(self.key(wanted.path())));
        wanted
    }

    /// The read of the sheet at `path` landed. One that waits for its symbol
    /// bodies takes them from the open `project`, else from the project file
    /// it names.
    pub(crate) fn land_sheet(
        &mut self,
        project: &LoadedProject,
        path: &Path,
        read: Result<SchematicSheet, UnreadReason>,
    ) {
        let landed = match read {
            Err(reason) => Landed::Unread(reason),
            Ok(sheet) => land(project, path, sheet),
        };
        self.landed.insert(self.key(path), landed);
        self.give_bodies();
    }

    /// The read of the project file at `path` landed: the bodies it holds,
    /// or `None` when it gives none.
    pub(crate) fn land_bodies(&mut self, path: &Path, bodies: Option<Arc<ProjectLibSymbols>>) {
        self.bodies.insert(self.key(path), bodies);
        self.give_bodies();
    }

    /// Settle every sheet whose project file was read.
    fn give_bodies(&mut self) {
        for landed in self.landed.values_mut() {
            let Landed::WaitsForBodies(sheet, named) = &*landed else {
                continue;
            };
            if let Some(bodies) = self.bodies.get(&path_key_with(named, self.fold)) {
                *landed = with_bodies(sheet, bodies.as_deref());
            }
        }
    }

    /// The sheets for an answer: the open ones as they are held now, the
    /// others as they landed. Called once nothing is wanted any more.
    pub(super) fn taken(&self, docs: &DocumentState, project: &LoadedProject) -> TakenSheets {
        let open = self.open_sheets(docs);
        let mut paths = self.walk(docs, project).reached;
        paths.extend(owned_open_sheets(docs, project));
        let mut taken = TakenSheets::new();
        for path in paths {
            let key = self.key(&path);
            let sheet = match (open.get(&key), self.landed.get(&key)) {
                (Some(_), _) if self.probed.get(&key) != Some(&true) => {
                    TakenSheet::Unread(UnreadReason::Refused)
                }
                (Some(sheet), _) => TakenSheet::Whole(Arc::new((*sheet).clone())),
                (None, Some(Landed::Sheet(sheet))) => TakenSheet::Whole(Arc::clone(sheet)),
                (None, Some(Landed::WithoutBodies(sheet))) => {
                    TakenSheet::WithoutBodies(Arc::clone(sheet))
                }
                (None, Some(Landed::Unread(reason))) => TakenSheet::Unread(*reason),
                (None, Some(Landed::WaitsForBodies(..)) | None) => continue,
            };
            taken.insert(key, sheet);
        }
        taken
    }

    fn open_sheets<'a>(&self, docs: &'a DocumentState) -> HashMap<String, &'a SchematicSheet> {
        (docs.engines.iter())
            .map(|(path, engine)| (self.key(path), engine.document()))
            .collect()
    }

    fn find<'a>(&'a self, open: &HashMap<String, &'a SchematicSheet>, path: &Path) -> Found<'a> {
        let key = self.key(path);
        if let Some(&sheet) = open.get(&key) {
            return match self.probed.get(&key) {
                Some(true) => Found::Sheet(sheet),
                Some(false) => Found::Unread,
                None => Found::Unprobed,
            };
        }
        match self.landed.get(&key) {
            Some(Landed::Sheet(sheet) | Landed::WithoutBodies(sheet)) => Found::Sheet(sheet),
            Some(Landed::WaitsForBodies(sheet, named)) => Found::WaitsForBodies(sheet, named),
            Some(Landed::Unread(_)) => Found::Unread,
            None => Found::Unknown,
        }
    }

    /// Walk the project down from its first sheet and its pages, as far as
    /// the sheets are known.
    fn walk(&self, docs: &DocumentState, project: &LoadedProject) -> Walked {
        let mut walked = Walked::default();
        let Some(first) = first_sheet(project) else {
            return walked;
        };
        let open = self.open_sheets(docs);
        let load = |path: &Path| -> Result<Option<SchematicSheet>, UnreadReason> {
            walked.reached.push(path.to_path_buf());
            Ok(match self.find(&open, path) {
                Found::Sheet(sheet) => Some(references_of(sheet)),
                Found::WaitsForBodies(sheet, named) => {
                    walked.wanted.push(Wanted::Bodies(named.to_path_buf()));
                    Some(references_of(sheet))
                }
                Found::Unread => None,
                Found::Unprobed => {
                    walked.unprobed.push(path.to_path_buf());
                    None
                }
                Found::Unknown => {
                    walked.wanted.push(Wanted::Sheet(path.to_path_buf()));
                    None
                }
            })
        };
        assemble_sheets(
            load,
            &project_pages(Some(project)),
            &first,
            self.fold,
            |_| {},
        );
        walked
    }
}

/// `sheet` with its child sheets alone, which is all a walk follows.
pub(super) fn references_of(sheet: &SchematicSheet) -> SchematicSheet {
    SchematicSheet {
        child_sheets: sheet.child_sheets.clone(),
        ..Default::default()
    }
}

/// The parsed `sheet` read from `path`, with its symbol bodies if the open
/// `project` holds them.
fn land(project: &LoadedProject, path: &Path, mut sheet: SchematicSheet) -> Landed {
    let data = &project.data;
    let is_whole = !sheet.unknown.bodies_pending
        || (data.gives_bodies() && data.lib_symbols.hydrate(&mut sheet));
    if is_whole {
        return Landed::Sheet(Arc::new(sheet));
    }
    let pointer = sheet.unknown.body_table.as_deref();
    match pointer.and_then(|pointer| body_table_path(path, pointer)) {
        Some(named) => Landed::WaitsForBodies(Arc::new(sheet), named),
        None => Landed::WithoutBodies(Arc::new(sheet)),
    }
}

fn with_bodies(sheet: &Arc<SchematicSheet>, bodies: Option<&ProjectLibSymbols>) -> Landed {
    let mut whole = SchematicSheet::clone(sheet);
    if bodies.is_some_and(|bodies| bodies.hydrate(&mut whole)) {
        Landed::Sheet(Arc::new(whole))
    } else {
        Landed::WithoutBodies(Arc::clone(sheet))
    }
}
