//! The Fonts section view (mockup row 205): Add font file... in the header,
//! the summary, then one row per family with its file count, styles,
//! embedding permission and license box, and Remove on row hover. Pure: the
//! project and the section's state in, widgets out.

use iced::widget::row;
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, RenderTranslatable, UserText, ids, t};
use signex_types::project::{FontEmbedding, ProjectFontFamily};
use signex_types::schematic::FontUses;
use signex_types::theme::ThemeTokens;
use signex_widgets::{text, text_input};

use signex_types::font::BUNDLED_DEFAULT_FAMILY;

use super::super::look::{
    ButtonKind, Glyph, err_box, icon_button, info_line, pill, text_button, warn_line,
};
use super::super::table::{
    SP, TS, TableRow, grid_table, note, problem, section_with_action, word_cell,
};
use super::FontsTabState;
use super::board_uses::BoardStrings;
use super::load;
use super::{ProjectFontsMsg, draft_key, embedding_word, message};
use crate::app::Message;
use crate::app::state::{LoadedProject, ProjectId};
use crate::styles::PillTone;
use crate::styles::{ti, tokens::resolve};

/// Width of the Embedding column (130 px).
const EMBEDDING_W: f32 = TS.body * 10.8;
/// Width of the Remove column (40 px).
const ACTIONS_W: f32 = TS.body * 3.4;

pub(in crate::app::project_tab) fn view<'a>(
    project: &LoadedProject,
    state: Option<&FontsTabState>,
    board: BoardStrings<'_>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let project_id = project.id;
    let adding = state.is_some_and(|state| state.adding);
    let read_only = project.data.unknown.newer_minor_source.is_some();
    let fonts = project.data.project_fonts();
    let can_add = !adding && !read_only && fonts.is_ok();
    let words = if adding {
        t!(i18n, ids::PROJECT_FONTS_ADDING)
    } else {
        t!(i18n, ids::PROJECT_FONTS_ADD)
    };
    let add = text_button(
        Some(Glyph::Plus),
        words,
        can_add.then(|| message(project_id, ProjectFontsMsg::AddRequested)),
        ButtonKind::Outline,
        tokens,
    );
    let mut body: Vec<Element<'a, Message>> = Vec::new();
    match fonts {
        Err(_) => body.push(err_box(
            text(t!(i18n, ids::PROJECT_FONTS_LIST_UNREADABLE))
                .size(TS.body)
                .boxed(),
            tokens,
        )),
        Ok(fonts) if fonts.is_empty() => body.push(info_line(
            text(t!(i18n, ids::PROJECT_FONTS_EMPTY))
                .size(TS.body)
                .boxed(),
            tokens,
        )),
        Ok(fonts) => {
            let files: usize = fonts.iter().map(|family| family.files.len()).sum();
            body.push(note(
                t!(
                    i18n,
                    ids::PROJECT_FONTS_SUMMARY,
                    "families" => fonts.len(),
                    "files" => files
                ),
                tokens,
            ));
            let defaults = Defaults {
                schematic: project.data.schematic_defaults.placed_font_family(),
                board: project.data.board_text_font(),
            };
            body.push(font_table(
                project_id, &fonts, state, board, &defaults, i18n, tokens,
            ));
            if let Some(board) = &defaults.board {
                body.push(note(
                    t!(
                        i18n,
                        ids::PROJECT_FONTS_BOARD_DEFAULT_NOTE,
                        "family" => board.clone()
                    ),
                    tokens,
                ));
            }
            let missing = state.map_or(&[][..], |state| &state.missing_files[..]);
            if fonts
                .iter()
                .any(|family| load::family_file_missing(family, missing))
            {
                body.push(warn_line(
                    Glyph::Warn,
                    text(t!(
                        i18n,
                        ids::PROJECT_FONTS_MISSING_NOTE,
                        "standin" => BUNDLED_DEFAULT_FAMILY.to_string()
                    ))
                    .size(TS.body)
                    .boxed(),
                    None,
                    tokens,
                ));
            }
            if fonts.iter().any(|family| family.license.is_none()) {
                body.push(warn_line(
                    Glyph::Warn,
                    text(t!(i18n, ids::PROJECT_FONTS_LICENSE_MISSING))
                        .size(TS.body)
                        .boxed(),
                    None,
                    tokens,
                ));
            }
        }
    }
    if let Some(refused) = state.and_then(|state| state.problem.as_ref()) {
        body.push(problem(refused.localized(i18n), tokens));
    }
    section_with_action(
        ids::PROJECT_FONTS_TITLE,
        ids::PROJECT_FONTS_HELP,
        add,
        body,
        i18n,
        tokens,
    )
}

/// The families new text is placed in: the Schematic defaults font and the
/// board text font (#3379).
struct Defaults {
    schematic: Option<String>,
    board: Option<String>,
}

fn font_table<'a>(
    project_id: ProjectId,
    fonts: &[ProjectFontFamily],
    state: Option<&FontsTabState>,
    board: BoardStrings<'_>,
    defaults: &Defaults,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let missing = state.map_or(&[][..], |state| &state.missing_files[..]);
    let columns = [
        (Some(ids::PROJECT_FONTS_COL_FAMILY), Length::FillPortion(3)),
        (Some(ids::PROJECT_FONTS_COL_STYLES), Length::FillPortion(3)),
        (
            Some(ids::PROJECT_FONTS_COL_EMBEDDING),
            Length::Fixed(EMBEDDING_W),
        ),
        (Some(ids::PROJECT_FONTS_COL_LICENSE), Length::FillPortion(3)),
        (Some(ids::PROJECT_FONTS_COL_USED_BY), Length::FillPortion(3)),
    ];
    let uses = state
        .and_then(|state| state.uses.as_ref())
        .map(|(_, uses)| &**uses);
    let lines = fonts
        .iter()
        .map(|family| {
            let marks = FamilyMarks {
                is_default: is_default_family(family, defaults.schematic.as_deref()),
                is_board_default: is_default_family(family, defaults.board.as_deref()),
                file_missing: load::family_file_missing(family, missing),
            };
            let remove = icon_button(
                Glyph::Trash,
                t!(i18n, ids::PROJECT_FONTS_REMOVE),
                Some(message(
                    project_id,
                    ProjectFontsMsg::Removed {
                        family: family.family.clone(),
                    },
                )),
                tokens,
            );
            TableRow {
                cells: vec![
                    family_cell(project_id, family, marks, i18n, tokens),
                    styles_cell(family, i18n, tokens),
                    word_cell(t!(i18n, embedding_word(strictest(family))), tokens),
                    license_cell(project_id, family, state, i18n),
                    used_by_cell(family, marks, uses, board, i18n, tokens),
                ],
                actions: Some(remove),
                is_error: false,
                grip: None,
            }
        })
        .collect();
    grid_table(
        &columns,
        Some(Length::Fixed(ACTIONS_W)),
        lines,
        i18n,
        tokens,
    )
}

/// What a family row says besides its name (#3358).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FamilyMarks {
    /// It is the Schematic defaults font.
    is_default: bool,
    /// It is the board text font (#3379).
    is_board_default: bool,
    /// A file the list names for it is not in the folder.
    file_missing: bool,
}

/// Whether `family` is the default named `default_family`, without case.
fn is_default_family(family: &ProjectFontFamily, default_family: Option<&str>) -> bool {
    default_family.is_some_and(|default| default.trim().eq_ignore_ascii_case(family.family.trim()))
}

/// The family name, then how many files hold it, muted; under it the
/// Schematic default badge or the button that sets it, and "missing" when a
/// file is gone.
fn family_cell<'a>(
    project_id: ProjectId,
    family: &ProjectFontFamily,
    marks: FamilyMarks,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let name = row![
        text(UserText::new(family.family.clone()))
            .size(TS.body)
            .color(ti(tokens.text))
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
        text(t!(i18n, ids::PROJECT_FONTS_FILES, "count" => family.files.len()))
            .size(TS.caption)
            .color(resolve(tokens).ink3)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    let mut tags = row![].spacing(SP.s).align_y(Alignment::Center);
    if marks.is_default {
        tags = tags.push(pill(
            t!(i18n, ids::PROJECT_FONTS_SCHEMATIC_DEFAULT),
            PillTone::Info,
            None,
            tokens,
        ));
    } else {
        tags = tags.push(text_button(
            None,
            t!(i18n, ids::PROJECT_FONTS_USE_FOR_NEW_TEXT),
            Some(message(
                project_id,
                ProjectFontsMsg::SetSchematicDefault {
                    family: family.family.clone(),
                },
            )),
            ButtonKind::Small,
            tokens,
        ));
    }
    tags = tags.push(board_default_tag(project_id, family, marks, i18n, tokens));
    if marks.file_missing {
        tags = tags.push(pill(
            t!(i18n, ids::PROJECT_FONTS_FILE_MISSING),
            PillTone::Warn,
            Some(Glyph::Warn),
            tokens,
        ));
    }
    iced::widget::column![name, tags].spacing(SP.xs).boxed()
}

/// The Board default badge and the button that clears it, or the button that
/// makes the family the board text font (#3379).
fn board_default_tag<'a>(
    project_id: ProjectId,
    family: &ProjectFontFamily,
    marks: FamilyMarks,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let set = |family: Option<String>| {
        Some(message(
            project_id,
            ProjectFontsMsg::SetBoardDefault { family },
        ))
    };
    if !marks.is_board_default {
        return text_button(
            None,
            t!(i18n, ids::PROJECT_FONTS_USE_FOR_BOARD_TEXT),
            set(Some(family.family.clone())),
            ButtonKind::Small,
            tokens,
        );
    }
    row![
        pill(
            t!(i18n, ids::PROJECT_FONTS_BOARD_DEFAULT),
            PillTone::Info,
            None,
            tokens,
        ),
        text_button(
            None,
            t!(i18n, ids::PROJECT_FONTS_CLEAR_BOARD_DEFAULT),
            set(None),
            ButtonKind::Small,
            tokens,
        ),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center)
    .boxed()
}

/// The styles of the family's files, each once, in file order.
fn styles_cell<'a>(
    family: &ProjectFontFamily,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let regular = t!(i18n, ids::PROJECT_FONTS_NO_STYLE).into_string();
    let mut styles: Vec<String> = Vec::new();
    for file in &family.files {
        let style = if file.style.is_empty() {
            regular.clone()
        } else {
            file.style.clone()
        };
        if !styles.contains(&style) {
            styles.push(style);
        }
    }
    text(UserText::new(styles.join(" · ")))
        .size(TS.body)
        .color(ti(tokens.text_secondary))
        .wrapping(iced::widget::text::Wrapping::None)
        .ellipsis(iced::widget::text::Ellipsis::End)
        .boxed()
}

/// The family's license box: the draft while typing, else what is stored.
fn license_cell<'a>(
    project_id: ProjectId,
    family: &ProjectFontFamily,
    state: Option<&FontsTabState>,
    i18n: &I18n,
) -> Element<'a, Message> {
    let typed = state.and_then(|state| state.license_drafts.get(&draft_key(&family.family)));
    let value = typed
        .cloned()
        .or_else(|| family.license.clone())
        .unwrap_or_default();
    let name = family.family.clone();
    let submitted = message(
        project_id,
        ProjectFontsMsg::LicenseSubmitted {
            family: name.clone(),
        },
    );
    text_input(t!(i18n, ids::PROJECT_FONTS_LICENSE_PLACEHOLDER), value)
        .on_input(move |text| {
            message(
                project_id,
                ProjectFontsMsg::LicenseEdited {
                    family: name.clone(),
                    text,
                },
            )
        })
        .on_submit(submitted)
        .style(crate::panels::form_look::text_input_style)
        .size(TS.body)
        .padding([SP.xs, SP.s])
        .width(Length::Fill)
        .boxed()
}

/// What uses the family (mockup row 205): the defaults it is, "Schematic
/// default · Board default", and under them how many sheet texts and board
/// strings are drawn in it once the count is read; "Not used" when nothing
/// does and the board's strings are known (`board_uses`).
fn used_by_cell<'a>(
    family: &ProjectFontFamily,
    marks: FamilyMarks,
    uses: Option<&FontUses>,
    board: BoardStrings<'_>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let mut roles: Vec<String> = Vec::new();
    if marks.is_default {
        roles.push(t!(i18n, ids::PROJECT_FONTS_SCHEMATIC_DEFAULT).into_string());
    }
    if marks.is_board_default {
        roles.push(t!(i18n, ids::PROJECT_FONTS_BOARD_DEFAULT).into_string());
    }
    // Sheet texts and board strings together. "Not used" only when both are
    // known: a closed board's strings are not read, so a family with no
    // counted text then shows no line.
    let sheet = uses.map(|uses| uses.texts_in(&family.family));
    let strings = board.texts_in(&family.family);
    let counted = sheet.unwrap_or(0) + strings.unwrap_or(0);
    let texts = match (sheet, strings) {
        (Some(_), Some(_)) => Some(counted),
        _ if counted > 0 => Some(counted),
        _ => None,
    };
    let mut lines = iced::widget::column![].spacing(SP.xs);
    if !roles.is_empty() {
        lines = lines.push(
            text(UserText::new(roles.join(" · ")))
                .size(TS.body)
                .color(ti(tokens.text_secondary))
                .wrapping(iced::widget::text::Wrapping::None)
                .ellipsis(iced::widget::text::Ellipsis::End),
        );
    }
    match texts {
        Some(0) if roles.is_empty() => {
            lines = lines.push(
                text(t!(i18n, ids::PROJECT_FONTS_UNUSED))
                    .size(TS.body)
                    .color(resolve(tokens).ink3),
            );
        }
        Some(count) if count > 0 => {
            lines = lines.push(
                text(t!(i18n, ids::PROJECT_FONTS_USED_TEXTS, "count" => count))
                    .size(TS.caption)
                    .color(resolve(tokens).ink3),
            );
        }
        _ => {}
    }
    lines.boxed()
}

/// The strictest embedding permission of the family's files.
fn strictest(family: &ProjectFontFamily) -> FontEmbedding {
    family
        .files
        .iter()
        .map(|file| file.embedding)
        .reduce(FontEmbedding::strictest)
        .unwrap_or(FontEmbedding::Installable)
}
