use super::profile::RENAMED_PROFILE_ID;
use super::{
    AppCommandId, CompiledKeymap, KeyStroke, KeyToken, Modifiers, Platform, ProfileLoadError,
    ShortcutBinding, ShortcutBindingAction, ShortcutContext, ShortcutProfile, ShortcutProfileKind,
    ShortcutProfileSet, ShortcutTrigger, back_up_profile_file_at, config_path_for_dir,
    discard_profile_backup_at, export_custom_profile, import_custom_profile, load_profile_set_at,
    read_backup_profiles_at, restore_profiles_at, save_profile_set_at,
};
use std::str::FromStr;

#[test]
fn loads_built_in_profiles() {
    let set = ShortcutProfileSet::built_ins().unwrap();
    assert_eq!(set.profiles().count(), 2);
    assert_eq!(set.active_profile().id, "signex_standard");
}

/// #2844: Save All is `Mod+Alt+S` in both profiles, Save As keeps
/// `Mod+Shift+S`. On macOS the same binding is Cmd+Alt+S.
#[test]
fn save_all_and_save_as_keep_their_own_keys_in_both_profiles() {
    let set = ShortcutProfileSet::built_ins().unwrap();
    let save_all = AppCommandId::new("save_all").unwrap();
    let save_as = AppCommandId::new("save_document_as").unwrap();
    for profile in set.profiles() {
        for (platform, all_key, as_key) in [
            (Platform::Windows, "Ctrl+Alt+S", "Ctrl+Shift+S"),
            (Platform::Linux, "Ctrl+Alt+S", "Ctrl+Shift+S"),
            (Platform::MacOs, "\u{2325}\u{2318}S", "\u{21E7}\u{2318}S"),
        ] {
            let keymap = CompiledKeymap::compile_for(profile, platform);
            let all_label = keymap.shortcut_label(&save_all);
            let as_label = keymap.shortcut_label(&save_as);
            assert_eq!(all_label.as_deref(), Some(all_key), "{}", profile.id);
            assert_eq!(as_label.as_deref(), Some(as_key), "{}", profile.id);
        }
    }
}

#[test]
fn lookup_supports_pending_multi_stroke_sequences() {
    let set = ShortcutProfileSet::built_ins().unwrap();
    let keymap = set.compile_active();
    let p = KeyStroke {
        modifiers: Modifiers::default(),
        key: KeyToken::Character("p".to_string()),
    };
    let lookup = keymap.lookup(&[p], &[ShortcutContext::Schematic]);
    assert!(lookup.pending);
    assert!(lookup.command.is_none());
}

#[test]
fn copies_built_in_profile_as_custom() {
    let set = ShortcutProfileSet::built_ins().unwrap();
    let custom = set
        .active_profile()
        .copy_as_custom("my-standard", "My Standard")
        .unwrap();
    assert_eq!(custom.kind, ShortcutProfileKind::Custom);
    assert_eq!(custom.base_profile.as_deref(), Some("signex_standard"));
    assert_eq!(custom.bindings.len(), set.active_profile().bindings.len());
}

#[test]
fn later_unbind_suppresses_earlier_command_binding() {
    let command = AppCommandId::new("save_document").unwrap();
    let trigger = ShortcutTrigger::parse("Ctrl+S").unwrap();
    let profile = ShortcutProfile {
        id: "test".to_string(),
        name: "Test".to_string(),
        kind: ShortcutProfileKind::Custom,
        schema_version: 1,
        description: None,
        base_profile: None,
        bindings: vec![
            ShortcutBinding {
                action: ShortcutBindingAction::Command(command.clone()),
                context: ShortcutContext::Global,
                triggers: vec![trigger.clone()],
                platform: None,
            },
            ShortcutBinding {
                action: ShortcutBindingAction::Unbind(command),
                context: ShortcutContext::Global,
                triggers: vec![trigger],
                platform: None,
            },
        ],
    };

    let keymap = CompiledKeymap::compile(&profile);
    let stroke = KeyStroke::from_str("Ctrl+S").unwrap();
    let lookup = keymap.lookup(&[stroke], &[ShortcutContext::Global]);
    assert!(lookup.matched);
    assert!(lookup.command.is_none());
    assert!(
        keymap
            .shortcut_label(&AppCommandId::new("save_document").unwrap())
            .is_none()
    );
}

#[test]
fn exports_and_imports_custom_profile_toml() {
    let set = ShortcutProfileSet::built_ins().unwrap();
    let custom = set
        .active_profile()
        .copy_as_custom("my-standard", "My Standard")
        .unwrap();

    let exported = export_custom_profile(&custom).unwrap();

    assert!(exported.contains("[signex_settings]"));
    assert!(exported.contains("[keyboard_shortcuts]"));
    assert!(exported.contains("profile_kind = \"custom\""));
    assert!(!exported.contains("\nlabel ="));
    assert!(!exported.contains("\ncategory ="));

    let imported = import_custom_profile(&exported).unwrap();
    assert_eq!(imported, custom);
}

#[test]
fn persistence_round_trip_keeps_bundled_profiles_and_active_custom_profile() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let mut set = ShortcutProfileSet::built_ins().unwrap();
    let custom = set
        .active_profile()
        .copy_as_custom("my-standard", "My Standard")
        .unwrap();
    set.insert_custom_profile(custom).unwrap();
    set.set_active_profile("my-standard").unwrap();

    save_profile_set_at(&path, &set).unwrap();

    let source = std::fs::read_to_string(&path).unwrap();
    assert!(source.contains("active_profile = \"my-standard\""));
    assert!(source.contains("profile_id = \"my-standard\""));
    assert!(!source.contains("profile_id = \"signex_standard\""));
    assert!(!source.contains("profile_id = \"classic\""));

    let loaded = load_profile_set_at(&path).unwrap();
    assert_eq!(loaded.active_profile().id, "my-standard");
    assert!(loaded.profile("signex_standard").is_some());
    assert!(loaded.profile("classic").is_some());
    assert!(loaded.profile("my-standard").is_some());

    // A successful atomic save strands no `.tmp` sibling.
    assert!(!crate::test_support::has_stray_tmp(path.parent().unwrap()));
}

/// `save_profile_set_at` must go through `atomic_write`, not `fs::write`:
/// a failed save leaves the user's previously saved custom keymap profiles
/// fully intact instead of truncating them.
///
/// Discriminator: denying new-file creation in the destination's parent
/// directory makes `atomic_write`'s temp-file creation fail before it can
/// touch the destination, regardless of the unique per-writer temp name it
/// picks (#416), and the call returns `Err`. A plain `fs::write` would
/// ignore that and clobber the old file — so this test fails on a revert.
#[test]
fn save_profile_set_at_leaves_previous_profiles_intact_when_write_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());

    let mut first = ShortcutProfileSet::built_ins().unwrap();
    let custom = first
        .active_profile()
        .copy_as_custom("keeper", "Keeper")
        .unwrap();
    first.insert_custom_profile(custom).unwrap();
    first.set_active_profile("keeper").unwrap();
    save_profile_set_at(&path, &first).unwrap();
    let before = std::fs::read_to_string(&path).unwrap();

    let _deny = crate::test_support::DenyNewFiles::on(path.parent().unwrap());

    let mut second = ShortcutProfileSet::built_ins().unwrap();
    let other = second
        .active_profile()
        .copy_as_custom("clobberer", "Clobberer")
        .unwrap();
    second.insert_custom_profile(other).unwrap();
    second.set_active_profile("clobberer").unwrap();

    assert!(save_profile_set_at(&path, &second).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    assert_eq!(
        load_profile_set_at(&path).unwrap().active_profile().id,
        "keeper"
    );
}

#[test]
fn import_rejects_built_in_profile_documents() {
    let source = r#"
[signex_settings]
application = "signex"
file_kind = "keyboard_shortcuts"
version = 1

[keyboard_shortcuts]
schema_version = 1
profile_id = "signex_standard"
profile_name = "Signex Standard"
profile_kind = "built_in"
"#;

    let err = import_custom_profile(source).unwrap_err().to_string();
    assert!(err.contains("built-in profile `signex_standard` cannot be modified"));
}

#[test]
fn persistence_rejects_custom_profile_shadowing_built_in_id() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"
[signex_settings]
application = "signex"
file_kind = "keyboard_shortcuts"
version = 1

[keyboard_shortcuts]
active_profile = "classic"

[[keyboard_shortcuts.profiles]]
schema_version = 1
profile_id = "classic"
profile_name = "Shadow"
profile_kind = "custom"
"#,
    )
    .unwrap();

    let err = load_profile_set_at(&path).unwrap_err().to_string();
    assert!(err.contains("built-in profile `classic` cannot be modified"));
}

// ─── #595 — a refused load must stay visible, and must never be
// ─── silently overwritten by the built-in fallback on the next save.

/// Write a shortcuts file at `path` holding one custom profile, and
/// return the exact bytes that landed on disk. Shared by the backup
/// tests so each one starts from a real, schema-valid saved document
/// rather than a hand-written blob that rots against the format.
fn seed_saved_profiles(path: &std::path::Path, profile_id: &str) -> Vec<u8> {
    let mut set = ShortcutProfileSet::built_ins().unwrap();
    let custom = set
        .active_profile()
        .copy_as_custom(profile_id, "Seeded")
        .unwrap();
    set.insert_custom_profile(custom).unwrap();
    set.set_active_profile(profile_id).unwrap();
    save_profile_set_at(path, &set).unwrap();
    std::fs::read(path).unwrap()
}

/// A shortcuts file that exists but cannot be parsed must surface as
/// `Err`, not as a silent fall back to the built-ins — that `Err` is what
/// raises the Preferences banner and arms the backup-before-save guard.
#[test]
fn load_reports_error_when_the_file_cannot_be_parsed() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "this is not = valid = toml [[[").unwrap();

    let error = load_profile_set_at(&path).unwrap_err();
    assert!(
        matches!(error, ProfileLoadError::Toml(_)),
        "expected a TOML parse failure, got {error:?}"
    );
}

/// A well-formed file whose `active_profile` no longer resolves fails in
/// `apply_to` -> `set_active_profile`. The user's custom profiles are all
/// still in that file, so this must not be mistaken for "no shortcuts".
#[test]
fn load_reports_error_when_the_active_profile_id_does_not_resolve() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    seed_saved_profiles(&path, "my-standard");

    // Round-trip a real saved document and edit only the active id, so
    // the fixture stays valid against the current schema.
    let saved = std::fs::read_to_string(&path).unwrap();
    let rotted = saved.replace(
        "active_profile = \"my-standard\"",
        "active_profile = \"renamed-elsewhere\"",
    );
    assert_ne!(
        saved, rotted,
        "fixture did not rewrite the active profile id — the saved key name changed"
    );
    std::fs::write(&path, &rotted).unwrap();

    let error = load_profile_set_at(&path).unwrap_err();
    assert!(
        matches!(&error, ProfileLoadError::UnknownActiveProfile(id) if id == "renamed-elsewhere"),
        "expected an unresolved active profile, got {error:?}"
    );
}

/// The non-error path must stay non-error: a missing file is a fresh
/// install, not a failure, and must never raise the banner.
#[test]
fn load_succeeds_when_the_file_is_absent() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    assert!(!path.exists());

    let set = load_profile_set_at(&path).unwrap();
    assert_eq!(set.active_profile().id, "signex_standard");
    assert!(!path.exists(), "loading must not create the file");
}

/// The copy aside must be byte-identical, so the custom profiles this
/// process could not parse survive the save that follows.
#[test]
fn back_up_preserves_the_original_profiles() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let original = seed_saved_profiles(&path, "keeper");

    let bak = back_up_profile_file_at(&path).unwrap().unwrap();

    assert!(bak.exists(), "backup was not created at {}", bak.display());
    assert_eq!(std::fs::read(&bak).unwrap(), original);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        original,
        "the original must be copied, not moved"
    );
}

/// The double-Apply hazard: the second Apply would copy the already
/// overwritten file over the backup and destroy the only surviving copy
/// of the user's profiles. An existing `.bak` is never clobbered — and
/// (#1378) it no longer stops the current file being backed up either:
/// the new copy goes to the next free slot.
#[test]
fn back_up_never_overwrites_an_existing_backup_and_still_makes_a_new_one() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    assert!(back_up_profile_file_at(&path).unwrap().is_none());

    let mut bak_name = path.file_name().unwrap().to_os_string();
    bak_name.push(".bak");
    let bak_path = path.with_file_name(bak_name);

    // The `.bak` holds the user's real profiles; the live file has
    // already been replaced by the built-in-only fallback.
    seed_saved_profiles(&path, "the-only-copy");
    let rescued = std::fs::read(&path).unwrap();
    std::fs::rename(&path, &bak_path).unwrap();
    seed_saved_profiles(&path, "built-in-fallback");
    let current = std::fs::read(&path).unwrap();
    assert_ne!(rescued, current, "fixture must differ from the backup");

    let second = back_up_profile_file_at(&path)
        .unwrap()
        .expect("a new backup is made even though a .bak exists");

    assert_ne!(second, bak_path, "the existing backup must not be reused");
    assert_eq!(
        std::fs::read(&bak_path).unwrap(),
        rescued,
        "the existing backup was clobbered — the user's only surviving copy is gone"
    );
    assert_eq!(std::fs::read(&second).unwrap(), current);
}

/// A name that cannot be stat'ed is not "absent". A path whose parent is
/// a regular file fails with `NotADirectory`, not `NotFound`.
#[cfg(unix)]
#[test]
fn back_up_surfaces_a_stat_error_instead_of_treating_the_file_as_absent() {
    let tmp = tempfile::tempdir().unwrap();
    let blocker = tmp.path().join("not-a-dir");
    std::fs::write(&blocker, b"x").unwrap();
    let path = blocker.join("keyboard_shortcuts.toml");

    assert!(back_up_profile_file_at(&path).is_err());
}

/// No file, nothing to preserve — and no stray `.bak` left behind.
#[test]
fn back_up_is_a_no_op_when_no_file_exists() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    assert!(!path.exists());

    assert!(back_up_profile_file_at(&path).unwrap().is_none());

    let mut bak_name = path.file_name().unwrap().to_os_string();
    bak_name.push(".bak");
    assert!(!path.with_file_name(bak_name).exists());
}

/// Guards the `OsString` handling: the backup appends to the whole file
/// name, so the stem AND the `.toml` extension survive. `set_extension`
/// would silently produce `keyboard_shortcuts.bak` instead.
#[test]
fn back_up_appends_bak_to_the_whole_file_name() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    assert_eq!(path.file_name().unwrap(), "keyboard_shortcuts.toml");
    seed_saved_profiles(&path, "named");

    let bak = back_up_profile_file_at(&path).unwrap().unwrap();

    assert_eq!(bak.file_name().unwrap(), "keyboard_shortcuts.toml.bak");
    assert_eq!(bak.parent(), path.parent());
}

/// The whole of #595 end to end, in the order the user hits it: a
/// recoverable file rots, the load fails, the app boots on the built-ins,
/// and the user opens Preferences and presses Apply to rebuild what
/// vanished. That Apply serialises only `Custom` profiles and the fallback
/// has none, so the write itself is unavoidably profile-free — the
/// property that has to hold is that their profiles are still recoverable
/// afterwards, and that pressing Apply a second time does not take that
/// away too.
#[test]
fn the_users_profiles_survive_an_apply_after_a_failed_load() {
    // Arrange — a real saved file with a custom profile, then one rotted
    // `active_profile` id. Every profile body in it is still intact.
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    seed_saved_profiles(&path, "keeper");
    let rotted = std::fs::read_to_string(&path)
        .unwrap()
        .replace("active_profile = \"keeper\"", "active_profile = \"gone\"");
    std::fs::write(&path, &rotted).unwrap();
    assert!(
        rotted.contains("keeper"),
        "the rotted fixture must still carry the custom profile"
    );
    assert!(load_profile_set_at(&path).is_err(), "the load must fail");

    // Act — what the Apply handler does while `keymap_load_error` is set:
    // copy aside first, then save the built-in fallback it is holding.
    let fallback = ShortcutProfileSet::built_ins().unwrap();
    let bak = back_up_profile_file_at(&path).unwrap().unwrap();
    save_profile_set_at(&path, &fallback).unwrap();

    // Assert — the live file lost the profile, as it must; the backup did
    // not, which is the difference between a recoverable mistake and data
    // loss.
    let live = std::fs::read_to_string(&path).unwrap();
    assert!(
        !live.contains("keeper"),
        "saving a custom-profile-free set necessarily drops it from the live file"
    );
    assert_eq!(
        std::fs::read_to_string(&bak).unwrap(),
        rotted,
        "the backup must be the user's original file, byte for byte"
    );

    // Act again — a second Apply. It gets its own backup slot (#1378)
    // rather than being skipped, and must not touch the first one.
    let second = back_up_profile_file_at(&path)
        .unwrap()
        .expect("a second Apply makes its own backup");
    assert_ne!(second, bak, "the first backup must not be reused");
    save_profile_set_at(&path, &fallback).unwrap();

    // Assert — the backup still holds the originals.
    assert_eq!(
        std::fs::read_to_string(&bak).unwrap(),
        rotted,
        "the second Apply must not copy the overwritten file over the backup"
    );
}

// ─── #603 — the backup has to be recoverable from inside the app, and
// ─── nothing but an explicit user action may remove it.

/// The most likely reason the file failed to load is a dangling
/// `active_profile`, and it is fully recoverable: the profiles are all
/// there, only the pointer is stale. Refusing the whole restore over it
/// would strand the user's work in a file the app can read perfectly.
#[test]
fn a_backup_whose_active_profile_is_gone_still_restores_its_profiles() {
    // Arrange — a real saved document, rotted the same way #595's
    // end-to-end test rots it.
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let saved = seed_saved_profiles(&path, "keeper");
    let rotted = String::from_utf8(saved)
        .unwrap()
        .replace("active_profile = \"keeper\"", "active_profile = \"gone\"");
    let bak = path.with_file_name("keyboard_shortcuts.toml.bak");
    std::fs::write(&bak, &rotted).unwrap();
    assert!(
        load_profile_set_at(&bak).is_err(),
        "precondition: this backup is one the normal loader refuses"
    );

    // Act
    let restored = read_backup_profiles_at(&bak).expect("the profiles are readable");

    // Assert
    assert_eq!(
        restored.active_profile_reset.as_deref(),
        Some("gone"),
        "the unresolvable pointer must be reported, not hidden"
    );
    assert!(
        restored.set.profiles().any(|p| p.id == "keeper"),
        "the custom profile the user cares about must come back"
    );
}

/// An unparseable backup is not recoverable, and the restore has to say
/// so rather than half-importing or silently producing built-ins.
#[test]
fn an_unparseable_backup_fails_the_restore_and_changes_nothing() {
    // Arrange
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let live = seed_saved_profiles(&path, "keeper");
    let bak = path.with_file_name("keyboard_shortcuts.toml.bak");
    std::fs::write(&bak, b"this is not = valid = toml [[[").unwrap();

    // Act
    let outcome = read_backup_profiles_at(&bak);

    // Assert
    assert!(outcome.is_err(), "an unparseable backup must not restore");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        live,
        "the live shortcuts file must be untouched by a failed restore"
    );
    assert_eq!(
        std::fs::read(&bak).unwrap(),
        b"this is not = valid = toml [[[",
        "the backup must be untouched by a failed restore"
    );
}

/// The `.bak` is never cleaned up, so it outlives the failure that made
/// it: months later the user may have a whole new set of profiles. A
/// restore that wrote straight over them would be the `prefs.json`
/// clobber of #594 with extra steps.
#[test]
fn restoring_moves_the_current_shortcuts_file_aside_instead_of_overwriting_it() {
    // Arrange — a live file with newer work, and an older backup.
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let newer = seed_saved_profiles(&path, "newer-work");
    let bak = path.with_file_name("keyboard_shortcuts.toml.bak");
    let older_path = tmp.path().join("older.toml");
    seed_saved_profiles(&older_path, "older-work");
    std::fs::copy(&older_path, &bak).unwrap();

    // Act
    let restored = read_backup_profiles_at(&bak).expect("the backup is readable");
    let aside = restore_profiles_at(&path, &restored.set).expect("the restore lands");

    // Assert
    let aside = aside.expect("the live file existed, so it must have been kept");
    assert_eq!(
        aside.file_name().and_then(|n| n.to_str()),
        Some("keyboard_shortcuts.toml.bak.2"),
        "the existing .bak is the original and must not be clobbered"
    );
    assert_eq!(
        std::fs::read(&aside).unwrap(),
        newer,
        "the newer work must survive the restore byte for byte"
    );
    assert!(
        load_profile_set_at(&path)
            .unwrap()
            .profiles()
            .any(|p| p.id == "older-work"),
        "the restored profiles must be the live ones now"
    );
}

/// Deleting is an explicit action and nothing else may do it — a
/// successful save removing the backup would throw the profiles away at
/// exactly the moment the user is most likely to want them back.
#[test]
fn discarding_removes_the_backup_and_is_a_no_op_when_there_is_none() {
    // Arrange
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    seed_saved_profiles(&path, "keeper");
    let bak = path.with_file_name("keyboard_shortcuts.toml.bak");
    std::fs::copy(&path, &bak).unwrap();

    // Act / Assert
    assert!(discard_profile_backup_at(&bak).unwrap(), "it was there");
    assert!(!bak.exists(), "and it is gone");
    assert!(
        !discard_profile_backup_at(&bak).unwrap(),
        "a second discard reports nothing to do rather than failing"
    );
    assert!(
        path.exists(),
        "discarding the backup must never touch the live file"
    );
}

// #1378 — `T A` / `T A E` in signex_standard.toml. A prefix pair is a legitimate
// "waits for the next key (or the chord timeout)" pair, not a conflict: the
// built-in profile is read-only, so a warning on it could never be cleared.
#[test]
fn a_chord_that_prefixes_a_longer_one_is_not_a_conflict() {
    let set = ShortcutProfileSet::built_ins().unwrap();
    let keymap = set.compile_active();
    let lookup = keymap.lookup(
        &[
            KeyStroke::from_str("T").unwrap(),
            KeyStroke::from_str("A").unwrap(),
        ],
        &[ShortcutContext::Global],
    );
    assert!(
        lookup.command.is_some() && lookup.pending,
        "fixture check: signex_standard really has the prefix pair"
    );
    assert!(
        keymap
            .conflicts()
            .iter()
            .all(|conflict| conflict.trigger != "T A"),
        "{:?}",
        keymap.conflicts()
    );
}

// #1378 — only a live `Command` can make a chord wait. An `Unbind` that
// happens to start with the same strokes must not stall the shorter one.
#[test]
fn an_unbind_binding_does_not_make_a_shorter_chord_wait() {
    let bind = |action, trigger: &str| ShortcutBinding {
        action,
        context: ShortcutContext::Global,
        triggers: vec![ShortcutTrigger::parse(trigger).unwrap()],
        platform: None,
    };
    let save = AppCommandId::new("save_document").unwrap();
    let undo = AppCommandId::new("undo").unwrap();
    let profile = ShortcutProfile {
        id: "t".to_string(),
        name: "T".to_string(),
        kind: ShortcutProfileKind::Custom,
        schema_version: 1,
        description: None,
        base_profile: None,
        bindings: vec![
            bind(ShortcutBindingAction::Command(save.clone()), "F8"),
            bind(ShortcutBindingAction::Unbind(undo), "F8 F9"),
        ],
    };
    let lookup = CompiledKeymap::compile(&profile).lookup(
        &[KeyStroke::from_str("F8").unwrap()],
        &[ShortcutContext::Global],
    );
    assert_eq!(lookup.command.as_ref(), Some(&save));
    assert!(!lookup.pending, "an Unbind must not hold the command back");
}

/// #1379 - a built-in profile must not bind one stroke to two commands in
/// the same context; the later one silently wins at lookup.
#[test]
fn no_built_in_profile_binds_a_stroke_to_two_commands() {
    for id in ["classic", "signex_standard"] {
        let mut set = ShortcutProfileSet::built_ins().unwrap();
        set.set_active_profile(id).unwrap();
        let conflicts = set.compile_active().conflicts();
        assert!(
            conflicts.is_empty(),
            "{id} has conflicting bindings: {conflicts:?}"
        );
    }
}

#[test]
fn shortcut_label_index_equals_the_reverse_scan_for_every_catalog_id() {
    let set = ShortcutProfileSet::built_ins().unwrap();
    for id in set.profiles().map(|profile| profile.id.clone()) {
        let mut set = set.clone();
        set.set_active_profile(id).unwrap();
        let keymap = set.compile_active();
        let mut labelled = 0;
        for command_id in crate::command::catalog::all_command_ids() {
            let command = AppCommandId::new(command_id).unwrap();
            let indexed = keymap.shortcut_label(&command);
            assert_eq!(
                indexed,
                keymap.shortcut_label_linear(&command),
                "{command_id}"
            );
            labelled += usize::from(indexed.is_some());
        }
        assert!(labelled > 20, "too few labelled commands: {labelled}");
    }
}

#[test]
fn shortcut_label_index_follows_a_recompiled_keymap() {
    let mut set = ShortcutProfileSet::built_ins().unwrap();
    let save = AppCommandId::new("save_document").unwrap();
    let before = set.compile_active().shortcut_label(&save);
    set.active_profile_mut()
        .bindings
        .retain(|binding| binding.action.command() != Some(&save));
    let after = set.compile_active().shortcut_label(&save);
    assert!(before.is_some());
    assert_eq!(after, None);
}

fn bind(action: ShortcutBindingAction, trigger: &str) -> ShortcutBinding {
    ShortcutBinding {
        action,
        context: ShortcutContext::Global,
        triggers: vec![ShortcutTrigger::parse(trigger).unwrap()],
        platform: None,
    }
}

fn custom_profile(bindings: Vec<ShortcutBinding>) -> ShortcutProfile {
    ShortcutProfile {
        id: "t".to_string(),
        name: "T".to_string(),
        kind: ShortcutProfileKind::Custom,
        schema_version: 1,
        description: None,
        base_profile: None,
        bindings,
    }
}

// An unbind of one trigger must not hide the hint of a trigger that still
// works (Ctrl+P unbound, F7 live).
#[test]
fn an_unbind_of_one_trigger_keeps_the_hint_of_the_surviving_one() {
    let print = AppCommandId::new("print").unwrap();
    let keymap = CompiledKeymap::compile(&custom_profile(vec![
        bind(ShortcutBindingAction::Command(print.clone()), "Ctrl+P"),
        bind(ShortcutBindingAction::Command(print.clone()), "F7"),
        bind(ShortcutBindingAction::Unbind(print.clone()), "Ctrl+P"),
    ]));
    assert_eq!(keymap.shortcut_label(&print).as_deref(), Some("F7"));
    assert_eq!(
        keymap.shortcut_label(&print),
        keymap.shortcut_label_linear(&print)
    );
}

/// The strokes a claim accepts for a hinted command are the strokes its
/// hint names: the surviving F7, not the unbound Ctrl+P (#2631).
#[test]
fn the_shown_sequence_is_the_binding_the_hint_names() {
    let print = AppCommandId::new("print").unwrap();
    let keymap = CompiledKeymap::compile(&custom_profile(vec![
        bind(ShortcutBindingAction::Command(print.clone()), "Ctrl+P"),
        bind(ShortcutBindingAction::Command(print.clone()), "F7"),
        bind(ShortcutBindingAction::Unbind(print.clone()), "Ctrl+P"),
    ]));
    let f7 = KeyStroke {
        modifiers: Modifiers::default(),
        key: KeyToken::Function(7),
    };
    assert_eq!(keymap.shown_sequence_for_id("print"), Some(&[f7][..]));
    assert_eq!(keymap.shown_sequence_for_id("copy"), None, "unbound");
    assert_eq!(keymap.shown_sequence_for_id("no such id!"), None);
}

#[test]
fn a_command_whose_every_binding_is_unbound_has_no_hint() {
    let print = AppCommandId::new("print").unwrap();
    let keymap = CompiledKeymap::compile(&custom_profile(vec![
        bind(ShortcutBindingAction::Command(print.clone()), "Ctrl+P"),
        bind(ShortcutBindingAction::Unbind(print.clone()), "Ctrl+P"),
    ]));
    assert_eq!(keymap.shortcut_label(&print), None);
    assert_eq!(keymap.shortcut_label_linear(&print), None);
}

#[test]
fn a_rebind_after_an_unbind_shows_the_rebound_stroke() {
    let print = AppCommandId::new("print").unwrap();
    let keymap = CompiledKeymap::compile_for(
        &custom_profile(vec![
            bind(ShortcutBindingAction::Unbind(print.clone()), "Ctrl+P"),
            bind(ShortcutBindingAction::Command(print.clone()), "Ctrl+P"),
        ]),
        Platform::Windows,
    );
    assert_eq!(keymap.shortcut_label(&print).as_deref(), Some("Ctrl+P"));
}

/// #1765: Ctrl+Shift+Z redoes in every built-in profile, Ctrl+Y keeps
/// working, no other command owns the stroke, and the menu still advertises
/// the primary Ctrl+Y.
#[test]
fn ctrl_shift_z_redoes_in_every_built_in_profile() {
    let redo = AppCommandId::new("redo").unwrap();
    let set = ShortcutProfileSet::built_ins().unwrap();
    for profile in set.profiles() {
        let mut set = set.clone();
        set.set_active_profile(profile.id.clone()).unwrap();
        let keymap = CompiledKeymap::compile_for(set.active_profile(), Platform::Windows);
        for keys in ["Ctrl+Shift+Z", "Ctrl+Y"] {
            let stroke = KeyStroke::from_str(keys).unwrap();
            let lookup = keymap.lookup(&[stroke], &[ShortcutContext::Global]);
            assert_eq!(
                lookup.command.as_ref(),
                Some(&redo),
                "{keys} in {}",
                profile.id
            );
        }
        let owners = profile
            .bindings
            .iter()
            .filter(|binding| {
                binding
                    .triggers
                    .contains(&ShortcutTrigger::parse("Ctrl+Shift+Z").unwrap())
            })
            .count();
        assert_eq!(owners, 1, "Ctrl+Shift+Z has one owner in {}", profile.id);
        assert_eq!(keymap.shortcut_label(&redo).as_deref(), Some("Ctrl+Y"));
    }
}

// ─── #2759 — the default built-in profile is Signex Standard. A file saved
// ─── under its previous id loads under the new one.

/// A saved shortcuts file: `active` is the active id, and a custom profile
/// `mine` is derived from `base` with one binding of its own.
fn saved_file_on(active: &str, base: &str) -> String {
    format!(
        r#"
[signex_settings]
application = "signex"
file_kind = "keyboard_shortcuts"
version = 1

[keyboard_shortcuts]
active_profile = "{active}"

[[keyboard_shortcuts.profiles]]
schema_version = 1
profile_id = "mine"
profile_name = "Mine"
profile_kind = "custom"
base_profile = "{base}"

[[keyboard_shortcuts.profiles.sections]]
context = "global"

[keyboard_shortcuts.profiles.sections.bindings]
"Ctrl+S" = "save_document"
"#
    )
}

#[test]
fn a_saved_active_profile_moves_to_the_new_id_and_the_file_waits_for_a_save() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let source = saved_file_on(RENAMED_PROFILE_ID, RENAMED_PROFILE_ID);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &source).unwrap();

    let set = load_profile_set_at(&path).unwrap();

    assert_eq!(set.active_profile().id, "signex_standard");
    assert_eq!(set.active_profile().name, "Signex Standard");
    assert!(set.profile(RENAMED_PROFILE_ID).is_none());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        source,
        "loading must not rewrite the file"
    );

    save_profile_set_at(&path, &set).unwrap();

    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("active_profile = \"signex_standard\""));
    assert!(saved.contains("base_profile = \"signex_standard\""));
    assert!(!saved.contains(RENAMED_PROFILE_ID), "{saved}");
}

#[test]
fn a_custom_profile_derived_from_the_old_id_keeps_working() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, saved_file_on("mine", RENAMED_PROFILE_ID)).unwrap();

    let set = load_profile_set_at(&path).unwrap();

    let mine = set.active_profile();
    assert_eq!(mine.id, "mine");
    assert_eq!(mine.base_profile.as_deref(), Some("signex_standard"));
    assert_eq!(mine.bindings.len(), 1);
    let base = mine.base_profile.as_deref().unwrap();
    assert!(set.profile(base).is_some(), "its base resolves");
}

#[test]
fn an_imported_profile_derived_from_the_old_id_names_the_new_one() {
    let source = format!(
        r#"
[signex_settings]
application = "signex"
file_kind = "keyboard_shortcuts"
version = 1

[keyboard_shortcuts]
schema_version = 1
profile_id = "shared"
profile_name = "Shared"
profile_kind = "custom"
base_profile = "{RENAMED_PROFILE_ID}"
"#
    );

    let imported = import_custom_profile(&source).unwrap();

    assert_eq!(imported.base_profile.as_deref(), Some("signex_standard"));
}

/// The old id stays reserved: a custom profile cannot take it and show up
/// as a second entry beside the built-in.
#[test]
fn a_custom_profile_under_the_old_id_is_refused_as_a_shadow_of_the_built_in() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let source = saved_file_on("mine", "classic").replace(
        "profile_id = \"mine\"",
        &format!("profile_id = \"{RENAMED_PROFILE_ID}\""),
    );
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, source).unwrap();

    let err = load_profile_set_at(&path).unwrap_err().to_string();

    assert!(err.contains("built-in profile `signex_standard` cannot be modified"));
}

/// A file holding a custom profile `signex_standard` named "Team Keys" with
/// one binding, and a custom `child` based on `child_base`.
fn file_with_custom_standard(active: &str, child_base: &str) -> String {
    format!(
        r#"{}
[[keyboard_shortcuts.profiles]]
schema_version = 1
profile_id = "signex_standard"
profile_name = "Team Keys"
profile_kind = "custom"

[[keyboard_shortcuts.profiles.sections]]
context = "global"

[keyboard_shortcuts.profiles.sections.bindings]
"Ctrl+K" = "save_document"
"#,
        saved_file_on(active, child_base).replace("\"mine\"", "\"child\"")
    )
}

#[test]
fn a_custom_profile_on_the_standard_id_survives_the_load_and_stays_active() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let source = file_with_custom_standard("signex_standard", "signex_standard");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &source).unwrap();

    let set = load_profile_set_at(&path).unwrap();

    let kept = set.active_profile();
    assert_eq!(kept.id, "signex_standard_custom");
    assert_eq!(kept.name, "Team Keys");
    assert_eq!(kept.kind, ShortcutProfileKind::Custom);
    assert_eq!(kept.bindings.len(), 1);
    assert_eq!(
        set.profile("child").unwrap().base_profile.as_deref(),
        Some("signex_standard_custom"),
        "a profile based on it follows it"
    );
    assert_eq!(
        set.profile("signex_standard").unwrap().kind,
        ShortcutProfileKind::BuiltIn
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        source,
        "loading must not rewrite the file"
    );

    save_profile_set_at(&path, &set).unwrap();
    let reloaded = load_profile_set_at(&path).unwrap();
    assert_eq!(reloaded.active_profile().id, "signex_standard_custom");
    assert_eq!(reloaded.active_profile().name, "Team Keys");
}

/// The renamed id always meant the built-in, even beside a custom profile
/// that holds the new id.
#[test]
fn the_old_id_still_means_the_built_in_beside_a_custom_standard() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        file_with_custom_standard(RENAMED_PROFILE_ID, RENAMED_PROFILE_ID),
    )
    .unwrap();

    let set = load_profile_set_at(&path).unwrap();

    assert_eq!(set.active_profile().id, "signex_standard");
    assert_eq!(set.active_profile().kind, ShortcutProfileKind::BuiltIn);
    assert_eq!(
        set.profile("child").unwrap().base_profile.as_deref(),
        Some("signex_standard")
    );
    assert_eq!(
        set.profile("signex_standard_custom").unwrap().name,
        "Team Keys"
    );
}

#[test]
fn the_new_id_of_a_custom_standard_avoids_ids_already_in_the_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let source = file_with_custom_standard("signex_standard", "classic")
        .replace("\"child\"", "\"signex_standard_custom\"");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, source).unwrap();

    let set = load_profile_set_at(&path).unwrap();

    assert_eq!(set.active_profile().id, "signex_standard_custom_2");
    assert_eq!(set.active_profile().name, "Team Keys");
    assert_eq!(set.profile("signex_standard_custom").unwrap().name, "Mine");
}

#[test]
fn a_backup_with_a_custom_profile_on_the_standard_id_restores_it() {
    let tmp = tempfile::tempdir().unwrap();
    let path = config_path_for_dir(tmp.path());
    let bak = path.with_file_name("keyboard_shortcuts.toml.bak");
    let source = file_with_custom_standard("signex_standard", "signex_standard");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&bak, &source).unwrap();

    let restored = read_backup_profiles_at(&bak).expect("the backup is readable");

    assert_eq!(restored.active_profile_reset, None);
    let kept = restored.set.active_profile();
    assert_eq!(kept.id, "signex_standard_custom");
    assert_eq!(kept.name, "Team Keys");
    assert_eq!(kept.bindings.len(), 1);
    assert_eq!(
        restored
            .set
            .profile("child")
            .unwrap()
            .base_profile
            .as_deref(),
        Some("signex_standard_custom")
    );
    assert_eq!(std::fs::read_to_string(&bak).unwrap(), source);
    assert!(!path.exists(), "reading a backup writes nothing");
}

#[test]
fn the_built_ins_list_signex_standard_first_and_never_the_old_name() {
    let set = ShortcutProfileSet::built_ins().unwrap();
    let listed: Vec<(&str, &str)> = set
        .profiles()
        .map(|profile| (profile.id.as_str(), profile.name.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ("signex_standard", "Signex Standard"),
            ("classic", "Classic")
        ]
    );
    for profile in set.profiles() {
        let shown = format!(
            "{} {} {}",
            profile.id,
            profile.name,
            profile.description.as_deref().unwrap_or_default()
        );
        assert!(
            !shown.to_lowercase().contains(RENAMED_PROFILE_ID),
            "{shown}"
        );
    }
}
