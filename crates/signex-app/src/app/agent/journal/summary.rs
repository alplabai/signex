//! The agent edits a save commit lists in its message body (#2253), when the
//! project's "Summarise agent changes in the commit message" is on. Per
//! committed file: only the edits of that file since the last commit that
//! touched it. The subject and the author are not touched here. The rules and
//! their limits are in `docs/AGENT_JOURNALS.md`, "Commit message summary".

use std::fmt::Display;
use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Utc};

use super::append::Journal;
use super::entry::EditEntry;
use super::queue::JournalMark;
use super::read::report;

/// The most edits one body lists; the rest are counted in a last line.
pub const MAX_LISTED: usize = 20;

/// The longest any one free text of a line is, in characters.
const TEXT_CHARS: usize = 120;

const HEADER: &str = "Agent edits since the previous commit:";

/// Commands whose change lands in the project file, whatever sheet they name.
const PROJECT_WIDE: [&str; 60] = [
    "assign_net_class",
    "rules_add",
    "rules_set",
    "rules_remove",
    "rules_enable",
    "add_net_class",
    "rename_net_class",
    "delete_net_class",
    "set_net_class_rules",
    "assign_board_net_class",
    "rules_matrix_set",
    "rules_set_create",
    "rules_set_edit",
    "rules_set_apply",
    "rules_set_unapply",
    "rules_preset_apply",
    "project_move_sheet",
    "project_add_variant",
    "project_rename_variant",
    "project_remove_variant",
    "project_set_active_variant",
    "project_set_default_variant",
    "project_set_variant_fit",
    "project_set_variant_alternate",
    "project_set_variant_override",
    "project_duplicate_variant",
    "project_move_library",
    "project_set_annotate_undo",
    "project_set_annotate_numbering",
    "project_set_version_control",
    "project_set_board_coordinate_limit",
    "project_add_requirement",
    "project_set_requirement",
    "project_remove_requirement",
    "project_enable_requirement",
    "project_start_checklist",
    "project_add_checklist_item",
    "project_set_checklist_item",
    "project_set_checklist_state",
    "project_remove_checklist_item",
    "project_reset_checklist",
    "project_import_checklist",
    "project_add_font",
    "project_remove_font",
    "project_set_font_license",
    "project_set_rail",
    "bom_add_alternate",
    "bom_remove_alternate",
    "bom_set_alternate_order",
    "set_net_drawing_policy",
    "set_sheet_rule",
    "add_sheet_keepout",
    "remove_sheet_keepout",
    "resize_sheet_keepout",
    "create_module",
    "rename_module",
    "set_module_core",
    "add_module_members",
    "remove_module_members",
    "delete_module",
];

/// How long a commit worker waits for the journal lines still queued.
const JOURNAL_WAIT: Duration = Duration::from_secs(5);

/// A character that could start a line, a paragraph or a reordered run of text:
/// a control character (a newline included), a Unicode line or paragraph
/// separator, or a bidirectional control.
fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{2028}' | '\u{2029}' | '\u{200E}' | '\u{200F}' | '\u{202A}'
                ..='\u{202E}' | '\u{2066}'..='\u{2069}'
        )
}

/// `text` as one safe line fragment: such characters become spaces and it is
/// cut to length, so no field can start a line, a trailer or a paragraph.
fn clean(text: &str) -> String {
    let spaced: String = text
        .chars()
        .map(|c| if is_unsafe(c) { ' ' } else { c })
        .take(TEXT_CHARS)
        .collect();
    spaced.trim().to_string()
}

/// Is `entry` an edit of `file` (an absolute path)? A project-wide command, or
/// one that names no document at all, belongs to the project file's commit. A
/// document with an id and no path (not saved yet) belongs to no commit.
fn is_edit_of(entry: &EditEntry, file: &Path) -> bool {
    let is_project_file = file.extension().is_some_and(|ext| ext == "snxprj");
    let project_wide = PROJECT_WIDE.contains(&entry.command.as_str());
    match entry.path.as_deref().map(Path::new) {
        Some(path) if !project_wide => path == file,
        Some(_) => is_project_file,
        None if project_wide || entry.document.is_none() => is_project_file,
        None => false,
    }
}

fn line(entry: &EditEntry, project_root: &Path) -> String {
    let who = match (&entry.client, entry.pid) {
        (Some(client), _) => clean(client),
        (None, Some(pid)) => format!("pid={pid}"),
        (None, None) => "unknown".to_string(),
    };
    let what = match &entry.path {
        Some(path) => {
            let path = Path::new(path);
            let shown = path.strip_prefix(project_root).unwrap_or(path);
            clean(&shown.display().to_string())
        }
        None => "project".to_string(),
    };
    let reason = entry
        .reason
        .as_deref()
        .map(|reason| format!(" ({})", clean(reason)))
        .unwrap_or_default();
    format!(
        "- {} client={who} command={} doc={what} outcome={}{reason}",
        clean(&entry.ts),
        clean(&entry.command),
        clean(&entry.outcome),
    )
}

/// The body for `file`, and how many lines had a time that could not be read
/// (skipped). `since` is the last commit of `file` in whole seconds; `None`
/// (never committed) lists every edit of it. `None` when nothing is listed.
fn body(
    entries: &[EditEntry],
    file: &Path,
    project_root: &Path,
    since: Option<i64>,
) -> (Option<String>, usize) {
    let mut unreadable = 0;
    let mut listed = Vec::new();
    for entry in entries.iter().filter(|entry| is_edit_of(entry, file)) {
        let Ok(at) = DateTime::parse_from_rfc3339(&entry.ts) else {
            unreadable += 1;
            continue;
        };
        if since.is_none_or(|since| at.timestamp() > since) {
            listed.push(entry);
        }
    }
    if listed.is_empty() {
        return (None, unreadable);
    }
    let hidden = listed.len().saturating_sub(MAX_LISTED);
    let mut lines = vec![HEADER.to_string()];
    lines.extend(
        listed[hidden..]
            .iter()
            .map(|entry| line(entry, project_root)),
    );
    if hidden > 0 {
        lines.push(format!("and {hidden} more earlier edit(s) not listed"));
    }
    (Some(lines.join("\n")), unreadable)
}

fn warn(text: String) {
    crate::diagnostics::log_warning(format!("[git] {text}"));
}

/// `message`, with the agent edits of `rel_path` since its last commit added
/// as the body. `last_commit` is the answer of the git adapter; `read` reads
/// the edit journal's bytes (`None`: there is none) once the mark's lines
/// are written. The message comes back unchanged when there are no such
/// edits, and also when the journal or the last commit cannot be read: the
/// save stands, Messages says why. Runs off the UI thread.
pub fn message_with_agent_summary<E: Display>(
    project_root: &Path,
    rel_path: &Path,
    message: &str,
    last_commit: Result<Option<DateTime<Utc>>, E>,
    queued: &JournalMark,
    read: impl FnOnce() -> Result<Option<Vec<u8>>, String>,
) -> String {
    // Lines the journal queue still holds are not on disk to be read.
    if !queued.wait(JOURNAL_WAIT) {
        warn(format!(
            "The commit of {} was made without the agent edit summary: the journal was still being written after {} s",
            rel_path.display(),
            JOURNAL_WAIT.as_secs()
        ));
        return message.to_string();
    }
    let since = match last_commit {
        Ok(at) => at.map(|at| at.timestamp()),
        Err(error) => {
            warn(format!(
                "The commit of {} was made without the agent edit summary: its last commit could not be read: {error}",
                rel_path.display()
            ));
            return message.to_string();
        }
    };
    let journal = project_root
        .join(".signex")
        .join(Journal::Edits.file_name());
    let report = match read() {
        Ok(bytes) => report::<EditEntry>(bytes.as_deref()),
        Err(error) => {
            // Kept whole: the journal's path comes last, past the cut of a
            // plain warning line.
            crate::diagnostics::log_worded_warning(format!(
                "[git] The commit of {} was made without the agent edit summary: {error}",
                rel_path.display()
            ));
            return message.to_string();
        }
    };
    for problem in report.problems(&journal) {
        warn(problem);
    }
    let file = project_root.join(rel_path);
    let (body, unreadable) = body(&report.entries, &file, project_root, since);
    if unreadable > 0 {
        warn(format!(
            "{} has {unreadable} line(s) with a time that cannot be read; they were not listed",
            journal.display()
        ));
    }
    match body {
        Some(body) => format!("{message}\n\n{body}"),
        None => message.to_string(),
    }
}
