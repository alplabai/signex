//! Key bindings from operands (#2495): `keymap_assign` and `keymap_clear`
//! edit one custom keyboard profile through the model the Preferences page
//! edits ([`KeymapEditorModel`]), write `keyboard_shortcuts.toml` with
//! `atomic_write`, only over a file that still holds the set they read
//! (#3033), and answer what they did. The built-in profiles stay read-only.
//! The active profile is not switched, and this process's running keymap
//! picks the change up at once. See `docs/KEYBOARD_SHORTCUTS.md`, "Key
//! bindings from the CLI".

use std::path::PathBuf;

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::ids;
use signex_i18n_ids::Translatable;

use super::{CommandArgs, CommandOutcome, queries::text_operand};
use crate::app::{Message, Signex};
use crate::command::catalog::metadata_for;
use crate::keymap::{
    AppCommandId, BindingConflict, KeymapEditorModel, LockWait, ProfileLoadError, ShortcutContext,
    ShortcutProfileSet, ShortcutTrigger,
};

type Ran = (CommandOutcome, Task<Message>);

/// The answer, or the refusal; nothing is changed on a refusal.
fn ran(result: Result<Value, Translatable>) -> Ran {
    let outcome = match result {
        Ok(answer) => CommandOutcome::Answered(answer),
        Err(reason) => CommandOutcome::Disabled { reason },
    };
    (outcome, Task::none())
}

/// The text operand `name` of `command`, or the refusal for its absence.
fn required<'a>(args: &'a CommandArgs, command: &str, name: &str) -> Result<&'a str, Translatable> {
    text_operand(args, name).ok_or_else(|| {
        Translatable::new(ids::PREFERENCES_KEYMAP_CMD_NEEDS)
            .arg("command", command.to_string())
            .arg("operand", name.to_string())
    })
}

/// The command a binding names: a catalog id, or an extension id; with
/// `installed_only` only an installed extension's (a kept binding to an
/// extension not installed can still be cleared).
fn command_operand(
    app: &Signex,
    text: &str,
    installed_only: bool,
) -> Result<AppCommandId, Translatable> {
    let unknown = || {
        Translatable::new(ids::PREFERENCES_KEYMAP_CMD_UNKNOWN_COMMAND)
            .arg("command", text.to_string())
    };
    let command = AppCommandId::new(text.trim()).map_err(|_| unknown())?;
    let installed = app.ui_state.extension_commands.get(&command).is_some();
    let known = metadata_for(&command).is_some()
        || (command.is_extension() && (installed || !installed_only));
    if known { Ok(command) } else { Err(unknown()) }
}

fn keys_operand(text: &str) -> Result<ShortcutTrigger, Translatable> {
    let refused = |error: String| {
        Translatable::new(ids::PREFERENCES_KEYMAP_CMD_BAD_KEYS)
            .arg("keys", text.to_string())
            .arg("error", error)
    };
    match ShortcutTrigger::parse(text) {
        Ok(trigger @ ShortcutTrigger::KeySequence(_)) => Ok(trigger),
        Ok(ShortcutTrigger::PointerGesture(_)) => Err(refused("a pointer gesture".to_string())),
        Err(error) => Err(refused(error.to_string())),
    }
}

/// A context's name as the profile file writes it (`global`, `board_3d`).
fn context_name(context: ShortcutContext) -> String {
    match serde_json::to_value(context) {
        Ok(Value::String(name)) => name,
        _ => format!("{context:?}"),
    }
}

/// A context as the profile file writes it; the refusal lists every name.
fn context_operand(text: &str) -> Result<ShortcutContext, Translatable> {
    ShortcutContext::ALL
        .into_iter()
        .find(|context| context_name(*context) == text.trim())
        .ok_or_else(|| {
            let names: Vec<String> = ShortcutContext::ALL.into_iter().map(context_name).collect();
            Translatable::new(ids::PREFERENCES_KEYMAP_CMD_BAD_CONTEXT)
                .arg("context", text.to_string())
                .arg("contexts", names.join(", "))
        })
}

/// One custom profile opened for an edit, made the editor's active one.
struct Opened {
    editor: KeymapEditorModel,
    /// The set's own active profile, put back before the write.
    active: String,
    /// The file the set is written to.
    path: PathBuf,
    /// The set as read, before the edit: the write goes ahead only while
    /// the file still holds it.
    base: ShortcutProfileSet,
}

fn file_not_loaded(error: impl ToString) -> Translatable {
    Translatable::new(ids::PREFERENCES_KEYMAP_CMD_FILE_NOT_LOADED).arg("error", error.to_string())
}

fn not_saved(error: impl ToString) -> Translatable {
    Translatable::new(ids::PREFERENCES_KEYMAP_CMD_NOT_SAVED).arg("error", error.to_string())
}

/// How often a headless run reads the file and makes its edit again when
/// another writer changed the file in between (#3033). A window's live set
/// is read once, so there a change is refused at the first try.
const HEADLESS_WRITE_ATTEMPTS: usize = 3;

/// What an edit did to the opened profile; each carries the answer's part.
enum Edit<T> {
    Unchanged(T),
    Changed(T),
}

/// An edit's outcome: its value, the file, and whether the file was written.
struct Edited<T> {
    value: T,
    path: PathBuf,
    written: bool,
}

/// Open `profile`, make `edit` and write the set when it changed. A file
/// changed by another writer since it was read is never written over: a
/// headless run reads it again and makes the edit again, so two runs at
/// once both land; a window refuses.
fn edit_profile<T>(
    app: &mut Signex,
    profile: &str,
    edit: impl Fn(&mut KeymapEditorModel) -> Result<Edit<T>, Translatable>,
) -> Result<Edited<T>, Translatable> {
    let (attempts, wait) = if app.ui_state.keymap_command_file.is_some() {
        (HEADLESS_WRITE_ATTEMPTS, LockWait::Blocking)
    } else {
        (1, LockWait::TryOnce)
    };
    let mut attempt = 1;
    loop {
        let mut opened = open_profile(app, profile)?;
        let value = match edit(&mut opened.editor)? {
            Edit::Unchanged(value) => {
                return Ok(Edited {
                    value,
                    path: opened.path,
                    written: false,
                });
            }
            Edit::Changed(value) => value,
        };
        #[cfg(test)]
        crate::keymap::write_hooks::run(&crate::keymap::write_hooks::BEFORE_WRITE);
        match write(opened, wait) {
            Ok((set, path)) => {
                commit(app, set);
                return Ok(Edited {
                    value,
                    path,
                    written: true,
                });
            }
            Err(ProfileLoadError::ChangedOnDisk) if attempt < attempts => attempt += 1,
            Err(error) => return Err(not_saved(error)),
        }
    }
}

/// Open the custom profile `profile` for an edit. In a headless `signex-cli`
/// run that set `UiState::keymap_command_file`, the
/// set is the user's own file, read now; otherwise the live set and its
/// file. Refused while the Keyboard shortcuts page holds work of its own
/// (Apply would write it over this edit), while the file could not be read,
/// and for a built-in or unknown profile.
fn open_profile(app: &Signex, profile: &str) -> Result<Opened, Translatable> {
    let ui = &app.ui_state;
    let page = &ui.preferences_keymap_editor;
    if ui.preferences_open && (page.differs_from(&ui.keymap_profiles) || page.has_trigger_drafts())
    {
        return Err(Translatable::new(ids::PREFERENCES_KEYMAP_CMD_PAGE_UNSAVED));
    }
    let (set, path) = match &ui.keymap_command_file {
        Some(path) => (
            crate::keymap::load_profile_set_at(path).map_err(file_not_loaded)?,
            path.as_ref().clone(),
        ),
        None => {
            // The running set is the built-in fallback while the file on
            // disk could not be read: writing now would lose the profiles
            // still in it (#595).
            if let Some(error) = &ui.keymap_load_error {
                return Err(file_not_loaded(error));
            }
            let path = crate::keymap::config_path()
                .ok_or_else(|| not_saved(ProfileLoadError::NoConfigDir))?;
            (ui.keymap_profiles.clone(), path)
        }
    };
    let active = set.active_profile_id().to_string();
    let base = set.clone();
    let mut editor = KeymapEditorModel::new(set);
    let no_profile = || {
        Translatable::new(ids::PREFERENCES_KEYMAP_CMD_NO_PROFILE)
            .arg("profile", profile.to_string())
    };
    editor
        .set_active_profile(profile)
        .map_err(|_| no_profile())?;
    if !editor.active_profile_is_custom() {
        return Err(Translatable::new(ids::PREFERENCES_KEYMAP_CMD_BUILT_IN)
            .arg("profile", profile.to_string()));
    }
    Ok(Opened {
        editor,
        active,
        path,
        base,
    })
}

/// Put the set's active profile back and write the file over the set it
/// was read as ([`crate::keymap::save_profile_set_over_at`], the check the
/// Preferences save makes too). Synchronous, unlike that save (#2969): a
/// command answers at once whether the file was written, and a headless
/// run has no later message to carry the answer. A window does not wait on
/// the lock (`update` must not block): it is refused while another program
/// holds it.
fn write(
    opened: Opened,
    wait: LockWait,
) -> Result<(ShortcutProfileSet, PathBuf), ProfileLoadError> {
    let Opened {
        mut editor,
        active,
        path,
        base,
    } = opened;
    editor.set_active_profile(active)?;
    let set = editor.into_profiles();
    crate::keymap::save_profile_set_over_at_with(&path, &base, &set, wait)?;
    Ok((set, path))
}

/// Make `set` the running keymap and the Keyboard shortcuts page's working
/// copy (which [`open_profile`] found clean); an open recorder closes, since
/// the rows it pointed at may have moved.
fn commit(app: &mut Signex, set: ShortcutProfileSet) {
    app.ui_state.preferences_keymap_recorder = None;
    app.ui_state.preferences_keymap_editor = KeymapEditorModel::new(set.clone());
    app.ui_state.set_keymap_profiles(set);
    app.ui_state.active_keymap = std::sync::Arc::new(
        app.ui_state
            .keymap_profiles
            .compile_active_in(&app.ui_state.i18n),
    );
    app.recompute_preferences_dirty();
}

/// The conflicts as the answer lists them.
fn conflicts_json(conflicts: &[BindingConflict]) -> Value {
    Value::Array(
        conflicts
            .iter()
            .map(|conflict| {
                json!({
                    "keys": conflict.trigger,
                    "context": conflict.context,
                    "commands": [conflict.first_command.as_str(), conflict.second_command.as_str()],
                    "reserved_by_os": conflict.system_reserved,
                })
            })
            .collect(),
    )
}

/// `keymap_assign command=.. keys=.. profile=.. [context=..]`: what OK in
/// the recorder does for a command with no key, then Apply.
pub(super) fn keymap_assign(app: &mut Signex, args: &CommandArgs) -> Ran {
    ran(assign(app, args))
}

fn assign(app: &mut Signex, args: &CommandArgs) -> Result<Value, Translatable> {
    const ID: &str = "keymap_assign";
    let command = command_operand(app, required(args, ID, "command")?, true)?;
    let keys = keys_operand(required(args, ID, "keys")?)?;
    let profile = required(args, ID, "profile")?.trim().to_string();
    let context = match text_operand(args, "context") {
        Some(text) => context_operand(text)?,
        None => crate::keymap::default_context(&command),
    };
    let edited = edit_profile(app, &profile, |editor| {
        // The same key on the same command and context is not added twice.
        if editor.has_active_key(&command, context, &keys) {
            return Ok(Edit::Unchanged(
                editor.key_conflicts(&command, context, &keys),
            ));
        }
        editor
            .assign_active_trigger(command.clone(), context, keys.clone())
            .map_err(not_saved)?;
        Ok(Edit::Changed(
            editor.key_conflicts(&command, context, &keys),
        ))
    })?;
    Ok(json!({
        "profile": profile,
        "command": command.as_str(),
        "keys": keys.config_text(),
        "context": context,
        "unchanged": !edited.written,
        "conflicts": conflicts_json(&edited.value),
        "file": edited.path.display().to_string(),
    }))
}

/// `keymap_clear command=.. profile=.. [keys=..]`: the key `keys`, or every
/// key, taken from the command, as Clear then OK in the recorder does.
pub(super) fn keymap_clear(app: &mut Signex, args: &CommandArgs) -> Ran {
    ran(clear(app, args))
}

fn clear(app: &mut Signex, args: &CommandArgs) -> Result<Value, Translatable> {
    const ID: &str = "keymap_clear";
    let command = command_operand(app, required(args, ID, "command")?, false)?;
    let keys = text_operand(args, "keys").map(keys_operand).transpose()?;
    let profile = required(args, ID, "profile")?.trim().to_string();
    let edited = edit_profile(app, &profile, |editor| {
        let removed = match &keys {
            Some(keys) => editor.clear_active_command_key(&command, keys),
            None => editor.clear_active_command_keys(&command),
        }
        .map_err(not_saved)?;
        Ok(if removed == 0 {
            Edit::Unchanged(removed)
        } else {
            Edit::Changed(removed)
        })
    })?;
    Ok(json!({
        "profile": profile,
        "command": command.as_str(),
        "keys": keys.map(|keys| keys.config_text()),
        "removed": edited.value,
        "unchanged": !edited.written,
        "file": edited.path.display().to_string(),
    }))
}
