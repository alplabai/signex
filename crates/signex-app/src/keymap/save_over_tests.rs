//! #3033: `save_profile_set_over_at` writes only over a file that still holds
//! the set the writer read, so one writer never loses another's edit.

use std::path::Path;

use super::{
    AppCommandId, KeymapEditorModel, LockWait, ProfileLoadError, ShortcutBindingAction,
    ShortcutContext, ShortcutProfileSet, ShortcutTrigger, export_custom_profiles,
    load_profile_set_at, save_profile_set_at, save_profile_set_over_at,
};

/// A catalog command the standard profile gives no key.
const UNBOUND: &str = "open_compiled_design";
/// Another one.
const ALSO_UNBOUND: &str = "open_net_classes";

/// The built-ins and the custom profile `mine`, the standard one active.
fn with_mine() -> ShortcutProfileSet {
    let mut editor = KeymapEditorModel::built_ins().unwrap();
    let active = editor.active_profile().id.clone();
    editor.create_custom_from_active("mine", "Mine").unwrap();
    editor.set_active_profile(active).unwrap();
    editor.into_profiles()
}

/// `set` with `keys` added to `command` in `mine`.
fn with_key(set: &ShortcutProfileSet, command: &str, keys: &str) -> ShortcutProfileSet {
    let active = set.active_profile_id().to_string();
    let mut editor = KeymapEditorModel::new(set.clone());
    editor.set_active_profile("mine").unwrap();
    editor
        .assign_active_trigger(
            AppCommandId::new(command).unwrap(),
            ShortcutContext::Global,
            ShortcutTrigger::parse(keys).unwrap(),
        )
        .unwrap();
    editor.set_active_profile(active).unwrap();
    editor.into_profiles()
}

fn keys_on_disk(path: &Path, command: &str) -> Vec<String> {
    let set = load_profile_set_at(path).unwrap();
    let mine = set.profiles().find(|p| p.id == "mine").expect("mine");
    let command = AppCommandId::new(command).unwrap();
    mine.bindings
        .iter()
        .filter(|binding| binding.action == ShortcutBindingAction::Command(command.clone()))
        .flat_map(|binding| binding.triggers.iter().map(|t| t.config_text()))
        .collect()
}

#[test]
fn two_sets_read_from_one_file_never_lose_each_others_key() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("keyboard_shortcuts.toml");
    save_profile_set_at(&path, &with_mine()).unwrap();
    let first_read = load_profile_set_at(&path).unwrap();
    let second_read = load_profile_set_at(&path).unwrap();
    let first = with_key(&first_read, UNBOUND, "Ctrl+Alt+Q");
    let second = with_key(&second_read, ALSO_UNBOUND, "Ctrl+Alt+F11");

    save_profile_set_over_at(&path, &first_read, &first).unwrap();
    let refused = save_profile_set_over_at(&path, &second_read, &second);

    assert!(
        matches!(refused, Err(ProfileLoadError::ChangedOnDisk)),
        "{refused:?}"
    );
    assert_eq!(keys_on_disk(&path, UNBOUND), ["Ctrl+Alt+Q"]);
    assert!(!keys_on_disk(&path, ALSO_UNBOUND).contains(&"Ctrl+Alt+F11".to_string()));

    // What a headless run does on the refusal: read again, edit again.
    let read_again = load_profile_set_at(&path).unwrap();
    let second = with_key(&read_again, ALSO_UNBOUND, "Ctrl+Alt+F11");
    save_profile_set_over_at(&path, &read_again, &second).unwrap();

    assert_eq!(keys_on_disk(&path, UNBOUND), ["Ctrl+Alt+Q"]);
    assert!(keys_on_disk(&path, ALSO_UNBOUND).contains(&"Ctrl+Alt+F11".to_string()));
}

/// A file this process wrote holds the set's own bytes; one it read in
/// another layout (a comment, a hand edit) loads back as the set. Both are
/// written over.
#[test]
fn a_file_written_or_read_as_the_set_is_written_over() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("keyboard_shortcuts.toml");
    let base = with_mine();
    save_profile_set_at(&path, &base).unwrap();
    let next = with_key(&base, UNBOUND, "Ctrl+Alt+Q");
    save_profile_set_over_at(&path, &base, &next).unwrap();
    assert_eq!(keys_on_disk(&path, UNBOUND), ["Ctrl+Alt+Q"]);

    let hand_edited = format!("# kept by hand\n{}", export_custom_profiles(&next).unwrap());
    std::fs::write(&path, hand_edited).unwrap();
    let read = load_profile_set_at(&path).unwrap();
    let after = with_key(&read, ALSO_UNBOUND, "Ctrl+Alt+F11");
    save_profile_set_over_at(&path, &read, &after).unwrap();
    assert!(keys_on_disk(&path, ALSO_UNBOUND).contains(&"Ctrl+Alt+F11".to_string()));
}

/// No file holds the built-ins alone: a set with a custom profile is not
/// written where its file went missing.
#[test]
fn a_missing_file_holds_only_the_built_ins() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("keyboard_shortcuts.toml");
    let built_ins = ShortcutProfileSet::built_ins().unwrap();

    let refused = save_profile_set_over_at(&path, &with_mine(), &with_mine());
    assert!(
        matches!(refused, Err(ProfileLoadError::ChangedOnDisk)),
        "{refused:?}"
    );
    assert!(!path.exists());

    save_profile_set_over_at(&path, &built_ins, &with_mine()).unwrap();
    assert!(path.exists());
}

#[test]
fn a_file_that_no_longer_loads_is_left_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("keyboard_shortcuts.toml");
    let base = with_mine();
    save_profile_set_at(&path, &base).unwrap();
    std::fs::write(&path, "this is [not a shortcuts file").unwrap();

    let refused = save_profile_set_over_at(&path, &base, &with_key(&base, UNBOUND, "F9"));

    assert!(
        matches!(refused, Err(ProfileLoadError::ChangedOnDisk)),
        "{refused:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "this is [not a shortcuts file"
    );
}

/// On a file system without file locks (`ErrorKind::Unsupported`) the write
/// goes ahead with the content check alone, so saving keeps working there.
/// The lock is held elsewhere here: the write could only finish unlocked.
#[test]
fn without_file_locks_the_checked_write_goes_ahead_unlocked() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("keyboard_shortcuts.toml");
    let base = with_mine();
    save_profile_set_at(&path, &base).unwrap();
    let held = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(tmp.path().join("keyboard_shortcuts.toml.lock"))
        .unwrap();
    held.lock().unwrap();
    super::write_hooks::set_lock_error(Some(std::io::ErrorKind::Unsupported));

    let written = save_profile_set_over_at(&path, &base, &with_key(&base, UNBOUND, "Ctrl+Alt+Q"));
    // The content check still runs without the lock.
    let refused = save_profile_set_over_at(&path, &base, &base);
    super::write_hooks::set_lock_error(None);

    written.unwrap();
    assert_eq!(keys_on_disk(&path, UNBOUND), ["Ctrl+Alt+Q"]);
    assert!(
        matches!(refused, Err(ProfileLoadError::ChangedOnDisk)),
        "{refused:?}"
    );
    drop(held);
}

/// A lock another program never lets go of refuses the write after the
/// deadline, naming the lock file, and writes nothing (#3340).
#[test]
fn a_lock_held_past_the_deadline_refuses_the_write_naming_the_sidecar() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("keyboard_shortcuts.toml");
    let sidecar = tmp.path().join("keyboard_shortcuts.toml.lock");
    let held = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&sidecar)
        .unwrap();
    held.lock().unwrap();
    let deadline = std::time::Duration::from_millis(150);

    let started = std::time::Instant::now();
    let refused = super::lock_profile_file_within(&path, LockWait::Blocking, deadline);

    assert!(started.elapsed() >= deadline, "waited for the deadline");
    match refused {
        Err(error @ ProfileLoadError::LockTimeout { .. }) => {
            assert!(error.to_string().contains(&sidecar.display().to_string()));
        }
        other => panic!("expected a lock timeout, got {:?}", other.map(|_| ())),
    }
    assert!(!path.exists(), "nothing written");
    drop(held);
}

/// A lock that frees while the writer polls is taken, not refused.
#[test]
fn a_lock_released_before_the_deadline_is_taken() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("keyboard_shortcuts.toml");
    let held = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(tmp.path().join("keyboard_shortcuts.toml.lock"))
        .unwrap();
    held.lock().unwrap();
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        drop(held);
    });

    let taken = super::lock_profile_file_within(
        &path,
        LockWait::Blocking,
        std::time::Duration::from_secs(5),
    );

    releaser.join().unwrap();
    assert!(matches!(taken, Ok(Some(_))), "{:?}", taken.map(|_| ()));
}

/// Any other failure of the lock call names the lock file.
#[test]
fn a_failing_lock_call_names_the_sidecar() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("keyboard_shortcuts.toml");
    super::write_hooks::set_lock_error(Some(std::io::ErrorKind::PermissionDenied));

    let refused = super::lock_profile_file_within(&path, LockWait::TryOnce, Default::default());
    super::write_hooks::set_lock_error(None);

    match refused {
        Err(error @ ProfileLoadError::LockFile { .. }) => {
            assert!(error.to_string().contains("keyboard_shortcuts.toml.lock"));
        }
        other => panic!("expected a lock file error, got {:?}", other.map(|_| ())),
    }
}
