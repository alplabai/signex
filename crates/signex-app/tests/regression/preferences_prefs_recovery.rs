//! #602 — the Preferences prefs-file banner and its recovery action must
//! actually be wired to the handler.
//!
//! `crates/signex-app/src/fonts/prefs_file.rs` owns the filesystem
//! behaviour (rename, `.bak` laddering, the `{}` re-seed, writes resuming)
//! and tests it hermetically against tempdirs. What no test covered
//! anywhere was the wiring: opening Preferences re-probes the file, saving
//! re-probes it again, and `PrefMsg::ResetPrefsFile` reaches the handler at
//! all. The keymap side left the same gap — `keymap/profile_tests.rs`
//! re-enacts its handler by hand rather than driving
//! `app/handlers/preferences.rs`.
//!
//! **Sharing the prefs path, safely.** Integration tests run under the
//! `__internal_tests` feature, so `config_root()` is ONE per-process
//! tempdir shared by every test in this binary, and `prefs_path()` caches
//! it in a `OnceLock`. Two tests here have to seed a broken file at that
//! shared path, because "the flag gets SET" is the direction that can
//! actually fail — a test that only ever sees a healthy file also passes
//! against an unconditional `prefs_load_error = None`, which would delete
//! the whole feature and leave the suite green.
//!
//! That is safe for three reasons, all checked rather than
//! assumed:
//!
//! 1. Every test in this module takes [`serial`] first, so no two of them
//!    disagree about what is at the shared path, and [`PrefsPathGuard`]
//!    puts it back on every exit path including a panicking assertion.
//! 2. No other registered test in this binary depends on that file. Every
//!    prefs test uses the `_at(tempdir)` variants
//!    (`tests/regression/prefs.rs`), no test drives `PrefMsg::Save`, and
//!    no test asserts on the shared prefs bytes. A reader that hits the
//!    seeded broken file falls back to exactly the defaults it already
//!    gets from the absent file, so no assertion anywhere changes. The
//!    exception is the stock-copy restart tests, which read their pref
//!    back and so hold [`serial`] too (#2493).
//! 3. Seeds and restores go through `replace_prefs_file_for_test`, under
//!    the app's own prefs lock, so a test outside [`serial`] that writes a
//!    setting at that moment cannot put its older copy back over them.

use std::sync::Mutex;

use signex_app::app::{Message, PreferencesMsg, Signex};
use signex_app::preferences::PrefMsg;

fn inner(msg: PrefMsg) -> Message {
    Message::Preferences(PreferencesMsg::Inner(msg))
}

/// Serialises the tests in this module against each other. They share one
/// per-process prefs path and two of them seed a broken file there, so
/// `cargo test`'s default parallelism would otherwise let one test's
/// broken file fail another's healthy-file precondition — and worse, let
/// the recovery action rename the shared file out from under it.
static PREFS_PATH_LOCK: Mutex<()> = Mutex::new(());

/// A poisoned lock is not a reason to fail every remaining test: the guard
/// protects a file path, not an invariant that a panicking test can leave
/// half-applied, and [`PrefsPathGuard`] has already restored the path by
/// the time this lock is released.
pub(crate) fn serial() -> std::sync::MutexGuard<'static, ()> {
    PREFS_PATH_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Snapshots the shared config files these tests can disturb and puts
/// them back when it goes out of scope — on the assertion-failure path
/// too, which is why this is a `Drop` guard and not a tail call at the end
/// of the test body.
///
/// The keymap file is in here because `PrefMsg::Save` persists the keymap
/// working copy as well as the prefs, so the one test that drives a real
/// Save would otherwise leave `keyboard_shortcuts.toml` behind for every
/// later `Signex::new()` in this binary to load.
pub(crate) struct PrefsPathGuard {
    path: std::path::PathBuf,
    before: Option<Vec<u8>>,
    keymap_path: Option<std::path::PathBuf>,
    keymap_before: Option<Vec<u8>>,
}

impl PrefsPathGuard {
    pub(crate) fn capture() -> Self {
        let path = signex_app::fonts::prefs_file_path();
        let before = std::fs::read(&path).ok();
        let keymap_path = signex_app::keymap::config_path();
        let keymap_before = keymap_path.as_ref().and_then(|p| std::fs::read(p).ok());
        Self {
            path,
            before,
            keymap_path,
            keymap_before,
        }
    }

    /// Put malformed JSON at the shared prefs path, under the app's prefs
    /// lock: a test outside [`serial`] may be writing the file just then.
    fn seed_broken(&self) {
        signex_app::fonts::replace_prefs_file_for_test(Some(br#"{"theme": "signex""#))
            .expect("seed a malformed shared prefs file");
    }
}

/// Put `path` back to `before` — content restored, or removed again when
/// it did not exist. A `NotFound` on the removal is already the state
/// being asked for.
fn restore(path: &std::path::Path, before: Option<&Vec<u8>>) -> std::io::Result<()> {
    match before {
        Some(bytes) => std::fs::write(path, bytes),
        None => match std::fs::remove_file(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    }
}

impl Drop for PrefsPathGuard {
    fn drop(&mut self) {
        let mut failures: Vec<String> = Vec::new();
        // Under the app's prefs lock, as a test outside `serial` may be
        // writing the file at this moment.
        let restored = signex_app::fonts::replace_prefs_file_for_test(self.before.as_deref());
        if let Err(error) = restored {
            failures.push(format!(
                "could not restore the shared prefs file at {}: {error}",
                self.path.display()
            ));
        }
        if let Some(keymap_path) = self.keymap_path.as_deref()
            && let Err(error) = restore(keymap_path, self.keymap_before.as_ref())
        {
            failures.push(format!(
                "could not restore the shared keymap file at {}: {error}",
                keymap_path.display()
            ));
        }
        if failures.is_empty() {
            return;
        }
        let message = failures.join("; ");
        // Panicking while already unwinding aborts the whole test binary
        // and hides the assertion that actually failed, so only escalate
        // when this drop is not itself part of a failure.
        if std::thread::panicking() {
            eprintln!("{message}");
        } else {
            panic!("{message}");
        }
    }
}

/// The guard is the whole reason the recovery action is safe to run beside
/// the other tests, and it is also the behaviour that protects a user who
/// repaired the file by hand between the banner being painted and the
/// click. A refactor that drops it renames a healthy prefs.json away —
/// #594 again.
#[test]
fn resetting_a_healthy_prefs_file_moves_nothing_and_says_so() {
    // Arrange
    let _serial = serial();
    let guard = PrefsPathGuard::capture();
    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let before = std::fs::read(&guard.path).ok();
    assert!(
        app.ui_state.prefs_load_error.is_none(),
        "fixture precondition: the shared test prefs file is healthy or absent, got {:?}",
        app.ui_state.prefs_load_error
    );

    // Act
    let _ = app.update(inner(PrefMsg::ResetPrefsFile));

    // Assert
    assert_eq!(
        app.ui_state.preferences_prefs_status,
        "Your preferences file is readable again — nothing was moved.",
        "a healthy file must be reported as healthy, not reset"
    );
    assert_eq!(
        std::fs::read(&guard.path).ok(),
        before,
        "a healthy prefs file must be left exactly as it was"
    );
    assert!(
        !guard.path.with_file_name("prefs.json.bak").exists(),
        "nothing may be moved aside while the file loads cleanly"
    );
}

/// The banner is state, and the action has to clear it — otherwise a user
/// who resets is left staring at the same warning with no way to dismiss
/// it. Pre-set the flag to a stale value the way a boot-time failure
/// would, then drive the message the button emits.
#[test]
fn resetting_clears_a_stale_load_error_flag() {
    // Arrange
    let _serial = serial();
    let _guard = PrefsPathGuard::capture();
    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    app.ui_state.prefs_load_error = Some("is not valid JSON: expected `,` or `}`".to_string());

    // Act
    let _ = app.update(inner(PrefMsg::ResetPrefsFile));

    // Assert
    assert!(
        app.ui_state.prefs_load_error.is_none(),
        "the banner flag must be cleared, got {:?}",
        app.ui_state.prefs_load_error
    );
    assert!(
        !app.ui_state.preferences_prefs_status.is_empty(),
        "the user must be told what the action did"
    );
}

/// Opening Preferences re-probes the file rather than trusting the boot
/// snapshot, so a hand repair is picked up without a restart.
///
/// Both directions, because only one of them can fail. Asserting that a
/// stale flag is cleared also passes against a handler changed to an
/// unconditional `prefs_load_error = None` — which deletes the feature and
/// keeps the suite green. Seeding a genuinely broken file and demanding
/// the flag be SET, naming the parse failure, is the half with teeth.
#[test]
fn opening_preferences_reprobes_the_prefs_file() {
    // Arrange
    let _serial = serial();
    let guard = PrefsPathGuard::capture();
    guard.seed_broken();
    let (mut app, _t) = Signex::new();

    // Act — the probe runs in the task Open returns (#3736).
    let task = app.update(Message::Preferences(PreferencesMsg::Open));
    crate::drive::drive(&mut app, task);

    // Assert
    let reported = app
        .ui_state
        .prefs_load_error
        .clone()
        .expect("a malformed prefs file must raise the flag when the dialog opens");
    assert!(
        reported.starts_with("is not valid JSON:"),
        "the banner must name the parse failure, got {reported}"
    );

    // Act — the other direction: repair the file (here, remove it, which
    // is the fresh-install state the writer starts from) and reopen.
    std::fs::remove_file(&guard.path).expect("remove the seeded malformed prefs file");
    let _ = app.update(Message::Preferences(PreferencesMsg::Close));
    let task = app.update(Message::Preferences(PreferencesMsg::Open));
    crate::drive::drive(&mut app, task);

    // Assert
    assert!(
        app.ui_state.prefs_load_error.is_none(),
        "a repaired file must clear the flag on the next open, got {:?}",
        app.ui_state.prefs_load_error
    );
}

/// #3736 (app-handlers-3-7): opening Preferences reads no file on the
/// update thread. The probe runs in the task Open returns, and its result
/// lands as a message.
#[test]
fn opening_preferences_probes_the_prefs_file_in_its_task() {
    // Arrange
    let _serial = serial();
    let guard = PrefsPathGuard::capture();
    guard.seed_broken();
    let (mut app, _t) = Signex::new();
    app.ui_state.prefs_load_error = None;

    // Act
    let task = app.update(Message::Preferences(PreferencesMsg::Open));

    // Assert — nothing read yet.
    assert!(
        app.ui_state.prefs_load_error.is_none(),
        "Open read prefs.json on the update thread: {:?}",
        app.ui_state.prefs_load_error
    );

    // Act — the task's probe lands.
    crate::drive::drive(&mut app, task);

    // Assert
    let reported = app
        .ui_state
        .prefs_load_error
        .clone()
        .expect("the probe in Open's task raises the flag");
    assert!(
        reported.starts_with("is not valid JSON:"),
        "the banner must name the parse failure, got {reported}"
    );
}

/// #3736 review: Discard & Close re-probes prefs.json as it did before the
/// probe moved off the update thread, so a file repaired while the dialog
/// was open does not keep its banner into the next opening's first frame.
#[test]
fn discard_and_close_reprobes_the_prefs_file() {
    // Arrange
    let _serial = serial();
    let guard = PrefsPathGuard::capture();
    guard.seed_broken();
    let (mut app, _t) = Signex::new();
    let task = app.update(Message::Preferences(PreferencesMsg::Open));
    crate::drive::drive(&mut app, task);
    assert!(
        app.ui_state.prefs_load_error.is_some(),
        "fixture precondition: the open probe raised the flag"
    );
    std::fs::remove_file(&guard.path).expect("remove the seeded malformed prefs file");

    // Act
    let task = app.update(inner(PrefMsg::DiscardAndClose));
    crate::drive::drive(&mut app, task);

    // Assert
    assert!(
        app.ui_state.prefs_load_error.is_none(),
        "Discard & Close left a repaired file's banner up: {:?}",
        app.ui_state.prefs_load_error
    );
}

/// A file that breaks *while* Preferences is open has no other route to
/// the banner: `handle_preferences_open_requested` early-returns when the
/// dialog is already up, so without the probe at the end of the Save arm
/// every write is refused while the dialog reports success — the exact
/// invisible-failure state #602 exists to remove.
#[test]
fn saving_reprobes_a_file_that_broke_while_the_dialog_was_open() {
    // Arrange
    let _serial = serial();
    let guard = PrefsPathGuard::capture();
    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    assert!(
        app.ui_state.prefs_load_error.is_none(),
        "fixture precondition: the file is healthy when the dialog opens, got {:?}",
        app.ui_state.prefs_load_error
    );

    // Act — hand-edit the file into a syntax error beside the running app,
    // the workflow the banner's own "repair it by hand" advice invites,
    // then save without ever closing the dialog.
    guard.seed_broken();
    {
        let task = app.update(inner(PrefMsg::Save));
        crate::drive::drive(&mut app, task);
    }

    // Assert
    let reported = app
        .ui_state
        .prefs_load_error
        .clone()
        .expect("a save whose prefs writes were refused must raise the banner");
    assert!(
        reported.starts_with("is not valid JSON:"),
        "the banner must name the parse failure, got {reported}"
    );
}

/// The status line is feedback about one action, not an edit — reporting
/// it must never trip the unsaved-changes guard, or the user is trapped in
/// a dialog that refuses to close. Same rule as the export status lines.
#[test]
fn reporting_the_reset_outcome_does_not_mark_the_dialog_dirty() {
    // Arrange
    let _serial = serial();
    let _guard = PrefsPathGuard::capture();
    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    assert!(
        !app.ui_state.preferences_dirty,
        "fixture precondition: a freshly opened dialog is clean"
    );

    // Act
    let _ = app.update(inner(PrefMsg::ResetPrefsFile));

    // Assert
    // The status line comes first on purpose: `preferences_dirty` was
    // already `false`, so asserting only that it stayed `false` passes
    // against an empty `PrefMsg::ResetPrefsFile` arm. Demanding the
    // action reported something makes a no-op arm fail here instead —
    // the same guard the sibling reopening test uses.
    assert!(
        !app.ui_state.preferences_prefs_status.is_empty(),
        "precondition for the real assertion: the action leaves a status line"
    );
    assert!(
        !app.ui_state.preferences_dirty,
        "a recovery status line is not an unsaved change"
    );
}

/// Reopening the dialog is a fresh session for transient feedback: the
/// last reset's result must not still be sitting in the banner.
#[test]
fn reopening_preferences_clears_the_reset_status() {
    // Arrange
    let _serial = serial();
    let _guard = PrefsPathGuard::capture();
    let (mut app, _t) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(inner(PrefMsg::ResetPrefsFile));
    assert!(
        !app.ui_state.preferences_prefs_status.is_empty(),
        "fixture precondition: the action leaves a status line"
    );
    let _ = app.update(Message::Preferences(PreferencesMsg::Close));

    // Act
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));

    // Assert
    assert!(
        app.ui_state.preferences_prefs_status.is_empty(),
        "a reopened dialog must not show the last session's result, got {:?}",
        app.ui_state.preferences_prefs_status
    );
}

/// #346 — an ERC severity override is stored verbatim, even when it equals
/// the rule's default. `BadHierSheetPin` grades its own findings, so picking
/// its default level is a real choice that must flatten them; dropping the
/// entry would silently discard it.
#[test]
fn erc_severity_override_equal_to_the_default_is_stored_verbatim() {
    use signex_app::app::ErcMsg;
    use signex_erc::RuleKind;

    // Arrange
    let _serial = serial();
    let _guard = PrefsPathGuard::capture();
    let rule = RuleKind::BadHierSheetPin;
    let default = rule.default_severity();
    let (mut app, _t) = Signex::new();
    app.document_state.machine_rules.severity.clear();

    // Act: ERC dialog
    {
        let task = app.update(Message::Erc(ErcMsg::SeverityChanged(rule, default)));
        crate::drive::drive(&mut app, task);
    }

    // Assert
    assert_eq!(
        app.document_state.machine_rules.severity.get(&rule),
        Some(&default),
        "the ERC dialog must keep an override equal to the default"
    );
}

/// #348 — a pin-matrix cell the user cycles in the ERC dialog reaches the
/// persisted `User Default` rule profile (#1608), survives a restart (a fresh
/// read of that file), and the matrix rebuilt from that read is what the rule
/// consults: Output/Output goes Error -> Warning -> Info -> Off, and the
/// mirrored cell moves with it.
#[test]
fn pin_matrix_cell_cycle_persists_and_drives_the_rule_matrix() {
    use signex_app::app::ErcMsg;
    use signex_erc::{PinAxis, PinMatrix, Severity};

    // Arrange
    let _serial = serial();
    let _guard = PrefsPathGuard::capture();
    let _profiles = crate::rule_profiles_ui::ProfilesDirGuard::empty();
    let (mut app, _t) = Signex::new();
    app.document_state.machine_rules.pin_matrix.clear();
    let output_output = |m: &PinMatrix| m.pair_severity(PinAxis::Output, PinAxis::Output);
    let restart_matrix = || {
        let stored = crate::rule_profiles_ui::stored_machine_rules();
        PinMatrix::with_overrides(&signex_erc::project_rules::resolve(&stored).pin_matrix)
    };

    // The write runs in the returned Task (#1469), the way the iced runtime
    // would run it; `update` itself leaves the disk alone.
    let cycle = |app: &mut Signex| {
        crate::rule_profiles_ui::drive(
            app,
            Message::Erc(ErcMsg::PinMatrixCellCycled { row: 1, col: 1 }),
        )
    };

    // Act + Assert: Error (baseline) -> Warning
    let task = app.update(Message::Erc(ErcMsg::PinMatrixCellCycled { row: 1, col: 1 }));
    assert_eq!(
        output_output(&restart_matrix()),
        Severity::Error,
        "update must not write the profile inline"
    );
    crate::rule_profiles_ui::finish(&mut app, task);
    assert_eq!(output_output(&restart_matrix()), Severity::Warning);

    // -> Info -> Off
    cycle(&mut app);
    cycle(&mut app);
    assert_eq!(output_output(&restart_matrix()), Severity::Off);

    // -> back to the baseline Error, which drops the override entirely.
    cycle(&mut app);
    assert_eq!(output_output(&restart_matrix()), Severity::Error);
    assert!(
        signex_erc::project_rules::resolve(&crate::rule_profiles_ui::stored_machine_rules())
            .pin_matrix
            .is_empty()
    );
}

/// #348 — cycling an off-diagonal cell writes its mirror too, so the dialog
/// never shows two verdicts for one unordered pair.
#[test]
fn pin_matrix_cell_cycle_keeps_the_mirror_cell_in_step() {
    use signex_app::app::ErcMsg;
    use signex_erc::Severity;

    // Arrange
    let _serial = serial();
    let _guard = PrefsPathGuard::capture();
    let _profiles = crate::rule_profiles_ui::ProfilesDirGuard::empty();
    let (mut app, _t) = Signex::new();
    app.document_state.machine_rules.pin_matrix.clear();

    // Act: Output (1) x PowerOut (4), baseline Error.
    let _ = app.update(Message::Erc(ErcMsg::PinMatrixCellCycled { row: 1, col: 4 }));

    // Assert
    assert_eq!(
        app.document_state.machine_rules.pin_matrix.get(&(1, 4)),
        Some(&Severity::Warning)
    );
    assert_eq!(
        app.document_state.machine_rules.pin_matrix.get(&(4, 1)),
        Some(&Severity::Warning)
    );
}
