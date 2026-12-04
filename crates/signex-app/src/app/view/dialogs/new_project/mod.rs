//! The New Project setup dialog (#2232): name and place, profile cards, the
//! folded-away Customize section and the stack-up
//! preview. Draft and rules: `app/new_project/`.

use iced::widget::{Space, column, container, row, scrollable};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_widgets::{CheckboxLabel as _, Label, checkbox, text, text_input};

use super::sizes;
use crate::app::new_project::{
    Blocker, NameProblem, NewProjectMsg, NewProjectState, StartFrom, TargetProblem,
};
use crate::app::{Message, Signex};
// The panes pad their own sides, so their scroller keeps only the bar's
// room, not a dock panel's side insets (#3529).
use crate::kit::pane_scroll::{PANE_SCROLL_ROOM, pane_scroll_room};
use crate::kit::{FooterAction, FooterKind};
use crate::styles::{Spacing, TypeScale, ti, tokens};

mod board_rules;
mod card_parts;
pub(crate) mod cards;
pub(crate) mod customize;
mod document_setup;
pub(crate) mod preview;
mod steps;
#[cfg(test)]
mod steps_tests;
// Its value line also names the setup in Add PCB's toast (#3475).
pub(crate) mod summary;
mod templates;
#[cfg(test)]
mod templates_tests;
#[cfg(test)]
mod tests;
pub(crate) mod user_cards;

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// Width of the preview column: the board rules drawing, the pane's
/// padding either side and the scrollbar's room, so the drawing and its
/// expand button are not cut, nor drawn under the scrollbar (#3473).
const PREVIEW_W: f32 = crate::app::new_project::preview::VIEW_W + 2.0 * SP.xl + PANE_SCROLL_ROOM;

fn np(msg: NewProjectMsg) -> Message {
    Message::from(msg)
}

fn template_msg(msg: crate::app::design_reuse::TemplatePickerMsg) -> Message {
    np(NewProjectMsg::Template(msg))
}

/// A catalog message as the string the dialog button takes.
fn s(i18n: &I18n, id: signex_i18n::MessageId) -> String {
    t!(i18n, id).into_string()
}

fn label<'a>(
    i18n: &I18n,
    id: signex_i18n::MessageId,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, Message> {
    text(t!(i18n, id))
        .size(TS.body)
        .color(ti(tokens.text_secondary))
        .boxed()
}

impl Signex {
    pub(in crate::app) fn view_new_project_dialog(&self) -> Element<'_, Message> {
        self.wrap_centred_dialog(self.view_new_project_card(false), sizes::NEW_PROJECT)
    }

    /// The dialog in its own OS window: the window's title bar replaces the
    /// header, and the card fills the window.
    pub(in crate::app::view) fn view_new_project_window(&self) -> Element<'_, Message> {
        self.view_new_project_card(true)
    }

    /// The body always `Fill`s between the header and the footer, so only it
    /// scrolls. `windowed`: header slot empty and the card fills the window;
    /// otherwise a fixed-size card in the main window.
    fn view_new_project_card(&self, windowed: bool) -> Element<'_, Message> {
        let Some(state) = self.ui_state.new_project.as_ref() else {
            return container(Space::new()).boxed();
        };
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = self.ui_state.i18n.as_ref();
        let creating = state.creating.is_some();
        let cancel = (!creating).then(|| np(NewProjectMsg::CancelRequested));
        let header = if windowed {
            super::widgets::os_title_bar_slot()
        } else {
            super::header::graphite_header_closing(
                s(i18n, ids::DIALOG_NEW_PROJECT_TITLE),
                None,
                None,
                cancel.clone(),
                super::header::DIALOG_HEADER_H,
                tokens,
            )
        };
        // An extension's step page (#3073), else the dialog's own page.
        let body = match self.new_project_step_body(state) {
            Some(step) => step,
            None => self.new_project_own_page(state),
        };
        let hint = self
            .new_project_step_hint(state)
            .unwrap_or_else(|| t!(i18n, ids::DIALOG_NEW_PROJECT_FOOTER_HINT));
        // Next stands where Create does while a step follows.
        let primary = if creating {
            ids::DIALOG_NEW_PROJECT_CREATING
        } else if self.new_project_has_next_page() {
            ids::DIALOG_NEW_PROJECT_NEXT
        } else {
            ids::DIALOG_NEW_PROJECT_CREATE
        };
        let mut buttons = vec![FooterAction {
            kind: FooterKind::Cancel,
            label: t!(i18n, ids::DIALOG_NEW_PROJECT_CANCEL).into(),
            on_press: cancel,
            icon: None,
        }];
        buttons.extend(self.new_project_step_buttons(state, i18n));
        buttons.push(FooterAction {
            kind: FooterKind::Primary,
            label: t!(i18n, primary).into(),
            on_press: state
                .can_create()
                .then(|| np(NewProjectMsg::SubmitRequested)),
            icon: None,
        });
        // Template mode's footer starts with Save current as template…
        // (mockup row 216).
        if state.start_from == StartFrom::Template && !creating {
            let owner = crate::app::design_reuse::PickerOwner::NewProject;
            buttons.insert(
                0,
                templates::save_current_action(self.can_save_template(owner), i18n, |msg| {
                    np(NewProjectMsg::Template(msg))
                }),
            );
        }
        let footer = crate::kit::dialog_footer(tokens, buttons, Some(hint.into()));
        let (width, height) = if windowed {
            (Length::Fill, Length::Fill)
        } else {
            // The fallback card has the height the wrapper centres on, so the
            // body scrolls inside it and the footer stays on the card.
            let (w, h) =
                super::widgets::fit_modal_size(self.ui_state.window_size, sizes::NEW_PROJECT);
            (Length::Fixed(w), Length::Fixed(h))
        };
        container(column![header, body, footer].width(width).height(height))
            .width(width)
            .height(height)
            .style(crate::styles::modal_card(tokens))
            .clip(true)
            .boxed()
    }

    /// The dialog's own page: the fields, Start from, then the profile cards
    /// and Customize or the template cards, beside their preview, with the
    /// larger preview over them while open.
    fn new_project_own_page<'a>(&'a self, state: &'a NewProjectState) -> Element<'a, Message> {
        let tokens = &self.document_view.panel_ctx.tokens;
        let i18n = self.ui_state.i18n.as_ref();
        // Start from: Profile keeps the profile cards and Customize; Template
        // shows the template cards and their preview (mockup row 216).
        let from_template = state.start_from == StartFrom::Template;
        let mut form = column![
            fields(state, i18n, tokens),
            templates::start_from(state.start_from, i18n, tokens).map(np),
        ]
        .spacing(SP.xl + SP.s);
        if from_template {
            form = form.push(
                templates::picker(&state.templates, i18n, tokens)
                    .map(template_msg)
                    .boxed(),
            );
        } else {
            form = form
                .push(
                    cards::profiles(state, &self.document_state.setup_profiles, i18n, tokens)
                        .map(np)
                        .boxed(),
                )
                .push(customize::section(state, i18n, tokens).map(np).boxed());
        }
        let left =
            scrollable(container(form).padding([SP.xl + SP.s, SP.xl + SP.m])).width(Length::Fill);
        let canvas_colors = &self.document_view.panel_ctx.canvas_colors;
        let pane: Element<'_, Message> = if from_template {
            templates::preview(&state.templates, i18n, tokens)
                .map(template_msg)
                .boxed()
        } else {
            preview::pane(
                state,
                ids::DIALOG_NEW_PROJECT_PREVIEW_NOTE,
                Some(canvas_colors),
                i18n,
                tokens,
            )
            .map(np)
            .boxed()
        };
        let columns: Element<'_, Message> = row![left, pane].height(Length::Fill).boxed();
        with_larger_preview(
            columns,
            board_rules::expanded_layer(state, canvas_colors, i18n, tokens)
                .map(|e| iced::Widget::boxed(e.map(np))),
        )
    }
}

/// The dialog's body with its larger preview over it, while one is open.
fn with_larger_preview<'a>(
    body: Element<'a, Message>,
    layer: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    match layer {
        Some(layer) => iced::widget::stack![body, layer]
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed(),
        None => body,
    }
}

/// Project name, location with Browse, the folder checkbox and the reason
/// Create is off.
fn fields<'a>(
    state: &'a NewProjectState,
    i18n: &I18n,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, Message> {
    let name = text_input(
        t!(i18n, ids::DIALOG_NEW_PROJECT_NAME_PLACEHOLDER),
        &state.name,
    )
    .id(crate::app::new_project::NAME_INPUT_ID.clone())
    .style(crate::panels::form_look::text_input_style)
    .on_input(|v| np(NewProjectMsg::NameEdited(v)))
    .on_submit(np(NewProjectMsg::SubmitRequested))
    .size(TS.label)
    .padding(SP.m)
    .width(Length::Fill);
    let location = text_input(
        t!(i18n, ids::DIALOG_NEW_PROJECT_LOCATION_PLACEHOLDER),
        &state.location,
    )
    .style(crate::panels::form_look::text_input_style)
    .on_input(|v| np(NewProjectMsg::LocationEdited(v)))
    .on_submit(np(NewProjectMsg::SubmitRequested))
    .size(TS.label)
    .padding(SP.m)
    .width(Length::Fill);
    let browse =
        signex_widgets::button(text(t!(i18n, ids::DIALOG_NEW_PROJECT_BROWSE)).size(TS.label))
            .padding([SP.m, SP.l])
            .on_press(np(NewProjectMsg::BrowseRequested))
            .style(crate::styles::outline_button(tokens));
    let make_folder = checkbox(state.make_folder)
        .style(crate::panels::form_look::checkbox_style)
        .size(TS.title)
        .labelled(make_folder_label(state, i18n))
        .text_size(TS.label)
        .on_toggle(|on| np(NewProjectMsg::MakeFolderToggled(on)));
    // Two equal columns, so the path sits under Location and a long name
    // in the checkbox label cannot squeeze it away.
    let path: Element<'a, Message> = match project_path_line(state, i18n) {
        Some(line) => text(line)
            .size(TS.body)
            .color(tokens::muted_text(tokens))
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .width(Length::FillPortion(1))
            .boxed(),
        None => Space::new().width(Length::FillPortion(1)).boxed(),
    };
    let folder_row = row![container(make_folder).width(Length::FillPortion(1)), path]
        .spacing(SP.l + SP.s)
        .align_y(Alignment::Center);
    let mut col = column![
        row![
            column![
                label(i18n, ids::DIALOG_NEW_PROJECT_NAME_LABEL, tokens),
                name
            ]
            .spacing(SP.m)
            .width(Length::FillPortion(1)),
            column![
                label(i18n, ids::DIALOG_NEW_PROJECT_LOCATION_LABEL, tokens),
                row![location, browse].spacing(SP.m)
            ]
            .spacing(SP.m)
            .width(Length::FillPortion(1)),
        ]
        .spacing(SP.l + SP.s),
        folder_row,
    ]
    .spacing(SP.m);
    if let Some(why) = &state.create_error {
        col = col.push(
            text(t!(
                i18n,
                ids::DIALOG_NEW_PROJECT_ERR_CREATE_FAILED,
                "why" => why.as_str()
            ))
            .size(TS.body)
            .color(tokens::danger(tokens))
            .boxed(),
        );
    }
    if let Some(reason) = blocker_text(state, i18n) {
        col = col.push(
            text(reason)
                .size(TS.body)
                .color(tokens::danger(tokens))
                .boxed(),
        );
    }
    col.boxed()
}

/// The folder checkbox's label: `Create "<name>" folder` with the name as
/// typed, or a neutral wording while the name is empty.
pub(crate) fn make_folder_label(state: &NewProjectState, i18n: &I18n) -> Localized {
    match state.folder_label_name() {
        "" => t!(i18n, ids::DIALOG_NEW_PROJECT_MAKE_FOLDER_UNNAMED),
        name => t!(i18n, ids::DIALOG_NEW_PROJECT_MAKE_FOLDER, "name" => name),
    }
}

/// The line beside the folder checkbox: the `.snxprj` Create would write, or
/// the request for a name. `None` when the reason line already says what is
/// wrong (an invalid name, an empty location).
fn project_path_line(state: &NewProjectState, i18n: &I18n) -> Option<Label<'static>> {
    if state.name_problem() == Some(NameProblem::Empty) {
        return Some(t!(i18n, ids::DIALOG_NEW_PROJECT_ERR_NAME_EMPTY).into());
    }
    let path = state.project_file()?;
    Some(UserText::new(path.display().to_string()).into())
}

/// The inline reason Create is off. An empty name is asked for on the path
/// line instead, so it is not said twice.
fn blocker_text(state: &NewProjectState, i18n: &I18n) -> Option<Label<'static>> {
    blocker_line(state.blocked_by()?, i18n)
}

/// The inline line for `blocker`; `None` for an empty name. Shared with
/// Save Project As (#2908), which checks its target the same way.
pub(in crate::app::view) fn blocker_line(blocker: Blocker, i18n: &I18n) -> Option<Label<'static>> {
    Some(match blocker {
        Blocker::Name(NameProblem::Empty) => return None,
        Blocker::Name(NameProblem::Invalid) => {
            t!(i18n, ids::DIALOG_NEW_PROJECT_ERR_NAME_INVALID).into()
        }
        Blocker::Target(TargetProblem::LocationEmpty) => {
            t!(i18n, ids::DIALOG_NEW_PROJECT_ERR_LOCATION_EMPTY).into()
        }
        Blocker::Target(TargetProblem::LocationMissing) => {
            t!(i18n, ids::DIALOG_NEW_PROJECT_ERR_LOCATION_MISSING).into()
        }
        Blocker::Target(TargetProblem::Exists(path)) => t!(
            i18n,
            ids::DIALOG_NEW_PROJECT_ERR_EXISTS,
            "path" => path.display().to_string()
        )
        .into(),
        Blocker::Target(TargetProblem::FolderNotEmpty(path)) => t!(
            i18n,
            ids::DIALOG_NEW_PROJECT_ERR_FOLDER_NOT_EMPTY,
            "path" => path.display().to_string()
        )
        .into(),
        Blocker::Target(TargetProblem::Other(why)) => UserText::new(why).into(),
    })
}

/// A field label and its control on one line, the control right-aligned.
fn labelled_row<'a, M: 'a>(
    caption: Localized,
    control: Element<'a, M>,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, M> {
    row![
        text(caption).size(TS.label).color(ti(tokens.text)),
        Space::new().width(Length::Fill),
        control
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center)
    .boxed()
}
