//! Compare with board on the Gerber Viewer tab (#3311, mockup row 193d): the
//! package's files drawn against the board they came from, every difference
//! listed, and the layer matching shown and overridden by hand. The board is
//! the one saved on disk, never a version-control revision (Caner,
//! 2026-12-01). The comparing is `signex_gerber::compare_with_board`; this
//! folder holds the app's side of it: the state (`state.rs`), the board
//! resolver (`resolve.rs`), the worker (`run.rs`), the updates (`update.rs`),
//! Show on board (`show_pcb.rs`), the board marks (`paint.rs`) and the views
//! (`bar.rs`, `side/`, `overlay_row.rs`). Rules: `docs/GERBER_VIEWER.md`,
//! "Compare with board".

mod bar;
mod colours;
mod command;
mod edge_rules;
mod filter;
mod hatch;
mod legend;
mod overlay_row;
mod paint;
mod resolve;
mod run;
mod show_pcb;
mod side;
mod stale;
mod state;
mod tolerance;
mod update;
mod zoom;

#[cfg(test)]
mod fixtures_tests;
#[cfg(test)]
mod fonts_tests;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod update_tests;
#[cfg(test)]
mod view_tests;

use std::path::PathBuf;

use super::state::OpenPackage;

pub(super) use bar::{banner, bar};
pub(super) use command::answer;
pub(crate) use command::compare_gerber_with_board;
pub(super) use filter::KindFilter;
pub(super) use legend::{count, legend, notes};
pub(super) use overlay_row::board_row;
pub(super) use paint::{Notes, draw, fade, labels};
pub(super) use run::{CompareFailure, CompareRun};
pub(super) use side::view as side_view;
pub(super) use state::{CompareState, MatchChoice, SideTab};

/// What happened on Compare with board. Namespaced under
/// `GerberViewerMsg::Compare`, routed to `dispatch_gerber_compare`.
#[derive(Debug, Clone)]
pub enum CompareMsg {
    /// The toolbar's Compare with board, or the catalog command without
    /// `on`: it starts, or stops when it is on.
    ToggleRequested,
    /// The run banner's Compare with board link, or `on=true`.
    Requested,
    /// Stop comparing, or `on=false`: the overlay and the list go.
    StopPressed,
    /// Compare again: the board is read from disk again.
    AgainPressed,
    /// Pick a board was pressed.
    BoardPickPressed,
    /// The board picker closed (`None`: cancelled), or the command gave
    /// `board=`.
    BoardPicked(Option<PathBuf>),
    /// The compare of `job` finished.
    Compared {
        job: u64,
        result: Result<CompareRun, CompareFailure>,
    },
    /// The tolerance field was typed in.
    ToleranceEdited(String),
    /// Enter in the tolerance field.
    ToleranceSubmitted,
    OverlayToggled,
    DifferencesOnlyToggled,
    /// The stale-board banner's Hide.
    BannerHidden,
    KindPicked(KindFilter),
    MaskPasteToggled,
    /// A row of the list, by its place in the comparison's rows.
    DifferencePicked(usize),
    /// Up (-1) or down (1) the listed rows.
    Stepped(isize),
    /// Zoom to, or Enter.
    ZoomPressed,
    ShowOnBoardPressed,
    TabPicked(SideTab),
    /// A layer-matching row's picker opened or closed, by package layer.
    MatchPickerToggled(usize),
    MatchChosen {
        layer: usize,
        choice: MatchChoice,
    },
}

impl From<CompareMsg> for super::GerberViewerMsg {
    fn from(msg: CompareMsg) -> Self {
        Self::Compare(msg)
    }
}

impl From<CompareMsg> for crate::app::Message {
    fn from(msg: CompareMsg) -> Self {
        Self::GerberViewer(super::GerberViewerMsg::Compare(msg))
    }
}

/// The keys of the tab while a compare is shown (mockup row 193d): up and
/// down walk the listed rows and the board follows, Enter zooms to the
/// row, B shows or hides the board. Plain keys only, and none while the
/// tolerance field is being typed in.
pub(super) fn key(
    compare: &CompareState,
    key: iced::keyboard::Key<&str>,
    modifiers: iced::keyboard::Modifiers,
) -> Option<super::GerberViewerMsg> {
    use iced::keyboard::Key;
    use iced::keyboard::key::Named;
    if compare.phase != state::Phase::Ready
        || compare.tolerance_edit.is_some()
        || !modifiers.is_empty()
    {
        return None;
    }
    let msg = match key {
        Key::Named(Named::ArrowUp) => CompareMsg::Stepped(-1),
        Key::Named(Named::ArrowDown) => CompareMsg::Stepped(1),
        Key::Named(Named::Enter) => CompareMsg::ZoomPressed,
        Key::Character(c) if c.eq_ignore_ascii_case("b") => CompareMsg::OverlayToggled,
        _ => return None,
    };
    Some(msg.into())
}

/// Esc on the tab, after the Open menu, a held row and a selected object:
/// the picked difference goes, then the compare stops.
pub(super) fn escape(open: &mut OpenPackage) {
    let Some(compare) = open.compare.as_mut() else {
        return;
    };
    if !compare.escape() {
        open.compare = None;
    }
}
