//! `color_net` and `clear_all_net_colors` on a named sheet (#2326): what
//! refuses them, in which order and in which words, and the one undo step on
//! that sheet.

use chrono::TimeZone;
use signex_engine::Engine;
use signex_i18n::RenderTranslatable;

use super::queries::tests::{app_with, path, sheet};
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::diagnostics::{entries_since, newest_entry_id};
use crate::io_ports::Clock;
use crate::keymap::AppCommandId;

/// The named sheet; another one is in view.
const FILE: &str = "net-colour-target.snxsch";
const IN_VIEW: &str = "net-colour-in-view.snxsch";
const COLOR: &str = "color_net";
const CLEAR: &str = "clear_all_net_colors";
const ON_A_WIRE: &[&str] = &["at=5,0", "color=#336699"];
const OFF_A_WIRE: &[&str] = &["at=200,200", "color=#336699"];
/// What each command is given beside the document.
const COMMANDS: [(&str, &[&str]); 2] = [(COLOR, ON_A_WIRE), (CLEAR, &[])];
const CHANNEL: &str = "is a compiled view";
const READ_ONLY: &str = "is read-only";

/// What stands in the way of an edit of the named sheet.
#[derive(Clone, Copy, Debug)]
struct Bars {
    read_only: bool,
    leased: bool,
    channel: bool,
}

const ALL: Bars = Bars {
    read_only: true,
    leased: true,
    channel: true,
};
const LEASED_CHANNEL: Bars = Bars {
    read_only: false,
    ..ALL
};
const ONLY_CHANNEL: Bars = Bars {
    leased: false,
    ..LEASED_CHANNEL
};
const FREE: Bars = Bars {
    channel: false,
    ..ONLY_CHANNEL
};

fn run(app: &mut Signex, name: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(name).expect("a catalog id");
    let document = format!("document={}", path(FILE).display());
    let operands: Vec<&str> = (operands.iter().copied())
        .chain([document.as_str()])
        .collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    app.run_operands(&command, &args).0
}

fn refusal(app: &mut Signex, name: &str, operands: &[&str]) -> String {
    match run(app, name, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{name} {operands:?} was not refused: {other:?}"),
    }
}

/// The two sheets open, the named one with a coloured net, behind `bars`.
fn coloured(bars: Bars) -> Signex {
    let (host, book) = holder_host();
    let mut app = app_with(&[(FILE, 100), (IN_VIEW, 101)]).with_extensions(host);
    let ran = run(&mut app, COLOR, &["at=5,0", "color=#ff0000"]);
    assert!(matches!(ran, CommandOutcome::Ran), "{ran:?}");
    if bars.read_only {
        let mut newer = sheet(100);
        newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
        let engine = Engine::new(newer).expect("engine");
        app.document_state.engines.insert(path(FILE), engine);
    }
    if bars.channel {
        place_as_repeat(&mut app, &path(FILE));
        app.set_shown_channel(path(FILE), Some(1));
    }
    if bars.leased {
        hold(&book, &path(FILE));
    }
    app
}

fn document(app: &Signex) -> serde_json::Value {
    let engine = &app.document_state.engines[&path(FILE)];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

/// The lines Messages took after `mark` that name one of the refusals here.
fn said_since(mark: Option<u64>) -> Vec<String> {
    let wanted = [CHANNEL, HELD_REASON, READ_ONLY, "Engine command"];
    entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .filter(|line| wanted.iter().any(|part| line.contains(part)))
        .collect()
}

#[test]
fn a_net_colour_names_read_only_then_the_lease_then_the_channel() {
    for (name, operands) in COMMANDS {
        for (bars, expected) in [
            (ALL, READ_ONLY),
            (LEASED_CHANNEL, HELD_REASON),
            (ONLY_CHANNEL, CHANNEL),
        ] {
            let mut app = coloured(bars);
            let before = document(&app);
            let mark = newest_entry_id();

            let reason = refusal(&mut app, name, operands);

            assert!(reason.contains(expected), "{name} {bars:?}: {reason}");
            let said = said_since(mark);
            assert_eq!(said.len(), 1, "{name} {bars:?}: {said:?}");
            assert!(said[0].contains(expected), "{name} {bars:?}: {said:?}");
            assert_eq!(document(&app), before, "{name} {bars:?}");
        }
    }
}

/// Clearing a barred sheet is refused with the reason every edit of it gets.
#[test]
fn a_clear_of_a_barred_sheet_gives_the_usual_reason() {
    for bars in [ALL, LEASED_CHANNEL, ONLY_CHANNEL] {
        let usual = refusal(&mut coloured(bars), COLOR, ON_A_WIRE);
        let clear = refusal(&mut coloured(bars), CLEAR, &[]);
        assert_eq!(clear, usual, "{bars:?}");
    }
}

/// What the command itself finds is said after the read-only sheet and the
/// lease, and before the channel view.
#[test]
fn a_net_colour_with_nothing_to_do_is_said_before_the_channel_view() {
    let mut app = coloured(LEASED_CHANNEL);
    let held = refusal(&mut app, COLOR, OFF_A_WIRE);
    assert!(held.contains(HELD_REASON), "{held}");

    let mut app = coloured(ONLY_CHANNEL);
    let off = refusal(&mut app, COLOR, OFF_A_WIRE);
    assert_eq!(off, "there is no wire at 200,200");

    // A colour the net has is found by the run, so the view is named first.
    let same = refusal(&mut app, COLOR, &["at=5,0", "color=#ff0000"]);
    assert!(same.contains(CHANNEL), "{same}");

    let (host, _book) = holder_host();
    let mut app = app_with(&[(FILE, 100)]).with_extensions(host);
    place_as_repeat(&mut app, &path(FILE));
    app.set_shown_channel(path(FILE), Some(1));
    let none = refusal(&mut app, CLEAR, &[]);
    assert_eq!(none, "there are no net colours to clear");
}

#[test]
fn a_net_colour_is_one_undo_step_on_the_named_sheet_alone() {
    let noon = chrono::Local.with_ymd_and_hms(2026, 3, 4, 12, 0, 0);
    let noon = noon.single().expect("noon is one local time");
    for (name, operands) in COMMANDS {
        let mut app = coloured(FREE);
        // A clock that stands still: a new minute draws `${CurrentTime}` anew.
        app.configure_clock(Clock::Fixed(noon));
        app.refresh_panel_ctx();
        let before = document(&app);
        let at = app.document_state.engines[&path(FILE)].undo_position();
        let in_view = app.document_state.engines[&path(IN_VIEW)].revision();
        let clears = app.interaction_state.active_canvas().content_cache_clears;

        let ran = run(&mut app, name, operands);

        assert!(matches!(ran, CommandOutcome::Ran), "{name}: {ran:?}");
        assert_ne!(document(&app), before, "{name}");
        assert!(app.document_state.is_document_dirty(&path(FILE)), "{name}");
        assert!(app.document_state.agent_edits.target.is_none(), "{name}");
        let shown = &app.document_state.engines[&path(IN_VIEW)];
        assert_eq!(shown.revision(), in_view, "{name}: the sheet in view");
        let after = app.interaction_state.active_canvas().content_cache_clears;
        assert_eq!(after, clears, "{name}: the sheet in view is not redrawn");
        let engine = app.document_state.engines.get_mut(&path(FILE));
        let engine = engine.expect("the named sheet");
        assert_eq!(engine.undo_position(), at + 1, "{name}");
        assert!(engine.undo().expect("it undoes").is_some(), "{name}");
        assert_eq!(document(&app), before, "{name} undone");
    }
}

#[test]
fn a_net_colour_the_net_has_is_refused_and_is_no_undo_step() {
    let mut app = coloured(FREE);
    let at = app.document_state.engines[&path(FILE)].undo_position();
    let same = refusal(&mut app, COLOR, &["at=5,0", "color=#ff0000"]);
    assert_eq!(same, "the net already has that colour");
    let engine = &app.document_state.engines[&path(FILE)];
    assert_eq!(engine.undo_position(), at);
}
