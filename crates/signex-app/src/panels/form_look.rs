//! Graphite look of the Properties form controls.
//!
//! The form-row builders only receive resolved colours, so the controls
//! find the look in their style closures: `&Theme` names the Graphite
//! theme ([`FormLook::of`]).

use super::graphite::PROPERTY_FIELD_RADIUS;
use super::*;
use crate::styles::selected_look::selected_look_of;
use crate::styles::tokens::resolve;
use crate::styles::{TypeScale, ti};
use iced::Widget;
use iced::widget::scrollable;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::{button, checkbox, text_input};

const TS: TypeScale = TypeScale::DEFAULT;

/// Corner radius of a segmented-control cell.
const SEGMENT_RADIUS: f32 = 6.0;
/// Corner radius of the frame around a segmented control.
const SEGMENT_FRAME_RADIUS: f32 = 8.0;
/// Alpha of the ink wash under a hovered, inactive segment: a neutral grey,
/// not the tinted accent pill.
const SEGMENT_HOVER_ALPHA: f32 = 0.08;
/// Corner radius of a checkbox box.
const CHECKBOX_RADIUS: f32 = 4.0;

/// The colours a Graphite form control draws with.
#[derive(Debug, Clone, Copy)]
pub(in crate::panels) struct FormLook {
    pub field: Color,
    pub raised: Color,
    pub sunken: Color,
    pub line: Color,
    pub line_strong: Color,
    pub ink: Color,
    pub ink3: Color,
    pub ink4: Color,
    pub accent: Color,
    /// Fill of a chosen option tile and a mixed checkbox (the Selected look).
    pub selected: Color,
    /// Text and glyph on [`Self::selected`].
    pub selected_ink: Color,
    /// Glow of a hover-linked field: the hover colour under Neutral, the
    /// accent at 0.25 under Accent.
    pub selected_hover: Color,
    /// Neutral fill of a hovered ghost button.
    pub hover: Color,
    pub primary: Color,
    pub primary_ink: Color,
}

impl FormLook {
    /// The look of `theme`: Light for the Graphite Light theme, Dark for
    /// every other.
    pub fn of(theme: &Theme) -> Self {
        let id = Self::theme_id(theme);
        let tokens = selected_look_of(theme).apply(id, theme_tokens(id));
        let r = resolve(&tokens);
        Self {
            field: r.field,
            raised: r.raised,
            sunken: r.sunken,
            line: ti(tokens.border),
            line_strong: r.line_strong,
            ink: ti(tokens.text),
            ink3: r.ink3,
            ink4: r.ink4,
            accent: ti(tokens.accent),
            selected: r.selected,
            selected_ink: r.selected_ink,
            selected_hover: r.selected_hover,
            hover: ti(tokens.hover),
            primary: r.primary,
            primary_ink: r.primary_ink,
        }
    }

    /// The Graphite theme `theme` stands for: Light for the Graphite Light
    /// theme, Dark for every other.
    fn theme_id(theme: &Theme) -> ThemeId {
        if theme.to_string().starts_with("Graphite Light") {
            ThemeId::GraphiteLight
        } else {
            ThemeId::GraphiteDark
        }
    }
}

/// Fill, border colour and radius of a read-only value box: Graphite's
/// field token and hairline.
pub(in crate::panels) fn value_box(theme: &Theme) -> (Color, Color, f32) {
    let l = FormLook::of(theme);
    (l.field, l.line, PROPERTY_FIELD_RADIUS)
}

/// A value the panel only reports: the sunken fill with no border, so it
/// cannot be taken for a field (mockup rows 42, 43, 45 and 50).
pub(in crate::panels) fn read_only_value(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(FormLook::of(theme).sunken)),
        border: Border {
            radius: PROPERTY_FIELD_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The tooltip that shows a field's whole value: a raised card with the
/// field's ink and hairline.
pub(in crate::panels) fn value_tip(theme: &Theme) -> container::Style {
    let l = FormLook::of(theme);
    container::Style {
        background: Some(Background::Color(l.raised)),
        text_color: Some(l.ink),
        border: Border {
            width: 1.0,
            radius: PROPERTY_FIELD_RADIUS.into(),
            color: l.line_strong,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `text_input` style for a form field.
pub(crate) fn text_input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let l = FormLook::of(theme);
    let border = match status {
        text_input::Status::Focused { .. } => l.accent,
        text_input::Status::Hovered => l.line_strong,
        _ => l.line,
    };
    text_input::Style {
        background: Background::Color(l.field),
        border: Border {
            width: 1.0,
            radius: PROPERTY_FIELD_RADIUS.into(),
            color: border,
            ..Border::default()
        },
        placeholder: l.ink4,
        value: l.ink,
        selection: Color { a: 0.4, ..l.accent },
    }
}

/// A multi-line box drawn as a form field (mockup row 47): the ground and
/// hairline of [`text_input_style`], the accent border while focused. A
/// disabled box takes the read-only look (`sunken_value`): the sunken
/// fill, no border, the value in ink3. A text note's Text and a board text
/// frame's Text (#2586) share it.
pub(crate) fn text_editor_style(
    theme: &Theme,
    status: iced::widget::text_editor::Status,
) -> iced::widget::text_editor::Style {
    use iced::widget::text_editor::{Status as Editor, Style};
    use iced::widget::text_input::Status as Field;
    let as_field = match status {
        Editor::Active => Field::Active,
        Editor::Hovered => Field::Hovered,
        Editor::Focused { is_hovered } => Field::Focused { is_hovered },
        Editor::Disabled => Field::Disabled,
    };
    let field = text_input_style(theme, as_field);
    let mut style = Style {
        background: field.background,
        border: field.border,
        placeholder: field.placeholder,
        value: field.value,
        selection: field.selection,
    };
    if matches!(status, Editor::Disabled) {
        let look = FormLook::of(theme);
        style.background = Background::Color(look.sunken);
        style.border.width = 0.0;
        style.value = look.ink3;
    }
    style
}

/// [`text_input_style`] for a value that reads inline in a list: no fill or
/// outline until the box is hovered or focused.
pub(crate) fn inline_value_input_style(
    theme: &Theme,
    status: text_input::Status,
) -> text_input::Style {
    let mut style = text_input_style(theme, status);
    if !matches!(
        status,
        text_input::Status::Hovered | text_input::Status::Focused { .. }
    ) {
        style.background = Background::Color(Color::TRANSPARENT);
        style.border.color = Color::TRANSPARENT;
    }
    style
}

/// [`text_input_style`] with the outline in `error` while the box holds text
/// it refuses (#2767).
pub(crate) fn refusable_input_style(
    error: Option<Color>,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let mut style = text_input_style(theme, status);
        if let Some(error) = error {
            style.border.color = error;
        }
        style
    }
}

/// [`text_input_style`] that greys while the field takes no input: the sunken
/// fill with faint ink (mockup row 111).
pub(crate) fn greyable_input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let mut style = text_input_style(theme, status);
    if matches!(status, text_input::Status::Disabled) {
        let l = FormLook::of(theme);
        style.background = Background::Color(l.sunken);
        style.value = l.ink4;
    }
    style
}

/// `checkbox` style for a form toggle.
pub(crate) fn checkbox_style(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let base = checkbox::primary(theme, status);
    let l = FormLook::of(theme);
    let checked = match status {
        checkbox::Status::Active { is_checked }
        | checkbox::Status::Hovered { is_checked }
        | checkbox::Status::Disabled { is_checked } => is_checked,
    };
    checkbox::Style {
        background: Background::Color(if checked { l.primary } else { l.field }),
        icon_color: l.primary_ink,
        border: Border {
            width: 1.0,
            radius: CHECKBOX_RADIUS.into(),
            color: if checked { l.primary } else { l.line_strong },
            ..Border::default()
        },
        text_color: base.text_color,
    }
}

/// `checkbox` style of a group box whose rows are partly ticked: drawn
/// checked, on the `selected` fill with an accent hairline, so it reads as
/// neither all nor none.
pub(crate) fn mixed_checkbox_style(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let l = FormLook::of(theme);
    checkbox::Style {
        background: Background::Color(l.selected),
        icon_color: l.selected_ink,
        border: Border {
            width: 1.0,
            radius: CHECKBOX_RADIUS.into(),
            color: l.accent,
            ..Border::default()
        },
        ..checkbox_style(theme, status)
    }
}

/// `scrollable` style of a dock panel: the thin Graphite scrollbar
/// ([`crate::styles::scrollbar_style`]) in the colours of `theme`.
pub(in crate::panels) fn scrollbar_style(
    theme: &Theme,
    status: scrollable::Status,
) -> scrollable::Style {
    let tokens = theme_tokens(FormLook::theme_id(theme));
    crate::styles::scrollbar_style(&tokens)(theme, status)
}

/// The one frame of a segmented control whose cells hold more than a label
/// (icons, tooltips, a disabled cell, a grid): `content` on the sunken fill,
/// inset by the cell gap. Text-only controls use [`signex_widgets::segmented`].
pub(in crate::panels) fn segmented_frame<'a>(
    content: impl Into<Element<'a, PanelMsg>>,
    width: Length,
) -> Element<'a, PanelMsg> {
    let content: Element<'a, PanelMsg> = content.into();
    container(content)
        .padding(crate::styles::Spacing::DEFAULT.xs)
        .width(width)
        .style(|theme: &Theme| container::Style {
            background: Some(Background::Color(FormLook::of(theme).sunken)),
            border: Border {
                radius: SEGMENT_FRAME_RADIUS.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// `cells` on [`segmented_frame`] at the full width, at most `max_columns`
/// to a line (`None`: as many as fit) and fewer when their labels need it.
pub(in crate::panels) fn segmented_row<'a>(
    cells: Vec<Element<'a, PanelMsg>>,
    max_columns: Option<usize>,
) -> Element<'a, PanelMsg> {
    let mut lines = signex_widgets::FitRow::new(cells)
        .spacing(crate::styles::Spacing::DEFAULT.xs)
        .fill(true);
    if let Some(columns) = max_columns {
        lines = lines.max_columns(columns.max(1));
    }
    segmented_frame(lines, Length::Fill)
}

/// One cell of a segmented control: `content` on the [`segment_cell`] look,
/// centred; `msg: None` takes no press and greys the text unless on.
pub(in crate::panels) fn segment_button<'a>(
    content: Element<'a, PanelMsg>,
    active: bool,
    msg: Option<PanelMsg>,
) -> Element<'a, PanelMsg> {
    let sp = crate::styles::Spacing::DEFAULT;
    let enabled = msg.is_some();
    // Sized by the `FitRow` around it: the content centres in what it gets.
    let cell = container(content).align_x(iced::alignment::Horizontal::Center);
    button(cell)
        .padding([sp.s, sp.xs])
        .on_press_maybe(msg)
        .style(move |theme: &Theme, status: iced::widget::button::Status| {
            let hovered = matches!(status, iced::widget::button::Status::Hovered);
            let mut style = segment_cell(theme, active, hovered && !active);
            if !enabled {
                style.text_color = FormLook::of(theme).ink4;
            }
            style
        })
        .boxed()
}

/// One cell of a Graphite segmented control: raised and bold-ink when on,
/// flat when off.
pub(in crate::panels) fn segment_cell(theme: &Theme, active: bool, hovered: bool) -> button::Style {
    let l = FormLook::of(theme);
    let fill = if active {
        Some(Background::Color(l.raised))
    } else if hovered {
        Some(Background::Color(Color {
            a: SEGMENT_HOVER_ALPHA,
            ..l.ink
        }))
    } else {
        None
    };
    button::Style {
        background: fill,
        text_color: if active { l.ink } else { l.ink3 },
        border: Border {
            radius: SEGMENT_RADIUS.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A justification cell and its dot, as ratios of the body text size
/// (22 px, 6 px and 8 px at a 12 px body, mockup row 44).
pub(in crate::panels) const ANCHOR_CELL_EM: f32 = 22.0 / 12.0;
const ANCHOR_DOT_EM: f32 = 6.0 / 12.0;
const ANCHOR_DOT_ON_EM: f32 = 8.0 / 12.0;

/// The 3 x 3 justification grid (mockup row 44): a sunken frame of dot
/// cells, `cells` row by row as (is the anchor, what a press sends). The
/// anchor's cell is raised with a shadow and an accent dot.
pub(in crate::panels) fn anchor_grid(
    cells: [[(bool, PanelMsg); 3]; 3],
) -> Element<'static, PanelMsg> {
    let gap = crate::styles::Spacing::DEFAULT.xs / 2.0;
    let mut grid = Column::<Element<'static, PanelMsg>>::new().spacing(gap);
    for line in cells {
        let mut cells_row = iced::widget::Row::<Element<'static, PanelMsg>>::new().spacing(gap);
        for (on, press) in line {
            cells_row = cells_row.push(anchor_cell(on, press));
        }
        grid = grid.push(cells_row.boxed());
    }
    container(grid)
        .padding(gap)
        .style(|theme: &Theme| container::Style {
            background: Some(Background::Color(FormLook::of(theme).sunken)),
            border: Border {
                radius: crate::styles::Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// One cell of [`anchor_grid`]: a line dot, or the raised, shadowed cell
/// with the larger accent dot when `on`.
fn anchor_cell(on: bool, press: PanelMsg) -> Element<'static, PanelMsg> {
    let dot = TS.body * if on { ANCHOR_DOT_ON_EM } else { ANCHOR_DOT_EM };
    let side = TS.body * ANCHOR_CELL_EM;
    let mark = container(Space::new())
        .width(dot)
        .height(dot)
        .style(move |theme: &Theme| {
            let l = FormLook::of(theme);
            container::Style {
                background: Some(Background::Color(if on { l.accent } else { l.line_strong })),
                border: Border {
                    radius: (dot / 2.0).into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }
        });
    button(container(mark).center(Length::Fill))
        .width(side)
        .height(side)
        .padding(0)
        .on_press(press)
        .style(move |theme: &Theme, _| {
            let shadow = if on {
                iced::Shadow {
                    color: resolve(&theme_tokens(FormLook::theme_id(theme))).shadow,
                    offset: iced::Vector::new(0.0, 1.0),
                    blur_radius: 2.0,
                }
            } else {
                iced::Shadow::default()
            };
            button::Style {
                background: on.then(|| Background::Color(FormLook::of(theme).raised)),
                border: Border {
                    radius: crate::styles::Radii::GRAPHITE.small.into(),
                    ..Border::default()
                },
                shadow,
                ..button::Style::default()
            }
        })
        .boxed()
}

/// Ghost button: transparent, hairline, radius 7; a neutral fill on hover
/// (#3245).
pub(crate) fn ghost_button(theme: &Theme, status: button::Status) -> button::Style {
    let l = FormLook::of(theme);
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: hovered.then_some(Background::Color(l.hover)),
        text_color: l.ink,
        border: Border {
            width: 1.0,
            radius: PROPERTY_FIELD_RADIUS.into(),
            color: l.line,
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Option tile of a Properties row (fill, placement, a class list): a ghost
/// button, the chosen one on the `selected` fill and ink with an accent
/// hairline.
pub(crate) fn option_tile(
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme, status| {
        let mut style = ghost_button(theme, status);
        if active {
            let l = FormLook::of(theme);
            style.background = Some(Background::Color(l.selected));
            style.text_color = l.selected_ink;
            style.border.color = l.accent;
        }
        style
    }
}

/// A value shown as a field that opens something when pressed (the canvas
/// font): field fill, hairline, ink text; the hairline strengthens on hover.
pub(crate) fn value_field_button(theme: &Theme, status: button::Status) -> button::Style {
    let l = FormLook::of(theme);
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(l.field)),
        text_color: l.ink,
        border: Border {
            width: 1.0,
            radius: PROPERTY_FIELD_RADIUS.into(),
            color: if hovered { l.line_strong } else { l.line },
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Section label of a Graphite form: uppercase, muted, at the page inset.
pub(in crate::panels) fn section_label<'a, 'b, M: 'a>(
    title: impl Into<signex_widgets::Label<'b>>,
    tokens: &ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'a, M> {
    let ink = resolve(tokens).ink4;
    let title = title.into();
    container(
        // raw: the title as given, upper-cased for the locale.
        text(raw(i18n.upper_for_display(title.as_str())))
            .size(TS.section)
            .color(ink),
    )
    .padding(iced::Padding {
        top: SECTION_TOP,
        right: SECTION_SIDE,
        bottom: SECTION_BOTTOM,
        left: SECTION_SIDE,
    })
    .width(Length::Fill)
    .boxed()
}

/// Collapsible-section header of a Graphite form: chevron plus the
/// uppercase label, no rule.
fn graphite_section_header<'a>(
    key: &str,
    title: &signex_i18n::Translatable,
    is_collapsed: bool,
    tokens: &ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Column<Element<'a, PanelMsg>> {
    Column::new()
        .spacing(0)
        .width(Length::Fill)
        .push(graphite_section_toggle(
            key,
            title,
            is_collapsed,
            tokens,
            i18n,
        ))
}

/// Insets of a Graphite section header's label: more air above than below.
const SECTION_TOP: f32 = 12.0;
const SECTION_BOTTOM: f32 = 6.0;
/// The property page's side inset, so section labels line up with the rows.
pub(in crate::panels) const SECTION_SIDE: f32 = super::PROPERTY_PAGE_INSET;

/// The clickable part of a Graphite section header: chevron and label,
/// toggling the section.
fn graphite_section_toggle<'a>(
    key: &str,
    title: &signex_i18n::Translatable,
    is_collapsed: bool,
    tokens: &ThemeTokens,
    i18n: &signex_i18n::I18n,
) -> Element<'a, PanelMsg> {
    let ink = resolve(tokens).ink4;
    let label = row![
        signex_widgets::chevron::chevron(!is_collapsed, TS.section, ink),
        // raw: the catalog title, upper-cased for the locale.
        text(raw(i18n.upper_for_display(&title.render(i18n))))
            .size(TS.section)
            .color(ink),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    let header = button(
        container(label)
            .padding(iced::Padding {
                top: SECTION_TOP,
                right: SECTION_SIDE,
                bottom: SECTION_BOTTOM,
                left: SECTION_SIDE,
            })
            .width(Length::Fill),
    )
    .padding(0)
    .width(Length::Fill)
    .on_press(PanelMsg::ToggleSection(key.to_string()))
    .style(|_: &Theme, _| button::Style::default());
    header.boxed()
}

impl PanelContext {
    /// A collapsible form section on the Graphite uppercase-label chrome;
    /// `title` is a catalog message, rendered here.
    pub(in crate::panels) fn collapsible<'a>(
        &self,
        key: &str,
        title: impl Into<signex_i18n::Translatable>,
        collapsed: &CollapsedSections,
        content: impl FnOnce() -> Column<Element<'a, PanelMsg>>,
    ) -> Column<Element<'a, PanelMsg>> {
        let is_collapsed = collapsed.contains(key);
        let title = title.into();
        let mut col = graphite_section_header(key, &title, is_collapsed, &self.tokens, &self.i18n);
        if !is_collapsed {
            col = col.push(content().boxed());
        }
        col
    }

    /// [`Self::collapsible`] with `action`, a small header button, at the
    /// right end of the header, level with the label.
    pub(in crate::panels) fn collapsible_with_action<'a>(
        &self,
        key: &str,
        title: impl Into<signex_i18n::Translatable>,
        collapsed: &CollapsedSections,
        action: Element<'a, PanelMsg>,
        content: impl FnOnce() -> Column<Element<'a, PanelMsg>>,
    ) -> Column<Element<'a, PanelMsg>> {
        let is_collapsed = collapsed.contains(key);
        let title = title.into();
        let toggle = graphite_section_toggle(key, &title, is_collapsed, &self.tokens, &self.i18n);
        // Centred on the label, which sits lower than the header's middle.
        let action = container(action)
            .padding(iced::Padding {
                top: SECTION_TOP - SECTION_BOTTOM,
                right: SECTION_SIDE,
                bottom: 0.0,
                left: 0.0,
            })
            .boxed();
        let header = row![toggle, action]
            .width(Length::Fill)
            .align_y(iced::Alignment::Center);
        let mut col = Column::new()
            .spacing(0)
            .width(Length::Fill)
            .push(header.boxed());
        if !is_collapsed {
            col = col.push(content().boxed());
        }
        col
    }
}
