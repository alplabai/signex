//! Tools ▸ External Tools: start a listed tool off the update loop and put
//! how it ended in Messages. The process contract is `crate::external_tools`.

use std::path::PathBuf;

use crate::app::state::Signex;
use crate::app::{FileMsg, Message};
use crate::external_tools::{self, ToolContext, ToolOutcome};

impl Signex {
    /// The labels of Tools ▸ External Tools, in order.
    pub(crate) fn external_tool_names(&self) -> Vec<String> {
        self.ui_state
            .external_tools
            .iter()
            .map(|tool| tool.name.clone())
            .collect()
    }

    /// What `{project}` and `{document}` stand for: the active tab's file
    /// and its project's `.snxprj`.
    fn external_tool_context(&self) -> ToolContext {
        let tab = self.document_state.tabs.get(self.document_state.active_tab);
        let project = tab
            .and_then(|tab| tab.project_id)
            .and_then(|id| self.document_state.project_by_id(id))
            .map(|project| project.path.clone());
        ToolContext {
            project,
            document: tab.map(|tab| tab.path.clone()),
        }
    }

    /// Run the tool at `index`. A tool that cannot start (a placeholder
    /// with no value, a stale index) is refused in Messages; nothing runs.
    pub(crate) fn run_external_tool(&mut self, index: usize) -> iced::Task<Message> {
        let Some(tool) = self.ui_state.external_tools.get(index).cloned() else {
            return iced::Task::none();
        };
        let context = self.external_tool_context();
        let argv = match external_tools::expand(&tool, &context) {
            Ok(argv) => argv,
            Err(reason) => {
                crate::diagnostics::log_warning(reason);
                return iced::Task::none();
            }
        };
        // The project's folder, so relative paths in the command line read
        // from the project; a loose file's own folder; else where Signex runs.
        let dir: Option<PathBuf> = context
            .project
            .as_deref()
            .or(context.document.as_deref())
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf);
        crate::diagnostics::log_info(format!("External tool \"{}\" started", tool.name));
        let name = tool.name;
        iced::Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || {
                    crate::io_ports::run_external_tool(name, &argv, dir.as_deref())
                })
                .await
                .unwrap_or_else(|error| Err(format!("External tool did not complete: {error}")))
            },
            |result| Message::File(FileMsg::ExternalToolFinished(result)),
        )
    }

    /// A tool ended (or could not start): one Messages line saying how,
    /// with the last lines it wrote.
    pub(crate) fn handle_external_tool_finished(&mut self, result: Result<ToolOutcome, String>) {
        match result {
            Ok(outcome) if outcome.succeeded() => {
                crate::diagnostics::log_info(outcome.summary());
            }
            Ok(outcome) => crate::diagnostics::log_warning(outcome.summary()),
            Err(reason) => crate::diagnostics::log_warning(reason),
        }
    }
}

#[cfg(test)]
mod tests;
