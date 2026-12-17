//! Shared pieces of the per-kind Properties builders: the colours every
//! builder is handed, the selection-info lookups, and the row kit every
//! schematic Properties panel builds its rows from (epic #2523).

use super::super::*;

/// The colours a Properties builder draws with.
#[derive(Clone, Copy)]
pub(super) struct PanelStyle {
    pub muted: Color,
    pub primary: Color,
    pub border_c: Color,
    pub palette: PanelPalette,
}

/// Rotation, in degrees, read from the panel's display text (`90°`). A
/// missing, malformed or non-finite value reads as `0`. Pure: this runs
/// while the panel is built, so no refusal is logged here.
pub(super) fn rotation_degrees(text: &str) -> f64 {
    signex_types::numeric::parse_finite_f64(text.trim_end_matches('°')).unwrap_or(0.0)
}

/// An engine `Yes` / `No` value in `i18n`'s language. Any other value is
/// engine text with no catalog message yet and passes through (#2060).
pub(super) fn yes_no_shown(i18n: &signex_i18n::I18n, value: String) -> String {
    match value.as_str() {
        "Yes" => i18n.message_plain(signex_i18n::ids::PROPERTIES_YES, &[]),
        "No" => i18n.message_plain(signex_i18n::ids::PROPERTIES_NO, &[]),
        _ => value,
    }
}

/// The row `key` of a selection's info, empty when the selection has none.
pub(super) fn info_row(info: &[(String, String)], key: &str) -> String {
    info.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

/// The horizontal justification row of a selection (#2024): the one lookup
/// every label, text note and symbol field panel shows it from.
pub(super) fn justify_h_row(info: &[(String, String)]) -> String {
    info_row(info, signex_engine::info_keys::JUSTIFY_H)
}

/// The vertical justification row of a selection (#2024).
pub(super) fn justify_v_row(info: &[(String, String)]) -> String {
    info_row(info, signex_engine::info_keys::JUSTIFY_V)
}

/// The justification a Properties row reports (`info_keys::JUSTIFY_H`).
pub(super) fn h_align_from_row(row: &str) -> signex_types::schematic::HAlign {
    use signex_types::schematic::HAlign;
    match row {
        "Left" => HAlign::Left,
        "Right" => HAlign::Right,
        _ => HAlign::Center,
    }
}

// ── The row kit (epic #2523) ──
//
// A row is a fixed label column and a control: a value field with its axis
// tag and unit inside, an X / Y or W / H pair, the 4-step Rotation control, a
// sunken read-only value, a checkbox grid. Sizes are Graphite's at a 12 px
// body, kept as ratios of the type scale; colours come from the form look.

use crate::kit::form::{ink3, ink4};
use crate::panels::form_look;
use crate::styles::{Spacing, TypeScale};
use iced::widget::{Row, stack};
use iced::{Alignment, Padding};
use signex_i18n::{I18n, Localized, Translatable, UserText, ids, t};
use signex_widgets::{CheckboxLabel, Label, SegmentedStyle};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Room an axis tag (X, Y, W, H) takes inside a field, in captions.
const AXIS_EM: f32 = 1.0;
/// Text size of a field's unit tag: the smallest step, so a seven-character
/// value fits beside it in a pair at the default dock (mockup row 43).
const UNIT_SIZE: f32 = TS.badge;
/// Room a unit (mm, mil, pt) takes inside a field, in [`UNIT_SIZE`]s.
const UNIT_EM: f32 = 1.8;
/// Room a seven-character value (`110.940`) takes in the mono face, in
/// bodies: seven advances of 0.6.
const PAIR_VALUE_EM: f32 = 4.2;
/// Narrowest a field of a pair gets beside its partner: the tags, their
/// insets and a seven-character value. Below it the pair stacks.
pub(in crate::panels) const PAIR_FIELD_MIN: f32 =
    TS.caption * AXIS_EM + UNIT_SIZE * UNIT_EM + 2.0 * SP.s + 2.0 * SP.xs + TS.body * PAIR_VALUE_EM;
/// Height of a count pill, as a ratio of the body size (16 px at 12 px).
const PILL_HEIGHT_EM: f32 = 16.0 / 12.0;
/// Side padding of a count pill (6 px at 12 px).
const PILL_PAD_EM: f32 = 6.0 / 12.0;
/// Section header padding, as the form look's: 12 px around (one body
/// size at 12 px), 6 px below.
const SECTION_PAD_EM: f32 = 1.0;
const SECTION_PAD_BOTTOM_EM: f32 = 6.0 / 12.0;

pub(in crate::panels) use crate::panels::rotation_steps::{
    ROTATION_STEPS, nearest_rotation_step as rotation_step,
};

/// How a rotation step reads: `90°`.
pub(in crate::panels) fn rotation_step_label(i18n: &I18n, degrees: f64) -> Localized {
    t!(i18n, ids::PROPERTIES_ROTATION_STEP, "degrees" => format!("{degrees:.0}"))
}

/// The unit symbol shown at the right of a length field.
pub(in crate::panels) fn unit_suffix(i18n: &I18n, unit: signex_types::coord::Unit) -> Localized {
    t!(i18n, ids::PROPERTIES_UNIT_SUFFIX, "unit" => unit.to_string())
}

pub(super) fn mono() -> iced::Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// The label cell of a row: the fixed label column in the third ink, cut
/// with an ellipsis rather than wrapped.
pub(in crate::panels) fn row_label<'a>(label: impl Into<Label<'a>>) -> Element<'a, PanelMsg> {
    container(
        text(label)
            .size(TS.body)
            .style(ink3)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
    )
    .width(PROPERTY_LABEL_COLUMN)
    .clip(true)
    .boxed()
}

/// A row: the label column, then `control` in the field column.
pub(in crate::panels) fn labelled_row<'a>(
    label: impl Into<Label<'a>>,
    control: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    row_of(row_label(label), control, Alignment::Center)
}

/// Inset over a top-aligned row's label, in bodies (5 px at a 12 px body,
/// mockup row 44 `.fr.top`).
pub(super) const TOP_LABEL_INSET_EM: f32 = 5.0 / 12.0;

/// [`labelled_row`] for a control taller than a line: the label sits at
/// the control's top, not its middle (mockup row 44).
pub(in crate::panels) fn labelled_row_top<'a>(
    label: impl Into<Label<'a>>,
    control: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    let label = container(row_label(label)).padding(iced::Padding {
        top: TS.body * TOP_LABEL_INSET_EM,
        ..iced::Padding::ZERO
    });
    row_of(label.boxed(), control, Alignment::Start)
}

/// The label column and the field column, aligned `align`.
fn row_of<'a>(
    label: Element<'a, PanelMsg>,
    control: Element<'a, PanelMsg>,
    align: Alignment,
) -> Element<'a, PanelMsg> {
    crate::kit::property_row(label, control, align, SP.m)
}

/// Two controls side by side in one row (X / Y, W / H, size and style).
pub(in crate::panels) fn pair_row<'a>(
    label: impl Into<Label<'a>>,
    first: Element<'a, PanelMsg>,
    second: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    labelled_row(label, pair_controls(first, second))
}

/// [`pair_row`] without the label.
pub(in crate::panels) fn pair_controls<'a>(
    first: Element<'a, PanelMsg>,
    second: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    pair_line(first, second, PAIR_FIELD_MIN)
}

/// Two fields sharing a line while each gets `min_field`, else one above
/// the other at the full width, so a value is never squeezed out of sight.
pub(in crate::panels) fn pair_line<'a>(
    first: Element<'a, PanelMsg>,
    second: Element<'a, PanelMsg>,
    min_field: f32,
) -> Element<'a, PanelMsg> {
    signex_widgets::FitRow::new(vec![first, second])
        .spacing(SP.s)
        .fill(true)
        .cell_floor(min_field)
        .into()
}

/// The left and right text insets of a field with these tags.
pub(super) fn field_insets(has_axis: bool, has_unit: bool) -> (f32, f32) {
    let tag = |is_shown: bool, room: f32| if is_shown { room + SP.xs } else { 0.0 };
    (
        SP.s + tag(has_axis, TS.caption * AXIS_EM),
        SP.s + tag(has_unit, UNIT_SIZE * UNIT_EM),
    )
}

/// The axis tag and the unit drawn over a field, left and right.
pub(super) fn field_tags<'a>(
    axis: Option<Label<'a>>,
    unit: Option<Label<'a>>,
) -> Element<'a, PanelMsg> {
    let mut tags = Row::<Element<'a, PanelMsg>>::new()
        .align_y(Alignment::Center)
        .height(Length::Fill)
        .padding(crate::kit::inset::horizontal(SP.s));
    if let Some(axis) = axis {
        tags = tags.push(text(axis).size(TS.caption).style(ink4).boxed());
    }
    tags = tags.push(Space::new().width(Length::Fill).boxed());
    if let Some(unit) = unit {
        tags = tags.push(text(unit).size(UNIT_SIZE).style(ink4).boxed());
    }
    tags.boxed()
}

/// An editable value field with an optional axis tag at the left and unit
/// at the right, inside the field. Typing reports each keystroke, Enter
/// submits; the field keeps the form look's hairline and focus border.
pub(in crate::panels) fn unit_input<'a>(
    axis: Option<Label<'a>>,
    value: String,
    unit: Option<Label<'a>>,
    on_input: impl Fn(String) -> PanelMsg + 'a,
    on_submit: PanelMsg,
) -> Element<'a, PanelMsg> {
    let (left, right) = field_insets(axis.is_some(), unit.is_some());
    let input = signex_widgets::text_input(UserText::new(String::new()), value)
        .on_input(on_input)
        .on_submit(on_submit)
        .size(TS.body)
        .font(mono())
        .padding(Padding {
            top: SP.s,
            bottom: SP.s,
            left,
            right,
        })
        .style(form_look::text_input_style)
        .width(Length::Fill);
    // The tags lie on top; text never captures, so the field gets every press.
    let field = stack![input, field_tags(axis, unit)].width(Length::Fill);
    // The keypad's decimal key types `.` on a comma layout too (#2182).
    signex_widgets::numpad_point::numpad_point(field.boxed())
}

/// A read-only value: sunken, in the third ink, with an optional axis tag
/// and the unit at the right (Length, a locked position).
pub(in crate::panels) fn sunken_value<'a>(
    axis: Option<Label<'a>>,
    value: String,
    unit: Option<Label<'a>>,
) -> Element<'a, PanelMsg> {
    let mut content = Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .align_y(Alignment::Center);
    if let Some(axis) = axis {
        content = content.push(text(axis).size(TS.caption).style(ink4).boxed());
    }
    // The value is a reading of the design, not catalog text.
    content = content.push(
        text(UserText::new(value))
            .size(TS.body)
            .font(mono())
            .style(ink3)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End)
            .width(Length::Fill)
            .boxed(),
    );
    if let Some(unit) = unit {
        content = content.push(text(unit).size(UNIT_SIZE).style(ink4).boxed());
    }
    container(content)
        .padding(SP.s)
        .width(Length::Fill)
        .style(form_look::read_only_value)
        .boxed()
}

/// The segmented-control look of the form: sunken track, raised chip, the
/// caption size of the mockup's small control, segments sharing the width.
pub(in crate::panels) fn segmented_style(tokens: &ThemeTokens) -> SegmentedStyle {
    let r = crate::styles::tokens::resolve(tokens);
    r.segmented(TS.caption).fill_width(true)
}

/// The Rotation control: 0° / 90° / 180° / 270°, the stored angle shown as
/// its nearest step; a pick reports the step in degrees.
pub(in crate::panels) fn rotation_control<'a>(
    i18n: &I18n,
    tokens: &ThemeTokens,
    degrees: f64,
    on_pick: impl Fn(f64) -> PanelMsg + 'a,
) -> Element<'a, PanelMsg> {
    let options = ROTATION_STEPS.map(|step| (step, Label::from(rotation_step_label(i18n, step))));
    signex_widgets::segmented(
        options,
        rotation_step(degrees),
        segmented_style(tokens),
        on_pick,
    )
}

/// The Rotation row: the 4-step control, or the step as a sunken value
/// while the object is locked.
pub(in crate::panels) fn rotation_row<'a>(
    i18n: &I18n,
    tokens: &ThemeTokens,
    degrees: f64,
    is_locked: bool,
    on_pick: impl Fn(f64) -> PanelMsg + 'a,
) -> Element<'a, PanelMsg> {
    let label = t!(i18n, ids::PANELS_PLACED_ROTATION);
    if is_locked {
        let step = rotation_step_label(i18n, rotation_step(degrees));
        return labelled_row(label, sunken_value(None, step.to_string(), None));
    }
    labelled_row(label, rotation_control(i18n, tokens, degrees, on_pick))
}

/// A small count pill beside a section title: sunken, third ink.
pub(in crate::panels) fn count_pill<'a>(i18n: &I18n, count: usize) -> Element<'a, PanelMsg> {
    let count = u32::try_from(count).unwrap_or(u32::MAX);
    // The count in the locale's digits.
    let shown = UserText::new(signex_widgets::chips::count_text(i18n, count));
    container(
        text(shown)
            .size(TS.caption)
            .style(ink3)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .height(TS.body * PILL_HEIGHT_EM)
    .padding(crate::kit::inset::horizontal(TS.body * PILL_PAD_EM))
    .align_y(iced::alignment::Vertical::Center)
    .style(crate::kit::form::count_pill)
    .boxed()
}

/// A collapsible section whose header carries a count pill (Parameters 4,
/// Pins 2): the chevron, the uppercase title, the pill; `None` draws no pill.
#[allow(
    dead_code,
    reason = "row kit of epic #2523; the g1 Properties units adopt it"
)]
pub(in crate::panels) fn counted_section<'a>(
    ctx: &PanelContext,
    key: &str,
    title: impl Into<Translatable>,
    count: Option<usize>,
    content: impl FnOnce() -> Column<Element<'a, PanelMsg>>,
) -> Column<Element<'a, PanelMsg>> {
    let is_collapsed = ctx.collapsed_sections.contains(key);
    let ink = crate::styles::tokens::resolve(&ctx.tokens).ink4;
    let title = title.into().render(&*ctx.i18n);
    // The catalog title, upper-cased for the locale.
    let shown = UserText::new(ctx.i18n.upper_for_display(&title));
    let mut label = Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.s + SP.xs)
        .align_y(Alignment::Center)
        .push(signex_widgets::chevron::chevron(!is_collapsed, TS.section, ink).boxed())
        .push(text(shown).size(TS.section).color(ink).boxed());
    if let Some(count) = count {
        label = label.push(count_pill(&ctx.i18n, count));
    }
    let pad = TS.body * SECTION_PAD_EM;
    let header = button(container(label).width(Length::Fill).padding(Padding {
        top: pad,
        right: pad,
        bottom: TS.body * SECTION_PAD_BOTTOM_EM,
        left: pad,
    }))
    .padding(Padding::ZERO)
    .width(Length::Fill)
    .on_press(PanelMsg::ToggleSection(key.to_string()))
    .style(crate::kit::button::bare);
    let mut col = Column::new().width(Length::Fill).push(header.boxed());
    if !is_collapsed {
        col = col.push(content().boxed());
    }
    col
}

/// One checkbox with its label beside it.
pub(in crate::panels) fn check_item<'a>(
    label: impl Into<Label<'a>>,
    is_checked: bool,
    on_toggle: PanelMsg,
) -> Element<'a, PanelMsg> {
    signex_widgets::checkbox(is_checked)
        .labelled(label)
        .on_toggle(move |_| on_toggle.clone())
        .size(TS.heading)
        .spacing(SP.m)
        .text_size(TS.body)
        .style(form_look::checkbox_style)
        .width(Length::Fill)
        .boxed()
}

/// Checkboxes two to a row (Mirror X / Mirror Y, Locked / DNP).
#[allow(
    dead_code,
    reason = "row kit of epic #2523; the g1 Properties units adopt it"
)]
pub(in crate::panels) fn check_grid<'a>(
    items: Vec<(Localized, bool, PanelMsg)>,
) -> Element<'a, PanelMsg> {
    let mut grid = Column::<Element<'a, PanelMsg>>::new().spacing(SP.xs);
    let mut items = items.into_iter();
    while let Some((label, is_checked, msg)) = items.next() {
        let mut pair = Row::<Element<'a, PanelMsg>>::new()
            .spacing(SP.m)
            .push(check_item(label, is_checked, msg));
        pair = match items.next() {
            Some((label, is_checked, msg)) => pair.push(check_item(label, is_checked, msg)),
            None => pair.push(Space::new().width(Length::Fill).boxed()),
        };
        grid = grid.push(pair.boxed());
    }
    container(grid)
        .padding([SP.xs, TS.body * SECTION_PAD_EM])
        .width(Length::Fill)
        .boxed()
}

/// The State section with its Locked box, the last section of a placed
/// object's Properties.
pub(in crate::panels) fn push_state_section<'a>(
    col: Column<Element<'a, PanelMsg>>,
    ctx: &'a PanelContext,
    is_locked: bool,
    on_toggle: PanelMsg,
) -> Column<Element<'a, PanelMsg>> {
    col.push(
        ctx.collapsible(
            "sel_state",
            ids::PROPERTIES_SECTION_STATE,
            &ctx.collapsed_sections,
            move || {
                let locked = t!(ctx.i18n, ids::PROPERTIES_LOCKED);
                Column::new().width(Length::Fill).push(
                    container(check_item(locked, is_locked, on_toggle))
                        .padding([SP.xs, TS.body * SECTION_PAD_EM])
                        .width(Length::Fill)
                        .boxed(),
                )
            },
        )
        .boxed(),
    )
}

#[cfg(test)]
mod kit_tests {
    use super::*;

    #[test]
    fn a_stored_angle_shows_as_its_nearest_quarter_turn() {
        assert_eq!(rotation_step(0.0), 0.0);
        assert_eq!(rotation_step(89.9999), 90.0);
        assert_eq!(rotation_step(181.0), 180.0);
        assert_eq!(rotation_step(-90.0), 270.0);
        assert_eq!(rotation_step(359.0), 0.0);
        assert_eq!(rotation_step(f64::NAN), 0.0);
    }

    #[test]
    fn every_step_is_a_stored_angle_that_maps_to_itself() {
        for step in ROTATION_STEPS {
            assert_eq!(rotation_step(step), step);
        }
    }

    #[test]
    fn a_step_reads_as_degrees_with_the_degree_sign() {
        let en = I18n::en_us();
        let shown = rotation_step_label(&en, 270.0)
            .to_string()
            .replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(shown, "270°");
    }

    /// A pick on the Rotation control hands back the stored degrees of
    /// that step: a press on the 180° segment reports 180.
    #[test]
    fn a_rotation_segment_reports_its_degrees() {
        use crate::layout_probe::{lay_out_texts, messages_for_events};
        let en = I18n::en_us();
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteDark);
        let size = iced::Size::new(240.0, 40.0);
        let control = || {
            rotation_control(&en, &tokens, 0.0, |deg| {
                PanelMsg::SetPrePlacementRotation(deg)
            })
        };
        let shown = lay_out_texts(control(), size);
        let at = shown
            .iter()
            .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == "180°")
            .expect("the 180° segment");
        let centre = iced::Point::new(
            at.bounds.x + at.bounds.width / 2.0,
            at.bounds.y + at.bounds.height / 2.0,
        );
        let press = [
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)),
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Left,
            )),
        ];
        let picked: Vec<f64> = messages_for_events(control(), size, centre, &press)
            .into_iter()
            .filter_map(|m| match m {
                PanelMsg::SetPrePlacementRotation(deg) => Some(deg),
                _ => None,
            })
            .collect();
        assert_eq!(picked, [180.0]);
    }

    /// #2182: a unit field (Position, Size, a note's lengths) takes the
    /// keypad's decimal key as `.` on a comma layout.
    #[test]
    fn the_keypad_decimal_key_types_a_point_in_a_unit_field() {
        use crate::keypad_probe::{keypad_decimal_into, last_typed};
        let messages = keypad_decimal_into(|| {
            unit_input(
                Some(Label::from(UserText::new("X".to_string()))),
                "1".to_string(),
                Some(Label::from(UserText::new("mm".to_string()))),
                PanelMsg::FpEditorSetNextPadSizeX,
                PanelMsg::Noop,
            )
        });
        let typed = last_typed(messages, |m| match m {
            PanelMsg::FpEditorSetNextPadSizeX(text) => Some(text),
            _ => None,
        });
        assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
    }
}
