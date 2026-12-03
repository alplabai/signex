//! Graphite canvas overlays of the footprint editor: the chips with the
//! sketch's constraint state and the footprint name with its pad count, and
//! the zoom pill. All read the document.

use iced::widget::{Space, column, container, row};
use iced::{Border, Element, Length, Widget};
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::sketch::SketchHost;
use signex_types::theme::ThemeTokens;
use signex_widgets::theme_ext;
use signex_widgets::{Label, text};

use crate::app::FootprintDocument;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::panels::SketchDof;
use crate::styles::{PillTone, Radii, pill_colors};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// The last solve's DOF state, which the chip, the Sketch DOF section and
/// its card all read (mockup row 179): its conflicts, a rejected edit, then
/// the free motions' count. The canvas badge counts the conflicts the same
/// way ([`crate::panels::conflict_count`], #3242). These are the
/// row-reduction reading of the solve; the QR entity colours stay with the
/// canvas (#2855). `None` with no sketch or no solve yet.
pub(crate) fn sketch_dof(editor: &FootprintDocument) -> Option<SketchDof> {
    editor.primitive().sketch.as_ref()?;
    let solve = editor.draft.content.last_solve.as_ref()?;
    Some(SketchDof::of(
        solve.over_constraints.len(),
        !editor.gui.state.conflict.is_empty(),
        solve.free_motions.dof,
    ))
}

/// What the last solve says about the sketch, or why there is nothing to say.
pub(crate) fn dof_state(editor: &FootprintDocument) -> (PillTone, MessageId) {
    if editor.primitive().sketch.is_none() {
        return (PillTone::Neutral, ids::EDITORS_SKETCH_NONE);
    }
    match sketch_dof(editor) {
        None => (PillTone::Neutral, ids::EDITORS_SKETCH_NOT_SOLVED),
        Some(SketchDof::Over { .. }) => (PillTone::Err, ids::EDITORS_SKETCH_OVER_CONSTRAINED),
        Some(SketchDof::Under { .. }) => (PillTone::Info, ids::EDITORS_SKETCH_UNDER_CONSTRAINED),
        Some(SketchDof::Full) => (PillTone::Ok, ids::EDITORS_SKETCH_FULLY_CONSTRAINED),
    }
}

fn pill<'a>(
    label: Label<'static>,
    dot: Option<iced::Color>,
    fill: iced::Color,
    ink: iced::Color,
    line: iced::Color,
) -> Element<'a, LibraryMessage> {
    let mut content = row![].spacing(SP.m).align_y(iced::Alignment::Center);
    if let Some(color) = dot {
        let size = TS.caption * 0.6;
        content = content.push(
            container(Space::new())
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    background: Some(iced::Background::Color(color)),
                    border: Border {
                        radius: 999.0.into(),
                        ..Border::default()
                    },
                    ..Default::default()
                })
                .boxed(),
        );
    }
    content = content.push(text(label).size(TS.caption).color(ink).boxed());
    container(content)
        .padding([SP.xs, SP.l])
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(fill)),
            border: Border {
                radius: Radii::GRAPHITE.pill.into(),
                width: 1.0,
                color: line,
                ..Border::default()
            },
            ..Default::default()
        })
        .boxed()
}

/// The chips of `editor` at the left and `bar` (the footprint editor bar or
/// a board's sketch info bar) at the right of one row under the Active
/// Bar's band (mockup rows 179 and 187, #2882). The Active Bar can be as
/// wide as the canvas, so nothing of this row starts inside its band, and
/// one row cannot lay the chips and the bar over each other. The band is
/// that of an Active Bar drawn at `bar_size`.
pub fn chrome_row<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
    bar: Element<'a, LibraryMessage>,
    bar_size: crate::active_bar::ActiveBarSize,
) -> Element<'a, LibraryMessage> {
    let line = row![
        chips(editor, tokens, i18n),
        Space::new().width(Length::Fill),
        bar
    ]
    .spacing(SP.m);
    container(column![
        Space::new().height(crate::active_bar::bar_band_bottom(&bar_size.metrics())),
        line
    ])
    .padding([0.0, SP.m])
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

/// The solve-state pill above the name chip, unplaced.
fn chips<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let line = theme_ext::border_color(tokens);
    let (tone, label) = dof_state(editor);
    let (fill, ink) = pill_colors(tokens, tone);
    let dot = (tone != PillTone::Neutral).then_some(ink);
    let dof = pill(t!(i18n, label).into(), dot, fill, ink, line);

    // A board sketch has no pads: its pill names the board only (#2234).
    let info: Label<'static> = if editor.gui.state.sketch_host() == SketchHost::Board {
        UserText::new(editor.primitive().name.as_str()).into()
    } else {
        t!(
            i18n,
            ids::EDITORS_FOOTPRINT_NAME_PADS,
            "name" => editor.primitive().name.as_str(),
            "pads" => editor.draft.content.pads.len()
        )
        .into()
    };
    let info = pill(
        info,
        None,
        theme_ext::to_color(&tokens.panel_bg),
        theme_ext::text_secondary(tokens),
        line,
    );
    column![dof, info].spacing(SP.m).boxed()
}

/// Scale factor of one zoom-pill click, the symbol editor's step.
pub(crate) const ZOOM_PILL_STEP: f32 = 1.25;

/// The Graphite zoom pill at the canvas's bottom right: `-` / `+` zoom about
/// the canvas centre, Fit arms the one-shot fit. The readout is the model's
/// last known camera scale.
pub fn zoom_pill_overlay<'a>(
    editor: &FootprintDocument,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let fp = |msg: FootprintEditorMsg| LibraryMessage::PrimitiveEditorEvent {
        path: editor.path.clone(),
        msg: PrimitiveEdit::Footprint(msg),
    };
    let pill = crate::canvas::zoom_pill::view(
        tokens,
        editor.gui.state.zoom_percent(),
        fp(FootprintEditorMsg::ZoomPillStepped {
            factor: 1.0 / ZOOM_PILL_STEP,
        }),
        fp(FootprintEditorMsg::ZoomPillStepped {
            factor: ZOOM_PILL_STEP,
        }),
        fp(FootprintEditorMsg::ZoomPillFitClicked),
    );
    container(pill)
        .padding(CORNER_INSET)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Bottom)
        .boxed()
}

/// Inset of the canvas's corner overlays: the zoom pill bottom right, the
/// orientation tile bottom left (#3474).
pub(super) const CORNER_INSET: f32 = SP.l;

/// The orientation tile in the canvas's bottom-left corner, at the zoom
/// pill's inset (#3474).
pub fn axis_tile_overlay<'a>(tokens: &ThemeTokens, i18n: &I18n) -> Element<'a, LibraryMessage> {
    let tile = container(crate::app::view::footprint_axis_tile(tokens, i18n)).id(axis_tile_id());
    container(tile)
        .padding(CORNER_INSET)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Left)
        .align_y(iced::alignment::Vertical::Bottom)
        .boxed()
}

/// The id of the footprint canvas's orientation tile.
pub(super) fn axis_tile_id() -> iced::widget::Id {
    iced::widget::Id::new("signex.footprint.axis_tile")
}

#[cfg(test)]
#[path = "footprint_chrome_tests.rs"]
mod tests;
