//! The Import DXF card of a sketch (#2794, mockup row 179c; a footprint
//! sketch's too, mockup row 219), at the canvas's bottom right over a preview
//! of the drawing: file, units, scale and a target per DXF layer, then the
//! profile check, then what landed. It takes the canvas's presses, so the
//! sketch cannot change under it.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{Column, column, container, opaque, pick_list, row, scrollable, stack};
use iced::{Alignment, Element, Length, Widget as _};
use signex_engine::pcb::dxf::DxfUnits;
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::sketch::{SketchHost, SketchRole};
use signex_types::theme::ThemeTokens;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::{text, text_input, theme_ext};

use crate::app::Message;
use crate::app::handlers::pcb_dxf_sketch::dialog_event;
use crate::app::state::{
    DxfLayerTarget, DxfSketchTarget, SketchDxfDialog, SketchDxfMsg, SketchDxfProblem, SketchDxfStep,
};
use crate::library::editor::footprint::parameters_table::view::field_style;
use crate::library::editor::footprint::sketch_mode::roles::role_label;
use crate::panels::form_look;
use crate::styles::{DialogButtonKind, Spacing, TypeScale, dialog_button};

mod check;
mod preview;
#[cfg(test)]
mod tests;

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// The card's width, its label column and the tallest its layer list grows,
/// in body text heights.
const CARD_EM: f32 = 24.0;
const LABEL_EM: f32 = 8.0;
const LAYERS_MAX_EM: f32 = 14.0;

static UNIT_CHOICES: [DxfUnits; 4] = DxfUnits::ALL;

/// A part of the card: what it sends is an event of the card, addressed to
/// its sketch once, in [`overlay`].
type Card<'a> = Element<'a, SketchDxfMsg>;

/// The dialog over `target`'s sketch canvas, with the drawing previewed
/// beside it. Every event it sends names `target`, so the card acts on its
/// own sketch in whichever window shows it.
pub(super) fn overlay<'a>(
    target: &DxfSketchTarget,
    dialog: &'a SketchDxfDialog,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, Message> {
    let card = match dialog.step {
        SketchDxfStep::Mapping => mapping_card(dialog, tokens, i18n),
        SketchDxfStep::Checking => check::check_card(dialog, tokens, i18n),
        SketchDxfStep::Imported(result) => check::result_card(result, dialog.host, tokens, i18n),
    };
    let target = target.clone();
    let card = card.map(move |event| dialog_event(target.clone(), event));
    let card_width = TS.body * CARD_EM;
    let card = container(card)
        .padding(SP.l)
        .width(Length::Fixed(card_width))
        .style(crate::styles::modal_card(tokens));
    let placed = container(card)
        .padding(SP.xl)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Right)
        .align_y(Vertical::Bottom);
    let preview = preview::preview(dialog, card_width + 2.0 * SP.xl, i18n);
    opaque(stack![preview, placed]).capture_scroll(true).boxed()
}

/// Units, scale and a target per layer, then Next: check profiles.
fn mapping_card<'a>(dialog: &'a SketchDxfDialog, tokens: &'a ThemeTokens, i18n: &I18n) -> Card<'a> {
    column![
        heading(
            t!(i18n, ids::BOARD_SKETCH_DXF_TITLE),
            theme_ext::text_primary(tokens)
        ),
        field(
            t!(i18n, ids::BOARD_SKETCH_DXF_FILE),
            text(UserText::new(dialog.file.as_str()))
                .size(TS.body)
                .color(theme_ext::text_primary(tokens))
                .boxed(),
            tokens,
        ),
        field(
            t!(i18n, ids::BOARD_SKETCH_DXF_UNITS),
            units_picker(dialog, i18n),
            tokens,
        ),
        field(
            t!(i18n, ids::BOARD_SKETCH_DXF_SCALE),
            scale_input(dialog, tokens, i18n),
            tokens,
        ),
        layer_rows(dialog, tokens, i18n),
        join_row(dialog, tokens, i18n),
        problem_line(dialog, tokens, i18n),
        buttons(dialog, tokens, i18n),
    ]
    .spacing(SP.s)
    .boxed()
}

/// The card's heading.
fn heading<'a>(label: Localized, color: iced::Color) -> Card<'a> {
    text(label)
        .size(TS.title)
        .font(iced::Font {
            weight: iced::font::Weight::Semibold,
            ..signex_widgets::ui_font::regular()
        })
        .color(color)
        .boxed()
}

fn field<'a>(label: Localized, control: Card<'a>, tokens: &ThemeTokens) -> Card<'a> {
    row![
        text(label)
            .size(TS.caption)
            .color(theme_ext::text_secondary(tokens))
            .width(Length::Fixed(TS.body * LABEL_EM)),
        container(control).width(Length::Fill),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center)
    .boxed()
}

fn units_label(units: DxfUnits, i18n: &I18n) -> String {
    let id = match units {
        DxfUnits::FromFile => ids::BOARD_SKETCH_DXF_UNITS_FILE,
        DxfUnits::Millimetre => ids::BOARD_SKETCH_DXF_UNITS_MM,
        DxfUnits::Mil => ids::BOARD_SKETCH_DXF_UNITS_MIL,
        DxfUnits::Inch => ids::BOARD_SKETCH_DXF_UNITS_INCH,
    };
    t!(i18n, id).into_string()
}

fn units_picker<'a>(dialog: &SketchDxfDialog, i18n: &I18n) -> Card<'a> {
    let labels: Vec<(DxfUnits, String)> = UNIT_CHOICES
        .iter()
        .map(|&units| (units, units_label(units, i18n)))
        .collect();
    let label_of = move |units: &DxfUnits| {
        labels
            .iter()
            .find(|(listed, _)| listed == units)
            .map(|(_, label)| label.clone())
            .unwrap_or_default()
    };
    pick_list(Some(dialog.units), UNIT_CHOICES.as_slice(), label_of)
        .graphite()
        .on_select(SketchDxfMsg::UnitsPicked)
        .padding(SP.xs)
        .width(Length::Fill)
        .boxed()
}

fn scale_input<'a>(dialog: &SketchDxfDialog, tokens: &ThemeTokens, i18n: &I18n) -> Card<'a> {
    let bad = dialog.check == Err(SketchDxfProblem::Scale);
    let input = text_input(
        t!(i18n, ids::BOARD_SKETCH_DXF_SCALE_HINT),
        dialog.scale.clone(),
    )
    .size(TS.dense)
    .padding(SP.xs)
    .style(field_style(tokens, bad))
    .on_input(SketchDxfMsg::ScaleEdited)
    .boxed();
    // A factor: the keypad's decimal key types `.` on a comma layout too
    // (#2182).
    signex_widgets::numpad_point::numpad_point(input)
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many target labels this thread worded.
    static TARGET_LABELS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn target_label(target: DxfLayerTarget, host: SketchHost, i18n: &I18n) -> String {
    #[cfg(test)]
    TARGET_LABELS.with(|n| n.set(n.get() + 1));
    match target {
        None => t!(i18n, ids::BOARD_SKETCH_DXF_SKIP).into_string(),
        Some(SketchRole::Unassigned) => t!(i18n, ids::BOARD_SKETCH_DXF_SKETCH_ONLY).into_string(),
        Some(role) => role_label(role, host, i18n),
    }
}

fn layer_rows<'a>(dialog: &'a SketchDxfDialog, tokens: &ThemeTokens, i18n: &I18n) -> Card<'a> {
    let mut list: Column<Card<'a>> = Column::new().spacing(SP.xs);
    let choices = dialog.target_choices();
    // Worded once; every row's picker shares them.
    let labels: std::rc::Rc<[(DxfLayerTarget, String)]> = choices
        .iter()
        .map(|&target| (target, target_label(target, dialog.host, i18n)))
        .collect();
    for (index, layer) in dialog.rows.iter().enumerate() {
        let labels = labels.clone();
        let label_of = move |target: &DxfLayerTarget| {
            labels
                .iter()
                .find(|(listed, _)| listed == target)
                .map(|(_, label)| label.clone())
                .unwrap_or_default()
        };
        let picked = dialog.targets.get(index).copied().flatten();
        let picker = pick_list(Some(picked), choices, label_of)
            .graphite()
            .on_select(move |target| SketchDxfMsg::TargetPicked { row: index, target })
            .padding(SP.xs)
            .width(Length::Fill);
        list = list.push(
            row![
                text(UserText::new(layer.name.as_str()))
                    .size(TS.caption)
                    .color(theme_ext::text_secondary(tokens))
                    .width(Length::Fixed(TS.body * LABEL_EM)),
                picker,
            ]
            .spacing(SP.s)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }
    scrollable(list)
        .height(Length::Fit.max(TS.body * LAYERS_MAX_EM))
        .boxed()
}

fn join_row<'a>(dialog: &SketchDxfDialog, tokens: &ThemeTokens, i18n: &I18n) -> Card<'a> {
    row![
        signex_widgets::checkbox(dialog.join)
            .on_toggle(SketchDxfMsg::JoinToggled)
            .size(TS.body)
            .spacing(iced::Pixels::ZERO)
            .style(form_look::checkbox_style),
        text(t!(i18n, ids::BOARD_SKETCH_DXF_JOIN))
            .size(TS.caption)
            .color(theme_ext::text_primary(tokens)),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center)
    .boxed()
}

/// Why the choices cannot import; nothing when they can, since the check
/// step names what the drawing holds.
fn problem_line<'a>(dialog: &SketchDxfDialog, tokens: &ThemeTokens, i18n: &I18n) -> Card<'a> {
    let Err(problem) = dialog.check else {
        return iced::widget::Space::new().boxed();
    };
    let id = match problem {
        SketchDxfProblem::Scale => ids::BOARD_SKETCH_DXF_BAD_SCALE,
        SketchDxfProblem::Range => ids::BOARD_SKETCH_DXF_OUT_OF_RANGE,
        SketchDxfProblem::NothingPicked => ids::BOARD_SKETCH_DXF_NOTHING,
    };
    text(t!(i18n, id))
        .size(TS.caption)
        .color(theme_ext::error_color(tokens))
        .boxed()
}

fn buttons<'a>(dialog: &SketchDxfDialog, tokens: &ThemeTokens, i18n: &I18n) -> Card<'a> {
    let next = dialog.check.is_ok().then_some(SketchDxfMsg::CheckRequested);
    row![
        dialog_button(
            t!(i18n, ids::BOARD_SKETCH_DXF_NEXT),
            DialogButtonKind::Primary,
            next,
            tokens,
        ),
        dialog_button(
            t!(i18n, ids::BOARD_SKETCH_DXF_CANCEL),
            DialogButtonKind::Secondary,
            Some(SketchDxfMsg::Cancelled),
            tokens,
        ),
    ]
    .spacing(SP.s)
    .boxed()
}
