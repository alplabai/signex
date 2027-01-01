//! Why a Design Notebook command is refused, as catalog lines
//! (`notebook_tab.ftl`, "Commands"), and the one rule for the open project
//! a command's `document` operand names.

use iced::Task;
use signex_i18n::{Translatable, ids};

use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document_ids::DocumentKind;
use crate::app::{LoadedProject, Message, Signex};

/// A command refused with `reason`, doing nothing.
pub(crate) fn refusal(reason: Translatable) -> (CommandOutcome, Task<Message>) {
    (CommandOutcome::Disabled { reason }, Task::none())
}

/// A reason another part of Signex gave as text (a document that cannot
/// be found, a file that cannot be read).
pub(crate) fn because(why: impl Into<String>) -> Translatable {
    Translatable::new(ids::NOTEBOOK_TAB_CMD_BECAUSE).arg("why", why.into())
}

/// "`command` needs the operand `operand`".
pub(crate) fn needs_operand(command: &str, operand: &'static str) -> Translatable {
    Translatable::new(ids::NOTEBOOK_TAB_CMD_NEEDS_OPERAND)
        .arg("command", command.to_string())
        .arg("operand", operand)
}

/// A catalog line naming the value the operand had.
pub(crate) fn bad_value(id: signex_i18n::MessageId, value: &str) -> Translatable {
    Translatable::new(id).arg("value", value.trim().to_string())
}

/// Blocking: read the notebook file, chapter or attachment `file`. With
/// `confine` (a headless or agent run, #2172, #3020) only a regular file
/// inside that project folder, reached through no link out of it, decided
/// on the opened handle (#3443).
pub(crate) fn read_notebook_file(
    confine: Option<&std::path::Path>,
    file: &std::path::Path,
) -> std::io::Result<Vec<u8>> {
    crate::app::document_ids::read_file_in(confine, file)
}

/// Blocking: refuse writing `target` for a headless or agent run (with
/// `confine`, the project folder) when it is not inside that folder, or
/// any existing folder on the way to it is a link out of it (#3020). A
/// target with `..` after its deepest existing part, or whose deepest
/// existing part is a link that leads nowhere, is refused too: the folders
/// made for it could climb out (#3080). A `..` within the existing part is
/// resolved with it. A check of the path only: the write itself goes
/// through `document_ids::write_file_in`, which decides on the opened
/// folder (#3443).
pub(crate) fn confined_write(
    confine: Option<&std::path::Path>,
    target: &std::path::Path,
) -> Result<(), String> {
    let Some(dir) = confine else {
        return Ok(());
    };
    use signex_i18n::RenderTranslatable;
    let refused = || {
        Translatable::new(ids::NOTEBOOK_TAB_CMD_WRITE_OUTSIDE)
            .arg("path", target.display().to_string())
            .render_en_us()
    };
    let Ok(folder) = std::fs::canonicalize(dir) else {
        return Err(refused());
    };
    // The deepest part of the path that exists (a link counts, whether it
    // leads anywhere or not), links followed, must be in the project; a
    // link at the target itself is refused too.
    let mut existing = target.to_path_buf();
    while std::fs::symlink_metadata(&existing).is_err() {
        if !existing.pop() {
            break;
        }
    }
    let made_plainly = target.strip_prefix(&existing).is_ok_and(|made| {
        !made
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    });
    if !made_plainly {
        return Err(refused());
    }
    let Ok(resolved) = std::fs::canonicalize(&existing) else {
        return Err(refused());
    };
    let is_link = std::fs::symlink_metadata(target).is_ok_and(|m| m.file_type().is_symlink());
    if !resolved.starts_with(&folder) || is_link {
        return Err(refused());
    }
    Ok(())
}

/// The `overwrite=true` operand of an export.
pub(crate) fn overwrite(args: &CommandArgs) -> bool {
    matches!(args.operand("overwrite"), Some(OperandValue::Bool(true)))
}

/// Refuse a write target inside a `.git` folder (any case), and on Windows
/// a name the file system would change or split: one ending in a dot or a
/// space, or holding `:` (an alternate data stream). The `path` of an
/// export or of the fabrication outputs' folder (#2470).
pub(crate) fn reserved_target(target: &std::path::Path) -> Result<(), Translatable> {
    let shown = || target.display().to_string();
    for part in target.components() {
        let std::path::Component::Normal(name) = part else {
            continue;
        };
        let name = name.to_string_lossy();
        if name.eq_ignore_ascii_case(".git") {
            return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_GIT_TARGET).arg("value", shown()));
        }
        if cfg!(windows) && (name.ends_with('.') || name.ends_with(' ') || name.contains(':')) {
            return Err(
                Translatable::new(ids::NOTEBOOK_TAB_CMD_RESERVED_NAME).arg("value", shown())
            );
        }
    }
    Ok(())
}

/// The file an export writes, `path` resolved against the project folder
/// `project_dir`: refused as [`export_path`] refuses it, and when it exists
/// without `overwrite`.
pub(crate) fn export_target(
    project_dir: &std::path::Path,
    path: &std::path::Path,
    extension: &str,
    overwrite: bool,
) -> Result<std::path::PathBuf, Translatable> {
    let target = export_path(project_dir, path, extension)?;
    if !overwrite && target.exists() {
        return Err(target_exists(false, &target));
    }
    Ok(target)
}

/// The refusal of [`export_target`] for the command of `args`: a file left
/// there because its caller agreed to replace it before a branch switch is
/// told as that ([`target_exists`]).
pub(crate) fn target_refusal(args: &CommandArgs, reason: Translatable) -> Translatable {
    let is_there = reason.id() == Some(ids::NOTEBOOK_TAB_CMD_TARGET_EXISTS);
    match args.operand("path") {
        Some(OperandValue::Path(path)) if is_there && args.agreed_before_switch() => {
            target_exists(true, std::path::Path::new(path))
        }
        _ => reason,
    }
}

/// Why a command leaves the file at `target`: its caller did not say to
/// replace it, or said so before a branch switch
/// ([`CommandArgs::agreed_before_switch`]).
pub(crate) fn target_exists(agreed_before_switch: bool, target: &std::path::Path) -> Translatable {
    let shown = target.display().to_string();
    if agreed_before_switch {
        return Translatable::new(ids::COMMAND_NEEDS_EXPORT_AGREED_BEFORE).arg("file", shown);
    }
    Translatable::new(ids::NOTEBOOK_TAB_CMD_TARGET_EXISTS).arg("value", shown)
}

/// `path`'s extension in lower case, empty without one: a file extension,
/// not UI text, so ASCII in every language.
fn extension_of(path: &std::path::Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

/// Refuse a write target that names a Signex document (`.snx*`, any case).
fn document_target(target: &std::path::Path) -> Result<(), Translatable> {
    if extension_of(target).starts_with("snx") {
        return Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_SNX_TARGET)
            .arg("value", target.display().to_string()));
    }
    Ok(())
}

/// Refuse a file no export writes, whatever its format: a Signex document
/// ([`document_target`]) or a reserved place ([`reserved_target`]).
pub(crate) fn protected_target(target: &std::path::Path) -> Result<(), Translatable> {
    document_target(target)?;
    reserved_target(target)
}

/// Refuse a folder named as a Signex document or below such a name
/// (`board.snxpcb/out`, `parts.snxlib/out`), by the closed list of document
/// extensions (`signex_types::output_job::document_folder`, #4287): a
/// folder only named like one (`out.snx_backup`) takes an export. A file's
/// name keeps the wider `.snx*` rule of [`document_target`].
pub(crate) fn document_folder(folder: &std::path::Path) -> Result<(), Translatable> {
    use signex_types::output_job::DocumentFolder;
    let id = match signex_types::output_job::document_folder(folder) {
        None => return Ok(()),
        Some(DocumentFolder::Named) => ids::NOTEBOOK_TAB_CMD_SNX_TARGET,
        Some(DocumentFolder::Below) => ids::NOTEBOOK_TAB_CMD_SNX_INSIDE,
    };
    Err(Translatable::new(id).arg("value", folder.display().to_string()))
}

/// Refuse a folder no export writes into (#4287), from its path alone: a
/// Signex document's place ([`document_folder`]) or a reserved place
/// ([`reserved_target`]). The folder exports' commands and pickers and the
/// fabrication outputs' folder.
pub(crate) fn protected_folder(folder: &std::path::Path) -> Result<(), Translatable> {
    document_folder(folder)?;
    reserved_target(folder)
}

/// `path` resolved against the project folder `project_dir`, without
/// looking at the disk: refused unless its extension is `extension`, and
/// when no export writes it ([`protected_target`]).
pub(crate) fn export_path(
    project_dir: &std::path::Path,
    path: &std::path::Path,
    extension: &str,
) -> Result<std::path::PathBuf, Translatable> {
    let target = if path.is_absolute() {
        path.to_path_buf()
    } else {
        project_dir.join(path)
    };
    protected_target(&target)?;
    target_extension(&target, &[extension])?;
    Ok(target)
}

/// Refuse `target` unless its extension, in any case, is one of
/// `extensions`; the refusal names them all (`.step/.stp`).
pub(crate) fn target_extension(
    target: &std::path::Path,
    extensions: &[&str],
) -> Result<(), Translatable> {
    if extensions.contains(&extension_of(target).as_str()) {
        return Ok(());
    }
    let named: Vec<String> = extensions.iter().map(|ext| format!(".{ext}")).collect();
    Err(Translatable::new(ids::NOTEBOOK_TAB_CMD_BAD_TARGET_EXT)
        .arg("ext", named.join("/"))
        .arg("value", target.display().to_string()))
}

impl Signex {
    /// The open project the `document` operand names: the project itself,
    /// or one of its documents.
    pub(crate) fn notebook_project_named(
        &self,
        command: &str,
        args: &CommandArgs,
    ) -> Result<&LoadedProject, Translatable> {
        let Some(OperandValue::Document(named)) = args.operand("document") else {
            return Err(needs_operand(command, "document"));
        };
        let entry = self.resolve_document_target(named).map_err(because)?;
        let path = match entry.kind {
            DocumentKind::Project => entry.path.clone(),
            _ => entry.project.as_ref().map(|project| project.path.clone()),
        };
        path.and_then(|path| {
            self.document_state
                .projects
                .iter()
                .find(|project| project.path == path)
        })
        .ok_or_else(|| {
            Translatable::new(ids::NOTEBOOK_TAB_CMD_NOT_IN_PROJECT)
                .arg("command", command.to_string())
                .arg("name", entry.name.clone())
        })
    }
}
