//! The notebook segment of a sheet's status bar (#3470, mockup row 197):
//! how many notebook blocks name the one selected part ("Selected R7 · 3
//! notebook blocks"), and while the badges show, how many parts and nets
//! of the sheet carry one. Read from the badges of the last notebook read,
//! and only for a sheet of the project that read was for. Worked out in
//! `update`, once per window, again only when what it reads changed: the
//! bar draws the kept segment (#3946).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::{I18n, Localized, ids, t};
use signex_notebook::{Badge, BadgeTarget, badge_of};
use signex_types::schematic::{SelectedItem, SelectedKind, selected_objects};

use crate::app::{ProjectId, Signex};
use crate::canvas::{CanvasSlot, DesignatorsKey};
use crate::schematic_runtime::notebook_badges::{
    NotebookBadges, badged_on_sheet, shown_designator,
};
use crate::status_bar::NotebookReadout;

/// One window's notebook segment, kept with what it was worked out from.
#[derive(Debug, Clone)]
pub(crate) struct NotebookStatus {
    stamp: Stamp,
    /// What the bar shows; `None` with nothing to say.
    pub(crate) readout: Option<NotebookReadout>,
}

/// What a window's segment is worked out from: its sheet and that sheet's
/// revision, the placement its designators are of, its selection, and the
/// notebook read.
#[derive(Debug, Clone)]
struct Stamp {
    sheet: Option<(PathBuf, Option<u64>)>,
    placement: Option<DesignatorsKey>,
    selected: Vec<SelectedItem>,
    badges: Arc<Vec<Badge>>,
    marks: Arc<NotebookBadges>,
    hidden: bool,
    target: Option<ProjectId>,
    /// The catalog the text was rendered in; a language switch replaces it.
    i18n: Arc<I18n>,
}

/// [`Stamp`] as it is now, borrowed, so an unchanged window costs no
/// allocation.
struct Inputs<'a> {
    sheet: Option<(&'a Path, Option<u64>)>,
    placement: Option<&'a DesignatorsKey>,
    selected: &'a [SelectedItem],
    badges: &'a Arc<Vec<Badge>>,
    marks: &'a Arc<NotebookBadges>,
    hidden: bool,
    target: Option<ProjectId>,
    i18n: &'a Arc<I18n>,
}

impl Inputs<'_> {
    fn are(&self, held: &Stamp) -> bool {
        self.sheet
            == held
                .sheet
                .as_ref()
                .map(|(path, rev)| (path.as_path(), *rev))
            && self.placement == held.placement.as_ref()
            && self.selected == held.selected.as_slice()
            && Arc::ptr_eq(self.badges, &held.badges)
            && Arc::ptr_eq(self.marks, &held.marks)
            && self.hidden == held.hidden
            && self.target == held.target
            && Arc::ptr_eq(self.i18n, &held.i18n)
    }

    fn to_stamp(&self) -> Stamp {
        Stamp {
            sheet: self.sheet.map(|(path, rev)| (path.to_path_buf(), rev)),
            placement: self.placement.cloned(),
            selected: self.selected.to_vec(),
            badges: Arc::clone(self.badges),
            marks: Arc::clone(self.marks),
            hidden: self.hidden,
            target: self.target,
            i18n: Arc::clone(self.i18n),
        }
    }
}

impl Signex {
    /// The notebook segment of `window`'s bar, as last worked out.
    pub(crate) fn status_notebook(&self, window: iced::window::Id) -> Option<NotebookReadout> {
        status_notebook(self, window)
    }

    /// Work out each window's notebook segment again where its sheet, the
    /// sheet's revision or placement, its selection or the notebook read
    /// changed. Runs after every message.
    pub(crate) fn sync_notebook_status(&mut self) {
        sync_notebook_status(self)
    }

    fn notebook_status_inputs(&self, window: iced::window::Id) -> Inputs<'_> {
        notebook_status_inputs(self, window)
    }

    /// The notebook segment of `window`'s bar; `None` off a sheet, on a
    /// sheet of another project than the notebook read, or with neither a
    /// selected part the notebook writes about nor a badge on the sheet.
    fn notebook_readout(&self, window: iced::window::Id) -> Option<NotebookReadout> {
        notebook_readout(self, window)
    }
}

fn status_notebook(app: &Signex, window: iced::window::Id) -> Option<NotebookReadout> {
    (app.ui_state.annotations.status_bars.get(&window)).and_then(|status| status.readout.clone())
}

fn sync_notebook_status(app: &mut Signex) {
    let main = app.ui_state.main_window_id;
    let mut held = std::mem::take(&mut app.ui_state.annotations.status_bars);
    let windows = &app.ui_state.windows;
    held.retain(|window, _| Some(*window) == main || windows.contains_key(window));
    let others = windows
        .keys()
        .copied()
        .filter(|window| Some(*window) != main);
    for window in main.into_iter().chain(others) {
        let inputs = app.notebook_status_inputs(window);
        if held
            .get(&window)
            .is_some_and(|kept| inputs.are(&kept.stamp))
        {
            continue;
        }
        let stamp = inputs.to_stamp();
        let readout = app.notebook_readout(window);
        held.insert(window, NotebookStatus { stamp, readout });
    }
    app.ui_state.annotations.status_bars = held;
}

fn notebook_status_inputs(app: &Signex, window: iced::window::Id) -> Inputs<'_> {
    let canvas = app.interaction_state.canvas_for_window(window);
    let state = &app.ui_state.annotations;
    let sheet = app.status_sheet_tab(window).map(|tab| {
        let engine = app.document_state.engines.get(&tab.path);
        (
            tab.path.as_path(),
            engine.map(signex_engine::Engine::revision),
        )
    });
    Inputs {
        sheet,
        placement: canvas.designators_key.as_ref(),
        selected: &canvas.selected,
        badges: &state.badges,
        marks: &state.badge_marks,
        hidden: state.badges_hidden,
        target: state.target.as_ref().map(|target| target.0),
        i18n: &app.ui_state.i18n,
    }
}

fn notebook_readout(app: &Signex, window: iced::window::Id) -> Option<NotebookReadout> {
    let tab = app.status_sheet_tab(window)?;
    if !app.of_scanned_project(&tab.path) {
        return None;
    }
    let canvas = app.interaction_state.canvas_for_window(window);
    let state = &app.ui_state.annotations;
    let i18n = &app.ui_state.i18n;
    let selection = selected_part_blocks(canvas, &state.badges, i18n);
    let badges = if state.badges_hidden {
        None
    } else {
        sheet_summary(canvas, &state.badge_marks, i18n)
    };
    (selection.is_some() || badges.is_some()).then_some(NotebookReadout { selection, badges })
}

/// "Notebook badges on · 12 parts and 3 nets carry notes on this sheet";
/// `None` when no part or net of the sheet carries a badge (a project with
/// no notebook among them).
fn sheet_summary(canvas: &CanvasSlot, marks: &NotebookBadges, i18n: &I18n) -> Option<Localized> {
    if marks.is_empty() {
        return None;
    }
    let snapshot = canvas.active_snapshot()?;
    let (parts, nets) = badged_on_sheet(snapshot, marks, &canvas.designators);
    (parts > 0 || nets > 0).then(|| {
        t!(
            i18n, ids::NOTEBOOK_STATUS_BADGES,
            "parts" => parts, "nets" => nets
        )
    })
}

/// "Selected R7 · 3 notebook blocks" when the selection is one part the
/// notebook writes about.
fn selected_part_blocks(canvas: &CanvasSlot, badges: &[Badge], i18n: &I18n) -> Option<Localized> {
    let snapshot = canvas.active_snapshot()?;
    // A parameter text counts with its part (#4070).
    let objects = selected_objects(&snapshot.texts_with_their_parts(&canvas.selected));
    let [only] = objects.as_slice() else {
        return None;
    };
    if only.kind != SelectedKind::Symbol {
        return None;
    }
    let symbol = snapshot.symbols.iter().find(|s| s.uuid == only.uuid)?;
    let name = shown_designator(&canvas.designators, symbol);
    let count = badge_of(badges, &BadgeTarget::Part(name.to_string()))?.count();
    (count > 0).then(|| {
        t!(
            i18n, ids::NOTEBOOK_STATUS_SELECTION_BLOCKS,
            "name" => name, "count" => count
        )
    })
}
