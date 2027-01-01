//! Which sheet an edit acts on, by where it comes from: the sheet in view,
//! the sheet its `document` names, and the sheet of the undocked window it
//! was made in. The edit, its undo step, the dirty mark, a refusal and the
//! repaint all follow that sheet, and the other open one is left alone.

use std::collections::{BTreeMap, HashMap};

use iced::Task;
use iced::window::Id;
use signex_engine::Command;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{Junction, Point};

use super::groups::undock;
use super::{dirty, fresh_cache};
use crate::app::command::queries::tests::{app_with, path, sheet};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver as colours;
use crate::app::sheet_write::SheetWrite;
use crate::app::{Signex, UndoGroupKind};
use crate::canvas::CanvasSlot;
use crate::keymap::AppCommandId;

/// The sheet the main window shows, and the one an undocked window shows.
const IN_VIEW: &str = "a.snxsch";
const IN_WINDOW: &str = "b.snxsch";

#[derive(Clone, Copy, Debug)]
enum Origin {
    /// The main window, with no `document`.
    InView,
    /// The main window, with `document` naming the other sheet.
    Named,
    /// The undocked window, with no `document`.
    Window,
}

const ALL: [Origin; 3] = [Origin::InView, Origin::Named, Origin::Window];

impl Origin {
    /// The sheet the edit belongs on, and the one it must not touch.
    fn sheets(self) -> (&'static str, &'static str) {
        match self {
            Self::InView => (IN_VIEW, IN_WINDOW),
            Self::Named | Self::Window => (IN_WINDOW, IN_VIEW),
        }
    }
}

/// Both sheets open and clean, each drawn where it is shown.
fn two_shown() -> (Signex, Id) {
    let mut app = app_with(&[(IN_WINDOW, 101), (IN_VIEW, 100)]);
    app.ui_state.main_window_id = Some(Id::unique());
    let cache = fresh_cache(&app, &path(IN_VIEW));
    app.interaction_state.canvas.set_render_cache(Some(cache));
    let window = undock(&mut app, &path(IN_WINDOW));
    (app, window)
}

/// Place a junction from `from`.
fn place(app: &mut Signex, window: Id, from: Origin) -> CommandOutcome {
    place_at(app, window, from, "at=50.8,50.8")
}

/// Place a junction from `from` at the point the operand `at` names.
fn place_at(app: &mut Signex, window: Id, from: Origin, at: &str) -> CommandOutcome {
    let command = AppCommandId::new("place_junction").expect("a valid id");
    let document = format!("document={}", path(IN_WINDOW).display());
    let mut operands = vec![at];
    if matches!(from, Origin::Named) {
        operands.push(&document);
    }
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    if !matches!(from, Origin::Window) {
        return app.run_operands_settled(&command, &args).0;
    }
    let mut outcome = None;
    let _task = app.run_in_window(window, false, |app| {
        outcome = Some(app.run_operands_settled(&command, &args).0);
        Task::none()
    });
    outcome.expect("the window is open")
}

/// Undo where the person sees the sheet: in the window, or on its tab.
fn undo(app: &mut Signex, window: Id, from: Origin) -> bool {
    if !matches!(from, Origin::Window) {
        colours::activate(app, &path(from.sheets().0));
        return app.apply_engine_undo(true);
    }
    step_in_window(app, window, true)
}

/// One undo (`undo`) or redo in the undocked `window`.
fn step_in_window(app: &mut Signex, window: Id, undo: bool) -> bool {
    let mut stepped = false;
    let _task = app.run_in_window(window, true, |app| {
        stepped = if undo {
            app.apply_engine_undo(true)
        } else {
            app.apply_engine_redo(true)
        };
        Task::none()
    });
    stepped
}

fn junctions(app: &Signex, file: &str) -> usize {
    let engine = &app.document_state.engines[&path(file)];
    engine.document().junctions.len()
}

/// How many junctions the window that shows `file` draws.
fn drawn(app: &Signex, window: Id, file: &str) -> usize {
    let slot: &CanvasSlot = if file == IN_VIEW {
        &app.interaction_state.canvas
    } else {
        &app.interaction_state.canvases[&window]
    };
    let snapshot = slot.active_snapshot().expect("a render cache");
    snapshot.junctions.len()
}

fn can_undo(app: &Signex, file: &str) -> bool {
    app.document_state.engines[&path(file)].can_undo()
}

/// Make the open sheet `file` read-only, as one from a newer Signex is.
fn make_read_only(app: &mut Signex, file: &str) {
    let mut newer = sheet(102);
    newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let engine = signex_engine::Engine::new(newer).expect("engine");
    app.document_state.engines.insert(path(file), engine);
}

fn assert_untouched(app: &Signex, window: Id, file: &str, before: usize, case: &str) {
    assert_eq!(junctions(app, file), before, "{case}: {file}");
    assert_eq!(drawn(app, window, file), before, "{case}: {file} drawn");
    assert!(!can_undo(app, file), "{case}: {file} has no undo step");
    assert!(!dirty(app, &path(file)), "{case}: {file} stays clean");
}

#[test]
fn an_edit_its_dirty_mark_repaint_and_undo_follow_the_sheet_it_came_from() {
    for from in ALL {
        let case = format!("{from:?}");
        let (mut app, window) = two_shown();
        let (own, other) = from.sheets();
        let before = junctions(&app, own);
        let other_before = junctions(&app, other);

        assert_eq!(place(&mut app, window, from), CommandOutcome::Ran, "{case}");

        assert_eq!(junctions(&app, own), before + 1, "{case}");
        assert_eq!(drawn(&app, window, own), before + 1, "{case}: repainted");
        assert!(can_undo(&app, own), "{case}: one undo step");
        assert!(dirty(&app, &path(own)), "{case}: dirty");
        assert_untouched(&app, window, other, other_before, &case);
        let docs = &app.document_state;
        assert_eq!(docs.active_path, Some(path(IN_VIEW)), "{case}: no switch");
        assert!(docs.agent_edits.target.is_none(), "{case}: target put back");

        assert!(undo(&mut app, window, from), "{case}: undone");
        assert_eq!(junctions(&app, own), before, "{case}: undone");
        assert_eq!(drawn(&app, window, own), before, "{case}: undo repainted");
        assert!(!can_undo(&app, own), "{case}: it was one step");
        assert!(!dirty(&app, &path(own)), "{case}: at the saved state");
        assert_eq!(junctions(&app, other), other_before, "{case}: {other}");
    }
}

/// Both sheets hold a step of their own: undo and redo move the one the
/// person is on, and the other keeps its edit.
#[test]
fn an_undo_and_a_redo_leave_the_other_sheets_own_step_alone() {
    for from in [Origin::InView, Origin::Window] {
        let case = format!("{from:?}");
        let (mut app, window) = two_shown();
        let (own, other) = from.sheets();
        let (own_before, other_before) = (junctions(&app, own), junctions(&app, other));
        for origin in [Origin::InView, Origin::Window] {
            let placed = place(&mut app, window, origin);
            assert_eq!(placed, CommandOutcome::Ran, "{case}: {origin:?}");
        }
        let assert_own = |app: &Signex, count: usize, edited: bool| {
            assert_eq!(junctions(app, own), count, "{case}: {own}");
            assert_eq!(drawn(app, window, own), count, "{case}: {own} drawn");
            assert_eq!(dirty(app, &path(own)), edited, "{case}: {own} dirty");
            assert_eq!(junctions(app, other), other_before + 1, "{case}: {other}");
            assert_eq!(drawn(app, window, other), other_before + 1, "{case}");
            assert!(can_undo(app, other), "{case}: {other} keeps its step");
            assert!(dirty(app, &path(other)), "{case}: {other} stays dirty");
        };

        assert!(undo(&mut app, window, from), "{case}: undone");
        assert_own(&app, own_before, false);

        let redone = match from {
            Origin::Window => step_in_window(&mut app, window, false),
            Origin::InView | Origin::Named => app.apply_engine_redo(true),
        };
        assert!(redone, "{case}: redone");
        assert_own(&app, own_before + 1, true);
    }
}

/// Place one junction on both sheets as one step, from the main window or
/// the undocked one.
fn place_on_both(app: &mut Signex, window: Id, from: Origin) {
    let write = |app: &mut Signex| {
        let loaded = HashMap::new();
        let run = SheetWrite {
            label: "Test run",
            outcome: "written",
            kind: UndoGroupKind::Parameters,
            loaded: &loaded,
        };
        let edits = BTreeMap::from([(path(IN_VIEW), 1_u128), (path(IN_WINDOW), 2)]);
        app.write_sheets_as_group(&run, edits, |_, id| {
            let junction = Junction {
                uuid: uuid::Uuid::from_u128(0xC0DE + id),
                position: Point::new(50.8, 50.8),
                ..Default::default()
            };
            vec![Command::PlaceJunction { junction }]
        })
    };
    let mut written = None;
    if matches!(from, Origin::Window) {
        let _task = app.run_in_window(window, true, |app| {
            written = Some(write(app));
            Task::none()
        });
    } else {
        written = Some(write(app));
    }
    assert_eq!(written, Some(Ok(2)), "{from:?}: both sheets changed");
}

/// A run over both sheets is one step, whichever window it starts in: both
/// change, and the window it starts in draws its own.
#[test]
fn a_run_over_both_sheets_is_one_step_from_either_window() {
    for from in [Origin::InView, Origin::Window] {
        let case = format!("{from:?}");
        let (mut app, window) = two_shown();
        let (own, _) = from.sheets();
        let before = [IN_VIEW, IN_WINDOW].map(|file| junctions(&app, file));

        place_on_both(&mut app, window, from);

        let after = [IN_VIEW, IN_WINDOW].map(|file| junctions(&app, file));
        assert_eq!(after, before.map(|count| count + 1), "{case}");
        assert_eq!(drawn(&app, window, own), junctions(&app, own), "{case}");
        for file in [IN_VIEW, IN_WINDOW] {
            assert!(dirty(&app, &path(file)), "{case}: {file} dirty");
        }
        assert_eq!(app.document_state.undo_groups.len(), 1, "{case}: one group");

        assert!(undo(&mut app, window, from), "{case}: undone");
        let undone = [IN_VIEW, IN_WINDOW].map(|file| junctions(&app, file));
        assert_eq!(undone, before, "{case}: both went back");
    }
}

/// Three sheets, each in a window of its own: an edit without a `document`
/// goes to the sheet of the window it was made in, and to no other.
#[test]
fn an_edit_from_each_of_several_windows_goes_to_the_sheet_of_that_window() {
    const IN_SECOND: &str = "c.snxsch";
    let files = [IN_VIEW, IN_WINDOW, IN_SECOND];
    let mut app = app_with(&[(IN_SECOND, 102), (IN_WINDOW, 101), (IN_VIEW, 100)]);
    let main = Id::unique();
    app.ui_state.main_window_id = Some(main);
    let cache = fresh_cache(&app, &path(IN_VIEW));
    app.interaction_state.canvas.set_render_cache(Some(cache));
    let first = undock(&mut app, &path(IN_WINDOW));
    let second = undock(&mut app, &path(IN_SECOND));

    for (window, own) in [(first, IN_WINDOW), (main, IN_VIEW), (second, IN_SECOND)] {
        let before = files.map(|file| junctions(&app, file));

        // `run_in_window` runs in the main window too, with nothing swapped.
        let placed = place(&mut app, window, Origin::Window);

        assert_eq!(placed, CommandOutcome::Ran, "{own}");
        for (file, count) in files.into_iter().zip(before) {
            let added = usize::from(file == own);
            assert_eq!(junctions(&app, file), count + added, "from {own}: {file}");
        }
        let docs = &app.document_state;
        assert_eq!(docs.active_path, Some(path(IN_VIEW)), "{own}: no switch");
    }
}

/// The checks of an edit read the sheet it came from too: the two sheets are
/// on grids of their own, and each point is on the grid of one only.
#[test]
fn a_point_is_judged_on_the_grid_of_the_sheet_it_came_from() {
    for from in ALL {
        let case = format!("{from:?}");
        let (mut app, window) = two_shown();
        colours::set_sheet_grid(&mut app, &path(IN_VIEW), 1.27);
        colours::set_sheet_grid(&mut app, &path(IN_WINDOW), 0.5);
        let (on_view, on_window) = ("at=50.8,50.8", "at=50.5,50.5");
        let (own, other) = from.sheets();
        let (fits, off, grid) = if own == IN_VIEW {
            (on_view, on_window, "the 1.27 mm grid")
        } else {
            (on_window, on_view, "the 0.5 mm grid")
        };
        let (before, other_before) = (junctions(&app, own), junctions(&app, other));

        let CommandOutcome::Disabled { reason } = place_at(&mut app, window, from, off) else {
            panic!("{case}: {off} is on the grid of {other} only");
        };
        let reason = reason.render_en_us();
        assert!(reason.contains(grid), "{case}: {reason}");
        assert_eq!(junctions(&app, own), before, "{case}");

        let placed = place_at(&mut app, window, from, fits);
        assert_eq!(placed, CommandOutcome::Ran, "{case}");
        assert_eq!(junctions(&app, own), before + 1, "{case}");
        assert_eq!(junctions(&app, other), other_before, "{case}: {other}");
    }
}

/// The read-only refusal is the edited sheet's: it stops an edit there and
/// changes nothing.
#[test]
fn an_edit_is_refused_when_the_sheet_it_came_from_is_read_only() {
    for from in ALL {
        let case = format!("{from:?}");
        let (mut app, window) = two_shown();
        let (own, other) = from.sheets();
        make_read_only(&mut app, own);
        let before = junctions(&app, own);
        let other_before = junctions(&app, other);

        let CommandOutcome::Disabled { reason } = place(&mut app, window, from) else {
            panic!("{case}: a read-only sheet takes no edit");
        };

        let reason = reason.render_en_us();
        assert!(reason.contains("read-only"), "{case}: {reason}");
        assert_untouched(&app, window, own, before, &case);
        assert_untouched(&app, window, other, other_before, &case);
    }
}

/// The other open sheet is read-only: that is no reason to refuse this edit.
#[test]
fn an_edit_lands_when_only_the_other_open_sheet_is_read_only() {
    for from in ALL {
        let (mut app, window) = two_shown();
        let (own, other) = from.sheets();
        make_read_only(&mut app, other);
        let before = junctions(&app, own);

        assert_eq!(
            place(&mut app, window, from),
            CommandOutcome::Ran,
            "{from:?}"
        );

        assert_eq!(junctions(&app, own), before + 1, "{from:?}");
        assert!(!can_undo(&app, other), "{from:?}: {other}");
    }
}
