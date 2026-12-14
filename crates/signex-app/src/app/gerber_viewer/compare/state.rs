//! The state of Compare with board on a package (mockup row 193d): the
//! board and what came of comparing, the list's filter and selection, and
//! the switches of the compare bar. Pure data and rules; the board is read
//! and compared in `run.rs`, off the UI thread.

use std::path::PathBuf;
use std::sync::Arc;

use pcb_geom::PointNm;
use signex_gerber::{Comparison, DEFAULT_TOLERANCE_NM, Difference, DifferenceKind, FileFunction};

use super::filter::{self, Counts, KindFilter};
use super::run::{CompareRun, LoadedBoard};
use super::stale::{self, Stale};
use super::zoom;
use crate::app::gerber_viewer::Camera;

/// A file's name as the bar and the board row show it.
pub fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Why the compare bar asks for a board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeedBoard {
    /// The files do not say which board they came from.
    Unknown,
    /// The board the files point at is not there: its path, when it has one.
    NotFound(Option<PathBuf>),
}

/// How far a compare has got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// The board is being read and compared.
    Running,
    /// No board to compare with; the bar offers Pick a board.
    NeedsBoard(NeedBoard),
    /// The board was read and compared.
    Ready,
    /// The board could not be read; Messages has the sentence, the bar
    /// offers Pick a board.
    Failed(super::run::CompareFailure),
}

/// The two tabs of the right-hand side while comparing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SideTab {
    #[default]
    Differences,
    Properties,
}

/// What the person chose for a file in the layer-matching table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchChoice {
    /// Compare with this board layer.
    Layer(FileFunction),
    /// Leave it as a drawing.
    Drawing,
    /// Back to matching by the file's own function.
    Automatic,
}

/// Compare with board on one package.
#[derive(Debug, Clone)]
pub struct CompareState {
    pub phase: Phase,
    /// The compare in flight or last landed, by job number; a result of
    /// another job is dropped.
    pub job: u64,
    pub board: Option<Arc<LoadedBoard>>,
    pub comparison: Option<Arc<Comparison>>,
    pub package_written: Option<i64>,
    pub tolerance_nm: i64,
    /// What is typed in the tolerance field and not applied yet.
    pub tolerance_edit: Option<String>,
    /// Package layers matched by hand, last entry of a layer wins.
    pub by_hand: Vec<(usize, Option<FileFunction>)>,
    pub kind: KindFilter,
    /// The Mask and paste chip: off at first (Caner, 2026-12-01).
    pub mask_paste: bool,
    /// The selected row, a place in `Comparison::differences`.
    pub selected: Option<usize>,
    /// The board drawn over the files (B).
    pub overlay: bool,
    /// The files faded so the marks stand out.
    pub differences_only: bool,
    pub banner_hidden: bool,
    pub tab: SideTab,
    /// The layer-matching row whose picker is open.
    pub picking: Option<usize>,
}

impl CompareState {
    /// A compare that has just been asked for: reading the board.
    pub fn started(job: u64) -> Self {
        Self {
            phase: Phase::Running,
            job,
            board: None,
            comparison: None,
            package_written: None,
            tolerance_nm: DEFAULT_TOLERANCE_NM,
            tolerance_edit: None,
            by_hand: Vec::new(),
            kind: KindFilter::All,
            mask_paste: false,
            selected: None,
            overlay: true,
            differences_only: false,
            banner_hidden: false,
            tab: SideTab::Differences,
            picking: None,
        }
    }

    /// Does the tolerance field hold a number typed with a comma, which
    /// Enter refuses and the field marks (#2182)?
    pub fn is_tolerance_refused(&self) -> bool {
        self.tolerance_edit
            .as_deref()
            .is_some_and(signex_types::measure::is_comma_decimal)
    }

    /// The differences found, none before a compare lands.
    pub fn differences(&self) -> &[Difference] {
        self.comparison
            .as_deref()
            .map_or(&[][..], |comparison| comparison.differences.as_slice())
    }

    /// The compare landed: the board, the rows and the time of the package.
    /// The first listed row is selected when none is.
    pub fn landed(&mut self, run: CompareRun) {
        self.board = Some(run.board);
        self.comparison = Some(run.comparison);
        self.package_written = run.package_written;
        self.phase = Phase::Ready;
        self.tolerance_edit = None;
        self.picking = None;
        let places = self.listed();
        self.selected = self
            .selected
            .filter(|place| places.contains(place))
            .or_else(|| places.first().copied());
    }

    /// The places of the listed rows.
    pub fn listed(&self) -> Vec<usize> {
        filter::listed_places(self.differences(), self.kind, self.mask_paste)
    }

    pub fn counts(&self) -> Counts {
        Counts::of(self.differences(), self.mask_paste)
    }

    pub fn selected_difference(&self) -> Option<&Difference> {
        self.differences().get(self.selected?)
    }

    /// Whether the row at `place` is drawn on the board: every row but a
    /// mask or paste one while that chip is off.
    pub fn is_marked(&self, place: usize) -> bool {
        self.differences()
            .get(place)
            .is_some_and(|d| self.mask_paste || !filter::is_mask_or_paste(d))
    }

    /// Select the row at `place`; a place that is not a row selects none.
    pub fn select(&mut self, place: usize) {
        self.selected = (place < self.differences().len()).then_some(place);
    }

    /// The camera for the selected row on a package inside `bounds`.
    pub fn camera_for_selected(&self, bounds: (PointNm, PointNm)) -> Option<Camera> {
        Some(zoom::target(bounds, self.selected_difference()?))
    }

    /// Move the selection `by` listed rows (up is -1), stopping at the ends;
    /// with none selected, or one the filter hides, the first listed row
    /// (down) or the last (up).
    pub fn step(&mut self, by: isize) {
        let places = self.listed();
        let now = self
            .selected
            .and_then(|place| places.iter().position(|p| *p == place));
        let last = places.len().saturating_sub(1);
        let next = match (now, by.signum()) {
            (Some(at), delta) => at.saturating_add_signed(delta).min(last),
            (None, delta) if delta < 0 => last,
            (None, _) => 0,
        };
        self.selected = places.get(next).copied();
    }

    /// The match chosen for the package layer `layer`: set, or taken back.
    pub fn choose_match(&mut self, layer: usize, choice: MatchChoice) {
        self.by_hand.retain(|(at, _)| *at != layer);
        match choice {
            MatchChoice::Layer(function) => self.by_hand.push((layer, Some(function))),
            MatchChoice::Drawing => self.by_hand.push((layer, None)),
            MatchChoice::Automatic => {}
        }
        self.picking = None;
    }

    /// Whether `layer` is matched with a board layer, and which.
    pub fn match_of(&self, layer: usize) -> Option<&FileFunction> {
        self.comparison
            .as_deref()?
            .matching
            .get(layer)?
            .board
            .as_ref()
    }

    /// How many package layers are matched with a board layer, of all.
    pub fn matched_files(&self) -> (usize, usize) {
        let Some(comparison) = self.comparison.as_deref() else {
            return (0, 0);
        };
        let matched = comparison.matching.iter().filter(|m| m.board.is_some());
        (matched.count(), comparison.matching.len())
    }

    /// How many rows the package layer `layer` has.
    pub fn rows_on(&self, layer: usize) -> usize {
        self.differences()
            .iter()
            .filter(|d| d.layer == layer && d.kind != DifferenceKind::UnmatchedLayer)
            .count()
    }

    /// The banner's rule: the board was saved after the package was written.
    pub fn stale(&self) -> Option<Stale> {
        stale::stale(self.board.as_ref()?.saved, self.package_written)
    }

    /// Esc: the picked row and an open picker go first; with neither,
    /// the compare stops (the caller clears it).
    pub fn escape(&mut self) -> bool {
        if self.close_picker() {
            return true;
        }
        self.selected.take().is_some()
    }

    /// Close the layer picker; whether one was open.
    pub fn close_picker(&mut self) -> bool {
        self.picking.take().is_some()
    }
}
