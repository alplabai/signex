//! The Properties panels of the Bezier, dimension and table drawings
//! (#1267, #1300): their messages, the half-typed text of their boxes, and
//! the Graphite rows they share (label | control, X/Y pair, segmented
//! choice, dropdown, check, collapsible section).

use iced::widget::text::Wrapping;
use iced::widget::{Column, container, pick_list, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{Localized, MessageId, t};
use signex_types::schematic::SchDrawing;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::{Label, button, checkbox, text, text_input};

use super::super::{PROPERTY_LABEL_COLUMN, PanelContext, PanelMsg, form_look};
use crate::app::sch_tables::{AnnotationEdit, Axis, table_padding_holds, table_text_size_holds};
use crate::choice::Choice;
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

pub(super) const TS: TypeScale = TypeScale::DEFAULT;
pub(super) const SP: Spacing = Spacing::DEFAULT;

/// A typed box of an annotation drawing's Properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnnotationField {
    /// A Bezier point (0 start, 1 C1, 2 C2, 3 end).
    BezierPoint(u8, Axis),
    /// A dimension's first (`false`) or second point.
    DimensionPoint(bool, Axis),
    OverrideText,
    TableTextSize,
    TableCellPadding,
    /// A curve's centre (#1267).
    CurveCenter(Axis),
    /// A curve's X or Y radius.
    CurveRadius(Axis),
    /// An arc's start (`false`) or end angle.
    CurveAngle(bool),
    /// A round rectangle's first (`false`) or opposite corner.
    CurveCorner(bool, Axis),
    CornerRadius,
}

impl AnnotationField {
    /// The edit typed `text` gives; `None` while it does not parse. A Y is
    /// typed from the page origin and `page_y` turns it into a sheet Y.
    pub fn edit(self, text: &str, page_y: impl Fn(f64) -> f64) -> Option<AnnotationEdit> {
        let number = || crate::numeric_field::parse_field_f64(text);
        let coordinate = |axis: Axis| {
            number().map(|v| match axis {
                Axis::X => v,
                Axis::Y => page_y(v),
            })
        };
        Some(match self {
            Self::BezierPoint(i, axis) => {
                AnnotationEdit::BezierPoint(usize::from(i), axis, coordinate(axis)?)
            }
            Self::DimensionPoint(second, axis) => {
                AnnotationEdit::DimensionPoint(second, axis, coordinate(axis)?)
            }
            Self::OverrideText => AnnotationEdit::OverrideText(text.to_string()),
            Self::TableTextSize => AnnotationEdit::TableTextSize(number()?),
            Self::TableCellPadding => AnnotationEdit::TableCellPadding(number()?),
            Self::CurveCenter(axis) => AnnotationEdit::CurveCenter(axis, coordinate(axis)?),
            Self::CurveRadius(axis) => AnnotationEdit::CurveRadius(axis, number()?),
            Self::CurveAngle(end) => AnnotationEdit::CurveAngle(end, number()?),
            Self::CurveCorner(second, axis) => {
                AnnotationEdit::CurveCorner(second, axis, coordinate(axis)?)
            }
            Self::CornerRadius => AnnotationEdit::CornerRadius(number()?),
        })
    }

    /// Whether a table style box holds text the table refuses (#2792).
    fn refuses(self, text: &str) -> bool {
        let number = signex_types::numeric::parse_finite_f64(text).ok();
        match self {
            Self::TableTextSize => !number.is_some_and(table_text_size_holds),
            Self::TableCellPadding => !number.is_some_and(table_padding_holds),
            Self::CurveRadius(_) => {
                !number.is_some_and(|v| v >= signex_types::schematic::MIN_CURVE_SIZE_MM)
            }
            Self::CornerRadius => !number.is_some_and(|v| v >= 0.0),
            Self::BezierPoint(..)
            | Self::DimensionPoint(..)
            | Self::OverrideText
            | Self::CurveCenter(_)
            | Self::CurveAngle(_)
            | Self::CurveCorner(..) => false,
        }
    }
}

/// What happened in the Properties of a Bezier, dimension or table.
#[derive(Debug, Clone)]
pub enum AnnotationPanelMsg {
    /// A keystroke in a box: kept as a draft, applied once it parses.
    FieldTyped(AnnotationField, String),
    /// Enter in a box: the draft is dropped and the box shows the stored
    /// value, except text the paused dimension form refuses, which stays.
    FieldSubmitted(AnnotationField),
    /// A choice was picked (segment, dropdown, checkbox).
    Picked(AnnotationEdit),
    /// Esc was pressed in the paused dimension tool's focused Override box.
    OverrideEscaped,
    CsvImportRequested,
    CsvExportRequested,
    /// A row or button of Properties ▸ Image (#1116).
    Image(crate::app::images::ImagePanelMsg),
    /// A row of Properties ▸ Timing Diagram (#3522 W5).
    Timing(crate::app::timing::TimingPanelMsg),
}

/// The Properties state of the selected annotation drawing.
#[derive(Debug, Clone, Default)]
pub struct AnnotationPanelState {
    /// The box being typed in: the drawing, the field and its raw text.
    pub draft: Option<(uuid::Uuid, AnnotationField, String)>,
    /// The parts on the active sheet, for a pin table's Component list.
    pub designators: Vec<String>,
    /// The selected table's part is gone from the sheet.
    pub source_missing: bool,
    /// The armed dimension tool's form; it takes Properties while set.
    pub dimension_tool: Option<Box<DimensionToolForm>>,
    /// A sheet tool is paused in another window: the tool's form here is
    /// read-only (#2842).
    pub is_tool_paused_elsewhere: bool,
    /// No placement tool is armed: the stored pre-placement form keeps its
    /// values for the next placement and does not take Properties.
    pub is_placement_form_idle: bool,
    /// Lanes and nets of the selected timing diagram (#3522 W6).
    pub timing_lanes: Option<std::sync::Arc<super::timing_lanes::TimingLanesView>>,
    /// The selected image's draft and file facts (#1116).
    pub image: super::image::ImagePanelState,
    /// The selected timing diagram's Source field and drafts (#3522 W5).
    pub timing: super::timing_state::TimingPanelState,
}

impl AnnotationPanelState {
    /// Whether `typed` in the paused dimension form's `field` does not read
    /// (mockup row 157). The drawing `id` of the tool's form is nil.
    pub(crate) fn paused_form_refuses(
        &self,
        id: uuid::Uuid,
        field: AnnotationField,
        typed: &str,
    ) -> bool {
        id.is_nil()
            && self.dimension_tool.as_ref().is_some_and(|f| f.is_paused)
            && field.edit(typed, |y| y).is_none()
    }
}

/// Widget id of the Override box in the paused dimension tool's form.
pub const DIMENSION_OVERRIDE_INPUT: &str = "signex.dimension_tool.override";

/// Section key of the dimension form's Text section, which holds that box.
pub const DIMENSION_TEXT_SECTION: &str = "dimension_text";

/// What Properties shows for the armed dimension tool (mockup row 157).
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionToolForm {
    /// The next dimension; a point not clicked yet holds a sample.
    pub dimension: signex_types::schematic::SchDimension,
    pub is_aligned: bool,
    pub has_from: bool,
    pub has_to: bool,
    /// From is clicked and To follows the pointer until the second click.
    pub is_to_following: bool,
    /// Tab paused the tool: the Override box takes typing while it is off.
    pub is_paused: bool,
    /// Another window holds the dimension under way: this form's Override
    /// box is read-only, with the look it has during a pause elsewhere
    /// (#2842).
    pub is_held_elsewhere: bool,
}

/// The armed dimension tool's form, scrolling in the panel.
pub(in crate::panels) fn view_dimension_tool_properties<'a>(
    ctx: &'a PanelContext,
    form: &DimensionToolForm,
) -> Element<'a, PanelMsg> {
    // The pane scroller wraps this (`panel_body`).
    super::dimension::view_dimension_tool(ctx, form)
}

/// The Properties of the selected Bezier, dimension or table; `None` for
/// any other selection.
pub(super) fn view_annotation_properties<'a>(
    ctx: &'a PanelContext,
) -> Option<Element<'a, PanelMsg>> {
    let drawing = ctx.selected_drawing.as_ref()?;
    match drawing {
        SchDrawing::Bezier(b) => Some(super::bezier::view_bezier_properties(
            ctx,
            drawing,
            b,
            |y| ctx.shown_y(y),
        )),
        SchDrawing::Dimension(d) => {
            Some(super::dimension::view_dimension_properties(ctx, drawing, d))
        }
        SchDrawing::Table(t) => Some(super::table::view_table_properties(ctx, drawing, t)),
        SchDrawing::Image(i) => Some(super::image::view_image_properties(ctx, i)),
        SchDrawing::Curve(c) => Some(super::curve::view_curve_properties(ctx, drawing, c)),
        SchDrawing::TimingDiagram(t) => Some(super::timing::view_timing_properties(ctx, t)),
        SchDrawing::Line { .. }
        | SchDrawing::Rect { .. }
        | SchDrawing::Circle { .. }
        | SchDrawing::Arc { .. }
        | SchDrawing::Polyline { .. } => None,
    }
}

pub(super) fn msg(m: AnnotationPanelMsg) -> PanelMsg {
    PanelMsg::Annotation(m)
}

pub(super) fn picked(edit: AnnotationEdit) -> PanelMsg {
    msg(AnnotationPanelMsg::Picked(edit))
}

/// The panel context with the shared row builders.
pub(super) struct Rows<'a> {
    pub ctx: &'a PanelContext,
    pub id: uuid::Uuid,
}

impl<'a> Rows<'a> {
    pub fn new(ctx: &'a PanelContext, drawing: &SchDrawing) -> Self {
        Self {
            ctx,
            id: drawing.uuid(),
        }
    }

    pub fn t(&self, id: MessageId) -> Localized {
        t!(self.ctx.i18n, id)
    }

    fn muted(&self) -> iced::Color {
        resolve(&self.ctx.tokens).ink3
    }

    pub fn faint(&self) -> iced::Color {
        resolve(&self.ctx.tokens).ink4
    }

    pub fn ink(&self) -> iced::Color {
        ti(self.ctx.tokens.text)
    }

    /// The header: the drawing's icon, its kind in bold and a caption.
    pub fn header(
        &self,
        icon: iced::widget::svg::Handle,
        title: Localized,
        caption: impl Into<Label<'a>>,
    ) -> Element<'a, PanelMsg> {
        let title = text(title)
            .size(TS.body)
            .color(self.ink())
            .font(iced::Font {
                weight: iced::font::Weight::Semibold,
                ..signex_widgets::ui_font::regular()
            });
        let caption = text(caption).size(TS.caption).color(self.faint());
        container(
            row![
                iced::widget::svg(icon).width(TS.heading).height(TS.heading),
                iced::widget::column![title, caption].spacing(crate::kit::metrics::STEP_XS_HALF),
            ]
            .spacing(SP.m)
            .align_y(Alignment::Center),
        )
        .padding([SP.s, SP.l])
        .width(Length::Fill)
        .boxed()
    }

    /// A collapsible section of `rows`.
    pub fn section(
        &self,
        key: &'static str,
        title: MessageId,
        rows: Vec<Element<'a, PanelMsg>>,
    ) -> Element<'a, PanelMsg> {
        let ctx = self.ctx;
        ctx.collapsible(key, title, &ctx.collapsed_sections, move || {
            Column::with_children(rows)
                .spacing(SP.xs)
                .width(Length::Fill)
        })
        .boxed()
    }

    /// Label | content: the Graphite property row.
    pub fn field(&self, label: Localized, content: Element<'a, PanelMsg>) -> Element<'a, PanelMsg> {
        let label = text(label)
            .size(TS.body)
            .color(self.muted())
            .wrapping(Wrapping::None);
        container(
            row![
                container(label).width(PROPERTY_LABEL_COLUMN).clip(true),
                container(content).width(Length::Fill),
            ]
            .spacing(SP.m)
            .align_y(Alignment::Center),
        )
        .padding([SP.xs, SP.l])
        .width(Length::Fill)
        .boxed()
    }

    /// A muted note line.
    pub fn note(&self, line: impl Into<Label<'a>>) -> Element<'a, PanelMsg> {
        container(text(line).size(TS.caption).color(self.faint()))
            .padding([SP.s, SP.l])
            .width(Length::Fill)
            .boxed()
    }

    /// A box showing `value` or its draft; typing applies once it parses.
    pub fn input(&self, field: AnnotationField, value: String) -> Element<'a, PanelMsg> {
        // On whole pixels, so the 1 px refused border is drawn crisp.
        let input = crate::styles::pixel_snap(self.input_box(field, value, String::new()).boxed());
        // Every field but the override text is a number: the keypad's
        // decimal key types `.` on a comma layout too (#2182).
        if field == AnnotationField::OverrideText {
            input
        } else {
            signex_widgets::numpad_point::numpad_point(input)
        }
    }

    /// The paused tool's Override box: empty until typed in, with the
    /// measured value showing as its placeholder.
    pub fn override_tool_input(&self, value: String, measured: String) -> Element<'a, PanelMsg> {
        let input = crate::styles::pixel_snap(
            self.input_box(AnnotationField::OverrideText, value, measured)
                .id(iced::widget::Id::new(DIMENSION_OVERRIDE_INPUT))
                .boxed(),
        );
        signex_widgets::focused_escape::FocusedEscape::new(
            input,
            msg(AnnotationPanelMsg::OverrideEscaped),
        )
        .into()
    }

    fn input_box(
        &self,
        field: AnnotationField,
        value: String,
        placeholder: String,
    ) -> iced::widget::TextInput<'a, PanelMsg> {
        let draft = match &self.ctx.annotation.draft {
            Some((id, f, draft)) if *id == self.id && *f == field => Some(draft.clone()),
            _ => None,
        };
        let error = draft
            .as_deref()
            .filter(|typed| {
                field.refuses(typed)
                    || self
                        .ctx
                        .annotation
                        .paused_form_refuses(self.id, field, typed)
            })
            .map(|_| ti(self.ctx.tokens.error));
        let shown = draft.unwrap_or(value);
        text_input(signex_i18n::UserText::new(placeholder), shown)
            .size(TS.body)
            .padding([SP.xs, SP.s])
            .on_input(move |s| msg(AnnotationPanelMsg::FieldTyped(field, s)))
            .on_submit(msg(AnnotationPanelMsg::FieldSubmitted(field)))
            .style(form_look::refusable_input_style(error))
            .width(Length::Fill)
    }

    /// `prefix` (X, Y) beside a box.
    fn prefixed(
        &self,
        prefix: MessageId,
        field: AnnotationField,
        value: String,
    ) -> Element<'a, PanelMsg> {
        row![
            text(self.t(prefix)).size(TS.caption).color(self.faint()),
            self.input(field, value),
        ]
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .boxed()
    }

    /// A point as an X and a Y box (mm, Y from the page origin).
    pub fn point(
        &self,
        label: Localized,
        fields: (AnnotationField, AnnotationField),
        (x, y): (f64, f64),
    ) -> Element<'a, PanelMsg> {
        let pair = row![
            self.prefixed(
                signex_i18n::ids::PROPERTIES_ANNOTATION_X,
                fields.0,
                format!("{x:.2}")
            ),
            self.prefixed(
                signex_i18n::ids::PROPERTIES_ANNOTATION_Y,
                fields.1,
                format!("{y:.2}")
            ),
        ]
        .spacing(SP.s)
        .width(Length::Fill);
        self.field(label, pair.boxed())
    }

    /// A point with nothing to edit yet: two empty boxes that take no text.
    pub fn blank_point(&self, label: Localized) -> Element<'a, PanelMsg> {
        self.read_only_point(label, None)
    }

    /// A point in two boxes that take no text; `None` leaves them blank.
    pub fn read_only_point(
        &self,
        label: Localized,
        at: Option<(f64, f64)>,
    ) -> Element<'a, PanelMsg> {
        let shown = |v: Option<f64>| v.map(|v| format!("{v:.2}")).unwrap_or_default();
        let cell = |prefix: MessageId, value: String| -> Element<'a, PanelMsg> {
            row![
                text(self.t(prefix)).size(TS.caption).color(self.faint()),
                text_input(signex_i18n::UserText::new(String::new()), value)
                    .size(TS.body)
                    .padding([SP.xs, SP.s])
                    .style(form_look::refusable_input_style(None))
                    .width(Length::Fill),
            ]
            .spacing(SP.xs)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .boxed()
        };
        let pair = row![
            cell(
                signex_i18n::ids::PROPERTIES_ANNOTATION_X,
                shown(at.map(|p| p.0))
            ),
            cell(
                signex_i18n::ids::PROPERTIES_ANNOTATION_Y,
                shown(at.map(|p| p.1))
            ),
        ]
        .spacing(SP.s)
        .width(Length::Fill);
        self.field(label, pair.boxed())
    }

    /// A segmented control: one cell per `(label, is chosen, edit)`. Caption
    /// text and the narrow side padding, as the other Properties segmented
    /// rows, so every annotation picker (Dimension Direction, Units and
    /// Precision, Table Borders, Bezier Style, Curve Fill) stays on one line
    /// at the default dock (mockup row 157, #3460).
    pub fn segmented(
        &self,
        options: Vec<(MessageId, bool, AnnotationEdit)>,
    ) -> Element<'a, PanelMsg> {
        // Cells are keyed by position; no cell is on when none is chosen.
        let mut chosen = usize::MAX;
        let mut labels: Vec<(usize, Label<'a>)> = Vec::with_capacity(options.len());
        let mut edits: Vec<AnnotationEdit> = Vec::with_capacity(options.len());
        for (index, (label, active, edit)) in options.into_iter().enumerate() {
            if active {
                chosen = index;
            }
            labels.push((index, Label::from(self.t(label))));
            edits.push(edit);
        }
        let style = super::rows::segmented_style(&self.ctx.tokens).compact(true);
        signex_widgets::segmented(labels, chosen, style, move |index| {
            picked(edits[index].clone())
        })
    }

    /// A dropdown of `choices`; picking one sends its edit.
    pub fn dropdown<T: Clone + PartialEq + 'a>(
        &self,
        choices: Vec<Choice<T>>,
        current: Option<T>,
        edit: impl Fn(T) -> AnnotationEdit + 'a,
    ) -> Element<'a, PanelMsg> {
        let selected = current.and_then(|v| crate::choice::chosen(&choices, &v));
        pick_list(selected, choices, |c: &Choice<T>| c.label.clone())
            .graphite()
            .on_select(move |c: Choice<T>| picked(edit(c.value)))
            .padding([SP.xs, SP.s])
            .width(Length::Fill)
            .boxed()
    }

    /// Checkbox then label; ticking sends `edit(on)`.
    pub fn check(
        &self,
        label: impl Into<Label<'a>>,
        checked: bool,
        edit: impl Fn(bool) -> AnnotationEdit + 'a,
    ) -> Element<'a, PanelMsg> {
        let tick = checkbox(checked)
            .size(TS.heading)
            .style(form_look::checkbox_style)
            .on_toggle(move |on| picked(edit(on)));
        row![
            tick,
            text(label)
                .size(TS.body)
                .color(self.muted())
                .wrapping(Wrapping::None)
        ]
        .spacing(SP.m)
        .align_y(Alignment::Center)
        .boxed()
    }

    /// A small ghost button.
    pub fn action(&self, label: MessageId, press: PanelMsg) -> Element<'a, PanelMsg> {
        button(text(self.t(label)).size(TS.body))
            .padding([SP.xs, SP.m])
            .on_press(press)
            .style(form_look::ghost_button)
            .boxed()
    }

    /// A read-only value.
    pub fn value(&self, value: impl Into<Label<'a>>) -> Element<'a, PanelMsg> {
        text(value)
            .size(TS.body)
            .color(self.faint())
            .wrapping(Wrapping::None)
            .boxed()
    }

    /// A property illustration: hover is not tracked yet, so its
    /// messages are dropped.
    pub fn illustration(
        &self,
        drawing: signex_widgets::property_illustration::Illustration,
    ) -> Element<'a, PanelMsg> {
        let hover = signex_widgets::property_illustration::IllustrationHover::default();
        let art = signex_widgets::property_illustration::property_illustration(
            drawing,
            &hover,
            &self.ctx.tokens,
            TS.caption,
        )
        .map(|_| PanelMsg::Noop);
        container(art)
            .padding([SP.s, SP.l])
            .width(Length::Fill)
            .boxed()
    }
}

#[cfg(test)]
mod keypad_tests {
    use super::*;

    /// #2182: on a comma layout the keypad's decimal key types `.` in each
    /// number box of an annotation drawing, each its own case; the
    /// override text is left out (it is text).
    #[test]
    fn the_keypad_decimal_key_types_a_point_in_each_number_box() {
        let (app, _boot) = crate::app::Signex::new();
        let id = uuid::Uuid::from_u128(5);
        for field in [
            AnnotationField::BezierPoint(0, Axis::X),
            AnnotationField::DimensionPoint(false, Axis::Y),
            AnnotationField::TableTextSize,
            AnnotationField::TableCellPadding,
            AnnotationField::CurveCenter(Axis::X),
            AnnotationField::CurveRadius(Axis::Y),
            AnnotationField::CurveAngle(true),
            AnnotationField::CurveCorner(false, Axis::X),
            AnnotationField::CornerRadius,
        ] {
            let mut ctx = app.document_view.panel_ctx.clone();
            ctx.annotation.draft = Some((id, field, "77".into()));
            let rows = Rows { ctx: &ctx, id };
            let messages =
                crate::keypad_probe::keypad_decimal_into(|| rows.input(field, String::new()));
            let typed = crate::keypad_probe::last_typed(messages, |m| match m {
                PanelMsg::Annotation(AnnotationPanelMsg::FieldTyped(f, text)) if f == field => {
                    Some(text)
                }
                _ => None,
            });
            assert!(
                typed.contains('.') && !typed.contains(','),
                "{field:?}: {typed:?}"
            );
        }
    }
}
