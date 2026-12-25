//! The extension stage of the Close Project and Exit confirms (#3897): the
//! same modal, intro and list box as the unsaved prompt, listing each
//! extension's unreviewed-work reason beside its name, with Close anyway
//! alone at the left and Cancel and Review at the right.

use iced::widget::container;
use iced::{Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use super::meta_cell;
use crate::app::state::ModalId;
use crate::app::view::dialogs::graphite_list::{LIST_ROW_H, list_box, list_row};
use crate::app::{Message, ProjectCloseChoice, Signex};
use crate::extension::close_check::{CloseTarget, Objection};
use crate::kit::modal::ModalSpec;
use crate::kit::{FooterAction, FooterKind};
use crate::library::modal_chrome::{UnsavedBody, unsaved_body};

/// The confirm the stage is drawn in, and what it is about.
pub(in crate::app::view) struct Stage {
    pub target: CloseTarget,
    /// The confirm's kit id and modal, so the stage keeps its place.
    pub id: &'static str,
    pub modal: ModalId,
    pub title: MessageId,
    pub question: MessageId,
    pub design: (f32, f32),
}

/// The stage's spec and body; `None` while no extension reason is shown
/// for `stage.target`, and the unsaved prompt is drawn instead.
pub(in crate::app::view) fn unreviewed_parts<'a>(
    app: &'a Signex,
    stage: Stage,
    choose: impl Fn(ProjectCloseChoice) -> Message,
) -> Option<(ModalSpec<'a, Message>, Element<'a, Message>)> {
    let listed = app.extensions.close_check.shown(stage.target)?;
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let body = unsaved_body(
        UnsavedBody {
            title: t!(i18n, stage.question).into_string(),
            detail: t!(i18n, ids::DIALOG_UNREVIEWED_WORK_DETAIL, "count" => listed.len())
                .into_string(),
            above: Vec::new(),
            list: reason_list(listed, tokens, app.ui_state.text_scale.type_scale.body),
            below: Vec::new(),
        },
        tokens,
    );
    let mut spec = app.kit_dialog_spec(
        stage.id,
        stage.modal,
        t!(i18n, stage.title).into(),
        choose(ProjectCloseChoice::Cancel),
        stage.design,
    );
    spec.actions = footer(i18n, choose);
    Some((spec, body))
}

/// One row per reason: the reason at `body` size (the live text scale),
/// then the extension's name, muted.
fn reason_list<'a>(listed: &[Objection], tokens: &ThemeTokens, body: f32) -> Element<'a, Message> {
    let ink = crate::styles::ti(tokens.text);
    let muted = crate::styles::tokens::resolve(tokens).ink4;
    let rows = listed
        .iter()
        .map(|objection| {
            let reason = container(
                text(UserText::new(objection.reason.clone()))
                    .size(body)
                    .color(ink),
            )
            .width(Length::Fill)
            .boxed();
            let name = meta_cell(objection.extension.name(), muted);
            list_row(vec![reason, name], LIST_ROW_H)
        })
        .collect();
    list_box(rows, tokens)
}

/// Close anyway alone at the left; Cancel, then the primary Review, at the
/// right.
fn footer<'a>(
    i18n: &I18n,
    choose: impl Fn(ProjectCloseChoice) -> Message,
) -> Vec<FooterAction<'a, Message>> {
    let action = |kind, label: Localized, choice| FooterAction {
        kind,
        label: label.into(),
        on_press: Some(choose(choice)),
        icon: None,
    };
    vec![
        action(
            FooterKind::Danger,
            t!(i18n, ids::DIALOG_UNREVIEWED_WORK_CLOSE_ANYWAY),
            ProjectCloseChoice::CloseAnyway,
        ),
        action(
            FooterKind::Cancel,
            t!(i18n, ids::DIALOG_BUTTON_CANCEL),
            ProjectCloseChoice::Cancel,
        ),
        action(
            FooterKind::Primary,
            t!(i18n, ids::DIALOG_UNREVIEWED_WORK_REVIEW),
            ProjectCloseChoice::Review,
        ),
    ]
}

#[cfg(test)]
#[path = "unreviewed_work_tests.rs"]
mod tests;
