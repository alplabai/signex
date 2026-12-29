//! The "Font" row of the Properties panel: "Default" (inherit the sheet
//! default), the open projects' fonts, then the installed families. Shared
//! by every text-bearing selection and by the sheet-wide default in Page
//! Options (#510, #3358).

use super::super::*;
use crate::fonts::project_fonts::{self, ProjectFamilies};
#[cfg(test)]
use crate::kit::form::disabled_face as disabled_style_cell;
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
    /// Add font file... or Manage project fonts..., at the end of the list
    /// (#3401): picking it runs the action and keeps the text's family.
    Action(FontListAction),
    /// Add <family> to project, before the actions while the list shows an
    /// installed family (Caner, 2026-12-02, #3401 Q3): picking it copies
    /// that family's own files into the project and keeps the text's family.
    AddInstalled(String),
}

/// What the actions at the end of the Font list do (#3401).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::panels) enum FontListAction {
    /// The picker of this machine's font families (Caner, 2026-12-02,
    /// #3401 Q13).
    AddInstalledFont,
    /// The Add font file... picker of the active sheet's project.
    AddToProject,
    /// The Fonts section of the active sheet's project.
    ManageProjectFonts,
}

impl FontListAction {
    const ALL: [Self; 3] = [
        Self::AddInstalledFont,
        Self::AddToProject,
        Self::ManageProjectFonts,
    ];

    fn message(self) -> PanelMsg {
        match self {
            Self::AddInstalledFont => PanelMsg::InstalledFontPickerRequested,
            Self::AddToProject => PanelMsg::ProjectFontAddRequested,
            Self::ManageProjectFonts => PanelMsg::ProjectFontsManageRequested,
        }
    }

    fn label(self) -> signex_i18n::MessageId {
        match self {
            Self::AddInstalledFont => signex_i18n::ids::PROPERTIES_FONT_ADD_INSTALLED_FONT,
            Self::AddToProject => signex_i18n::ids::PROPERTIES_FONT_ADD_TO_PROJECT,
            Self::ManageProjectFonts => signex_i18n::ids::PROPERTIES_FONT_MANAGE,
        }
    }
}

/// The installed family names, borrowed from the catalog. This runs in
/// `view`, so it never scans: until the background scan lands only the
/// bundled families are offered, and the scan's completion message triggers
/// the redraw that shows the rest.
fn system_names() -> &'static [String] {
    crate::fonts::catalog::installed_or_bundled().names()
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
    let project = project_fonts::current();
    let mut options = with_current(options_of(system_names(), &project), current);
    options.extend(add_installed_option(
        current,
        crate::fonts::catalog::installed(),
        &project,
    ));
    options.extend(FontListAction::ALL.map(FontOption::Action));
    options
}

/// Add <family> to project for the family the list shows (`current`), when
/// the machine has it as font files: installed, not a bundled face, and not
/// already a project font. `None` before the installed-font scan lands.
fn add_installed_option(
    current: Option<&str>,
    catalog: Option<&crate::fonts::catalog::FontCatalog>,
    project: &ProjectFamilies,
) -> Option<FontOption> {
    let installed = catalog?.canonical(current?)?;
    let bundled = (crate::fonts::catalog::BUNDLED_FAMILIES.iter())
        .any(|name| name.eq_ignore_ascii_case(installed));
    (!bundled && !project.has(installed)).then(|| FontOption::AddInstalled(installed.to_string()))
}

/// The families Replace with another font... offers for `missing` (#3401):
/// the project's, then the installed ones, the missing family left out.
pub(in crate::panels) fn replacement_families(missing: &str) -> Vec<String> {
    let project = project_fonts::current();
    let mut names = project.names().to_vec();
    names.extend(
        system_names()
            .iter()
            .filter(|name| !project.has(name))
            .cloned(),
    );
    names.retain(|name| !name.trim().eq_ignore_ascii_case(missing.trim()));
    names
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
        FontOption::Header(_) | FontOption::Action(_) | FontOption::AddInstalled(_) => None,
        FontOption::Family(name) => Some(Some(name.clone())),
    }
}

/// What picking `option` sends: an action runs, a family is picked through
/// `on_pick`, a header sends nothing.
pub(in crate::panels) fn option_message(
    option: &FontOption,
    on_pick: impl Fn(Option<String>) -> PanelMsg,
) -> PanelMsg {
    match (option, family_from_option(option)) {
        (FontOption::Action(action), _) => action.message(),
        (FontOption::AddInstalled(family), _) => PanelMsg::ProjectFontAddInstalledRequested {
            family: family.clone(),
        },
        (_, Some(family)) => on_pick(family),
        (_, None) => PanelMsg::Noop,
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
        FontOption::Action(action) => i18n.message_plain(action.label(), &[]),
        FontOption::AddInstalled(family) => i18n.message_plain(
            ids::PROPERTIES_FONT_ADD_INSTALLED,
            &[("family", family.as_str().into())],
        ),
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
    let (choices, selected) = font_family_list(current, i18n);
    let line = font_stand_in(current, i18n, muted);
    let row = form_choice_row(
        label,
        choices,
        selected,
        move |option: FontOption| option_message(&option, &on_pick),
        muted,
    );
    match line {
        Some(line) => iced::widget::column![row, line].boxed(),
        None => row,
    }
}

/// The entries of the Font list and the one `current` selects, for a row of
/// any style; [`option_message`] turns a pick into its message.
pub(in crate::panels) fn font_family_list(
    current: Option<&str>,
    i18n: &signex_i18n::I18n,
) -> (
    Vec<crate::choice::Choice<FontOption>>,
    crate::choice::Choice<FontOption>,
) {
    let shown = current.map(shown_spelling);
    let choices = font_family_options(shown.as_deref())
        .into_iter()
        .map(|option| family_choice(i18n, option))
        .collect();
    let selected = shown.map_or(FontOption::Default, FontOption::Family);
    (choices, family_choice(i18n, selected))
}

/// [`stand_in_line`] for the family a row shows.
pub(in crate::panels) fn font_stand_in<'a>(
    current: Option<&str>,
    i18n: &signex_i18n::I18n,
    muted: Color,
) -> Option<Element<'a, PanelMsg>> {
    stand_in_line(&shown_spelling(current?), i18n, muted)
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
            .padding(crate::kit::inset::horizontal(sp.m))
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
            .style(crate::kit::form::disabled_cell);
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

/// The Style row of a text that stores its bold and italic (#4394): a Bold
/// and an Italic box, in the row style of a board string's (#4383). A box
/// sends `on_pick` with the stored `style` and its own flag turned.
pub(in crate::panels) fn text_style_row<'a>(
    i18n: &signex_i18n::I18n,
    style: signex_types::schematic::TextStyle,
    on_pick: impl Fn(signex_types::schematic::TextStyle) -> PanelMsg,
) -> Element<'a, PanelMsg> {
    use signex_i18n::{ids, t};
    let label = t!(i18n, ids::PROPERTIES_STYLE);
    text_style_row_labelled(label, i18n, style, on_pick)
}

/// [`text_style_row`] under `label`: a power port's row reads "Text Style",
/// its "Style" row being the power symbol's shape (#4394).
pub(in crate::panels) fn text_style_row_labelled<'a>(
    label: signex_i18n::Localized,
    i18n: &signex_i18n::I18n,
    style: signex_types::schematic::TextStyle,
    on_pick: impl Fn(signex_types::schematic::TextStyle) -> PanelMsg,
) -> Element<'a, PanelMsg> {
    use signex_i18n::{ids, t};
    let bold = signex_types::schematic::TextStyle {
        bold: !style.bold,
        ..style
    };
    let italic = signex_types::schematic::TextStyle {
        italic: !style.italic,
        ..style
    };
    super::rows::labelled_row(
        label,
        super::rows::pair_controls(
            super::rows::check_item(
                t!(i18n, ids::PROPERTIES_STYLE_BOLD),
                style.bold,
                on_pick(bold),
            ),
            super::rows::check_item(
                t!(i18n, ids::PROPERTIES_STYLE_ITALIC),
                style.italic,
                on_pick(italic),
            ),
        ),
    )
}

/// The stored bold and italic a text's selection rows name; plain when they
/// name none.
pub(in crate::panels) fn info_text_style(
    info: &[(String, String)],
) -> signex_types::schematic::TextStyle {
    let cell = super::rows::info_row(info, signex_engine::info_keys::TEXT_STYLE);
    signex_types::schematic::TextStyle::from_cell(&cell).unwrap_or_default()
}

/// The Font, Font Size and Style rows of a sheet symbol's name or file name
/// or of a sheet entry (#4400). "Default" is the unset family or size.
pub(in crate::panels) fn sheet_font_rows<'a>(
    i18n: &signex_i18n::I18n,
    muted: Color,
    target: signex_engine::TextTarget,
    (family, size_pt): (Option<&str>, Option<u32>),
    style: signex_types::schematic::TextStyle,
) -> Element<'a, PanelMsg> {
    use signex_i18n::{ids, t};
    let default = crate::choice::Choice {
        value: None,
        label: i18n.message_plain(ids::PROPERTIES_FONT_DEFAULT, &[]),
    };
    let sized = |pt: u32| crate::choice::Choice {
        value: Some(pt),
        label: size_choice(i18n, pt).label,
    };
    let mut choices = vec![default.clone()];
    choices.extend(FONT_SIZES_PT.into_iter().map(sized));
    let size = size_list(size_pt.map_or(default, sized), choices, move |size_pt| {
        PanelMsg::PlacedEdit(crate::panels::PlacedEditMsg::SheetTextSizePicked { target, size_pt })
    });
    iced::widget::column![
        font_family_row(
            t!(i18n, ids::PROPERTIES_FONT),
            family,
            muted,
            move |family| PanelMsg::EditTextFontFamily(target, family),
            i18n,
        ),
        super::rows::labelled_row(t!(i18n, ids::PROPERTIES_FONT_SIZE), size),
        text_style_row(i18n, style, move |style| {
            PanelMsg::PlacedEdit(crate::panels::PlacedEditMsg::TextStylePicked { target, style })
        }),
    ]
    .width(Length::Fill)
    .boxed()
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
    let size = size_list(size_choice(i18n, size_pt), choices, on_pick);
    super::rows::pair_controls(size, text_style_buttons(i18n))
}

/// The drop-down of a Font Size row.
fn size_list<'a, T: Copy + PartialEq + 'a>(
    selected: crate::choice::Choice<T>,
    choices: Vec<crate::choice::Choice<T>>,
    on_pick: impl Fn(T) -> PanelMsg + 'a,
) -> Element<'a, PanelMsg> {
    let sp = crate::styles::Spacing::DEFAULT;
    iced::widget::pick_list(Some(selected), choices, |c: &crate::choice::Choice<T>| {
        c.label.clone()
    })
    .graphite()
    .on_select(move |c: crate::choice::Choice<T>| on_pick(c.value))
    .padding([sp.xs, sp.s + sp.xs])
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every font row reads the family list in `view`; it is borrowed from
    /// the catalog, not cloned per row.
    #[test]
    fn the_system_names_are_borrowed_from_the_catalog() {
        let catalog = crate::fonts::catalog::installed_or_bundled().names();
        assert!(std::ptr::eq(system_names().as_ptr(), catalog.as_ptr()));
    }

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

    /// #3401 (mockup row 205): the list ends with Add font file... and
    /// Manage project fonts...; picking one runs it and picks no family.
    #[test]
    fn the_list_ends_with_the_project_font_actions() {
        let options = font_family_options(Some("Surely Not Installed 3401"));
        let n = options.len();
        let add = FontOption::Action(FontListAction::AddToProject);
        let manage = FontOption::Action(FontListAction::ManageProjectFonts);
        assert_eq!(options[n - 2..], [add.clone(), manage.clone()]);
        assert!(
            options[..n - 2].contains(&family("Surely Not Installed 3401")),
            "the stored family is still offered, before the actions"
        );

        let picked = |option: &FontOption| option_message(option, PanelMsg::SetDocumentFontFamily);
        assert!(matches!(picked(&add), PanelMsg::ProjectFontAddRequested));
        assert!(matches!(
            picked(&manage),
            PanelMsg::ProjectFontsManageRequested
        ));
        assert!(matches!(
            picked(&family("Fira Mono")),
            PanelMsg::SetDocumentFontFamily(Some(name)) if name == "Fira Mono"
        ));
        assert!(matches!(
            picked(&FontOption::Header(FontGroup::Project)),
            PanelMsg::Noop
        ));

        let en = signex_i18n::I18n::en_us();
        // Caner (2026-12-02), #3401 Q9: was "Add to project...".
        assert_eq!(option_label(&en, &add), "Add font file…");
        assert_eq!(option_label(&en, &manage), "Manage project fonts…");
    }

    /// Caner (2026-12-02), #3401 Q3: Add <family> to project is offered
    /// only while the list shows an installed font that is not bundled and
    /// not already the project's; picking it asks for that family's files.
    #[test]
    fn add_family_to_project_is_offered_only_for_the_installed_font_shown() {
        let catalog = crate::fonts::catalog::FontCatalog::from_families(["Fira Mono"]);
        let none = ProjectFamilies::default();
        let offered = |current: Option<&str>, project: &ProjectFamilies| {
            add_installed_option(current, Some(&catalog), project)
        };
        let add = FontOption::AddInstalled("Fira Mono".into());
        assert_eq!(offered(Some("fira mono"), &none), Some(add.clone()));
        assert_eq!(offered(None, &none), None, "nothing shown");
        assert_eq!(
            offered(Some("Ghost Sans 3401"), &none),
            None,
            "not installed"
        );
        assert_eq!(offered(Some("Iosevka"), &none), None, "a bundled face");
        let project = ProjectFamilies::from_families(["Fira Mono"]);
        assert_eq!(
            offered(Some("Fira Mono"), &project),
            None,
            "already the project's"
        );
        assert_eq!(
            add_installed_option(Some("Fira Mono"), None, &none),
            None,
            "before the scan lands"
        );

        assert!(matches!(
            option_message(&add, PanelMsg::SetDocumentFontFamily),
            PanelMsg::ProjectFontAddInstalledRequested { family } if family == "Fira Mono"
        ));
        let en = signex_i18n::I18n::en_us();
        assert_eq!(
            option_label(&en, &add).replace(['\u{2068}', '\u{2069}'], ""),
            "Add Fira Mono to project"
        );
    }

    /// Caner (2026-12-02), #3401 Q13: every Font list offers Add installed
    /// font..., before Add font file..., whatever font it shows; picking it
    /// opens the picker and picks no family.
    #[test]
    fn add_installed_font_is_listed_before_the_picker_actions() {
        let entry = FontOption::Action(FontListAction::AddInstalledFont);
        for current in [None, Some("Fira Mono"), Some("Surely Not Installed 3401")] {
            let options = font_family_options(current);
            let n = options.len();
            assert_eq!(options[n - 3], entry, "{current:?}: {options:?}");
        }
        assert!(matches!(
            option_message(&entry, PanelMsg::SetDocumentFontFamily),
            PanelMsg::InstalledFontPickerRequested
        ));
        let en = signex_i18n::I18n::en_us();
        assert_eq!(option_label(&en, &entry), "Add installed font…");
    }

    /// #3401: Replace with another font... offers every family but the
    /// missing one, whatever its case.
    #[test]
    fn the_replacement_list_leaves_out_the_missing_family() {
        let names = replacement_families("iosevka");
        assert!(
            !names
                .iter()
                .any(|name| name.eq_ignore_ascii_case("Iosevka")),
            "{names:?}"
        );
        assert!(names.iter().any(|name| name == "Roboto"), "{names:?}");
    }
}
