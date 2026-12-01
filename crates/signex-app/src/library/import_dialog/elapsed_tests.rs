//! Step 3's elapsed time (#3307): shown while an import runs, read off the
//! host's clock ticks (set here, never slept for), and the phase list is
//! the converter's own, unchanged by it.

use std::time::{Duration, Instant};

use signex_i18n::I18n;

use super::progress::{RunClock, format_elapsed};
use super::tests::{d, dialog};
use super::view::elapsed_words;
use super::{ImportDialogMsg, ImportDialogState, Step};
use crate::app::Signex;
use crate::library_import::{ProgressEvent, RunMode};

/// The app with the dialog on step 3 of a running import that began at
/// `started`.
fn importing(started: Instant) -> Signex {
    let (mut app, _boot) = Signex::new();
    let mut state = ImportDialogState {
        step: Step::Import,
        awaiting: Some(RunMode::Import),
        ..ImportDialogState::new()
    };
    state.clock.start(started);
    app.library.import_dialog = Some(Box::new(state));
    app
}

/// The elapsed line as shown, without the isolation marks Fluent adds
/// around a placeable.
fn shown(app: &Signex) -> Option<String> {
    let line = elapsed_words(dialog(app), &I18n::en_us())?;
    Some(
        line.into_string()
            .chars()
            .filter(|c| !matches!(c, '\u{2068}' | '\u{2069}'))
            .collect(),
    )
}

fn at(base: Instant, secs: u64) -> crate::app::Message {
    d(ImportDialogMsg::ElapsedTicked(
        base + Duration::from_secs(secs),
    ))
}

#[test]
fn the_elapsed_line_follows_the_hosts_clock_while_an_import_runs() {
    let base = Instant::now();
    let mut app = importing(base);
    assert_eq!(shown(&app).as_deref(), Some("Elapsed 0:00"));
    drop(app.update(at(base, 75)));
    assert_eq!(shown(&app).as_deref(), Some("Elapsed 1:15"));
    drop(app.update(at(base, 3725)));
    assert_eq!(shown(&app).as_deref(), Some("Elapsed 1:02:05"));
}

#[test]
fn no_elapsed_line_before_a_run_has_started() {
    let app = {
        let (mut app, _boot) = Signex::new();
        app.library.import_dialog = Some(Box::new(ImportDialogState::new()));
        app
    };
    assert_eq!(shown(&app), None);
}

#[test]
fn a_tick_that_runs_backwards_or_before_any_run_changes_nothing() {
    let base = Instant::now();
    let mut clock = RunClock::default();
    clock.tick(base + Duration::from_secs(9));
    assert_eq!(clock.elapsed(), None, "no run, no time");
    clock.start(base);
    clock.tick(base + Duration::from_secs(30));
    clock.tick(base + Duration::from_secs(10));
    assert_eq!(clock.elapsed(), Some(Duration::from_secs(30)));
}

#[test]
fn the_phase_list_is_the_converters_with_or_without_the_clock() {
    let base = Instant::now();
    let mut app = importing(base);
    let phase = |name: &str| ProgressEvent::Phase {
        phase: name.into(),
        total: Some(4),
    };
    {
        let state = app.library.import_dialog.as_deref_mut().expect("open");
        state.record_progress(&phase("read"));
        state.record_progress(&phase("convert"));
    }
    let before = dialog(&app).phases.clone();
    drop(app.update(at(base, 42)));
    assert_eq!(dialog(&app).phases, before);
    let names: Vec<&str> = before.iter().map(|l| l.phase.as_str()).collect();
    assert_eq!(names, ["read", "convert"]);
}

#[test]
fn elapsed_time_reads_as_minutes_and_seconds_then_hours() {
    let secs = Duration::from_secs;
    assert_eq!(format_elapsed(secs(0)), "0:00");
    assert_eq!(format_elapsed(secs(59)), "0:59");
    assert_eq!(format_elapsed(secs(600)), "10:00");
    assert_eq!(format_elapsed(secs(3600)), "1:00:00");
    assert_eq!(format_elapsed(Duration::from_millis(1999)), "0:01");
}
