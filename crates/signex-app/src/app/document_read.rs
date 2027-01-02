//! Off-thread document reads (#859).
//!
//! Opening a schematic, PCB or primitive from the project tree used to read
//! and parse the file inside `update`. The read is now a `Task`; this module
//! holds the plain data that crosses the thread boundary and what a worker
//! makes of the bytes, none of which touch `Signex` state. [`OpenRoute`] says
//! which port reads them; `handlers/document_files/open_read.rs` runs it.
//!
//! A request is identified by its path plus a generation number from
//! [`InFlightReads`]. The completion handler applies a result only while the
//! tracker still holds that exact pair; closing the project, re-requesting the
//! path or finishing the read already makes any other completion stale.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use signex_types::listed_files::{may_read_as_board, may_read_as_sheet};
use signex_types::pcb::PcbBoard;
use signex_types::schematic::SchematicSheet;

mod open_plan;

pub(crate) use open_plan::OpenRoute;

/// Paths with a read in flight. A *tracked* claim (from [`Self::begin`])
/// carries a generation its completion must present; an *untracked* one (from
/// [`Self::insert`]: File > Open and project opens) only dedupes and is
/// cleared by its own completion.
#[derive(Debug, Default, Clone)]
pub struct InFlightReads {
    next_generation: u64,
    claims: HashMap<PathBuf, Claim>,
}

#[derive(Debug, Clone, Copy)]
struct Claim {
    generation: u64,
    tracked: bool,
    /// Set by the `cancel_*_retaining` methods: the work is abandoned but
    /// its worker still runs, so the claim stays until the worker reports.
    cancelled: bool,
    /// Opened behind the person's tab (#2984): its tab is added without
    /// taking the view.
    behind: bool,
    /// A command client's open behind (#4147): a failure is a Messages
    /// line and the client's answer, never a notice card over the
    /// person's work.
    quiet: bool,
}

/// How a finished worker relates to the claim it started under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finished {
    /// Still the tracked request: apply the result.
    Current,
    /// Abandoned while it ran, claim held until now: drop the result.
    Cancelled,
    /// Not the tracked request (superseded or its claim already dropped).
    Stale,
}

impl InFlightReads {
    pub fn contains(&self, path: &Path) -> bool {
        self.claims.contains_key(path)
    }

    pub fn is_empty(&self) -> bool {
        self.claims.is_empty()
    }

    pub fn len(&self) -> usize {
        self.claims.len()
    }

    /// Every claimed path, cancelled-but-running ones included.
    pub fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.claims.keys()
    }

    /// A claimed path equal to `target` or under it.
    pub fn find_under(&self, target: &Path) -> Option<PathBuf> {
        self.claims.keys().find(|p| p.starts_with(target)).cloned()
    }

    fn claim(&mut self, path: PathBuf, tracked: bool) -> Option<u64> {
        if self.claims.contains_key(&path) {
            return None;
        }
        self.next_generation += 1;
        let generation = self.next_generation;
        self.claims.insert(
            path,
            Claim {
                generation,
                tracked,
                cancelled: false,
                behind: false,
                quiet: false,
            },
        );
        Some(generation)
    }

    /// The generation of the tracked claim on `path`, if any.
    pub fn generation_of(&self, path: &Path) -> Option<u64> {
        self.claims
            .get(path)
            .filter(|c| c.tracked)
            .map(|c| c.generation)
    }

    /// Would a completion presenting `generation` still be applied? True only
    /// for the live, not cancelled, tracked claim.
    pub fn is_current(&self, path: &Path, generation: u64) -> bool {
        self.claims
            .get(path)
            .is_some_and(|c| c.tracked && !c.cancelled && c.generation == generation)
    }

    /// Start a tracked claim on `path`. `None` when a read for it is already
    /// in flight, so the caller must not spawn a second one.
    pub fn begin(&mut self, path: PathBuf) -> Option<u64> {
        self.claim(path, true)
    }

    /// An untracked claim: dedupes only, never cancelled, cleared by
    /// [`Self::remove_untracked`].
    pub fn insert(&mut self, path: PathBuf) -> bool {
        self.claim(path, false).is_some()
    }

    /// Mark the claim on `path` as an open behind the person's tab (#2984),
    /// `quiet` when a command client asked for it (#4147). A later mark only
    /// clears `quiet`: a read Update PCB started stays loud when a command
    /// client asks for the same file behind.
    pub fn mark_behind(&mut self, path: &Path, quiet: bool) {
        if let Some(claim) = self.claims.get_mut(path) {
            claim.quiet = if claim.behind {
                claim.quiet && quiet
            } else {
                quiet
            };
            claim.behind = true;
        }
    }

    /// The person asked for `path` while it opens behind their tab: its tab
    /// comes to the front when the read lands (#3044), and a failure is
    /// theirs to see.
    pub fn clear_behind(&mut self, path: &Path) {
        if let Some(claim) = self.claims.get_mut(path) {
            claim.behind = false;
            claim.quiet = false;
        }
    }

    /// Is the claim on `path` an open behind the person's tab?
    pub fn is_behind(&self, path: &Path) -> bool {
        self.claims.get(path).is_some_and(|c| c.behind)
    }

    /// Is the claim on `path` a command client's open behind, whose
    /// failure raises no notice card (#4147)?
    pub fn is_quiet(&self, path: &Path) -> bool {
        self.claims.get(path).is_some_and(|c| c.quiet)
    }

    /// Clear an untracked claim. A tracked claim for the same path belongs to
    /// a newer request and is left alone.
    pub fn remove_untracked(&mut self, path: &Path) {
        if self.claims.get(path).is_some_and(|c| !c.tracked) {
            self.claims.remove(path);
        }
    }

    /// Consume the claim of a finished read. `true` only when `generation` is
    /// still the one tracked for `path`; anything else is a stale completion
    /// that must not be applied.
    pub fn finish(&mut self, path: &Path, generation: u64) -> bool {
        self.finish_claim(path, generation) == Finished::Current
    }

    /// Consume the claim of a finished worker, telling a live request from
    /// one cancelled with a `cancel_*_retaining` method (whose claim kept
    /// refusing saves until now).
    pub fn finish_claim(&mut self, path: &Path, generation: u64) -> Finished {
        match self.claims.get(path) {
            Some(c) if c.tracked && c.generation == generation => {
                let cancelled = c.cancelled;
                self.claims.remove(path);
                if cancelled {
                    Finished::Cancelled
                } else {
                    Finished::Current
                }
            }
            _ => Finished::Stale,
        }
    }

    /// Abandon the tracked claim on `path` but keep it until its worker
    /// finishes: the worker may still write the file, so the path stays
    /// claimed (and `contains` stays true) meanwhile.
    pub fn cancel_retaining(&mut self, path: &Path) {
        if let Some(c) = self.claims.get_mut(path).filter(|c| c.tracked) {
            c.cancelled = true;
        }
    }

    /// [`Self::cancel_retaining`] for every tracked claim under `dir`.
    pub fn cancel_under_retaining(&mut self, dir: &Path) {
        for (path, c) in &mut self.claims {
            if c.tracked && path.starts_with(dir) {
                c.cancelled = true;
            }
        }
    }

    /// [`Self::cancel_retaining`] for every tracked claim.
    pub fn cancel_all_retaining(&mut self) {
        for c in self.claims.values_mut().filter(|c| c.tracked) {
            c.cancelled = true;
        }
    }

    /// Drop the tracked claim on `path`, so its completion turns stale.
    pub fn cancel(&mut self, path: &Path) {
        if self.claims.get(path).is_some_and(|c| c.tracked) {
            self.claims.remove(path);
        }
    }

    /// Cancel every tracked claim under `dir`.
    pub fn cancel_under(&mut self, dir: &Path) {
        self.claims
            .retain(|path, c| !c.tracked || !path.starts_with(dir));
    }

    /// Cancel every tracked claim.
    pub fn cancel_all(&mut self) {
        self.claims.retain(|_, c| !c.tracked);
    }
}

/// What a read completion is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadRequest {
    pub path: PathBuf,
    pub generation: u64,
}

/// A document read and parsed on a worker thread.
#[derive(Debug, Clone)]
pub enum LoadedDocument {
    Schematic {
        title: String,
        sheet: Box<SchematicSheet>,
        /// What the read learned about the file behind `sheet` (#1826, #1827).
        disk: crate::persist::DiskRead,
    },
    Pcb {
        title: String,
        board: Box<PcbBoard>,
        disk: crate::persist::DiskRead,
    },
    Symbol {
        file: Box<signex_library::SymbolFile>,
        /// What the read removed from a file an older build wrote broken
        /// (#3129); the editor reports it and opens read-only until saved.
        repairs: Vec<signex_library::SymbolLoadRepair>,
    },
    Footprint(Box<signex_library::FootprintFile>),
}

/// Why a read failed, and how the UI reports it (the same split the
/// synchronous paths had).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenFailure {
    /// Logged to the Messages panel only: what a project-tree open of a
    /// schematic or PCB always did.
    LogOnly(String),
    /// Logged and raised as the error card: what opening a primitive did.
    Card(String),
    /// The file is not there: a canvas descent offers to create the sheet
    /// instead of reporting a failure (#1275).
    Missing(String),
}

/// Why the bytes of a file being opened did not arrive.
pub(crate) enum ReadFault {
    /// It, or its folder, is not there.
    Missing(String),
    Unread(String),
}

impl ReadFault {
    /// The reason, in the words a failed open says after what it read.
    fn into_reason(self) -> String {
        match self {
            Self::Missing(why) | Self::Unread(why) => why,
        }
    }
}

/// What the read of a file being opened answered.
pub(crate) type ReadBytes = Result<Vec<u8>, ReadFault>;

/// A sheet or a board and what its read learned of its file, or why it did
/// not load.
pub(crate) type Loaded<T> = Result<(Box<T>, crate::persist::DiskRead), String>;

/// What an open makes of the bytes its port read.
#[derive(Debug, Clone)]
pub enum ReadJob {
    TreeSchematic {
        title: String,
    },
    TreePcb {
        title: String,
    },
    /// A child sheet opened by descending through its sheet symbol on the
    /// canvas: like `TreeSchematic`, but a missing file is its own answer.
    ChildSchematic {
        title: String,
    },
    /// A symbol opened from outside the project tree: the library panel,
    /// File > Open, Edit Symbol on a placed part, among others. The tree's
    /// own open is `tree_symbol_read.rs`.
    DirectSymbol,
    /// `from_tree` says a missing file in the project tree's own words.
    Footprint {
        from_tree: bool,
    },
}

impl ReadJob {
    /// The document in `read`, the bytes of `path`. Runs on a worker and
    /// never touches app state.
    pub(crate) fn load(
        self,
        path: &Path,
        read: ReadBytes,
    ) -> Result<Box<LoadedDocument>, OpenFailure> {
        if let Err(ReadFault::Missing(_)) = &read
            && let Some(missing) = self.missing(path)
        {
            return Err(missing);
        }
        match self {
            Self::TreeSchematic { title } | Self::ChildSchematic { title } => {
                may_read_as_sheet(path)
                    .map_err(|why| format!("{} {why}", path.display()))
                    .and_then(|()| load_sheet(path, read))
                    .map(|(sheet, disk)| LoadedDocument::Schematic { title, sheet, disk })
                    .map_err(OpenFailure::LogOnly)
            }
            Self::TreePcb { title } => may_read_as_board(path)
                .map_err(|why| format!("{} {why}", path.display()))
                .and_then(|()| load_board(path, read))
                .map(|(board, disk)| LoadedDocument::Pcb { title, board, disk })
                .map_err(OpenFailure::LogOnly),
            Self::DirectSymbol => read
                .map_err(|fault| unread(path, &fault.into_reason()))
                .and_then(|bytes| parse_symbol(path, &bytes)),
            Self::Footprint { .. } => text_of(read)
                .map_err(|why| unread(path, &why))
                .and_then(|text| parse_footprint(path, &text)),
        }
        .map(Box::new)
    }

    /// What this open says of a file that is not there; `None` when it is a
    /// failed read like any other.
    fn missing(&self, path: &Path) -> Option<OpenFailure> {
        match self {
            Self::TreeSchematic { .. }
            | Self::TreePcb { .. }
            | Self::Footprint { from_tree: true } => Some(tree_file_missing(path)),
            Self::ChildSchematic { .. } => Some(OpenFailure::Missing(format!(
                "Child-sheet file not found: {}",
                path.display()
            ))),
            Self::DirectSymbol | Self::Footprint { from_tree: false } => None,
        }
    }
}

fn unread(path: &Path, why: &str) -> OpenFailure {
    OpenFailure::Card(format!("could not read {}: {why}", path.display()))
}

/// What a project tree open says of a file that is not there.
pub(crate) fn tree_file_missing(path: &Path) -> OpenFailure {
    OpenFailure::LogOnly(format!(
        "project tree file does not exist: {}",
        path.display()
    ))
}

/// The text in `read`; bytes that are not UTF-8 fail as a read of the file
/// as text does.
fn text_of(read: ReadBytes) -> Result<String, String> {
    let bytes = read.map_err(ReadFault::into_reason)?;
    std::io::read_to_string(bytes.as_slice()).map_err(|error| error.to_string())
}

/// The sheet in `read`, the bytes of `path`. Blocking: a 1.6 sheet's bodies
/// are read from its project file (#2212).
pub(crate) fn load_sheet(path: &Path, read: ReadBytes) -> Loaded<SchematicSheet> {
    let text = text_of(read).map_err(|why| format!("read schematic {}: {why}", path.display()))?;
    let disk = crate::persist::DiskRead::of(path, &text);
    crate::app::project_bodies::parse_sheet(&text, path)
        .with_context(|| format!("parse schematic {}", path.display()))
        .map(|parsed| (Box::new(parsed.sheet), disk))
        .map_err(|error| format!("{error:#}"))
}

/// The board in `read`, the bytes of `path`.
pub(crate) fn load_board(path: &Path, read: ReadBytes) -> Loaded<PcbBoard> {
    let text = text_of(read).map_err(|why| format!("read pcb {}: {why}", path.display()))?;
    let disk = crate::persist::DiskRead::of(path, &text);
    signex_types::format::SnxPcb::parse(&text)
        .with_context(|| format!("parse pcb {}", path.display()))
        .map(|parsed| (Box::new(parsed.board), disk))
        .map_err(|error| format!("{error:#}"))
}

/// The symbol container `bytes`, read from `path`, as an open document.
pub(crate) fn parse_symbol(path: &Path, bytes: &[u8]) -> Result<LoadedDocument, OpenFailure> {
    let card = |why: String| OpenFailure::Card(why);
    // v0.18.4 — auto-detect TOML vs legacy JSON.
    let (file, repairs) = signex_library::SymbolFile::from_bytes_repairing(bytes)
        .map_err(|e| card(format!("could not parse {}: {e}", path.display())))?;
    // Reported, not ignored: a container that decodes but holds nothing is a
    // different problem from a corrupt one (#532).
    if file.symbols.is_empty() {
        return Err(card(format!("{} contains no symbols", path.display())));
    }
    Ok(LoadedDocument::Symbol {
        file: Box::new(file),
        repairs,
    })
}

fn parse_footprint(path: &Path, text: &str) -> Result<LoadedDocument, OpenFailure> {
    let card = |why: String| OpenFailure::Card(why);
    let file = signex_library::FootprintFile::from_toml_str(text)
        .map_err(|e| card(format!("could not parse {}: {e}", path.display())))?;
    if file.footprints.is_empty() {
        return Err(card(format!("{} contains no footprints", path.display())));
    }
    Ok(LoadedDocument::Footprint(Box::new(file)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #4147: a command client's behind mark is quiet on a fresh claim, and
    /// never silences a behind read someone else (Update PCB) started.
    #[test]
    fn a_later_behind_mark_only_clears_quiet() {
        let mut reads = InFlightReads::default();
        let path = PathBuf::from("/p/board.snxpcb");
        assert!(reads.insert(path.clone()));
        reads.mark_behind(&path, true);
        assert!(reads.is_quiet(&path), "a fresh client mark is quiet");
        let other = PathBuf::from("/p/other.snxpcb");
        assert!(reads.insert(other.clone()));
        reads.mark_behind(&other, false);
        reads.mark_behind(&other, true);
        assert!(!reads.is_quiet(&other), "Update PCB's read stays loud");
        assert!(reads.is_behind(&other));
    }

    #[test]
    fn a_second_begin_for_the_same_path_is_refused_until_it_finishes() {
        let mut reads = InFlightReads::default();
        let path = PathBuf::from("/p/a.snxsch");
        let first = reads.begin(path.clone()).expect("first");
        assert!(reads.begin(path.clone()).is_none());
        assert!(reads.finish(&path, first));
        assert!(reads.begin(path).is_some());
    }

    #[test]
    fn a_cancelled_read_cannot_finish_even_after_the_path_is_requested_again() {
        let mut reads = InFlightReads::default();
        let path = PathBuf::from("/p/a.snxsch");
        let old = reads.begin(path.clone()).expect("old");
        reads.cancel_under(Path::new("/p"));
        assert!(!reads.finish(&path, old), "cancelled");
        let old = reads.begin(path.clone()).expect("again");
        reads.cancel_all();
        let new = reads.begin(path.clone()).expect("new");
        assert!(!reads.finish(&path, old), "superseded");
        assert!(reads.finish(&path, new));
    }

    #[test]
    fn cancelling_leaves_untracked_claims_alone_and_they_never_clear_tracked_ones() {
        let mut reads = InFlightReads::default();
        reads.insert(PathBuf::from("/a/p.snxprj"));
        reads.begin(PathBuf::from("/a/x.snxsch"));
        reads.cancel_all();
        assert!(reads.contains(Path::new("/a/p.snxprj")));
        assert!(!reads.contains(Path::new("/a/x.snxsch")));
        let generation = reads.begin(PathBuf::from("/a/y.snxsch")).expect("tracked");
        reads.remove_untracked(Path::new("/a/y.snxsch"));
        assert!(reads.finish(Path::new("/a/y.snxsch"), generation));
        reads.remove_untracked(Path::new("/a/p.snxprj"));
        assert!(!reads.contains(Path::new("/a/p.snxprj")));
    }

    #[test]
    fn cancel_under_keeps_reads_outside_the_directory() {
        let mut reads = InFlightReads::default();
        reads.begin(PathBuf::from("/a/x.snxsch"));
        reads.begin(PathBuf::from("/b/y.snxsch"));
        reads.cancel_under(Path::new("/a"));
        assert!(!reads.contains(Path::new("/a/x.snxsch")));
        assert!(reads.contains(Path::new("/b/y.snxsch")));
    }

    #[test]
    fn a_retained_cancel_keeps_the_claim_until_its_worker_finishes() {
        let mut reads = InFlightReads::default();
        let path = PathBuf::from("/a/x.snxsch");
        let generation = reads.begin(path.clone()).expect("tracked");
        reads.cancel_retaining(&path);
        assert!(reads.contains(&path), "still claimed");
        assert!(reads.begin(path.clone()).is_none(), "no second worker");
        assert_eq!(reads.finish_claim(&path, generation), Finished::Cancelled);
        assert!(!reads.contains(&path));
        assert_eq!(reads.finish_claim(&path, generation), Finished::Stale);
    }

    #[test]
    fn retained_cancels_by_directory_and_all_leave_the_rest_live() {
        let mut reads = InFlightReads::default();
        let a = reads.begin(PathBuf::from("/a/x")).expect("a");
        let b = reads.begin(PathBuf::from("/b/y")).expect("b");
        reads.cancel_under_retaining(Path::new("/a"));
        assert_eq!(
            reads.finish_claim(Path::new("/a/x"), a),
            Finished::Cancelled
        );
        let c = reads.begin(PathBuf::from("/c/z")).expect("c");
        reads.cancel_all_retaining();
        assert_eq!(
            reads.finish_claim(Path::new("/b/y"), b),
            Finished::Cancelled
        );
        assert_eq!(
            reads.finish_claim(Path::new("/c/z"), c),
            Finished::Cancelled
        );
    }
}
