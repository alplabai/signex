//! The generated features under the courtyard (mockup row 124): Silkscreen
//! outline with its line width, pad clearance and pin 1 marker, and Assembly
//! outline with the body size. A switch that is off greys its fields.

use iced::widget::{Column, container, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::enable_section::EnableSection;
use signex_widgets::{Label, text};

use super::super::pad::{Shown, number_input, with_refusals};
use super::super::rows::{ROW_INSET, control_row};
use super::Ctx;
use crate::library::editor::footprint::{PAD_CLEARANCE_BUFFER, SILK_LINE_WIDTH_BUFFER};
use crate::panels::enable_section::enable_section_style;
use crate::panels::{FootprintFeatureEdit as Edit, PanelMsg, form_look};
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

fn msg(edit: Edit) -> PanelMsg {
    PanelMsg::FpEditorGeneratedFeature(edit)
}

pub(super) fn view<'a>(
    col: Column<Element<'a, PanelMsg>>,
    cx: Ctx<'a, '_>,
) -> Column<Element<'a, PanelMsg>> {
    col.push(silk_section(cx)).push(assembly_section(cx))
}

/// The typed text while it is refused or spells the stored value; text an
/// undo has left behind gives way to the stored value. Silent: the view asks.
pub(super) fn live_text(
    buffer: Option<&String>,
    stored: f64,
    fits: fn(f64) -> bool,
) -> Option<&String> {
    buffer.filter(|text| match signex_types::numeric::parse_finite_f64(text) {
        Ok(value) if fits(value) => value == stored,
        _ => true,
    })
}

fn silk_section<'a>(cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    let Ctx {
        fp, tokens, i18n, ..
    } = cx;
    let settings = &fp.generated;
    let muted = cx.palette.muted;
    let width_text = live_text(
        fp.numeric_buffers.get(SILK_LINE_WIDTH_BUFFER),
        settings.silk_line_width_mm,
        |v| v > 0.0,
    );
    let width = Shown::from_buffer(
        width_text,
        settings.silk_line_width_mm.to_string(),
        true,
        |_| true,
    );
    let clearance_text = live_text(
        fp.numeric_buffers.get(PAD_CLEARANCE_BUFFER),
        settings.pad_clearance_mm,
        |v| v >= 0.0,
    );
    let clearance = Shown::non_negative(clearance_text, settings.pad_clearance_mm.to_string());
    let width_row = control_row(
        &t!(i18n, ids::EDITORS_FP_PROPS_LINE_WIDTH).into_string(),
        number_input(&width, |v| msg(Edit::SilkLineWidthTyped(v)), tokens),
        muted,
    );
    let clearance_row = control_row(
        &t!(i18n, ids::EDITORS_FP_PROPS_PAD_CLEARANCE).into_string(),
        number_input(&clearance, |v| msg(Edit::PadClearanceTyped(v)), tokens),
        muted,
    );
    let mut body = Column::new()
        .width(Length::Fill)
        .push(with_refusals(width_row, &[width.refusal], tokens, i18n))
        .push(with_refusals(
            clearance_row,
            &[clearance.refusal],
            tokens,
            i18n,
        ))
        .push(pin_one_row(cx));
    if fp.pin_one_dot_missing {
        body = body.push(pin_one_missing_note(cx));
    }
    let note = if fp.body_extent_mm.is_some() {
        t!(i18n, ids::EDITORS_FP_PROPS_SILK_CLIPPED)
    } else {
        t!(i18n, ids::EDITORS_FP_PROPS_NO_BODY)
    };
    EnableSection::new(
        t!(i18n, ids::EDITORS_FP_PROPS_SILK_OUTLINE),
        settings.silk_outline,
    )
    .on_toggle(|_| msg(Edit::SilkOutlineToggled))
    .trailing(header_note(note, cx))
    .indent_body(ROW_INSET)
    .view(enable_section_style(tokens), body.boxed())
}

fn pin_one_row<'a>(cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    let Ctx { fp, i18n, .. } = cx;
    let muted = cx.palette.muted;
    let check = signex_widgets::checkbox(fp.generated.pin_one_marker)
        .on_toggle(|_| msg(Edit::PinOneMarkerToggled))
        .size(TS.body)
        .spacing(iced::Pixels::ZERO)
        .style(form_look::checkbox_style);
    let dot = text(t!(i18n, ids::EDITORS_FP_PROPS_PIN_ONE_DOT))
        .size(TS.caption)
        .color(muted);
    // The pad the dot sits beside (#4219), by number.
    let named = fp.generated.pin_one_number().to_owned();
    let selected = fp.pin_one_pads.contains(&named).then_some(named);
    let pad = crate::kit::dropdown::dropdown(
        &fp.pin_one_pads,
        selected,
        Some(|number: String| msg(Edit::PinOnePadPicked(number))),
    );
    let field = row![check.boxed(), dot.boxed(), pad]
        .spacing(SP.s)
        .align_y(iced::Alignment::Center);
    control_row(
        &t!(i18n, ids::EDITORS_FP_PROPS_ILLUSTRATION_PIN_ONE).into_string(),
        field.boxed(),
        muted,
    )
}

/// Says why the marker that is on draws no dot.
fn pin_one_missing_note<'a>(cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    let pad = cx.fp.generated.pin_one_number().to_owned();
    let note = text(t!(cx.i18n, ids::EDITORS_FP_PROPS_PIN_ONE_NO_DOT, "pad" => pad))
        .size(TS.caption)
        .color(cx.palette.muted);
    container(note)
        .padding(crate::kit::inset::horizontal(SP.m))
        .width(Length::Fill)
        .boxed()
}

fn assembly_section<'a>(cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    let Ctx {
        fp, tokens, i18n, ..
    } = cx;
    let body: Column<Element<'a, PanelMsg>> = Column::new().width(Length::Fill);
    let note = match fp.body_extent_mm {
        Some([x0, y0, x1, y1]) => t!(
            i18n,
            ids::EDITORS_FP_PROPS_ASSEMBLY_BODY,
            "width" => format!("{:.2}", x1 - x0),
            "height" => format!("{:.2}", y1 - y0)
        ),
        None => t!(i18n, ids::EDITORS_FP_PROPS_NO_BODY),
    };
    EnableSection::new(
        t!(i18n, ids::EDITORS_FP_PROPS_ILLUSTRATION_ASSEMBLY),
        fp.generated.assembly_outline,
    )
    .on_toggle(|_| msg(Edit::AssemblyOutlineToggled))
    .trailing(header_note(note, cx))
    .indent_body(ROW_INSET)
    .view(enable_section_style(tokens), body.boxed())
}

/// `note` for a section's header line: right-aligned in the room the
/// header label leaves, wrapping there rather than running into the label
/// (#3008).
fn header_note<'a>(note: impl Into<Label<'a>>, cx: Ctx<'a, '_>) -> Element<'a, PanelMsg> {
    text(note)
        .size(TS.caption)
        .color(resolve(cx.tokens).ink4)
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::live_text;

    /// `live_text` runs in the view, so a refused infinity must not add a
    /// Messages line on every redraw.
    #[test]
    fn a_refused_infinity_stays_shown_and_logs_nothing() {
        let text = "-iNfInItY".to_string();
        // `live_text` is a direct call, so it would log on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        assert_eq!(live_text(Some(&text), 1.0, |v| v > 0.0), Some(&text));
        assert_eq!(caught.count(&text), 0);
    }
}
