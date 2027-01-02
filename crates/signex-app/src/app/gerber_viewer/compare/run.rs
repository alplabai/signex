//! The compare itself, on a worker (mockup row 193d): the board is read off
//! the disk (the board as it is saved, never a version-control revision,
//! Caner 2026-12-01), the package and the board are compared by
//! `signex_gerber::compare_with_board`, and the times of both are read for
//! the stale-board banner. Nothing here runs on the UI thread, and nothing
//! writes a file.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_gerber::{
    CompareOptions, CompareRefusal, Comparison, FileFunction, Package, board_layers,
    compare_with_board,
};
use signex_i18n::{Translatable, ids};
use signex_types::format::SnxPcb;
use signex_types::pcb::PcbBoard;

use super::edge_rules::EdgeRules;
use super::stale;
use crate::app::core::board_faces::DiskBoardFaces;

/// A board read off the disk.
#[derive(Debug)]
pub struct LoadedBoard {
    pub path: PathBuf,
    pub board: PcbBoard,
    /// The board layers the picker offers an unmatched file.
    pub layers: Vec<FileFunction>,
    /// When the board file was saved, Unix seconds.
    pub saved: Option<i64>,
}

/// Where the board comes from.
#[derive(Debug, Clone)]
pub enum BoardSource {
    /// Read the first of these that is there.
    Search(BoardFiles),
    /// The board of the last run: a new tolerance or a new match compares
    /// again without reading the disk.
    Loaded(Arc<LoadedBoard>),
}

/// Files a board is read from, tried in this order.
#[derive(Debug, Clone)]
pub struct BoardFiles {
    paths: Vec<PathBuf>,
    /// The person or the call named the file: it may have any name.
    is_picked: bool,
}

impl BoardSource {
    /// The first of `paths` that is there; none is read under a name no
    /// board has.
    pub fn search(paths: Vec<PathBuf>) -> Self {
        Self::Search(BoardFiles {
            paths,
            is_picked: false,
        })
    }

    /// The file `path`, which the person or the call named: it may have any
    /// name.
    pub fn picked(path: PathBuf) -> Self {
        Self::Search(BoardFiles {
            paths: vec![path],
            is_picked: true,
        })
    }
}

/// One compare to run.
#[derive(Debug, Clone)]
pub struct CompareJob {
    pub source: BoardSource,
    pub package: Arc<Package>,
    /// What the package was opened from, for the time it was written.
    pub paths: Vec<PathBuf>,
    pub tolerance_nm: i64,
    /// Chosen by hand: a package layer and the board layer it is compared
    /// with, `None` for a drawing.
    pub by_hand: Vec<(usize, Option<FileFunction>)>,
    /// Per board file the search may read, the project fonts its TrueType
    /// strings are drawn from; a file not named here draws from none.
    pub(crate) faces: Vec<(PathBuf, DiskBoardFaces)>,
    /// The rules the board's pours keep their board-edge gap by (#4299).
    pub edge_rules: Arc<EdgeRules>,
}

/// What a compare gives.
#[derive(Debug, Clone)]
pub struct CompareRun {
    pub board: Arc<LoadedBoard>,
    pub comparison: Arc<Comparison>,
    /// When the package was written, Unix seconds.
    pub package_written: Option<i64>,
    /// The line that says the board's pours were compared with less
    /// board-edge gap than its rule text asks: its rules do not compile
    /// (#4382) or apply only in part (#4389). Said in Messages when it lands.
    pub no_edge_gaps: Option<String>,
}

/// Why nothing was compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareFailure {
    /// None of the candidates is a file.
    NotFound(Vec<PathBuf>),
    /// The file is there and cannot be read.
    Unreadable { path: PathBuf, why: String },
    /// The file is not a board: what it holds, or the name it has.
    NotABoard { path: PathBuf, why: String },
    /// The worker failed.
    Worker(String),
    /// The board has TrueType strings and its project's fonts are not read
    /// yet (#4383): what those strings print as is not known.
    FontsNotRead { path: PathBuf },
    /// The board has TrueType strings and is in no open project (#4408): it
    /// has no project fonts, so those strings would be compared as stroke
    /// text.
    NotInProject { path: PathBuf },
    /// The board has pours whose fill could not be computed (#4012): its
    /// copper cannot be drawn, so nothing is compared.
    PourFillsFailed {
        path: PathBuf,
        failed: Vec<pcb_geom::FailedFill>,
    },
    /// The board has solid zones the geometry cannot hold (#4211).
    ZoneOutlinesFailed {
        path: PathBuf,
        failed: Vec<signex_output::fab::FailedZone>,
    },
    /// The board has pads whose shape cannot be built (#4288).
    PadsUnbuildable {
        path: PathBuf,
        pads: Vec<signex_output::fab::UnbuildablePad>,
    },
    /// The board has mask or paste openings that cannot be built (#4328).
    OpeningsUnbuildable {
        path: PathBuf,
        openings: Vec<signex_output::fab::UnbuildableOpening>,
    },
    /// The board has copper on a layer name this build does not know
    /// (#4216).
    UnknownLayers {
        path: PathBuf,
        items: Vec<signex_output::fab::UnknownLayerItem>,
    },
}

/// The sentence for [`CompareFailure::FontsNotRead`].
pub(super) fn fonts_failure(path: &Path) -> Translatable {
    Translatable::new(ids::GERBER_COMPARE_FAILED_FONTS).arg("board", super::state::file_name(path))
}

/// The sentence for [`CompareFailure::NotInProject`].
pub(super) fn no_project_failure(path: &Path) -> Translatable {
    Translatable::new(ids::GERBER_COMPARE_FAILED_NO_PROJECT)
        .arg("board", super::state::file_name(path))
}

/// The sentence for [`CompareFailure::PourFillsFailed`]: the board, then
/// each pour with its reason in the catalog's words.
pub(super) fn pours_failure(path: &Path, failed: &[pcb_geom::FailedFill]) -> Translatable {
    Translatable::new(ids::GERBER_COMPARE_FAILED_POURS)
        .arg("board", super::state::file_name(path))
        .arg("count", failed.len())
        .arg("pours", signex_output::fab::failed_fills_list(failed))
}

/// The sentence for [`CompareFailure::ZoneOutlinesFailed`]: the board, then
/// each zone with its layer.
pub(super) fn zones_failure(
    path: &Path,
    failed: &[signex_output::fab::FailedZone],
) -> Translatable {
    Translatable::new(ids::GERBER_COMPARE_FAILED_ZONES)
        .arg("board", super::state::file_name(path))
        .arg("count", failed.len())
        .arg("zones", signex_output::fab::failed_zones_list(failed))
}

/// The sentence for [`CompareFailure::PadsUnbuildable`]: the board, then
/// each pad with its fault, as the fabrication refusal names it.
pub(super) fn pads_failure(
    path: &Path,
    pads: &[signex_output::fab::UnbuildablePad],
) -> Translatable {
    Translatable::new(ids::GERBER_COMPARE_FAILED_PADS)
        .arg("board", super::state::file_name(path))
        .arg("count", pads.len())
        .arg("pads", signex_output::fab::unbuildable_pads_list(pads))
}

/// The sentence for [`CompareFailure::OpeningsUnbuildable`]: the board,
/// then each opening with its fault, as the fabrication refusal names it.
pub(super) fn openings_failure(
    path: &Path,
    openings: &[signex_output::fab::UnbuildableOpening],
) -> Translatable {
    Translatable::new(ids::GERBER_COMPARE_FAILED_OPENINGS)
        .arg("board", super::state::file_name(path))
        .arg("count", openings.len())
        .arg(
            "openings",
            signex_output::fab::unbuildable_openings_list(openings),
        )
}

/// The sentence for [`CompareFailure::UnknownLayers`]: the board, then each
/// item with its layer name, as the fabrication refusal names it.
pub(super) fn unknown_layers_failure(
    path: &Path,
    items: &[signex_output::fab::UnknownLayerItem],
) -> Translatable {
    Translatable::new(ids::GERBER_COMPARE_FAILED_UNKNOWN_LAYERS)
        .arg("board", super::state::file_name(path))
        .arg("count", items.len())
        .arg("items", signex_output::fab::unknown_layers_list(items))
}

/// Run `job`. Blocking.
pub fn run(job: CompareJob) -> Result<CompareRun, CompareFailure> {
    let read = matches!(job.source, BoardSource::Search(_));
    let mut board = match job.source {
        BoardSource::Search(candidates) => Arc::new(read_first(&candidates)?),
        BoardSource::Loaded(board) => board,
    };
    if read {
        fill_read_board(&mut board, &job.faces);
    }
    if is_loose(&board.path, &job.faces) && names_a_family(&board.board) {
        return Err(CompareFailure::NotInProject {
            path: board.path.clone(),
        });
    }
    if board_glyphs_pending(&board.board) {
        return Err(CompareFailure::FontsNotRead {
            path: board.path.clone(),
        });
    }
    let options = CompareOptions {
        tolerance_nm: job.tolerance_nm,
    };
    let (gaps, no_edge_gaps) = job.edge_rules.gaps(&board.path, &board.board);
    let comparison = compare_with_board(&job.package, &board.board, &gaps, &options, &job.by_hand)
        .map_err(|refusal| {
            let path = board.path.clone();
            match refusal {
                CompareRefusal::PourFillsFailed(failed) => {
                    CompareFailure::PourFillsFailed { path, failed }
                }
                CompareRefusal::ZoneOutlinesFailed(failed) => {
                    CompareFailure::ZoneOutlinesFailed { path, failed }
                }
                CompareRefusal::PadsUnbuildable(pads) => {
                    CompareFailure::PadsUnbuildable { path, pads }
                }
                CompareRefusal::OpeningsUnbuildable(openings) => {
                    CompareFailure::OpeningsUnbuildable { path, openings }
                }
                CompareRefusal::UnknownLayers(items) => {
                    CompareFailure::UnknownLayers { path, items }
                }
            }
        })?;
    Ok(CompareRun {
        board,
        comparison: Arc::new(comparison),
        package_written: stale::package_written(&job.paths),
        no_edge_gaps,
    })
}

/// The first of `candidates` that is a file, read and parsed. A file that is
/// there and cannot be read ends the search: a later candidate must not
/// stand in for a board that exists.
/// Draw the TrueType strings of a board the search just read from the
/// faces its project holds (#4383); a file `faces` does not name draws
/// from none. The board is not shared yet, so it is filled in place.
fn fill_read_board(board: &mut Arc<LoadedBoard>, faces: &[(PathBuf, DiskBoardFaces)]) {
    let Some(loaded) = Arc::get_mut(board) else {
        return;
    };
    let faces = (faces.iter())
        .find(|(path, _)| *path == loaded.path)
        .map(|(_, faces)| faces.clone())
        .unwrap_or_default();
    faces.fill(&mut loaded.board);
}

/// Whether the board at `path` is in no open project, by the faces the job
/// was given for it.
fn is_loose(path: &Path, faces: &[(PathBuf, DiskBoardFaces)]) -> bool {
    (faces.iter()).any(|(file, faces)| file == path && matches!(faces, DiskBoardFaces::Loose))
}

/// Whether a string, a footprint's shown designator or comment, or a
/// footprint's free text (#4582) names a TrueType family.
fn names_a_family(board: &PcbBoard) -> bool {
    board.texts.iter().any(|text| text.face.family().is_some())
        || (board.footprints.iter()).any(|footprint| {
            (pcb_geom::footprint_texts(footprint).iter()).any(|text| text.face.family().is_some())
        })
        || free_texts(board).any(|text| text.face.family().is_some())
}

/// Whether a TrueType string, a footprint's shown designator or comment,
/// or a footprint's free text still owes its glyphs: what it prints is not
/// known yet.
fn board_glyphs_pending(board: &PcbBoard) -> bool {
    board.texts.iter().any(|text| text.glyphs_pending())
        || (board.footprints.iter()).any(|footprint| {
            (pcb_geom::footprint_texts(footprint).iter())
                .any(|text| footprint.properties[text.index].glyphs_pending())
        })
        || free_texts(board).any(|text| text.glyphs_pending())
}

/// Every footprint free text of `board`, as the board string it draws as.
fn free_texts(board: &PcbBoard) -> impl Iterator<Item = signex_types::pcb::BoardText> + '_ {
    (board.footprints.iter()).flat_map(|footprint| {
        (footprint.graphics.iter())
            .filter_map(move |graphic| pcb_geom::footprint_free_text(footprint, graphic).ok()?)
    })
}

fn read_first(candidates: &BoardFiles) -> Result<LoadedBoard, CompareFailure> {
    for path in &candidates.paths {
        if !candidates.is_picked
            && let Err(why) = signex_types::listed_files::may_read_as_board(path)
        {
            if crate::io_ports::is_nothing_at(path) {
                continue;
            }
            return Err(CompareFailure::NotABoard {
                path: path.clone(),
                why,
            });
        }
        match std::fs::read_to_string(path) {
            Ok(text) => return parse(path, &text),
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(CompareFailure::Unreadable {
                    path: path.clone(),
                    why: error.to_string(),
                });
            }
        }
    }
    Err(CompareFailure::NotFound(candidates.paths.clone()))
}

fn parse(path: &Path, text: &str) -> Result<LoadedBoard, CompareFailure> {
    let board = SnxPcb::parse(text)
        .map_err(|error| CompareFailure::NotABoard {
            path: path.to_path_buf(),
            why: error.to_string(),
        })?
        .board;
    Ok(LoadedBoard {
        layers: board_layers(&board),
        saved: stale::modified(path),
        path: path.to_path_buf(),
        board,
    })
}
