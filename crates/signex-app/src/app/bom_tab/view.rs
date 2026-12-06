//! The BOM Studio tab's view: the shared document-tab shell around an empty
//! body, until the full view lands (#2793).

use iced::widget::Space;
use iced::{Element, Length};
use signex_widgets::doc_tab_shell::{DocTabShell, DocTabShellStyle};

use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::styles::TypeScale;

impl Signex {
    /// The BOM Studio tab of `project_id`. Pure: reads nothing but the theme.
    pub(crate) fn view_bom_studio_tab(&self, _project_id: ProjectId) -> Element<'_, Message> {
        let tokens = &self.document_view.panel_ctx.tokens;
        let body: Element<'_, Message> =
            Space::new().width(Length::Fill).height(Length::Fill).into();
        DocTabShell::new(
            body,
            DocTabShellStyle::from_tokens(tokens, TypeScale::default().body),
        )
        .view()
    }
}
