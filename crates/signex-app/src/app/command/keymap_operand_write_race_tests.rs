//! #3033: `keymap_assign` writes the user's file only over the set it read.
//! A headless run whose file changed between its read and its write reads
//! again and makes its edit again; two runs writing at once both keep their
//! key, because the checked write holds the `.lock` sidecar from the check to
//! the rename.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use super::CommandOutcome;
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::keymap::write_hooks::{AFTER_CHECK, BEFORE_WRITE, set};
use crate::keymap::{
    AppCommandId, KeymapEditorModel, ShortcutBindingAction, ShortcutContext, ShortcutTrigger,
    load_profile_set_at, save_profile_set_at,
};

/// Commands the standard profile gives no key.
const UNBOUND: &str = "open_compiled_design";
const ALSO_UNBOUND: &str = "open_net_classes";

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

/// The user's file with the custom profile `mine`, the standard one active.
fn seeded_file(dir: &Path) -> PathBuf {
    let path = dir.join("keyboard_shortcuts.toml");
    let mut editor = KeymapEditorModel::built_ins().unwrap();
    let active = editor.active_profile().id.clone();
    editor.create_custom_from_active("mine", "Mine").unwrap();
    editor.set_active_profile(active).unwrap();
    save_profile_set_at(&path, &editor.into_profiles()).unwrap();
    path
}

/// Another writer's edit: `keys` added to `command` in `mine`, on disk.
fn add_key_on_disk(path: &Path, command: &str, keys: &str) {
    let set = load_profile_set_at(path).unwrap();
    let active = set.active_profile_id().to_string();
    let mut editor = KeymapEditorModel::new(set);
    editor.set_active_profile("mine").unwrap();
    editor
        .assign_active_trigger(
            id(command),
            ShortcutContext::Global,
            ShortcutTrigger::parse(keys).unwrap(),
        )
        .unwrap();
    editor.set_active_profile(active).unwrap();
    save_profile_set_at(path, &editor.into_profiles()).unwrap();
}

fn keys_on_disk(path: &Path, command: &str) -> Vec<String> {
    let set = load_profile_set_at(path).unwrap();
    let mine = set.profiles().find(|p| p.id == "mine").expect("mine");
    mine.bindings
        .iter()
        .filter(|binding| binding.action == ShortcutBindingAction::Command(id(command)))
        .flat_map(|binding| binding.triggers.iter().map(|t| t.config_text()))
        .collect()
}

/// `keymap_assign` as a `signex-cli` run does it, on the user's file `path`.
fn assign_headless(path: &Path, command: &str, keys: &str) -> CommandOutcome {
    let (mut app, _boot) = Signex::new();
    app.edit_user_shortcuts_at(path.to_path_buf());
    let assign = id("keymap_assign");
    let command = format!("command={command}");
    let keys = format!("keys={keys}");
    let args = CommandArgs::parse_operands(&assign, &[&command, &keys, "profile=mine"]).unwrap();
    app.run_headless_command_in_test(&assign, args).0
}

fn assert_answered(outcome: CommandOutcome) {
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "not answered: {outcome:?}"
    );
}

/// The file changes after the run read it and before it writes: the first
/// write is refused, and the run reads again and keeps both keys. With one
/// attempt (`HEADLESS_WRITE_ATTEMPTS = 1`) the run is refused instead.
#[test]
fn a_headless_run_reads_again_when_the_file_changed_before_its_write() {
    let tmp = tempfile::tempdir().unwrap();
    let path = seeded_file(tmp.path());
    let other = path.clone();
    set(&BEFORE_WRITE, move || {
        add_key_on_disk(&other, ALSO_UNBOUND, "Ctrl+Alt+F11");
    });

    assert_answered(assign_headless(&path, UNBOUND, "Ctrl+Alt+Q"));

    assert_eq!(keys_on_disk(&path, UNBOUND), ["Ctrl+Alt+Q"]);
    assert!(keys_on_disk(&path, ALSO_UNBOUND).contains(&"Ctrl+Alt+F11".to_string()));
}

/// Threads meet here before going on; one that never arrives fails the test
/// after a timeout instead of hanging it.
#[derive(Default)]
struct Rendezvous {
    arrived: Mutex<usize>,
    all_here: Condvar,
}

impl Rendezvous {
    fn meet(&self, count: usize) {
        let mut arrived = self.arrived.lock().unwrap();
        *arrived += 1;
        self.all_here.notify_all();
        let (arrived, waited) = self
            .all_here
            .wait_timeout_while(arrived, Duration::from_secs(30), |arrived| {
                *arrived < count
            })
            .unwrap();
        assert!(
            !waited.timed_out(),
            "only {} of {count} runs reached their write",
            *arrived
        );
    }
}

/// Two runs read the same file and write at once. Each pauses inside its
/// checked write, after the check: without the lock the other run's check
/// passes in that pause too, and the later rename drops the earlier key.
/// With it, the other run waits, finds the file changed and reads again.
#[test]
fn two_headless_runs_writing_at_once_both_keep_their_key() {
    let tmp = tempfile::tempdir().unwrap();
    let path = seeded_file(tmp.path());
    let both_read = Arc::new(Rendezvous::default());
    let runs: Vec<_> = [(UNBOUND, "Ctrl+Alt+Q"), (ALSO_UNBOUND, "Ctrl+Alt+F11")]
        .into_iter()
        .map(|(command, keys)| {
            let (path, both_read) = (path.clone(), Arc::clone(&both_read));
            std::thread::Builder::new()
                .stack_size(32 * 1024 * 1024)
                .spawn(move || {
                    set(&BEFORE_WRITE, move || both_read.meet(2));
                    set(&AFTER_CHECK, || {
                        std::thread::sleep(Duration::from_millis(300))
                    });
                    matches!(
                        assign_headless(&path, command, keys),
                        CommandOutcome::Answered(_)
                    )
                })
                .unwrap()
        })
        .collect();
    for run in runs {
        assert!(run.join().unwrap(), "both runs are answered");
    }

    assert_eq!(keys_on_disk(&path, UNBOUND), ["Ctrl+Alt+Q"]);
    assert!(keys_on_disk(&path, ALSO_UNBOUND).contains(&"Ctrl+Alt+F11".to_string()));
}
