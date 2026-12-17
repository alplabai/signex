//! A line's own overage (decision 15: 2 % per project, a per-line override).
//! The project keeps it in the line's `bom_alternates` entry (#3715), so it
//! is shared through git; an edit is one undo step of the project's General
//! history (`bom_tab::settings`). An empty box clears the override.

use iced::Task;
use signex_engine::ProjectBomCommand;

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
        // Enter sends the box's text again unchanged: the typing ends. A box
        // not typed in shows the built line's overage (`view::pane`), which
        // a build still running may not have caught up with.
        let shown = match &tab.sourcing.overage_draft {
            Some((held, typed)) if *held == line => typed.clone(),
            _ => {
                let built = tab
                    .model()
                    .and_then(|model| model.lines.iter().find(|shown| shown.id == line))
                    .map(|shown| shown.overage);
                let own = tab.line_overage.get(&line).copied();
                crate::bom_overage::percent_text(built.or(own).unwrap_or(tab.overage))
            }
        };
        if text == shown {
            self.close_bom_typing(id);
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
        let command = ProjectBomCommand::SetLineOverage {
            line,
            overage: wanted.map(|overage| overage.basis_points()),
        };
        self.bom_project_edit(id, &command, signex_i18n::ids::BOM_STUDIO_SETTING_REFUSED);
        self.request_bom_studio_build(id)
    }
}
