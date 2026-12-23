//! `signex-cli agent-log <project> [--access]` (#2253): print a project's agent
//! journal as a table. Read-only: the journal is read through the journal
//! reader port under a bind of the project folder alone and an agent's read
//! stamp of that one journal (`signex_app::headless::read_agent_edits`). A
//! partial last line and lines of a newer version are skipped and said on
//! standard error; nothing is written. See `docs/AGENT_JOURNALS.md`.

use std::io::Write;
use std::path::{Path, PathBuf};

use signex_app::headless::agent_journal::{AccessEntry, EditEntry, Journal};
use signex_app::headless::{read_agent_access, read_agent_edits};

/// Which journal to print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Edits,
    Access,
}

/// The project folder whose journals are read: `project` when it is a
/// folder, a project file's folder otherwise, as the file system names it.
/// A path that does not exist is an error and never falls back to its
/// parent.
fn journal_folder(project: &Path) -> Result<PathBuf, String> {
    let is_folder = std::fs::metadata(project)
        .map_err(|error| format!("{}: {error}", project.display()))?
        .is_dir();
    let folder = if is_folder {
        project.to_path_buf()
    } else {
        project
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    };
    crate::confine::canonical(&folder).map_err(|error| format!("{}: {error}", folder.display()))
}

/// Print the journal of the project `project` (its `.snxprj` or its
/// folder) to `out`; what the reader skipped goes to `problems`.
pub fn run(
    project: &Path,
    which: Which,
    out: &mut impl Write,
    problems: &mut impl Write,
) -> Result<(), String> {
    let folder = &journal_folder(project)?;
    let journal = match which {
        Which::Edits => Journal::Edits,
        Which::Access => Journal::Access,
    };
    let path = folder.join(".signex").join(journal.file_name());
    let (table, skipped) = match which {
        Which::Edits => {
            let report = read_agent_edits(folder)?;
            (edits_table(&report.entries), report.problems(&path))
        }
        Which::Access => {
            let report = read_agent_access(folder)?;
            (access_table(&report.entries), report.problems(&path))
        }
    };
    for line in skipped {
        writeln!(problems, "signex-cli: {line}").map_err(|error| error.to_string())?;
    }
    out.write_all(table.as_bytes())
        .map_err(|error| format!("writing to standard output: {error}"))
}

fn who(pid: Option<u32>, client: Option<&String>) -> String {
    match (client, pid) {
        (Some(client), Some(pid)) => format!("{client} ({pid})"),
        (Some(client), None) => client.clone(),
        (None, Some(pid)) => format!("pid {pid}"),
        (None, None) => "?".to_string(),
    }
}

fn file_name(path: Option<&String>) -> String {
    path.and_then(|path| Path::new(path).file_name())
        .map_or_else(
            || "-".to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
}

fn revisions(entry: &EditEntry) -> String {
    let show = |revision: Option<u64>| revision.map_or_else(|| "-".to_string(), |r| r.to_string());
    format!(
        "{} > {}",
        show(entry.revision_before),
        show(entry.revision_after)
    )
}

/// The edit journal as a table, oldest first.
pub fn edits_table(entries: &[EditEntry]) -> String {
    let mut rows = vec![row([
        "TIME", "AGENT", "COMMAND", "DOCUMENT", "REVISION", "GROUP", "OUTCOME",
    ])];
    for entry in entries {
        let outcome = match (&entry.reason, entry.truncated) {
            (Some(reason), _) => format!("{}: {reason}", entry.outcome),
            (None, true) => format!("{} (truncated)", entry.outcome),
            (None, false) => entry.outcome.clone(),
        };
        rows.push(row([
            entry.ts.as_str(),
            who(entry.pid, entry.client.as_ref()).as_str(),
            entry.command.as_str(),
            file_name(entry.path.as_ref()).as_str(),
            revisions(entry).as_str(),
            entry
                .group
                .map_or_else(|| "-".to_string(), |g| g.to_string())
                .as_str(),
            outcome.as_str(),
        ]));
    }
    aligned(&rows)
}

/// The access journal as a table, oldest first.
pub fn access_table(entries: &[AccessEntry]) -> String {
    let mut rows = vec![row(["TIME", "EVENT", "MODE", "AGENT", "DETAIL"])];
    for entry in entries {
        let mut detail = Vec::new();
        if !entry.capabilities.is_empty() {
            detail.push(entry.capabilities.join(","));
        }
        if let Some(reason) = &entry.reason {
            detail.push(reason.clone());
        }
        rows.push(row([
            entry.ts.as_str(),
            entry.event.as_str(),
            entry.mode.as_str(),
            who(entry.pid, entry.client.as_ref()).as_str(),
            detail.join("; ").as_str(),
        ]));
    }
    aligned(&rows)
}

fn row<const N: usize>(cells: [&str; N]) -> Vec<String> {
    cells.iter().map(|cell| single_line(cell)).collect()
}

/// A cell on one line: a newline or a control character would break the table
/// (and, for a terminal, could do worse), so each becomes a `?`.
fn single_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Rows with each column padded to its widest cell; the last column is not.
fn aligned(rows: &[Vec<String>]) -> String {
    let columns = rows.first().map_or(0, Vec::len);
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            rows.iter()
                .map(|row| row[column].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut out = String::new();
    for row in rows {
        for (column, cell) in row.iter().enumerate() {
            if column + 1 == columns {
                out.push_str(cell);
            } else {
                out.push_str(&format!("{cell:<width$}  ", width = widths[column]));
            }
        }
        out.push('\n');
    }
    out
}
