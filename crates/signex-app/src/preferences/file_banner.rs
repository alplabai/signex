//! The broken-file banner of the Preferences dialog (#602, mockup row 143),
//! drawn at the dialog's text scale (#4084). Split out of `mod.rs`.

use iced::widget::{Widget, column, container, row};
use iced::{Element, Length};
use signex_widgets::{button, raw, text};

use super::PrefMsg;
use crate::styles::TextScale;

/// The broken-file banner: full width under the header, in the error tone.
/// It names the file and the loader's reason, says what is showing
/// defaults, and offers Start a fresh preferences file and Open folder.
/// After the recovery action it carries that action's result.
///
/// `None` — a dialog without the banner — is the healthy case: nothing to
/// report and nothing to offer.
pub(super) fn build_prefs_file_banner<'a>(
    load_error: Option<&'a str>,
    status: &'a str,
    i18n: &signex_i18n::I18n,
    t: &signex_types::theme::ThemeTokens,
    scale: TextScale,
) -> Option<Element<'a, PrefMsg>> {
    use super::setting_row::{StatusGlyph, status_glyph};
    use crate::kit::{callout, surface};
    use crate::styles::{PillTone, pill_colors, ti};
    if load_error.is_none() && status.is_empty() {
        return None;
    }
    let sp = scale.spacing;
    let ink = ti(t.text);
    let (glyph, tone) = if load_error.is_some() {
        (StatusGlyph::Warn, PillTone::Err)
    } else {
        (StatusGlyph::Info, PillTone::Info)
    };
    let (fill, tone_ink) = pill_colors(t, tone);

    let mut lines = column![].spacing(sp.xs).width(Length::Fill);
    if let Some(error) = load_error {
        // Name the real file, resolved through the same accessor the
        // probe and the recovery use, so the path the user is told about
        // is the path the app actually reads and writes.
        let path = crate::fonts::prefs_file_path().display().to_string();
        lines = error_lines(lines, (error, path), i18n, t, scale);
    }
    if !status.is_empty() {
        // raw: the recovery result is set by its handler (#2061: handler-worded state text).
        lines = lines.push(
            text(raw(status))
                .size(scale.type_scale.caption)
                .color(ink)
                .boxed(),
        );
    }
    // Offered only while the file is actually broken: once it loads, the
    // banner is a result line and there is nothing left to act on.
    if load_error.is_some() {
        lines = lines.push(recovery_buttons(i18n, t, scale));
    }

    let strip = container(
        row![
            container(status_glyph(glyph, tone_ink)).padding(iced::Padding {
                top: 1.0,
                ..iced::Padding::ZERO
            }),
            lines,
        ]
        .spacing(sp.m)
        .align_y(iced::Alignment::Start),
    )
    .padding(callout::padding())
    .width(Length::Fill)
    .style(surface::soft(fill));
    Some(
        container(strip)
            .padding(iced::Padding {
                top: sp.m,
                right: sp.l,
                bottom: 0.0,
                left: sp.l,
            })
            .width(Length::Fill)
            .boxed(),
    )
}

/// What the banner says about a broken file: the headline, the path, the
/// loader's reason and what shows defaults. `path` is the prefs file.
fn error_lines<'a>(
    mut lines: iced::widget::Column<iced::Element<'a, PrefMsg>>,
    (error, path): (&str, String),
    i18n: &signex_i18n::I18n,
    t: &signex_types::theme::ThemeTokens,
    scale: TextScale,
) -> iced::widget::Column<iced::Element<'a, PrefMsg>> {
    use super::setting_row::semibold;
    use crate::styles::{ti, tokens};
    use signex_i18n::{ids, t};
    let ts = scale.type_scale;
    let ink = ti(t.text);
    lines = lines.push(
        text(t!(i18n, ids::PREFERENCES_FILE_BROKEN))
            .size(ts.body)
            .font(semibold())
            .color(ink)
            .boxed(),
    );
    // The path alone in mono (mockup row 143, #3040). A path wider than the
    // banner breaks inside it rather than running past its edge.
    lines = lines.push(
        text(signex_i18n::UserText::new(path))
            .size(scale.chrome_px(11.5 * 11.0 / 12.0))
            .font(crate::fonts::iced_font_for_family(
                crate::fonts::CHROME_MONO_FONT,
            ))
            .color(ink)
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .boxed(),
    );
    // $error is the loader's English reason (#2061), as plain text.
    lines = lines.push(
        text(t!(i18n, ids::PREFERENCES_FILE_REASON, "error" => error))
            .size(ts.caption)
            .color(ink)
            .width(Length::Fill)
            .boxed(),
    );
    // Scoped to what `prefs.json` actually backs: Keyboard Shortcuts
    // (`keyboard_shortcuts.toml`) and Distributor APIs
    // (`distributors.toml`) still save.
    lines.push(
        text(t!(i18n, ids::PREFERENCES_FILE_DEFAULTS))
            .size(ts.caption)
            .color(tokens::resolve(t).ink4)
            .boxed(),
    )
}

/// Start a fresh preferences file and Open folder, as small buttons.
fn recovery_buttons<'a>(
    i18n: &signex_i18n::I18n,
    t: &signex_types::theme::ThemeTokens,
    scale: TextScale,
) -> Element<'a, PrefMsg> {
    use super::setting_row::small_button_style;
    use crate::kit::inset;
    use crate::styles::ti;
    use signex_i18n::{ids, t};
    let (ts, sp) = (scale.type_scale, scale.spacing);
    let ink = ti(t.text);
    let small = |label: signex_i18n::Localized, msg: PrefMsg| {
        button(
            container(text(label).size(ts.caption).color(ink))
                .height(Length::Fill)
                .align_y(iced::alignment::Vertical::Center),
        )
        .padding(inset::horizontal(sp.m))
        .height(Length::Fixed(scale.chrome_px(22.0 * 11.0 / 12.0)))
        .on_press(msg)
        .style(small_button_style(t))
        .boxed()
    };
    container(
        row![
            small(
                t!(i18n, ids::PREFERENCES_FILE_START_FRESH),
                PrefMsg::ResetPrefsFile
            ),
            small(
                t!(i18n, ids::PREFERENCES_FILE_OPEN_FOLDER),
                PrefMsg::PrefsFolderOpenRequested
            ),
        ]
        .spacing(sp.s + sp.xs),
    )
    .padding(iced::Padding {
        top: sp.s + sp.xs,
        ..iced::Padding::ZERO
    })
    .boxed()
}
