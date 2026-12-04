//! The cards Compare puts over the board (mockup row 193d): "N differences"
//! at the top right, and the legend of the marks at the bottom left
//! (Missing copper, Extra copper, Drill size mismatch, then Board and
//! Keep-out while the overlay shows). Also the words the canvas prints:
//! the selected kind and each keep-out's "Keep-Out K1 · Bottom".

use iced::widget::{Row, Space, container, row};
use iced::{Alignment, Background, Border, Color, Element, Theme, Widget as _};
use signex_gerber::DifferenceKind;
use signex_i18n::{Arg, I18n, MessageId, ids, t};
use signex_types::pcb_layer::CopperLayer;
use signex_widgets::text;

use super::colours::{self, BOARD, KEEPOUT, colour};
use super::paint::Notes;
use super::side::kind_title;
use super::state::CompareState;
use crate::app::gerber_viewer::GerberViewerMsg;
use crate::app::gerber_viewer::state::OpenPackage;
use crate::app::gerber_viewer::view::Look;
use crate::app::gerber_viewer::view::board_overlay::{INK, card};
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// A legend swatch's side, in caption ems.
const SWATCH_EMS: f32 = 0.85;

/// The kinds the legend names, in the mockup's order.
const MARKED: [DifferenceKind; 3] = [
    DifferenceKind::MissingCopper,
    DifferenceKind::ExtraCopper,
    DifferenceKind::DrillSizeMismatch,
];

/// The comparison shown, once the board is read.
fn shown(open: &OpenPackage) -> Option<&CompareState> {
    open.compare
        .as_ref()
        .filter(|compare| compare.comparison.is_some())
}

/// "N differences" over the board's top-right corner.
pub fn count<'a>(look: Look<'a>, open: &OpenPackage) -> Option<Element<'a, GerberViewerMsg>> {
    let compare = shown(open)?;
    let words = t!(look.i18n, ids::GERBER_COMPARE_COUNT, "count" => compare.counts().all);
    Some(card(text(words).size(TS.caption).color(INK)))
}

/// The legend over the board's bottom-left corner.
pub fn legend<'a>(look: Look<'a>, open: &OpenPackage) -> Option<Element<'a, GerberViewerMsg>> {
    let compare = shown(open)?;
    let mut keys: Row<Element<'a, GerberViewerMsg>> =
        Row::new().spacing(SP.s).align_y(Alignment::Center);
    for kind in MARKED {
        let fill = colour(colours::tone(kind).canvas);
        keys = keys.push(key(look, kind_title(kind), Some(fill), fill));
    }
    if compare.overlay {
        keys = keys
            .push(key(
                look,
                ids::GERBER_COMPARE_LEGEND_BOARD,
                None,
                colour(BOARD),
            ))
            .push(key(
                look,
                ids::GERBER_COMPARE_LEGEND_KEEPOUT,
                Some(colour(KEEPOUT)),
                colour(KEEPOUT),
            ));
    }
    Some(card(keys))
}

/// One swatch and its name: filled, or an empty square edged in `edge`.
fn key<'a>(
    look: Look<'a>,
    name: MessageId,
    fill: Option<Color>,
    edge: Color,
) -> Element<'a, GerberViewerMsg> {
    let side = TS.caption * SWATCH_EMS;
    let swatch =
        container(Space::new().width(side).height(side)).style(move |_: &Theme| container::Style {
            background: fill.map(Background::Color),
            border: Border {
                color: edge,
                width: 1.5,
                radius: (side / 5.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    row![swatch, text(look.t(name)).size(TS.caption).color(INK)]
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .boxed()
}

/// The words the canvas prints while comparing; empty when not.
pub fn notes(i18n: &I18n, open: &OpenPackage) -> Notes {
    let Some(compare) = shown(open) else {
        return Notes::default();
    };
    let selected = compare
        .selected_difference()
        .filter(|d| d.kind != DifferenceKind::UnmatchedLayer)
        .map(|d| i18n.message_plain(kind_title(d.kind), &[]));
    let keepouts = compare
        .comparison
        .as_deref()
        .map(|comparison| {
            comparison
                .overlay
                .keepouts
                .iter()
                .enumerate()
                .map(|(place, keepout)| keepout_name(i18n, place, &keepout.layers))
                .collect()
        })
        .unwrap_or_default();
    Notes { selected, keepouts }
}

/// "Keep-Out K1 · Bottom": its place from 1 and the copper it keeps clear.
fn keepout_name(i18n: &I18n, place: usize, layers: &[CopperLayer]) -> String {
    let mut sides: Vec<MessageId> = Vec::new();
    for layer in layers {
        let side = match layer {
            CopperLayer::Top => ids::GERBER_COMPARE_KEEPOUT_TOP,
            CopperLayer::Inner(_) => ids::GERBER_COMPARE_KEEPOUT_INNER,
            CopperLayer::Bottom => ids::GERBER_COMPARE_KEEPOUT_BOTTOM,
        };
        if !sides.contains(&side) {
            sides.push(side);
        }
    }
    let sides: Vec<String> = sides
        .into_iter()
        .map(|side| i18n.message_plain(side, &[]))
        .collect();
    i18n.message_plain(
        ids::GERBER_COMPARE_KEEPOUT_LABEL,
        &[
            ("number", Arg::from(place + 1)),
            ("layers", Arg::from(sides.join(", "))),
        ],
    )
}

#[cfg(test)]
mod tests {
    use signex_types::pcb_layer::InnerCopper;

    use super::*;

    fn inner(index: u8) -> CopperLayer {
        CopperLayer::Inner(InnerCopper::new(index).expect("an inner layer"))
    }

    /// Each side once, in the order the keep-out lists its copper; two
    /// inner layers read as one "Inner".
    #[test]
    fn a_keepout_is_named_by_its_place_and_each_side_once() {
        let i18n = I18n::en_us_ref();
        let layers = [CopperLayer::Top, inner(1), inner(2), CopperLayer::Bottom];
        assert_eq!(
            keepout_name(i18n, 0, &layers),
            "Keep-Out K1 · Top, Inner, Bottom"
        );
        assert_eq!(
            keepout_name(i18n, 2, &[CopperLayer::Bottom, CopperLayer::Bottom]),
            "Keep-Out K3 · Bottom"
        );
        assert_eq!(
            keepout_name(i18n, 1, &[inner(3), CopperLayer::Top]),
            "Keep-Out K2 · Inner, Top"
        );
    }
}
