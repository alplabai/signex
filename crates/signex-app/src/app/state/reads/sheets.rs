//! What one query knows of a project's sheets and board: which open sheets it may take,
//! and what the reads of the others landed as. An open sheet always counts as
//! it is held; a landed one only while its file is not open.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{StartPage, Wanted};
use signex_i18n_ids::Translatable;
use signex_net::assemble::assemble_sheets;
use signex_output::bom::board_left_out;
use signex_types::format::FormatError;
use signex_types::format_version::FormatVersionError;
use signex_types::path_key::CaseFold;
use signex_types::pcb::{PcbBoard, SymbolLink};
use signex_types::project::ProjectLibSymbols;
use signex_types::schematic::SchematicSheet;

use crate::app::core::project::paths::{path_key_with, project_pages};
use crate::app::project_bodies::body_table_path;
use crate::app::state::queries::project_reads::board_path;
use crate::app::state::{DocumentState, LoadedProject};
use crate::app::unread_sheets::UnreadReason;

/// The sheets of an answer by path key.
pub(super) type TakenSheets = HashMap<String, TakenSheet>;

/// What the read of a project file for its symbol bodies gave: the bodies,
/// `None` when it holds none.
pub(crate) type BodiesRead = Result<Option<Arc<ProjectLibSymbols>>, UnreadReason>;

/// Why a board was not read: the word a program reads, and what a person is
/// told, with the reader's own text for a board that does not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoardUnread {
    pub(crate) reason: UnreadReason,
    pub(crate) told: String,
}

impl From<UnreadReason> for BoardUnread {
    fn from(reason: UnreadReason) -> Self {
        Self {
            reason,
            told: reason.in_words(),
        }
    }
}

impl BoardUnread {
    /// A board whose text did not parse, with the parser's text.
    pub(crate) fn not_parsed(error: &FormatError) -> Self {
        let reason = match error {
            FormatError::Version(FormatVersionError::Newer { .. }) => UnreadReason::NewerFormat,
            _ => UnreadReason::NotABoard,
        };
        Self {
            reason,
            told: error.to_string(),
        }
    }
}

/// What the read of a board gave.
type BoardRead = Result<Arc<PcbBoard>, BoardUnread>;

/// The project file a sheet names for its symbol bodies, when it was not
/// read, and why.
pub(super) type UnreadBodies = Option<(PathBuf, UnreadReason)>;

/// One sheet of an answer.
pub(super) enum TakenSheet {
    /// As it is held or was read.
    Whole(Arc<SchematicSheet>),
    /// Read, but its symbol bodies were nowhere: unread for the answer, while
    /// the sheets it places still count.
    WithoutBodies(Arc<SchematicSheet>, UnreadBodies),
    Unread(UnreadReason),
}

/// What one query probed and read so far. Keys are `path_key_with(path,
/// fold)`, as in the walk, so one file under two spellings is read once.
#[derive(Debug)]
pub(crate) struct SheetReads {
    fold: CaseFold,
    landed: HashMap<String, Landed>,
    /// What the read of each project file named for symbol bodies gave.
    bodies: HashMap<String, BodiesRead>,
    /// The open sheets asked about, and whether the caller may take each.
    probed: HashMap<String, bool>,
    /// The boards read, or why one was not.
    boards: HashMap<String, BoardRead>,
    /// Why the closed sheets were not read at all, for a reader that goes
    /// on without them: the project folder is not bound.
    not_bound: Option<Translatable>,
}

/// What the read of one sheet landed as.
#[derive(Debug, Clone)]
enum Landed {
    Sheet(Arc<SchematicSheet>),
    /// Parsed; its symbol bodies are in the project file named here.
    WaitsForBodies(Arc<SchematicSheet>, PathBuf),
    /// Parsed; its symbol bodies are nowhere.
    WithoutBodies(Arc<SchematicSheet>, UnreadBodies),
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
    StartPage::of(project).map(|start| start.path)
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
            boards: HashMap::new(),
            not_bound: None,
        }
    }

    /// Whether nothing was probed or read yet.
    pub(crate) fn is_empty(&self) -> bool {
        self.landed.is_empty()
            && self.bodies.is_empty()
            && self.probed.is_empty()
            && self.boards.is_empty()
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
    pub(crate) fn wanted(&self, docs: &DocumentState, project: &LoadedProject) -> Vec<Wanted> {
        let mut wanted = self.walk(docs, project).wanted;
        wanted.sort_by(|a, b| a.path().cmp(b.path()));
        // Several sheets may name one project file.
        let mut seen = HashSet::new();
        wanted.retain(|wanted| seen.insert(self.key(wanted.path())));
        wanted
    }

    /// The board file of `project`, while it is not open and not read yet.
    pub(super) fn wanted_board(
        &self,
        docs: &DocumentState,
        project: &LoadedProject,
    ) -> Option<Wanted> {
        let path = board_path(project)?;
        let is_known =
            docs.pcb_board(&path).is_some() || self.boards.contains_key(&self.key(&path));
        (!is_known).then_some(Wanted::Board(path))
    }

    /// The read of the board at `path` landed.
    pub(crate) fn land_board(&mut self, path: &Path, read: BoardRead) {
        self.boards.insert(self.key(path), read);
    }

    /// The parts the board of `project` leaves out of the BOM, from the open
    /// board or the one read, or why it was not read; `None` when the project
    /// has no board.
    pub(super) fn left_out_by_board(
        &self,
        docs: &DocumentState,
        project: &LoadedProject,
    ) -> Option<(PathBuf, Result<Vec<SymbolLink>, BoardUnread>)> {
        let path = board_path(project)?;
        let left_out = match (docs.pcb_board(&path), self.boards.get(&self.key(&path))) {
            (Some(board), _) => Ok(board_left_out(board)),
            (None, Some(Ok(board))) => Ok(board_left_out(board)),
            (None, Some(Err(why))) => Err(why.clone()),
            (None, None) => Err(UnreadReason::ReadFailed.into()),
        };
        Some((path, left_out))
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

    /// The read of the project file at `path` landed.
    pub(crate) fn land_bodies(&mut self, path: &Path, bodies: BodiesRead) {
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
                *landed = with_bodies(sheet, named, bodies);
            }
        }
    }

    /// None of `files` is read, because the project folder is not bound:
    /// `why` names the first and says so.
    pub(crate) fn land_not_bound(&mut self, files: &[Wanted], why: Translatable) {
        for file in files {
            match file {
                Wanted::Sheet(path) => {
                    let unread = Landed::Unread(UnreadReason::ReadFailed);
                    self.landed.insert(self.key(path), unread);
                }
                Wanted::Bodies(path) => self.land_bodies(path, Err(UnreadReason::ReadFailed)),
                Wanted::Board(path) => {
                    self.land_board(path, Err(UnreadReason::FolderNotBound.into()));
                }
            }
        }
        self.not_bound = Some(why);
    }

    /// Why no closed sheet was read, when the folder is not bound.
    pub(crate) fn not_bound(&self) -> Option<&Translatable> {
        self.not_bound.as_ref()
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
                (Some(_), _) if self.probed.get(&key) == Some(&false) => {
                    TakenSheet::Unread(UnreadReason::RefusedOutside)
                }
                // Not looked at, so nothing says where it is.
                (Some(_), _) if !self.probed.contains_key(&key) => {
                    TakenSheet::Unread(UnreadReason::Refused)
                }
                (Some(sheet), _) => TakenSheet::Whole(Arc::new((*sheet).clone())),
                (None, Some(Landed::Sheet(sheet))) => TakenSheet::Whole(Arc::clone(sheet)),
                (None, Some(Landed::WithoutBodies(sheet, file))) => {
                    TakenSheet::WithoutBodies(Arc::clone(sheet), file.clone())
                }
                (None, Some(Landed::Unread(reason))) => TakenSheet::Unread(*reason),
                // Not read yet, which is not proof that it is not there.
                (None, Some(Landed::WaitsForBodies(..)) | None) => {
                    TakenSheet::Unread(UnreadReason::ReadFailed)
                }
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
            Some(Landed::Sheet(sheet) | Landed::WithoutBodies(sheet, _)) => Found::Sheet(sheet),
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

/// Where the symbol bodies of a sheet are once it was parsed.
pub(crate) enum BodiesAt {
    /// In the sheet: it held them, or the open project gave them.
    Sheet,
    /// In the project file the sheet names, still to be read.
    File(PathBuf),
    Nowhere,
}

/// Give the `sheet` parsed from `path` its symbol bodies if the open
/// `project` holds them, and say where they are. The one rule of every query
/// that reads a sheet which is not open.
pub(crate) fn bodies_at(
    project: &LoadedProject,
    path: &Path,
    sheet: &mut SchematicSheet,
) -> BodiesAt {
    let data = &project.data;
    let is_whole =
        !sheet.unknown.bodies_pending || (data.gives_bodies() && data.lib_symbols.hydrate(sheet));
    if is_whole {
        return BodiesAt::Sheet;
    }
    let pointer = sheet.unknown.body_table.as_deref();
    match pointer.and_then(|pointer| body_table_path(path, pointer)) {
        Some(named) => BodiesAt::File(named),
        None => BodiesAt::Nowhere,
    }
}

fn land(project: &LoadedProject, path: &Path, mut sheet: SchematicSheet) -> Landed {
    match bodies_at(project, path, &mut sheet) {
        BodiesAt::Sheet => Landed::Sheet(Arc::new(sheet)),
        BodiesAt::File(named) => Landed::WaitsForBodies(Arc::new(sheet), named),
        BodiesAt::Nowhere => Landed::WithoutBodies(Arc::new(sheet), None),
    }
}

/// `sheet` with the bodies the read of the project file `named` gave.
fn with_bodies(sheet: &Arc<SchematicSheet>, named: &Path, read: &BodiesRead) -> Landed {
    let mut whole = SchematicSheet::clone(sheet);
    let bodies = match read {
        Ok(bodies) => bodies.as_deref(),
        Err(reason) => {
            let file = (named.to_path_buf(), *reason);
            return Landed::WithoutBodies(Arc::clone(sheet), Some(file));
        }
    };
    if bodies.is_some_and(|bodies| bodies.hydrate(&mut whole)) {
        Landed::Sheet(Arc::new(whole))
    } else {
        Landed::WithoutBodies(Arc::clone(sheet), None)
    }
}
