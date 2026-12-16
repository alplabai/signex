//! Tools ▸ External Tools: programs the person lists in `prefs.json`, run
//! from the menu as separate processes.
//!
//! A tool is a name and a command line. Signex starts it, does not wait for
//! it on the update loop, and puts how it ended in Messages. Nothing of the
//! tool is linked in: it is reached only across a process boundary, and a
//! tool that changes a document does it through `signex-cli` and the agent
//! socket like any other client (`docs/AGENT_SOCKET.md`). The process itself
//! is started by the shell's adapter, `crate::io_ports::run_external_tool`.
//!
//! ```json
//! "external_tools": [
//!   { "name": "Autoroute", "command": ["autoroute", "{project}", "{document}"] }
//! ]
//! ```
//!
//! Placeholders in an argument: `{project}` (the active document's `.snxprj`),
//! `{project_dir}` (its folder) and `{document}` (the active document's file).
//! A tool whose command names a placeholder that has no value is refused
//! with the reason, before anything starts. Rules: `docs/MENU_BAR.md`,
//! "Tools ▸ External Tools".

use std::path::{Path, PathBuf};

/// The `prefs.json` key that lists the tools.
pub const PREF_KEY: &str = "external_tools";

/// Most lines of a tool's output that go to Messages when it ends.
const LINES_SHOWN: usize = 8;

/// One tool of Tools ▸ External Tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalTool {
    /// The row's label.
    pub name: String,
    /// The program, then its arguments, placeholders not yet filled in.
    pub command: Vec<String>,
}

/// The tools listed under [`PREF_KEY`], in order, and a line for each entry
/// that was left out and why. A missing key is no tools and no problem.
pub fn read_from(json: Option<&serde_json::Value>) -> (Vec<ExternalTool>, Vec<String>) {
    let Some(list) = json.and_then(|json| json.get(PREF_KEY)) else {
        return (Vec::new(), Vec::new());
    };
    let Some(list) = list.as_array() else {
        return (
            Vec::new(),
            vec![format!(
                "Preferences: \"{PREF_KEY}\" is not a list; no external tools are shown"
            )],
        );
    };
    let mut tools = Vec::new();
    let mut problems = Vec::new();
    for (index, entry) in list.iter().enumerate() {
        match tool_from(entry) {
            Ok(tool) if tools.iter().any(|t: &ExternalTool| t.name == tool.name) => {
                problems.push(format!(
                    "Preferences: external tool {} repeats the name \"{}\"; it is not shown",
                    index + 1,
                    tool.name
                ))
            }
            Ok(tool) => tools.push(tool),
            Err(reason) => problems.push(format!(
                "Preferences: external tool {} is not shown: {reason}",
                index + 1
            )),
        }
    }
    (tools, problems)
}

/// [`read_from`] for the app's start: each entry left out is named in
/// Messages, and the tools that were read are returned.
pub fn read_reported(json: Option<&serde_json::Value>) -> Vec<ExternalTool> {
    let (tools, problems) = read_from(json);
    for problem in problems {
        crate::diagnostics::log_warning(problem);
    }
    tools
}

fn tool_from(entry: &serde_json::Value) -> Result<ExternalTool, String> {
    let name = entry
        .get("name")
        .and_then(|n| n.as_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .ok_or("it has no \"name\"")?;
    let command = entry
        .get("command")
        .and_then(|c| c.as_array())
        .ok_or("its \"command\" is not a list of strings")?
        .iter()
        .map(|arg| arg.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()
        .ok_or("its \"command\" is not a list of strings")?;
    if command
        .first()
        .is_none_or(|program| program.trim().is_empty())
    {
        return Err("its \"command\" names no program".into());
    }
    Ok(ExternalTool {
        name: name.to_owned(),
        command,
    })
}

/// What the placeholders stand for when a tool is chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolContext {
    /// The `.snxprj` of the active document; a loose file has none.
    pub project: Option<PathBuf>,
    /// The active document's file.
    pub document: Option<PathBuf>,
}

/// `tool`'s command line with its placeholders filled in from `context`, or
/// the reason it cannot run (a placeholder with no value).
pub fn expand(tool: &ExternalTool, context: &ToolContext) -> Result<Vec<String>, String> {
    let project_dir = context
        .project
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    let values: [(&str, Option<&Path>, &str); 3] = [
        (
            "{project_dir}",
            project_dir.as_deref(),
            "the active document is in no project",
        ),
        (
            "{project}",
            context.project.as_deref(),
            "the active document is in no project",
        ),
        (
            "{document}",
            context.document.as_deref(),
            "no document is open",
        ),
    ];
    tool.command
        .iter()
        .map(|arg| {
            let mut out = arg.clone();
            for (placeholder, value, missing) in &values {
                if out.contains(placeholder) {
                    let value = value.ok_or_else(|| {
                        format!("\"{}\" needs {placeholder}, but {missing}", tool.name)
                    })?;
                    out = out.replace(placeholder, &value.to_string_lossy());
                }
            }
            Ok(out)
        })
        .collect()
}

/// How a tool run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutcome {
    /// The tool's name, for the Messages line.
    pub name: String,
    /// The exit code; `None` when the process was ended by a signal.
    pub code: Option<i32>,
    /// The end of its standard output.
    pub stdout: String,
    /// The end of its standard error.
    pub stderr: String,
}

impl ToolOutcome {
    pub fn succeeded(&self) -> bool {
        self.code == Some(0)
    }

    /// The Messages line: how the tool ended, then the last lines it wrote
    /// (standard error for a failure, standard output otherwise).
    pub fn summary(&self) -> String {
        let ended = match self.code {
            Some(0) => format!("External tool \"{}\" finished", self.name),
            Some(code) => format!("External tool \"{}\" failed (exit code {code})", self.name),
            None => format!("External tool \"{}\" was stopped", self.name),
        };
        let output = if self.succeeded() || self.stderr.trim().is_empty() {
            &self.stdout
        } else {
            &self.stderr
        };
        let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
        let shown = &lines[lines.len().saturating_sub(LINES_SHOWN)..];
        if shown.is_empty() {
            ended
        } else {
            format!("{ended}:\n{}", shown.join("\n"))
        }
    }
}

#[cfg(test)]
mod tests;
