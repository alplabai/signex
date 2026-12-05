//! The New PCB and New Schematic setup dialogs (#2232, 2026-11-12): the New
//! Project dialog's card look and fields, for one document of a project.
//! State and update: `app/document_setup/`.

use iced::widget::{Space, column, container, row, scrollable};
use iced::{Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};

use super::{SP, TS, board_rules, cards, customize, preview, s, summary, templates, user_cards};
use crate::app::design_reuse::{PickerOwner, TemplatePicker, TemplatePickerMsg};
use crate::app::new_project::NewProjectMsg;
use crate::app::{DocumentSetupMsg, DocumentSetupState, Message, SetupKind, Signex};
use crate::kit::{FooterAction, FooterKind};
use crate::styles::{DialogIcon, dialog_intro};

fn ds(msg: DocumentSetupMsg) -> Message {
    Message::from(msg)
}

fn edit(msg: NewProjectMsg) -> Message {
    ds(DocumentSetupMsg::Setup(msg))
}

/// Design size, in body-text units, so the card scales with the font. A
/// board's is wide enough for the cards beside the preview and tall enough
/// for the rule fields and the preview column (mockup row 22).
pub(super) fn design_size(kind: SetupKind) -> (f32, f32) {
    match kind {
        SetupKind::Pcb => (TS.body * 83.0, TS.body * 60.0),
        SetupKind::Sheet => (TS.body * 52.0, TS.body * 44.0),
    }
}

/// Design size of New Schematic from template: three cards to a row
/// beside the preview column (mockup row 216).
const TEMPLATE_SIZE: (f32, f32) = (TS.body * 72.0, TS.body * 42.0);

/// The design size of the open dialog.
fn dialog_size(state: &DocumentSetupState) -> (f32, f32) {
    if state.picks_a_template() {
        TEMPLATE_SIZE
    } else {
        design_size(state.kind)
    }
}

/// The intro's words: a board of a project with no saved setup is asked for
/// a profile instead of being told it starts from one (mockup row 22).
pub(super) fn intro_id(kind: SetupKind, has_saved_setup: bool) -> signex_i18n::MessageId {
    match (kind, has_saved_setup) {
        (SetupKind::Pcb, true) => ids::SETUP_PCB_INTRO,
        (SetupKind::Pcb, false) => ids::SETUP_PCB_INTRO_NO_SETUP,
        (SetupKind::Sheet, _) => ids::SETUP_SHEET_INTRO,
    }
}

/// The intro line: which project the document goes into, and what it starts
/// from.
fn intro<'a>(
    state: &DocumentSetupState,
    i18n: &I18n,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, Message> {
    let (icon, question) = match state.kind {
        SetupKind::Pcb => (DialogIcon::File, ids::SETUP_PCB_INTRO_QUESTION),
        SetupKind::Sheet => (DialogIcon::NewSheet, ids::SETUP_SHEET_INTRO_QUESTION),
    };
    let id = intro_id(state.kind, state.shows_project_summary());
    dialog_intro(
        icon,
        t!(i18n, question, "project" => state.project_name.as_str()).into_string(),
        Some(t!(i18n, id).into_string()),
        tokens,
    )
}

impl Signex {
    pub(in crate::app::view) fn view_document_setup_dialog(&self) -> Element<'_, Message> {
        let Some(state) = self.ui_state.document_setup.as_ref() else {
            return container(Space::new()).boxed();
        };
        self.wrap_centred_dialog(self.view_document_setup_card(state), dialog_size(state))
    }

    fn view_document_setup_card<'a>(
        &'a self,
        state: &'a DocumentSetupState,
    ) -> Element<'a, Message> {
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = self.ui_state.i18n.as_ref();
        let (title, create) = match state.kind {
            SetupKind::Pcb => (ids::NEW_PCB_TITLE, ids::SETUP_CREATE_PCB),
            SetupKind::Sheet if state.picks_a_template() => (
                ids::SETUP_SHEET_TEMPLATE_TITLE,
                ids::SETUP_CREATE_SHEET_FROM_TEMPLATE,
            ),
            SetupKind::Sheet => (ids::SETUP_SHEET_TITLE, ids::SETUP_CREATE_SHEET),
        };
        let cancel = Some(ds(DocumentSetupMsg::CancelRequested));
        let header = super::super::header::graphite_header_closing(
            s(i18n, title),
            Some(state.project_name.clone()),
            None,
            cancel.clone(),
            super::super::header::DIALOG_HEADER_H,
            tokens,
        );
        let body = match state.templates.as_ref() {
            Some(picker) => template_body(state, picker, i18n, tokens),
            None => self.setup_body(state),
        };
        // The template picker's footer starts with Save current as
        // template… (mockup row 216); every footer keeps New Project's hint
        // (Caner, 2026-12-05, #3573).
        let mut actions = Vec::new();
        if state.picks_a_template() {
            let can_save = self.can_save_template(PickerOwner::DocumentSetup);
            actions.push(templates::save_current_action(can_save, i18n, template));
        }
        let hint = Some(t!(i18n, ids::DIALOG_NEW_PROJECT_FOOTER_HINT).into());
        actions.extend([
            FooterAction {
                kind: FooterKind::Cancel,
                label: t!(i18n, ids::DIALOG_NEW_PROJECT_CANCEL).into(),
                on_press: cancel,
                icon: None,
            },
            FooterAction {
                kind: FooterKind::Primary,
                label: t!(i18n, create).into(),
                on_press: state
                    .can_create()
                    .then(|| ds(DocumentSetupMsg::SubmitRequested)),
                icon: None,
            },
        ]);
        let footer = crate::kit::dialog_footer(tokens, actions, hint);
        let (w, h) =
            super::super::widgets::fit_modal_size(self.ui_state.window_size, dialog_size(state));
        container(
            column![header, body, footer]
                .width(Length::Fixed(w))
                .height(Length::Fixed(h)),
        )
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
        .style(crate::styles::modal_card(tokens))
        .clip(true)
        .boxed()
    }

    /// The profile cards (or the project's summary row) and the fields of
    /// New PCB and New Schematic, with New PCB's preview.
    fn setup_body<'a>(&'a self, state: &'a DocumentSetupState) -> Element<'a, Message> {
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = self.ui_state.i18n.as_ref();
        let users = &self.document_state.setup_profiles;
        let draft = &state.draft;
        // A sheet takes only the user's profiles: the built-ins differ in
        // board rules alone. A project with a saved setup folds the cards
        // behind its summary row (#2538), and the Fab tier field leaves with
        // them (F06).
        let summary_shown = state.shows_project_summary();
        let (choices, fields) = match state.kind {
            SetupKind::Pcb => (
                if summary_shown {
                    cards::choices(draft, users, i18n, tokens)
                } else {
                    cards::profiles(draft, users, i18n, tokens)
                },
                customize::pcb_form(draft, !summary_shown, i18n, tokens),
            ),
            SetupKind::Sheet => (
                user_cards::section(draft, users, user_cards::Caption::Sheet, i18n, tokens),
                customize::schematic(draft, i18n, tokens),
            ),
        };
        let mut col = column![intro(state, i18n, tokens)].spacing(SP.xl);
        if let Some(project_setup) = state.project_setup.as_ref() {
            let open = state.other_profile_open;
            let mut block = column![
                summary::row_view(project_setup, state.kind, open, users, i18n, tokens).map(ds)
            ]
            .spacing(SP.m + SP.xs);
            if open {
                block = block.push(choices.map(edit).boxed());
            }
            col = col.push(block.boxed());
        } else {
            col = col.push(choices.map(edit).boxed());
        }
        col = col.push(fields.map(edit).boxed());
        let left =
            scrollable(container(col).padding([SP.xl + SP.s, SP.xl + SP.m])).width(Length::Fill);
        match state.kind {
            SetupKind::Pcb => super::with_larger_preview(
                row![
                    left,
                    preview::pane(draft, ids::SETUP_PCB_PREVIEW_NOTE, None, i18n, tokens).map(edit)
                ]
                .height(Length::Fill)
                .boxed(),
                board_rules::expanded_layer(
                    draft,
                    &self.document_view.panel_ctx.canvas_colors,
                    i18n,
                    tokens,
                )
                .map(|layer| iced::Widget::boxed(layer.map(edit))),
            ),
            SetupKind::Sheet => container(left).height(Length::Fill).boxed(),
        }
    }
}

/// New Schematic from template (mockup row 216): the intro and the sheet
/// template cards, beside the picked card's preview.
fn template_body<'a>(
    state: &DocumentSetupState,
    picker: &TemplatePicker,
    i18n: &I18n,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, Message> {
    let col = column![
        intro(state, i18n, tokens),
        templates::picker(picker, i18n, tokens).map(template),
    ]
    .spacing(SP.xl);
    let left = scrollable(container(col).padding([SP.xl + SP.s, SP.xl + SP.m])).width(Length::Fill);
    row![left, templates::preview(picker, i18n, tokens).map(template)]
        .height(Length::Fill)
        .boxed()
}

fn template(msg: TemplatePickerMsg) -> Message {
    ds(DocumentSetupMsg::Template(msg))
}
