//! The "Create Sheet" dialog (#1275): where to write the file of a sheet
//! symbol whose file does not exist yet. A confirm-class dialog: it opens in
//! its own window and locks the main window (docs/DETACHED_MODALS.md).
//!
//! Two states: a new file (Create is the Enter action), and a typed name
//! that already exists ("Use existing file" is offered beside a disabled
//! Create, and Enter does nothing, so picking another name stays the safe
//! default). Design: docs/HIERARCHY.md, "Creating the child sheet".

use iced::widget::{Space, column, container, row};
use iced::{Element, Length, Widget};
use signex_i18n::RenderTranslatable;
use signex_i18n::{Localized, UserText, ids, t};
use signex_widgets::{text, text_input};

use super::*;
use crate::app::contracts::CreateChildSheetConfirmState;
use crate::kit::{FooterAction, FooterKind};
use crate::styles::{
    CalloutTone, DialogButtonKind, dialog_body, dialog_button, dialog_callout, dialog_caption,
    dialog_field_label,
};

fn msg(m: ProjectMsg) -> Message {
    Message::Project(m)
}

impl Signex {
    /// The Esc and Enter of the open dialog, while it paints in the main
    /// window: Esc is Later; Enter is Create for a new file and nothing when
    /// the typed name exists, so picking another name stays the safe default.
    pub(crate) fn create_child_sheet_keys(&self) -> Option<crate::kit::modal::ModalKeys<Message>> {
        create_child_sheet_keys(self)
    }

    pub(in crate::app::view) fn view_create_child_sheet_confirm(&self) -> Element<'_, Message> {
        view_create_child_sheet_confirm(self)
    }

    /// The dialog body: the card in the main window, or the content of its
    /// own window (no title bar; the native one has the title).
    pub(in crate::app::view) fn view_create_child_sheet_body(&self) -> Element<'_, Message> {
        view_create_child_sheet_body(self)
    }

    /// The dialog's spec (title, size, drag, footer) and its body; `None`
    /// while it is closed.
    fn create_child_sheet_parts(
        &self,
    ) -> Option<(
        crate::kit::modal::ModalSpec<'_, Message>,
        Element<'_, Message>,
    )> {
        create_child_sheet_parts(self)
    }

    /// The "File" label with the folder the path is relative to on the
    /// right (the full folder in its tooltip), over the path field and
    /// Browse.... The field submits Create only while the typed name is new.
    fn create_child_sheet_file_row<'a>(
        &'a self,
        confirm: &'a CreateChildSheetConfirmState,
    ) -> Element<'a, Message> {
        create_child_sheet_file_row(self, confirm)
    }
}

fn create_child_sheet_keys(app: &Signex) -> Option<crate::kit::modal::ModalKeys<Message>> {
    let confirm = app.ui_state.create_child_sheet_confirm.as_ref()?;
    let modal = crate::app::state::ModalId::CreateChildSheet;
    let later = msg(ProjectMsg::CreateChildSheetAnswered { create: false });
    let mut keys = app.kit_dialog_keys("create-child-sheet", modal, later)?;
    keys.enter =
        (!confirm.exists).then(|| msg(ProjectMsg::CreateChildSheetAnswered { create: true }));
    Some(keys)
}

fn view_create_child_sheet_confirm(app: &Signex) -> Element<'_, Message> {
    let Some((spec, body)) = app.create_child_sheet_parts() else {
        return container(Space::new()).boxed();
    };
    crate::kit::modal::modal(&app.document_view.panel_ctx.tokens, spec, body, None)
}

fn view_create_child_sheet_body(app: &Signex) -> Element<'_, Message> {
    let Some((spec, body)) = app.create_child_sheet_parts() else {
        return container(Space::new()).boxed();
    };
    crate::kit::modal::modal_card(&app.document_view.panel_ctx.tokens, spec, body, None)
}

fn create_child_sheet_parts(
    app: &Signex,
) -> Option<(
    crate::kit::modal::ModalSpec<'_, Message>,
    Element<'_, Message>,
)> {
    let confirm = app.ui_state.create_child_sheet_confirm.as_ref()?;
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let later = msg(ProjectMsg::CreateChildSheetAnswered { create: false });
    let modal = crate::app::state::ModalId::CreateChildSheet;

    let question = text(t!(
        i18n,
        ids::DIALOG_CREATE_CHILD_SHEET_QUESTION,
        "name" => confirm.name.as_str()
    ))
    .size(TS.body)
    .color(crate::styles::tokens::resolve(tokens).ink3)
    .boxed();
    let intro = crate::styles::dialog_intro_with(
        crate::styles::DialogIcon::NewSheet,
        t!(
            i18n,
            ids::DIALOG_CREATE_CHILD_SHEET_INTRO,
            "name" => confirm.name.as_str()
        )
        .into_string(),
        Some(question),
        tokens,
    );

    let mut body = column![intro, app.create_child_sheet_file_row(confirm)].spacing(SP.m);
    if let Some(error) = &confirm.error {
        body = body.push(callout(CalloutTone::Error, error.localized(i18n), tokens));
    }
    if let Some(warning) = &confirm.reuse_warning {
        body = body.push(callout(CalloutTone::Warn, warning.localized(i18n), tokens));
    }
    if confirm.error.is_none() && !confirm.exists {
        body = body.push(dialog_caption(
            t!(i18n, ids::DIALOG_CREATE_CHILD_SHEET_FILE_NOTE),
            tokens,
        ));
    }

    let hint = t!(i18n, ids::DIALOG_CREATE_CHILD_SHEET_LATER_HINT);
    let mut spec = app.kit_dialog_spec(
        "create-child-sheet",
        modal,
        t!(i18n, ids::DIALOG_CREATE_CHILD_SHEET_TITLE).into(),
        later.clone(),
        super::sizes::CREATE_CHILD_SHEET,
    );
    spec.actions = footer_buttons(confirm, later, i18n);
    // Three buttons and the hint do not share one line at the design
    // width (mockup row 27): the hint goes above the buttons.
    if confirm.exists {
        body = body.push(
            container(dialog_caption(hint, tokens))
                .padding(iced::Padding {
                    bottom: SP.m,
                    ..iced::Padding::ZERO
                })
                .boxed(),
        );
    } else {
        spec = spec.hint(hint.into());
    }
    Some((spec, dialog_body(body)))
}

fn create_child_sheet_file_row<'a>(
    app: &'a Signex,
    confirm: &'a CreateChildSheetConfirmState,
) -> Element<'a, Message> {
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let parent_dir = confirm.parent.parent().unwrap_or(std::path::Path::new(""));
    let full_folder = parent_dir.display().to_string();
    let fold = crate::app::state::project_case::fold_of(
        app.document_state.document_project(&confirm.parent),
    );
    let folder =
        match crate::app::handlers::canvas::relative_within(&confirm.project_dir, parent_dir, fold)
        {
            Some(rel) if rel.as_os_str().is_empty() => {
                t!(i18n, ids::DIALOG_CREATE_CHILD_SHEET_RELATIVE_TO_PROJECT)
            }
            Some(rel) => t!(
                i18n,
                ids::DIALOG_CREATE_CHILD_SHEET_RELATIVE_TO,
                "folder" => format!("{}/", rel.display())
            ),
            None => t!(
                i18n,
                ids::DIALOG_CREATE_CHILD_SHEET_RELATIVE_TO,
                "folder" => full_folder.clone()
            ),
        };
    let label_line = row![
        dialog_field_label(t!(i18n, ids::DIALOG_CREATE_CHILD_SHEET_FILE_LABEL), tokens),
        Space::new().width(Length::Fill),
        signex_widgets::tooltip(
            dialog_caption(folder, tokens),
            text(UserText::new(full_folder)).size(TS.caption),
            iced::widget::tooltip::Position::Bottom,
        ),
    ]
    .align_y(iced::Alignment::Center);

    let mut field = text_input(
        t!(i18n, ids::PLACEHOLDER_CHILD_SHEET_PATH),
        &confirm.path_text,
    )
    .style(crate::panels::form_look::text_input_style)
    .on_input(|t| msg(ProjectMsg::CreateChildSheetPathChanged(t)))
    .font(super::graphite::mono())
    .padding(crate::kit::view_faces::path_field_pad())
    .size(TS.label)
    .width(Length::Fill);
    // A name that exists: Enter does nothing and focus stays here, so
    // the user picks another name or chooses "Use existing file".
    if !confirm.exists {
        field = field.on_submit(msg(ProjectMsg::CreateChildSheetAnswered { create: true }));
    }
    column![
        label_line,
        row![
            field,
            dialog_button(
                t!(i18n, ids::DIALOG_CREATE_CHILD_SHEET_BROWSE),
                DialogButtonKind::Secondary,
                Some(msg(ProjectMsg::CreateChildSheetBrowse)),
                tokens,
            ),
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center),
    ]
    .boxed()
}

/// Later, then "Use existing file" when the typed name exists, then Create
/// (disabled while the typed name exists).
fn footer_buttons<'a>(
    confirm: &CreateChildSheetConfirmState,
    later: Message,
    i18n: &signex_i18n::I18n,
) -> Vec<FooterAction<'a, Message>> {
    let action = |kind, label: Localized, on_press| FooterAction {
        kind,
        label: label.into(),
        on_press,
        icon: None,
    };
    let mut buttons = vec![action(
        FooterKind::Cancel,
        t!(i18n, ids::DIALOG_CREATE_CHILD_SHEET_LATER),
        Some(later),
    )];
    if confirm.exists {
        buttons.push(action(
            FooterKind::Apply,
            t!(i18n, ids::DIALOG_CREATE_CHILD_SHEET_OPEN_EXISTING),
            Some(msg(ProjectMsg::CreateChildSheetOpenExisting)),
        ));
    }
    let create =
        (!confirm.exists).then(|| msg(ProjectMsg::CreateChildSheetAnswered { create: true }));
    buttons.push(action(
        FooterKind::Primary,
        t!(i18n, ids::DIALOG_BUTTON_CREATE),
        create,
    ));
    buttons
}

/// A callout under the field holding `message` in the tone's ink.
fn callout<'a>(
    tone: CalloutTone,
    message: Localized,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, Message> {
    dialog_callout(tone, text(message).size(TS.body).boxed(), tokens)
}

#[cfg(test)]
mod tests {
    use crate::app::Signex;
    use crate::app::state::ModalId;
    use crate::layout_probe::{LaidOutText, find, lay_out_texts, root_size};
    use iced::{Rectangle, Size};

    const ERROR: &str = "A file with that name already exists. Use it, or pick another name.";
    const HINT: &str = "Later keeps the symbol without a file";
    const BUTTONS: [&str; 3] = ["Later", "Use existing file", "Create"];

    /// The dialog in its typed-name-exists state, with its error.
    fn exists_app(detached: bool) -> (Signex, iced::window::Id) {
        let (mut app, _boot) = Signex::new();
        let main = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(main);
        app.ui_state.main_window_opened = detached;
        app.ui_state.first_run_tour_open = false;
        app.ui_state.create_child_sheet_confirm =
            Some(crate::app::contracts::CreateChildSheetConfirmState {
                symbol: uuid::Uuid::from_u128(1),
                name: "Power".to_string(),
                parent: "proj/top.snxsch".into(),
                project_dir: "proj".into(),
                path_text: "power.snxsch".to_string(),
                error: Some(signex_i18n::ids::DIALOG_CREATE_CHILD_SHEET_FILE_EXISTS.into()),
                exists: true,
                reuse_warning: None,
            });
        (app, main)
    }

    fn texts_of(texts: &[LaidOutText]) -> Vec<(&'static str, Rectangle)> {
        [ERROR, HINT]
            .into_iter()
            .chain(BUTTONS)
            .map(|label| (label, find(texts, label).bounds))
            .collect()
    }

    /// No two of the error, the hint and the button labels touch (with a
    /// small margin, so a label is not crowded against another), and each
    /// lies inside `dialog`.
    fn assert_apart_and_inside(texts: &[LaidOutText], dialog: Rectangle) {
        let placed = texts_of(texts);
        for (label, b) in &placed {
            assert!(
                b.x >= dialog.x
                    && b.y >= dialog.y
                    && b.x + b.width <= dialog.x + dialog.width
                    && b.y + b.height <= dialog.y + dialog.height,
                "{label:?} leaves the dialog {dialog:?}: {b:?}"
            );
        }
        for (i, (a, ab)) in placed.iter().enumerate() {
            for (b, bb) in &placed[i + 1..] {
                let grown = ab.expand(4.0);
                assert!(
                    grown.intersection(bb).is_none(),
                    "{a:?} {ab:?} crowds {b:?} {bb:?}"
                );
            }
        }
    }

    /// Mockup row 27: with a typed name that exists, the error sits under
    /// the field and the footer buttons have their own room, in the dialog's
    /// own window at the size it opens at.
    #[test]
    fn the_exists_error_the_hint_and_the_buttons_do_not_crowd_in_its_window() {
        let (mut app, _main) = exists_app(true);
        let _ = app.sync_detached_modals();
        let window = app
            .detached_window_of(ModalId::CreateChildSheet)
            .expect("Create Sheet has its own window");
        let size = app.dialog_window_size(
            ModalId::CreateChildSheet,
            app.dialog_window_is_borderless(window),
        );
        let texts = lay_out_texts(app.view(window), size);
        assert_apart_and_inside(&texts, Rectangle::with_size(size));
        let field = find(&texts, "Browse…").bounds;
        let error = find(&texts, ERROR).bounds;
        assert!(
            error.y >= field.y + field.height,
            "the error is under the field"
        );
    }

    /// The same at the card's design width in the main window.
    #[test]
    fn the_exists_error_the_hint_and_the_buttons_do_not_crowd_on_the_card() {
        let (app, _main) = exists_app(false);
        let roomy = Size::new(1200.0, 900.0);
        let card = Size::new(
            super::super::sizes::CREATE_CHILD_SHEET.0,
            root_size(app.view_create_child_sheet_body(), roomy).height,
        );
        let texts = lay_out_texts(app.view_create_child_sheet_body(), roomy);
        assert_apart_and_inside(&texts, Rectangle::with_size(card));
    }
}
