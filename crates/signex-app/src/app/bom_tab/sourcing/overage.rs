//! A line's own overage (decision 15: 2 % per project, a per-line override).
//! It is a view setting kept for the project in `prefs.json` beside the
//! project's overage (`crate::bom_overage`), not in the project file, so it
//! is not shared through git. An empty box clears the override.

use std::sync::Arc;

use iced::Task;

use crate::app::bom_tab::msg::BomStudioMsg;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// The line's Overage box was edited: the text is kept as typed, and a
    /// percentage from 0 to 100 gives the line that overage; an empty box
    /// takes the override away. Text that is no number changes nothing.
    pub(super) fn bom_line_overage_edited(
        &mut self,
        id: ProjectId,
        line: String,
        text: String,
    ) -> Task<Message> {
        let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) else {
            return Task::none();
        };
        // A snapshot has no project to keep it for.
        if tab.snapshot.is_some() {
            return Task::none();
        }
        let wanted = if text.trim().is_empty() {
            Some(None)
        } else {
            crate::bom_overage::parse_percent(&text).map(Some)
        };
        tab.sourcing.overage_draft = Some((line.clone(), text));
        let Some(wanted) = wanted.filter(|wanted| *wanted != tab.line_overage.get(&line).copied())
        else {
            return Task::none();
        };
        match wanted {
            Some(overage) => tab.line_overage.insert(line.clone(), overage),
            None => tab.line_overage.remove(&line),
        };
        Task::batch([
            self.keep_bom_studio_line_overage(id, &line, wanted),
            self.request_bom_studio_build(id),
        ])
    }

    /// Keep the line's overage for the project in `prefs.json`, off the UI
    /// thread.
    fn keep_bom_studio_line_overage(
        &mut self,
        id: ProjectId,
        line: &str,
        overage: Option<signex_output::bom::studio::Overage>,
    ) -> Task<Message> {
        let Some(project) = self
            .document_state
            .project_by_id(id)
            .map(|project| project.path.clone())
        else {
            return Task::none();
        };
        let kept = &mut self.document_view.bom_overage;
        let Some(value) = kept.keep_line(&project, line, overage) else {
            return Task::none();
        };
        let sink = Arc::clone(&kept.store);
        crate::fonts::background_pref_merge(
            crate::bom_overage::PREFS_KEY,
            move || sink.write(&value),
            |result| Message::from(BomStudioMsg::OverageKept(result)),
        )
    }
}
