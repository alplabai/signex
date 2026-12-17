//! The floating pad links on the footprint canvas (mockup row 192). On the
//! sketch canvas: "◂ Back to pad N" after Edit in Sketch from a pad,
//! anchored beside that pad, above-right of it or below a bottom-row pad
//! (Caner 2026-11-28, #3244); Jump to pad is the Linked pad row in
//! Properties. On the Footprint canvas: "Edit in Sketch ▸" while a selected
//! pad has sketch geometry behind it. Nothing shows on a board sketch or
//! without a pad to go to.

use crate::library::editor::footprint::state::FootprintContent;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{Space, container};
use iced::{Element, Length, Padding, Point, Rectangle, Widget as _};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text, theme_ext};

use crate::app::FootprintDocument;
use crate::library::editor::footprint::state::{
    EditorPad, FootprintEditorState, PadLinkMsg, PadLinkOffer,
};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::styles::tokens::{Overlay, composite_over, overlay, resolve};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;
/// The link's left edge right of the pad's centre, px (the mockup's 14).
const LINK_SHIFT_X: f32 = 14.0;
/// The room between the pad and the link, px.
const LINK_GAP: f32 = SP.m;
/// iced's default line height, as a multiple of the font size.
const LINE_HEIGHT: f32 = 1.3;

/// The height of the link button: one label line, its padding and rim.
fn link_height() -> f32 {
    TS.label * LINE_HEIGHT + 2.0 * SP.xs + 2.0
}

/// Pad `pad`'s rectangle on the canvas, px, by the camera the canvas last
/// reported (`view_px_per_mm`, `view_offset_px`).
pub(crate) fn pad_screen_rect(state: &FootprintEditorState, pad: &EditorPad) -> Rectangle {
    let scale = state.view_px_per_mm;
    let [ox, oy] = state.view_offset_px;
    let corners = pad.rotated_corners_mm();
    let xs = corners.iter().map(|c| c.0 as f32 * scale + ox);
    let ys = corners.iter().map(|c| c.1 as f32 * scale + oy);
    let (x0, x1) = xs.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
    let (y0, y1) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
    Rectangle::new(Point::new(x0, y0), iced::Size::new(x1 - x0, y1 - y0))
}

/// Whether `pad` is on the footprint's bottom row: its centre within half
/// its height of the lowest pad centre (y grows down the canvas).
fn is_bottom_row(content: &FootprintContent, pad: &EditorPad) -> bool {
    let lowest = content
        .pads
        .iter()
        .map(|p| p.position_mm.1)
        .fold(f64::NEG_INFINITY, f64::max);
    pad.position_mm.1 >= lowest - pad.size_mm.1 / 2.0
}

/// Where the link's top-left corner sits, px: right of pad `pad_idx`'s
/// centre and above the pad, or below it on the bottom row (mockup row
/// 192), kept inside the canvas's top.
pub(crate) fn link_origin(
    state: &FootprintEditorState,
    content: &FootprintContent,
    pad_idx: usize,
) -> Option<Point> {
    let pad = content.pads.get(pad_idx)?;
    let rect = pad_screen_rect(state, pad);
    let y = if is_bottom_row(content, pad) {
        rect.y + rect.height + LINK_GAP
    } else {
        rect.y - LINK_GAP - link_height()
    };
    Some(Point::new(rect.center_x() + LINK_SHIFT_X, y.max(0.0)))
}

/// "◂ Back to pad N" beside its pad, or nothing while the canvas offers no
/// way back (Caner 2026-11-28, #3244).
pub fn back_to_pad_overlay<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let Some(PadLinkOffer::BackToPad { pad_idx, entity }) =
        editor.gui.state.pad_link_offer(&editor.draft.content)
    else {
        return Space::new().boxed();
    };
    let (Some(pad), Some(at)) = (
        editor.draft.content.pads.get(pad_idx),
        link_origin(&editor.gui.state, &editor.draft.content, pad_idx),
    ) else {
        return Space::new().boxed();
    };
    let label = t!(i18n, ids::SKETCH_TOOLS_BACK_TO_PAD, "designator" => pad.number.as_str());
    let msg = PadLinkMsg::PadLinkPressed { entity };
    container(floating_link(editor, label, msg, tokens))
        .padding(Padding {
            top: at.y,
            right: 0.0,
            bottom: 0.0,
            left: at.x.max(0.0),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Left)
        .align_y(Vertical::Top)
        .boxed()
}

/// The Footprint-mode overlay with the floating "Edit in Sketch ▸" link at
/// the canvas's bottom left, right of the axes tile, while a selected pad
/// has sketch geometry behind it (mockup row 192); empty otherwise.
pub fn edit_in_sketch_overlay<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let offer = editor
        .gui
        .state
        .edit_in_sketch_offer(&editor.draft.content, editor.primitive().sketch.as_ref());
    let Some(pad_idx) = offer else {
        return Space::new().boxed();
    };
    let label = t!(i18n, ids::EDITORS_FP_PAD_EDIT_IN_SKETCH);
    let msg = PadLinkMsg::EditInSketchPressed { pad_idx };
    // Right of the axes tile in the same corner, never over it (#3995).
    let inset = super::dof_chip::CORNER_INSET;
    let tile = crate::app::view::footprint_axis_tile_width(i18n);
    container(floating_link(editor, label, msg, tokens))
        .padding(Padding {
            top: 0.0,
            right: 0.0,
            bottom: inset,
            left: inset + tile + SP.m,
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Horizontal::Left)
        .align_y(Vertical::Bottom)
        .boxed()
}

/// A floating link button rimmed in the selection colour that sends `msg`.
fn floating_link<'a>(
    editor: &'a FootprintDocument,
    label: Localized,
    msg: PadLinkMsg,
    tokens: &'a ThemeTokens,
) -> Element<'a, LibraryMessage> {
    let ink = theme_ext::text_primary(tokens);
    let rest = resolve(tokens).raised;
    let hover = composite_over(overlay(tokens, Overlay::Hover), rest);
    let pressed = composite_over(overlay(tokens, Overlay::Pressed), rest);
    // The selection colour rims the link, as it does the profile it names.
    let rim = theme_ext::accent(tokens);
    let link = button(text(label).size(TS.label).color(ink))
        .padding([SP.xs, SP.l])
        .on_press(LibraryMessage::PrimitiveEditorEvent {
            path: editor.path.clone(),
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::PadLink(msg)),
        })
        .style(crate::kit::prefs_faces::faded_button(
            rest,
            hover,
            pressed,
            ink,
            rim,
            crate::styles::Radii::GRAPHITE.small,
            crate::kit::prefs_faces::NEVER_FADED,
        ));
    link.boxed()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use iced::Rectangle;
    use signex_library::{Footprint, FootprintFile, Pad};
    use signex_sketch::id::SketchEntityId;
    use signex_types::theme::{ThemeId, theme_tokens};

    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use crate::library::editor::footprint::EditorMode;
    use crate::library::editor::footprint::state::PadLinkFocus;

    /// A footprint in sketch mode at the default zoom with a top-row pad
    /// "1" at (0, -2) and a bottom-row pad "2" at (0, 2), 1 × 0.5 mm, after
    /// Edit in Sketch from pad `from`, so the canvas offers Back to pad.
    fn back_to_pad(from: usize) -> FootprintDocument {
        let mut fp = Footprint::empty("link");
        for (number, y) in [("1", -2.0), ("2", 2.0)] {
            fp.pads.push(Pad {
                number: number.into(),
                position: [0.0, y],
                size: [1.0, 0.5],
                ..Pad::default()
            });
        }
        let mut editor = FootprintDocument::new(
            PathBuf::from("link.snxfpt"),
            FootprintFile::from_footprint(fp),
        );
        editor.gui.state.mode = EditorMode::Sketch;
        editor.gui.state.view_px_per_mm =
            crate::library::editor::footprint::state::DEFAULT_PX_PER_MM;
        editor.gui.state.view_offset_px = [240.0, 180.0];
        let entity = SketchEntityId::new();
        editor.draft.content.pads[from].sketch_entity_id = Some(entity);
        editor.gui.state.selected_sketch = Some(entity);
        editor.gui.state.pad_link = Some(PadLinkFocus {
            pad_idx: from,
            entity,
            is_instance: false,
        });
        assert!(matches!(
            editor.gui.state.pad_link_offer(&editor.draft.content),
            Some(PadLinkOffer::BackToPad { .. })
        ));
        editor
    }

    /// A footprint in Footprint mode whose pad 1 a sketch point drives,
    /// selected when `selected`.
    fn driven_pad(selected: bool) -> FootprintDocument {
        let mut fp = Footprint::empty("link");
        fp.pads.push(Pad {
            number: "1".into(),
            ..Pad::default()
        });
        fp.sketch = Some(signex_sketch::SketchData::default());
        let mut editor = FootprintDocument::new(
            PathBuf::from("link.snxfpt"),
            FootprintFile::from_footprint(fp),
        );
        editor.gui.state.mode = EditorMode::Normal;
        if let Some(pad) = editor.draft.content.pads.first_mut() {
            pad.sketch_entity_id = Some(SketchEntityId::new());
        }
        editor.gui.state.selected_pad = selected.then_some(0);
        editor
    }

    /// Mockup row 192: a selected pad the sketch drives shows a floating
    /// "Edit in Sketch ▸" on the Footprint canvas, at its bottom left, and
    /// a click on it asks for that pad's sketch.
    #[test]
    fn the_footprint_canvas_offers_edit_in_sketch_for_a_selected_driven_pad() {
        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let i18n = I18n::en_us();
        let label = t!(i18n, ids::EDITORS_FP_PAD_EDIT_IN_SKETCH).into_string();
        let window = iced::Size::new(480.0, 360.0);

        let unselected = driven_pad(false);
        let texts = lay_out_texts(edit_in_sketch_overlay(&unselected, &tokens, &i18n), window);
        assert!(texts.iter().all(|t| t.text != label), "{texts:?}");

        let editor = driven_pad(true);
        let texts = lay_out_texts(edit_in_sketch_overlay(&editor, &tokens, &i18n), window);
        let link = find(&texts, &label).bounds;
        assert!(link.x < window.width / 2.0, "{link:?} is not at the left");
        assert!(
            link.y > window.height / 2.0,
            "{link:?} is not at the bottom"
        );

        let sent = crate::layout_probe::messages_on_click(
            edit_in_sketch_overlay(&editor, &tokens, &i18n),
            window,
            &label,
        );
        assert!(
            sent.iter().any(|m| matches!(
                m,
                LibraryMessage::PrimitiveEditorEvent {
                    msg: PrimitiveEdit::Footprint(FootprintEditorMsg::PadLink(
                        PadLinkMsg::EditInSketchPressed { pad_idx: 0 }
                    )),
                    ..
                }
            )),
            "a click sends Edit in Sketch for pad 1: {sent:?}"
        );
    }

    /// #3995, mockup row 125: the canvas's "Edit in Sketch ▸" sits beside
    /// the axes tile in the bottom-left corner, never over it, in both
    /// Graphite themes.
    #[test]
    fn edit_in_sketch_stays_clear_of_the_axes_tile() {
        use super::super::dof_chip::{axis_tile_id, axis_tile_overlay};
        let i18n = I18n::en_us();
        let label = t!(i18n, ids::EDITORS_FP_PAD_EDIT_IN_SKETCH).into_string();
        let window = iced::Size::new(480.0, 360.0);
        let editor = driven_pad(true);
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(theme);
            let tile =
                crate::layout_probe::lay_out_containers(axis_tile_overlay(&tokens, &i18n), window)
                    .into_iter()
                    .find(|(id, _)| *id == axis_tile_id())
                    .map(|(_, bounds)| bounds)
                    .unwrap_or_else(|| panic!("{theme:?}: no axes tile"));
            let texts = lay_out_texts(edit_in_sketch_overlay(&editor, &tokens, &i18n), window);
            let link = button_rect(find(&texts, &label).bounds);
            assert!(
                !overlaps(link, tile),
                "{theme:?}: {link:?} covers the axes tile {tile:?}"
            );
            assert!(
                link.x >= tile.x + tile.width,
                "{theme:?}: {link:?} is not right of {tile:?}"
            );
            assert!(
                link.y > window.height / 2.0,
                "{theme:?}: {link:?} left the bottom"
            );
        }
    }

    fn overlaps(a: Rectangle, b: Rectangle) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    /// The link's button rectangle: its label grown by the button padding.
    fn button_rect(label: Rectangle) -> Rectangle {
        Rectangle::new(
            iced::Point::new(label.x - SP.l, label.y - SP.xs),
            iced::Size::new(label.width + 2.0 * SP.l, label.height + 2.0 * SP.xs),
        )
    }

    /// Caner 2026-11-28, #3244 (mockup row 192): "◂ Back to pad" sits
    /// above-right of a top-row pad and below a bottom-row pad, and at the
    /// default zoom its rectangle never overlaps the pad, in both Graphite
    /// themes; a click still goes back to the pad.
    #[test]
    fn back_to_pad_sits_beside_its_pad_without_covering_it() {
        let i18n = I18n::en_us();
        let window = iced::Size::new(480.0, 360.0);
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(theme);
            for (from, below) in [(0, false), (1, true)] {
                let editor = back_to_pad(from);
                let pad = editor.draft.content.pads[from].clone();
                let label =
                    t!(i18n, ids::SKETCH_TOOLS_BACK_TO_PAD, "designator" => pad.number.as_str())
                        .into_string();
                let texts = lay_out_texts(back_to_pad_overlay(&editor, &tokens, &i18n), window);
                let link = button_rect(find(&texts, &label).bounds);
                let rect = pad_screen_rect(&editor.gui.state, &pad);
                assert!(
                    !overlaps(link, rect),
                    "{theme:?}: {link:?} covers pad {} at {rect:?}",
                    pad.number
                );
                assert!(
                    link.x > rect.center_x(),
                    "{theme:?}: {link:?} is not right of {rect:?}"
                );
                if below {
                    assert!(
                        link.y >= rect.y + rect.height,
                        "{theme:?}: {link:?} not below {rect:?}"
                    );
                } else {
                    assert!(
                        link.y + link.height <= rect.y,
                        "{theme:?}: {link:?} not above {rect:?}"
                    );
                }
                let sent = crate::layout_probe::messages_on_click(
                    back_to_pad_overlay(&editor, &tokens, &i18n),
                    window,
                    &label,
                );
                assert!(
                    sent.iter().any(|m| matches!(
                        m,
                        LibraryMessage::PrimitiveEditorEvent {
                            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::PadLink(
                                PadLinkMsg::PadLinkPressed { .. }
                            )),
                            ..
                        }
                    )),
                    "{theme:?}: {sent:?}"
                );
            }
        }
    }

    /// Jump to pad is no longer on the canvas: a selected driving entity
    /// without an Edit in Sketch focus shows nothing there (it has the
    /// Linked pad row in Properties).
    #[test]
    fn jump_to_pad_is_not_on_the_canvas() {
        let mut editor = back_to_pad(0);
        editor.gui.state.pad_link = None;
        assert!(matches!(
            editor.gui.state.pad_link_offer(&editor.draft.content),
            Some(PadLinkOffer::JumpToPad { .. })
        ));
        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let i18n = I18n::en_us();
        let texts = lay_out_texts(
            back_to_pad_overlay(&editor, &tokens, &i18n),
            iced::Size::new(480.0, 360.0),
        );
        assert!(texts.is_empty(), "{texts:?}");
    }
}
