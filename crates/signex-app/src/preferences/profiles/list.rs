//! The left column of the Rule Profiles page (mockup row 148): the radio list
//! of profiles, New / Duplicate / Rename / Delete under it, and the name field
//! those actions open.

use iced::widget::{Column, Row, column, container, hover, row, svg};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget};
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::{Label, button, text, text_input};

use super::super::theme_cards::radio;
use super::super::{PrefMsg, SP, TS, danger_button_style, text_muted, text_warning};
use super::{ProfileNameAction, ProfilePageMsg, ProfilesMsg, page, pane};
use crate::app::rule_profile_ui::ProfileManager;
use crate::app::view::dialogs::section_heading;
use crate::rule_profiles::ProfileKind;
use crate::styles::{Radii, ti, tokens::resolve};

/// The lock and plus glyphs.
const GLYPH: f32 = TS.body;

/// Heading, framed list, actions, the open name field and the hint. The page
/// adds its problem and status lines under them.
pub(super) fn view<'a>(
    manager: &'a ProfileManager,
    default_profile: Option<&'a str>,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Column<Element<'a, PrefMsg>> {
    let mut rows: Column<Element<'a, PrefMsg>> = Column::new().width(Length::Fill).push(list_row(
        ListRow {
            title: t!(i18n, ids::PREFERENCES_PROFILES_AUTOMATIC_NAME).into(),
            version: None,
            note: Some(ids::PREFERENCES_PROFILES_AUTOMATIC_NOTE),
            is_locked: false,
            is_default: default_profile.is_none(),
            is_selected: false,
            choose: None,
            select: None,
        },
        tokens,
        i18n,
    ));
    for listed in &manager.listing.profiles {
        let name = listed.profile.name.as_str();
        let is_default = default_profile == Some(name);
        let note = match listed.kind {
            ProfileKind::Builtin => Some(ids::PREFERENCES_PROFILES_NOTE_BUILTIN),
            ProfileKind::UserDefault => Some(ids::PREFERENCES_PROFILES_NOTE_USER_DEFAULT),
            ProfileKind::User => is_default.then_some(ids::PREFERENCES_PROFILES_IS_DEFAULT),
        };
        rows = rows.push(list_row(
            ListRow {
                title: UserText::new(name.to_string()).into(),
                version: Some(UserText::new(format!("v{}", listed.profile.version))),
                note,
                is_locked: listed.kind == ProfileKind::Builtin,
                is_default,
                is_selected: manager.selected.as_deref() == Some(name),
                choose: Some(name.to_string()),
                select: Some(pane(ProfilesMsg::Selected(name.to_string()))),
            },
            tokens,
            i18n,
        ));
    }
    let edge = resolve(tokens).line_strong;
    let frame = container(rows)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            border: Border {
                width: 1.0,
                color: edge,
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let mut out = column![
        section_heading(i18n, ids::PREFERENCES_PROFILES_LIST_HEADING, tokens),
        frame,
        actions(manager, tokens, i18n),
    ]
    .spacing(SP.s)
    .width(Length::Fill);
    if let Some(action) = manager.name_prompt {
        out = out.push(name_prompt(manager, action, tokens, i18n));
    }
    if let Some(name) = &manager.confirm_delete {
        out = out.push(delete_confirm(name, tokens, i18n));
    }
    out.push(
        text(t!(i18n, ids::PREFERENCES_PROFILES_HINT))
            .size(TS.caption)
            .style(text_muted)
            .boxed(),
    )
}

/// One row of the list.
struct ListRow {
    title: Label<'static>,
    /// `v1.0`, shown after the name; the Automatic row has none.
    version: Option<UserText>,
    note: Option<MessageId>,
    is_locked: bool,
    is_default: bool,
    is_selected: bool,
    /// The profile the radio makes the default; `None` is automatic.
    choose: Option<String>,
    /// What a click on the row does; the Automatic row opens nothing.
    select: Option<PrefMsg>,
}

/// A radio for the default, the row's name and note, and "Use as default"
/// while the pointer is over a row that is not the default.
fn list_row<'a>(item: ListRow, tokens: &'a ThemeTokens, i18n: &I18n) -> Element<'a, PrefMsg> {
    let r = resolve(tokens);
    // The selected row is on the `selected` fill: its text takes its inks.
    let (title_ink, note_ink) = if item.is_selected {
        (r.selected_ink, r.selected_ink_muted)
    } else {
        (ti(tokens.text), r.ink3)
    };
    let choose = pane(ProfilesMsg::DefaultChosen(item.choose));
    let mark = button(radio(item.is_default, tokens))
        .padding(0)
        .on_press(choose.clone())
        .style(crate::styles::ghost_button(tokens));
    let weight = if item.is_selected {
        iced::font::Weight::Semibold
    } else {
        iced::font::Weight::Normal
    };
    // The name, then the version as a mono caption (the mockup's `.caption.mono`).
    let mut name_line: Row<Element<'a, PrefMsg>> =
        Row::new().spacing(SP.s).align_y(Alignment::Center).push(
            text(item.title)
                .size(TS.label)
                .font(signex_widgets::ui_font::at(weight))
                .color(title_ink)
                .boxed(),
        );
    if let Some(version) = item.version {
        name_line = name_line.push(
            text(version)
                .size(TS.caption)
                .font(crate::fonts::iced_font_for_family(
                    crate::fonts::CHROME_MONO_FONT,
                ))
                .color(note_ink)
                .boxed(),
        );
    }
    let mut label: Column<Element<'a, PrefMsg>> = Column::new().push(name_line.boxed());
    if let Some(note) = item.note {
        let ink = note_ink;
        let mut line: Row<Element<'a, PrefMsg>> =
            Row::new().spacing(SP.xs).align_y(Alignment::Center);
        if item.is_locked {
            line = line.push(
                svg(crate::icons::icon_chrome_lock(ThemeId::GraphiteDark))
                    .width(GLYPH)
                    .height(GLYPH)
                    .style(move |_: &Theme, _| svg::Style {
                        color: Some(ink),
                        ..Default::default()
                    })
                    .boxed(),
            );
        }
        let line = line.push(text(t!(i18n, note)).size(TS.caption).color(ink).boxed());
        label = label.push(line.boxed());
    }
    let open = button(label)
        .padding(0)
        .width(Length::Fill)
        .on_press_maybe(item.select)
        .style(crate::styles::ghost_button(tokens));
    let fill = item.is_selected.then_some(r.selected);
    let base = container(
        row![mark, open]
            .spacing(SP.m)
            .align_y(Alignment::Center)
            .padding([SP.xs, SP.m]),
    )
    .width(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        ..container::Style::default()
    });
    if item.is_default {
        return base.boxed();
    }
    let use_it = button(text(t!(i18n, ids::PREFERENCES_PROFILES_USE_AS_DEFAULT)).size(TS.caption))
        .padding([SP.xs, SP.s])
        .on_press(choose)
        .style(crate::styles::outline_button(tokens));
    hover(
        base,
        container(use_it)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([0.0, SP.m])
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Center),
    )
    .boxed()
}

/// New, Duplicate, Rename and Delete; each opens a field or a question.
fn actions<'a>(
    manager: &'a ProfileManager,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PrefMsg> {
    let kind = manager.selected_profile().map(|l| l.kind);
    let ink = ti(tokens.text);
    // `.btn.sm`: 22 px high, content width.
    let small = crate::kit::button::size(true);
    let action = |label: MessageId, enabled: bool, msg: PrefMsg| {
        button(text(t!(i18n, label)).size(TS.caption))
            .height(small.height)
            .padding(small.padding)
            .on_press_maybe(enabled.then_some(msg))
            .style(crate::kit::button::small(tokens))
    };
    let new = button(
        row![
            svg(crate::icons::icon_plus(ThemeId::GraphiteDark))
                .width(GLYPH)
                .height(GLYPH)
                .style(move |_: &Theme, _| svg::Style {
                    color: Some(ink),
                    ..Default::default()
                }),
            text(t!(i18n, ids::PREFERENCES_PROFILES_NEW)).size(TS.caption),
        ]
        .spacing(SP.xs)
        .align_y(Alignment::Center),
    )
    .height(small.height)
    .padding(small.padding)
    .on_press(page(ProfilePageMsg::NamePromptOpened(
        ProfileNameAction::New,
    )))
    .style(crate::kit::button::small(tokens));
    let can_delete = kind == Some(ProfileKind::User);
    let delete_ink = if can_delete {
        ti(tokens.error)
    } else {
        resolve(tokens).ink4
    };
    let delete = button(
        text(t!(i18n, ids::PREFERENCES_PROFILES_DELETE_ACTION))
            .size(TS.caption)
            .color(delete_ink),
    )
    .height(small.height)
    .padding(small.padding)
    .on_press_maybe(can_delete.then_some(pane(ProfilesMsg::DeleteRequested)))
    .style(crate::kit::button::small(tokens));
    let bar: Row<Element<'a, PrefMsg>> = Row::new()
        .spacing(SP.xs)
        .push(new.boxed())
        .push(
            action(
                ids::PREFERENCES_PROFILES_DUPLICATE,
                kind.is_some(),
                page(ProfilePageMsg::NamePromptOpened(
                    ProfileNameAction::Duplicate,
                )),
            )
            .boxed(),
        )
        .push(
            action(
                ids::PREFERENCES_PROFILES_RENAME,
                kind == Some(ProfileKind::User),
                page(ProfilePageMsg::NamePromptOpened(ProfileNameAction::Rename)),
            )
            .boxed(),
        )
        .push(delete.boxed());
    bar.wrap().vertical_spacing(SP.xs).boxed()
}

/// The name field of the open action, with its confirm and Cancel.
fn name_prompt<'a>(
    manager: &'a ProfileManager,
    action: ProfileNameAction,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PrefMsg> {
    let confirm = match action {
        ProfileNameAction::New => ids::PREFERENCES_PROFILES_NEW,
        ProfileNameAction::Duplicate => ids::PREFERENCES_PROFILES_DUPLICATE,
        ProfileNameAction::Rename => ids::PREFERENCES_PROFILES_RENAME,
    };
    let is_named = !manager.name_input.trim().is_empty();
    column![
        row![
            text(t!(i18n, ids::PREFERENCES_PROFILES_NAME))
                .size(TS.body)
                .style(text_muted),
            text_input(t!(i18n, ids::PLACEHOLDER_PROFILE_NAME), &manager.name_input)
                .size(TS.label)
                .on_input(|v| pane(ProfilesMsg::NameInputChanged(v)))
                .on_submit(page(ProfilePageMsg::NamePromptConfirmed)),
        ]
        .spacing(SP.s)
        .align_y(Alignment::Center),
        row![
            button(text(t!(i18n, confirm)).size(TS.body))
                .padding([SP.xs, SP.m])
                .on_press_maybe(is_named.then_some(page(ProfilePageMsg::NamePromptConfirmed)))
                .style(crate::styles::outline_button(tokens)),
            button(text(t!(i18n, ids::DIALOG_BUTTON_CANCEL)).size(TS.body))
                .padding([SP.xs, SP.m])
                .on_press(page(ProfilePageMsg::NamePromptCancelled))
                .style(crate::styles::outline_button(tokens)),
        ]
        .spacing(SP.xs),
    ]
    .spacing(SP.xs)
    .boxed()
}

/// The question before a delete.
fn delete_confirm<'a>(name: &'a str, tokens: &'a ThemeTokens, i18n: &I18n) -> Element<'a, PrefMsg> {
    column![
        text(t!(
            i18n,
            ids::PREFERENCES_PROFILES_DELETE_CONFIRM,
            "name" => name
        ))
        .size(TS.body)
        .style(text_warning),
        row![
            button(text(t!(i18n, ids::DIALOG_BUTTON_DELETE)).size(TS.body))
                .padding([SP.xs, SP.m])
                .on_press(pane(ProfilesMsg::DeleteConfirmed))
                .style(danger_button_style),
            button(text(t!(i18n, ids::PREFERENCES_PROFILES_KEEP)).size(TS.body))
                .padding([SP.xs, SP.m])
                .on_press(pane(ProfilesMsg::DeleteCancelled))
                .style(crate::styles::outline_button(tokens)),
        ]
        .spacing(SP.xs),
    ]
    .spacing(SP.xs)
    .boxed()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use iced::{Element, Size, Widget as _};
    use signex_types::project::ErcRules;

    use crate::app::{Message, PreferencesMsg, Signex};
    use crate::layout_probe::{LaidOutText, lay_out_texts, messages_on_click_at};
    use crate::preferences::{PrefMsg, ProfilesMsg};
    use crate::rule_profiles;

    const WINDOW: Size = Size::new(400.0, 900.0);
    const DEFAULT: &str = "Automotive";
    const OTHER: &str = "Prototype";

    fn send(app: &mut Signex, msg: ProfilesMsg) {
        let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
            PrefMsg::Profiles(msg),
        )));
    }

    /// Two custom profiles beside the shipped and the machine's rules.
    fn app_with_two_custom_profiles(lib: &std::path::Path) -> Signex {
        rule_profiles::write_user_default(lib, ErcRules::default()).unwrap();
        for name in [DEFAULT, OTHER] {
            rule_profiles::save_named_profile(lib, name, "1.0", ErcRules::default(), false)
                .unwrap();
        }
        let (mut app, _) = Signex::new();
        let listing = rule_profiles::list_library(Some(lib));
        send(&mut app, ProfilesMsg::Listed(Arc::new(listing)));
        app
    }

    /// The list column with `DEFAULT` as the default for new projects.
    fn list(app: &Signex) -> Element<'_, PrefMsg> {
        super::view(
            &app.ui_state.profile_manager,
            Some(DEFAULT),
            &app.document_view.panel_ctx.tokens,
            &app.ui_state.i18n,
        )
        .boxed()
    }

    fn texts(app: &Signex) -> Vec<LaidOutText> {
        lay_out_texts(list(app), WINDOW)
            .into_iter()
            .map(|t| LaidOutText {
                text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
                bounds: t.bounds,
            })
            .collect()
    }

    /// The top of the row title that starts with `name`.
    fn title_top(texts: &[LaidOutText], name: &str) -> f32 {
        crate::layout_probe::find(texts, name).bounds.y
    }

    /// Mockup row 148: the custom profile that is the default carries
    /// "Default for new projects" on a second line, and every other row
    /// offers Use as default.
    #[test]
    fn the_default_custom_row_notes_it_and_the_others_offer_use_as_default() {
        let lib = tempfile::tempdir().unwrap();
        let app = app_with_two_custom_profiles(lib.path());
        let texts = texts(&app);
        let (top, next) = (title_top(&texts, DEFAULT), title_top(&texts, OTHER));

        let note = crate::layout_probe::find(&texts, "Default for new projects").bounds;
        assert!(
            note.y > top && note.y < next,
            "{note:?} not under {DEFAULT}"
        );
        let offers: Vec<f32> = texts
            .iter()
            .filter(|t| t.text == "Use as default")
            .map(|t| t.bounds.center_y())
            .collect();
        let rows = app.ui_state.profile_manager.listing.profiles.len() + 1;
        assert_eq!(offers.len(), rows - 1, "{texts:#?}");
        assert!(
            !offers.iter().any(|&y| y > top && y < next),
            "the default row offers Use as default"
        );
    }

    /// Mockup row 148: Use as default on a row makes its profile the default.
    #[test]
    fn use_as_default_chooses_that_rows_profile() {
        let lib = tempfile::tempdir().unwrap();
        let app = app_with_two_custom_profiles(lib.path());
        let texts = texts(&app);
        let top = title_top(&texts, OTHER);
        let offer = texts
            .iter()
            .find(|t| t.text == "Use as default" && t.bounds.center_y() > top)
            .expect("the other row offers Use as default")
            .bounds
            .center();

        let sent = messages_on_click_at(list(&app), WINDOW, None, offer);

        assert!(
            matches!(
                sent.as_slice(),
                [PrefMsg::Profiles(ProfilesMsg::DefaultChosen(Some(name)))] if name == OTHER
            ),
            "{sent:?}"
        );
    }

    /// Mockup row 148: the delete action reads Delete… because it asks
    /// first, and asks for the selected custom profile.
    #[test]
    fn delete_reads_with_an_ellipsis_and_asks_first() {
        let lib = tempfile::tempdir().unwrap();
        let mut app = app_with_two_custom_profiles(lib.path());
        send(&mut app, ProfilesMsg::Selected(OTHER.into()));
        let texts = texts(&app);
        assert!(texts.iter().any(|t| t.text == "Delete…"), "{texts:#?}");
        assert!(!texts.iter().any(|t| t.text == "Delete"), "{texts:#?}");

        let at = crate::layout_probe::find(&texts, "Delete…").bounds.center();
        let sent = messages_on_click_at(list(&app), WINDOW, None, at);

        assert!(
            matches!(
                sent.as_slice(),
                [PrefMsg::Profiles(ProfilesMsg::DeleteRequested)]
            ),
            "{sent:?}"
        );
    }
}
