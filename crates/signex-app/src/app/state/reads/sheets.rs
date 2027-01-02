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
use signex_types::pcb::SymbolLink;
use signex_types::schematic::SchematicSheet;

use crate::app::core::project::paths::project_pages;
use crate::app::core::sheet_reads::{BoardUnread, ReadLanding, SheetReads, UnreadBodies};
use crate::app::core::unread_reason::UnreadReason;
use crate::app::project_bodies::body_table_path;
use crate::app::state::queries::project_reads::board_path;
use crate::app::state::{DocumentState, LoadedProject};

/// The sheets of an answer by path key.
pub(super) type TakenSheets = HashMap<String, TakenSheet>;

impl From<UnreadReason> for BoardUnread {
    fn from(reason: UnreadReason) -> Self {
        Self {
            reason,
            told: reason.in_words(),
        }
    }
}

/// What a person is told.
impl From<BoardUnread> for String {
    fn from(unread: BoardUnread) -> Self {
        unread.told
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

/// One sheet of an answer.
pub(super) enum TakenSheet {
    /// As it is held or was read.
    Whole(Arc<SchematicSheet>),
    /// Read, but its symbol bodies were nowhere: unread for the answer, while
    /// the sheets it places still count.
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
    /// The open sheets of `project` that were not asked about yet.
    pub(crate) fn unprobed(&self, docs: &DocumentState, project: &LoadedProject) -> Vec<PathBuf> {
        let owned = owned_open_sheets(docs, project);
        let mut unprobed = self.walk(docs, project).unprobed;
        unprobed.extend(owned);
        unprobed.retain(|path| self.may_take(path).is_none());
        unprobed.sort();
        unprobed.dedup();
        unprobed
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
        let is_known = docs.pcb_board(&path).is_some() || self.board(&path).is_some();
        (!is_known).then_some(Wanted::Board(path))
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
        let left_out = match (docs.pcb_board(&path), self.board(&path)) {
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
        let landing = match read {
            Err(reason) => ReadLanding::Unread(reason),
            Ok(sheet) => land(project, path, sheet),
        };
        self.note_landing(path, landing);
    }

    /// None of `files` is read, because the project folder is not bound:
    /// `why` names the first and says so.
    pub(crate) fn land_not_bound(&mut self, files: &[Wanted], why: Translatable) {
        for file in files {
            match file {
                Wanted::Sheet(path) => {
                    self.note_landing(path, ReadLanding::Unread(UnreadReason::ReadFailed));
                }
                Wanted::Bodies(path) => self.land_bodies(path, Err(UnreadReason::ReadFailed)),
                Wanted::Board(path) => {
                    self.land_board(path, Err(UnreadReason::FolderNotBound.into()));
                }
            }
        }
        self.note_not_bound(why);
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
            let sheet = match (open.get(&key), self.landing(&path)) {
                (Some(sheet), _) => match self.may_take(&path) {
                    Some(true) => TakenSheet::Whole(Arc::new((*sheet).clone())),
                    Some(false) => TakenSheet::Unread(UnreadReason::RefusedOutside),
                    // Not looked at, so nothing says where it is.
                    None => TakenSheet::Unread(UnreadReason::Refused),
                },
                (None, Some(ReadLanding::Sheet(sheet))) => TakenSheet::Whole(Arc::clone(sheet)),
                (None, Some(ReadLanding::WithoutBodies(sheet, file))) => {
                    TakenSheet::WithoutBodies(Arc::clone(sheet), file.clone())
                }
                (None, Some(ReadLanding::Unread(reason))) => TakenSheet::Unread(*reason),
                // Not read yet, which is not proof that it is not there.
                (None, Some(ReadLanding::WaitsForBodies(..)) | None) => {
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
        if let Some(&sheet) = open.get(&self.key(path)) {
            return match self.may_take(path) {
                Some(true) => Found::Sheet(sheet),
                Some(false) => Found::Unread,
                None => Found::Unprobed,
            };
        }
        match self.landing(path) {
            Some(ReadLanding::Sheet(sheet) | ReadLanding::WithoutBodies(sheet, _)) => {
                Found::Sheet(sheet)
            }
            Some(ReadLanding::WaitsForBodies(sheet, named)) => Found::WaitsForBodies(sheet, named),
            Some(ReadLanding::Unread(_)) => Found::Unread,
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
            self.fold(),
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

fn land(project: &LoadedProject, path: &Path, mut sheet: SchematicSheet) -> ReadLanding {
    match bodies_at(project, path, &mut sheet) {
        BodiesAt::Sheet => ReadLanding::Sheet(Arc::new(sheet)),
        BodiesAt::File(named) => ReadLanding::WaitsForBodies(Arc::new(sheet), named),
        BodiesAt::Nowhere => ReadLanding::WithoutBodies(Arc::new(sheet), None),
    }
}
