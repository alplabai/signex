//! The "Font" row of the Properties panel: "Default" (inherit the sheet
//! default), the open projects' fonts, then the installed families. Shared
//! by every text-bearing selection and by the sheet-wide default in Page
//! Options (#510, #3358).

use super::super::*;
use crate::fonts::project_fonts::{self, ProjectFamilies};
use signex_widgets::dropdown_style::GraphiteDropdown as _;

/// The group a header of the list names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::panels) enum FontGroup {
    Project,
    System,
}

/// One entry of the Font list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::panels) enum FontOption {
    /// No family of its own: the sheet default applies.
    Default,
    /// A group header; picking it does nothing.
    Header(FontGroup),
    Family(String),
}

/// The installed family names, built once per catalog. This runs in `view`,
/// so it never scans: until the background scan lands only the bundled
/// families are offered, and the scan's completion message triggers the
/// redraw that shows the rest.
fn system_names() -> Vec<String> {
    use crate::fonts::catalog;
    static SCANNED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    match catalog::installed() {
        Some(scanned) => SCANNED.get_or_init(|| scanned.names().to_vec()).clone(),
        None => catalog::installed_or_bundled().names().to_vec(),
    }
}

/// "Default", the project families under a "Project fonts" header, then the
/// installed ones under "On this computer". With no project font there is
/// one group and no headers. A family both have is listed once, with the
/// project's.
fn options_of(system: &[String], project: &ProjectFamilies) -> Vec<FontOption> {
    let mut options = vec![FontOption::Default];
    if !project.is_empty() {
        options.push(FontOption::Header(FontGroup::Project));
        options.extend(project.names().iter().cloned().map(FontOption::Family));
        options.push(FontOption::Header(FontGroup::System));
    }
    options.extend(
        system
            .iter()
            .filter(|name| !project.has(name))
            .cloned()
            .map(FontOption::Family),
    );
    options
}

/// The entries to offer, and the stored family itself when neither this
/// machine nor the project has it, so the row shows what the document names
/// rather than hiding it.
pub(in crate::panels) fn font_family_options(current: Option<&str>) -> Vec<FontOption> {
    with_current(
        options_of(&system_names(), &project_fonts::current()),
        current,
    )
}

fn with_current(mut options: Vec<FontOption>, current: Option<&str>) -> Vec<FontOption> {
    if let Some(current) = current
        && !options
            .iter()
            .any(|option| matches!(option, FontOption::Family(name) if name == current))
    {
        options.push(FontOption::Family(current.to_string()));
    }
    options
}

/// `Default` is `None`; a family is its name. A header picks nothing.
fn family_from_option(option: &FontOption) -> Option<Option<String>> {
    match option {
        FontOption::Default => Some(None),
        FontOption::Header(_) => None,
        FontOption::Family(name) => Some(Some(name.clone())),
    }
}

/// How an entry reads: "Default" and the headers from the catalog, a family
/// by its own name.
fn option_label(i18n: &signex_i18n::I18n, option: &FontOption) -> String {
    use signex_i18n::ids;
    match option {
        FontOption::Default => i18n.message_plain(ids::PROPERTIES_FONT_DEFAULT, &[]),
        FontOption::Header(FontGroup::Project) => format!(
            "\u{2014} {} \u{2014}",
            i18n.message_plain(ids::PROPERTIES_FONT_GROUP_PROJECT, &[])
        ),
        FontOption::Header(FontGroup::System) => format!(
            "\u{2014} {} \u{2014}",
            i18n.message_plain(ids::PROPERTIES_FONT_GROUP_SYSTEM, &[])
        ),
        FontOption::Family(name) => name.clone(),
    }
}

fn family_choice(
    i18n: &signex_i18n::I18n,
    option: FontOption,
) -> crate::choice::Choice<FontOption> {
    crate::choice::Choice {
        label: option_label(i18n, &option),
        value: option,
    }
}

/// The spelling the font system knows `name` by: the installed one, else the
/// project's, else as the document spells it.
fn shown_spelling(name: &str) -> String {
    crate::fonts::catalog::installed_or_bundled()
        .canonical(name)
        .map(str::to_string)
        .or_else(|| project_fonts::current().canonical(name).map(str::to_string))
        .unwrap_or_else(|| name.to_string())
}

pub(in crate::panels) fn font_family_row<'a>(
    label: signex_i18n::Localized,
    current: Option<&str>,
    muted: Color,
    on_pick: impl Fn(Option<String>) -> PanelMsg + 'a,
    i18n: &signex_i18n::I18n,
) -> Element<'a, PanelMsg> {
    let shown = current.map(shown_spelling);
    let choices = font_family_options(shown.as_deref())
        .into_iter()
        .map(|option| family_choice(i18n, option))
        .collect();
    let selected = shown
        .clone()
        .map_or(FontOption::Default, FontOption::Family);
    let row = form_choice_row(
        label,
        choices,
        family_choice(i18n, selected),
        move |option: FontOption| match family_from_option(&option) {
            Some(family) => on_pick(family),
            None => PanelMsg::Noop,
        },
        muted,
    );
    match shown
        .as_deref()
        .and_then(|name| stand_in_line(name, i18n, muted))
    {
        Some(line) => iced::widget::column![row, line].boxed(),
        None => row,
    }
}

/// The line under the row when `family` is neither installed nor a project
/// font: what the canvas and the exports draw instead (#3358). The stand-in
/// is the bundled default, named from code.
fn stand_in_line<'a>(
    family: &str,
    i18n: &signex_i18n::I18n,
    muted: Color,
) -> Option<Element<'a, PanelMsg>> {
    use signex_i18n::{ids, t};
    // Before the scan lands nothing can be called missing (as in Messages).
    let catalog = crate::fonts::catalog::installed()?;
    if !crate::fonts::document_report::is_missing_family(family, catalog, &project_fonts::current())
    {
        return None;
    }
    let ts = crate::styles::TypeScale::DEFAULT;
    let sp = crate::styles::Spacing::DEFAULT;
    let words = t!(
        i18n,
        ids::PROPERTIES_FONT_STAND_IN,
        "standin" => signex_types::font::BUNDLED_DEFAULT_FAMILY.to_string()
    );
    Some(
        container(text(words).size(ts.caption).color(muted))
            .padding([0.0, sp.m])
            .width(Length::Fill)
            .boxed(),
    )
}

/// The sizes the Font Size list offers, in points.
pub(in crate::panels) const FONT_SIZES_PT: [u32; 13] =
    [6, 8, 10, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72];

/// A Font Size choice: the size and how it reads (`10 pt`).
fn size_choice(i18n: &signex_i18n::I18n, size_pt: u32) -> crate::choice::Choice<u32> {
    crate::choice::Choice {
        value: size_pt,
        label: i18n.message_plain(
            signex_i18n::ids::PROPERTIES_FONT_SIZE_PT,
            &[("size", size_pt.to_string().into())],
        ),
    }
}

/// The B / I / U / T buttons beside the size, in one segmented frame. Placed
/// text does not store a text style yet, so they are drawn disabled in the
/// faint ink and send nothing (mockup row 41); the tooltip still names each.
pub(in crate::panels) fn text_style_buttons<'a>(i18n: &signex_i18n::I18n) -> Element<'a, PanelMsg> {
    use signex_i18n::{ids, t};
    let ts = crate::styles::TypeScale::DEFAULT;
    let sp = crate::styles::Spacing::DEFAULT;
    let style_button =
        |glyph: signex_i18n::MessageId, tip: signex_i18n::MessageId, font: iced::Font| {
            let face = button(
                text(t!(i18n, glyph))
                    .size(ts.caption)
                    .font(font)
                    .align_x(iced::alignment::Horizontal::Center)
                    .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([sp.xs, sp.xs])
            .style(|theme: &Theme, _| disabled_style_cell(theme));
            signex_widgets::tooltip(
                face,
                // The style's name, then why the button does nothing (the
                // decision of 2026-11-24: no text style is stored yet).
                container(iced::widget::column![
                    text(t!(i18n, tip)).size(ts.caption),
                    text(t!(i18n, ids::PROPERTIES_TEXT_STYLE_NOT_STORED)).size(ts.caption),
                ])
                .padding([sp.xs, sp.s])
                    .style(crate::panels::form_look::value_tip),
                iced::widget::tooltip::Position::Bottom,
            )
            .boxed()
        };
    let bold = iced::Font {
        weight: iced::font::Weight::Bold,
        ..signex_widgets::ui_font::regular()
    };
    let italic = iced::Font {
        style: iced::font::Style::Italic,
        ..signex_widgets::ui_font::regular()
    };
    crate::panels::form_look::segmented_frame(
        iced::widget::row![
            style_button(
                ids::PROPERTIES_STYLE_BOLD_GLYPH,
                ids::PROPERTIES_STYLE_BOLD,
                bold
            ),
            style_button(
                ids::PROPERTIES_STYLE_ITALIC_GLYPH,
                ids::PROPERTIES_STYLE_ITALIC,
                italic
            ),
            style_button(
                ids::PROPERTIES_STYLE_UNDERLINE_GLYPH,
                ids::PROPERTIES_STYLE_UNDERLINE,
                signex_widgets::ui_font::regular()
            ),
            style_button(
                ids::PROPERTIES_STYLE_STRIKE_GLYPH,
                ids::PROPERTIES_STYLE_STRIKE,
                signex_widgets::ui_font::regular()
            ),
        ]
        .spacing(sp.xs)
        .width(Length::Fill)
        .boxed(),
        Length::Fill,
    )
}

/// A flat segment cell in the faint ink: how a disabled style button reads.
fn disabled_style_cell(theme: &Theme) -> iced::widget::button::Style {
    let cell = crate::panels::form_look::segment_cell(theme, false, false);
    iced::widget::button::Style {
        text_color: crate::panels::form_look::FormLook::of(theme).ink4,
        ..cell
    }
}

/// The "Font Size  [10 pt ▾] [B I U T]" row: the size list and the text
/// style buttons on one row. `on_pick` builds the message for a size.
pub(in crate::panels) fn font_size_row<'a>(
    i18n: &signex_i18n::I18n,
    size_pt: u32,
    on_pick: impl Fn(u32) -> PanelMsg + 'a,
) -> Element<'a, PanelMsg> {
    super::rows::labelled_row(
        signex_i18n::t!(i18n, signex_i18n::ids::PROPERTIES_FONT_SIZE),
        font_size_controls(i18n, size_pt, on_pick),
    )
}

/// The size list and the segmented B / I / U / T frame, side by side
/// (mockup `.two` + `seg.sm`), without the row label.
pub(in crate::panels) fn font_size_controls<'a>(
    i18n: &signex_i18n::I18n,
    size_pt: u32,
    on_pick: impl Fn(u32) -> PanelMsg + 'a,
) -> Element<'a, PanelMsg> {
    let choices: Vec<_> = FONT_SIZES_PT
        .into_iter()
        .map(|size| size_choice(i18n, size))
        .collect();
    let sp = crate::styles::Spacing::DEFAULT;
    let size = iced::widget::pick_list(
        Some(size_choice(i18n, size_pt)),
        choices,
        |c: &crate::choice::Choice<u32>| c.label.clone(),
    )
    .graphite()
    .on_select(move |c: crate::choice::Choice<u32>| on_pick(c.value))
    .padding([sp.xs, sp.s + sp.xs])
    .width(Length::Fill);
    super::rows::pair_controls(size.boxed(), text_style_buttons(i18n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A size reads with its unit, and the list hands back the points.
    #[test]
    fn a_font_size_reads_in_points_and_picks_its_value() {
        let en = signex_i18n::I18n::en_us();
        let choice = size_choice(&en, 12);
        assert_eq!(choice.label, "12 pt");
        assert_eq!(choice.value, 12);
        assert!(FONT_SIZES_PT.contains(&10), "the 10 pt default is offered");
    }

    /// The row is labelled Font Size and shows the size and the four style
    /// buttons; they are disabled until text styles are stored (mockup row
    /// 41), so a press sends nothing.
    #[test]
    fn the_font_size_row_shows_the_size_and_the_style_buttons() {
        let en = signex_i18n::I18n::en_us();
        let size = iced::Size::new(320.0, 60.0);
        let shown: Vec<String> = crate::layout_probe::lay_out_texts(
            font_size_row(&en, 10, PanelMsg::SetPrePlacementFontSize),
            size,
        )
        .into_iter()
        .map(|t| t.text)
        .collect();
        for label in ["Font Size", "B", "I", "U", "T"] {
            assert!(shown.iter().any(|t| t == label), "{label:?} in {shown:?}");
        }
        for glyph in ["B", "I", "U", "T"] {
            let pressed = crate::layout_probe::messages_on_click(
                font_size_row(&en, 10, PanelMsg::SetPrePlacementFontSize),
                size,
                glyph,
            );
            assert!(pressed.is_empty(), "{glyph}: {pressed:?}");
        }
    }

    /// A disabled style button reads in the faint ink, not the live one, in
    /// Graphite Light and Dark.
    #[test]
    fn a_disabled_style_button_uses_the_faint_ink() {
        use signex_types::theme::ThemeId;
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let theme = crate::app::Signex::id_to_iced_theme(id);
            let look = crate::panels::form_look::FormLook::of(&theme);
            let style = disabled_style_cell(&theme);
            assert_eq!(style.text_color, look.ink4, "{id:?}");
        }
    }

    /// S78 (mockup row 44): B I U T are one segmented frame on the size's
    /// line, the size reads with its unit.
    #[test]
    fn the_style_buttons_share_one_line_with_the_size() {
        let en = signex_i18n::I18n::en_us();
        assert_eq!(size_choice(&en, 10).label, "10 pt");
        let laid = crate::layout_probe::lay_out_texts(
            font_size_row(&en, 10, PanelMsg::SetPrePlacementFontSize),
            iced::Size::new(320.0, 80.0),
        );
        let at = |t: &str| crate::layout_probe::find(&laid, t).bounds;
        let (b, i, u, strike) = (at("B"), at("I"), at("U"), at("T"));
        assert!(b.x < i.x && i.x < u.x && u.x < strike.x);
        for cell in [i, u, strike] {
            assert!((cell.y - b.y).abs() < 0.5, "one line: {cell:?} {b:?}");
        }
    }

    #[test]
    fn default_option_means_inherit_and_any_other_entry_is_the_family() {
        assert_eq!(family_from_option(&FontOption::Default), Some(None));
        assert_eq!(
            family_from_option(&FontOption::Family("Fira Mono".into())),
            Some(Some("Fira Mono".into()))
        );
        assert_eq!(
            family_from_option(&FontOption::Header(FontGroup::Project)),
            None,
            "a header picks nothing"
        );
    }

    fn system_of(families: &[&str]) -> Vec<String> {
        crate::fonts::catalog::FontCatalog::from_families(families.iter().copied())
            .names()
            .to_vec()
    }

    fn family(name: &str) -> FontOption {
        FontOption::Family(name.to_string())
    }

    #[test]
    fn a_stored_family_this_machine_lacks_is_still_offered() {
        let options = with_current(
            options_of(&system_of(&["Fira Mono"]), &ProjectFamilies::default()),
            Some("Surely Not Installed 510"),
        );
        assert_eq!(options[0], FontOption::Default);
        assert!(options.contains(&family("Surely Not Installed 510")));
        assert!(options.contains(&family("Fira Mono")));
        assert!(
            options.contains(&family("Iosevka")),
            "the bundled family is always offered"
        );
        assert!(
            !options.iter().any(|o| matches!(o, FontOption::Header(_))),
            "no project font, no headers"
        );
    }

    /// #3358: project families come first, under their own header, then the
    /// installed ones under theirs; "Default" stays first.
    #[test]
    fn project_families_are_listed_first_under_their_own_group() {
        let project = ProjectFamilies::from_families(["Project Slab", "Fira Mono"]);
        let options = options_of(&system_of(&["Fira Mono", "Other"]), &project);

        assert_eq!(options[0], FontOption::Default);
        assert_eq!(options[1], FontOption::Header(FontGroup::Project));
        assert_eq!(options[2], family("Fira Mono"));
        assert_eq!(options[3], family("Project Slab"));
        assert_eq!(options[4], FontOption::Header(FontGroup::System));
        let system: Vec<_> = options[5..].iter().collect();
        assert!(system.contains(&&family("Other")));
        assert!(system.contains(&&family("Iosevka")));
        assert_eq!(
            options
                .iter()
                .filter(|o| **o == family("Fira Mono"))
                .count(),
            1,
            "a family both have is listed once"
        );
    }

    #[test]
    fn the_group_headers_read_from_the_catalog() {
        let en = signex_i18n::I18n::en_us();
        let project = option_label(&en, &FontOption::Header(FontGroup::Project));
        let system = option_label(&en, &FontOption::Header(FontGroup::System));
        assert!(project.contains("Project fonts"), "{project}");
        assert!(system.contains("On this computer"), "{system}");
    }

    /// #3358: a family neither installed nor in the project is named with
    /// the bundled stand-in under the row; an installed one gets no line.
    #[test]
    fn a_missing_family_gets_a_stand_in_line_naming_the_bundled_font() {
        crate::fonts::catalog::install(crate::fonts::catalog::FontCatalog::from_families([
            "Fira Mono",
        ]));
        let en = signex_i18n::I18n::en_us();
        let size = iced::Size::new(320.0, 80.0);
        let shown = |family: &str| -> Vec<String> {
            let row = font_family_row(
                signex_i18n::t!(&en, signex_i18n::ids::PROPERTIES_FONT),
                Some(family),
                iced::Color::WHITE,
                PanelMsg::SetDocumentFontFamily,
                &en,
            );
            crate::layout_probe::lay_out_texts(row, size)
                .into_iter()
                .map(|t| t.text)
                .collect()
        };
        let missing = shown("Ghost Sans 3358");
        assert!(
            missing
                .iter()
                .any(|t| t.replace(['\u{2068}', '\u{2069}'], "")
                    == "Not installed, drawn with Iosevka"),
            "{missing:?}"
        );
        let installed = shown("Roboto");
        assert!(
            !installed.iter().any(|t| t.contains("drawn with")),
            "{installed:?}"
        );
    }

    /// `view` calls this on every frame; it must never trigger the blocking
    /// system-font scan.
    #[test]
    fn building_the_options_does_not_scan_the_system_fonts() {
        let scanned_before = crate::fonts::catalog::installed().is_some();
        let options = font_family_options(None);
        assert_eq!(
            crate::fonts::catalog::installed().is_some(),
            scanned_before,
            "font_family_options started the scan"
        );
        assert!(options.contains(&family("Iosevka")));
    }
}
