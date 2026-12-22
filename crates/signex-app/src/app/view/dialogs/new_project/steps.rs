//! The New Project dialog's extension steps (#3073): a step page's body
//! (its heading and the extension's view) and the footer the dialog shows
//! once an extension added a step. With no step none of this is drawn.
//! Draft and flow: `app/new_project/steps.rs`.

use iced::widget::{column, container, scrollable};
use iced::{Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_widgets::text;

use super::{SP, TS};
use crate::app::new_project::{ExtensionStepMsg, NewProjectMsg, NewProjectState};
use crate::app::{Message, Signex};
use crate::extension::{DocumentReader, ViewContext};
use crate::kit::{FooterAction, FooterKind};
use crate::styles::ti;

fn step(msg: ExtensionStepMsg) -> Message {
    Message::from(NewProjectMsg::Step(msg))
}

impl Signex {
    /// The body of the step page shown, `None` on the dialog's own page.
    pub(super) fn new_project_step_body<'a>(
        &'a self,
        state: &'a NewProjectState,
    ) -> Option<Element<'a, Message>> {
        new_project_step_body(self, state)
    }

    /// The footer line with steps: which page of how many, hidden steps
    /// left out (#3889).
    pub(super) fn new_project_step_hint(
        &self,
        state: &NewProjectState,
    ) -> Option<signex_i18n::Localized> {
        new_project_step_hint(self, state)
    }

    /// Back and Skip on a step page, between Cancel and the primary; none on
    /// the dialog's own page.
    pub(super) fn new_project_step_buttons<'a>(
        &self,
        state: &NewProjectState,
        i18n: &I18n,
    ) -> Vec<FooterAction<'a, Message>> {
        new_project_step_buttons(self, state, i18n)
    }
}

fn new_project_step_body<'a>(
    app: &'a Signex,
    state: &'a NewProjectState,
) -> Option<Element<'a, Message>> {
    let index = state.steps.page.checked_sub(1)?;
    let surface = *app.extensions.new_project_steps().get(index)?;
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let value = state.steps.values.get(surface.extension);
    let extension = surface.extension;
    let cx = ViewContext::new(tokens, i18n, app.extensions.agent_connections())
        .with_new_project(&state.steps.draft)
        .with_documents(DocumentReader::of(app))
        .with_text_scale(app.ui_state.text_scale);
    let body = surface.view(cx, value).map(move |value| {
        step(ExtensionStepMsg::ValueEdited {
            extension: extension.to_owned(),
            value,
        })
    });
    let heading = text(t!(i18n, surface.title))
        .size(TS.title)
        .color(ti(tokens.text));
    Some(
        scrollable(
            container(column![heading, body].spacing(SP.l))
                .padding([SP.xl + SP.s, SP.xl + SP.m])
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed(),
    )
}

fn new_project_step_hint(app: &Signex, state: &NewProjectState) -> Option<signex_i18n::Localized> {
    let count = app.new_project_pages();
    (count > 1).then(|| {
        t!(
            app.ui_state.i18n,
            ids::DIALOG_NEW_PROJECT_STEP_OF,
            "step" => state.steps.position(),
            "count" => count
        )
    })
}

fn new_project_step_buttons<'a>(
    _app: &Signex,
    state: &NewProjectState,
    i18n: &I18n,
) -> Vec<FooterAction<'a, Message>> {
    if state.steps.page == 0 {
        return Vec::new();
    }
    let idle = state.creating.is_none();
    let action = |label: signex_i18n::MessageId, message: ExtensionStepMsg| FooterAction {
        kind: FooterKind::Apply,
        label: t!(i18n, label).into(),
        on_press: idle.then(|| step(message)),
        icon: None,
    };
    vec![
        action(
            ids::DIALOG_NEW_PROJECT_BACK,
            ExtensionStepMsg::BackRequested,
        ),
        action(ids::DIALOG_NEW_PROJECT_SKIP, ExtensionStepMsg::Skipped),
    ]
}
