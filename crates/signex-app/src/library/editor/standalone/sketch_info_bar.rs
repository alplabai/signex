//! The sketch info bar (mockup rows 187 and 179): what is being sketched, on which plane
//! and at which grid step, and the Parameters button that opens the
//! parameters table. On a footprint it is the sketch half of the editor bar,
//! after the Footprint / Sketch switch; on a board it sits alone at the
//! canvas's top right, across from the DOF chips. Its buttons are the bar's
//! control height, like the mode segments.

use iced::widget::{container, row};
use iced::{Alignment, Border, Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_sketch::plane::PlaneKind;
use signex_sketch::unit::Quantity;
use signex_types::sketch::SketchHost;
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text, theme_ext};

use crate::app::FootprintDocument;
use crate::library::editor::footprint::pads_active_bar::EDITOR_BAR_CONTROL_HEIGHT;
use crate::library::editor::footprint::parameters_table::SketchParametersMsg;
use crate::library::editor::footprint::parameters_table::state::display_value;
use crate::library::editor::footprint::state::EditorMode;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::styles::{Radii, accent_button, outline_button};

const TS: crate::styles::TypeScale = crate::styles::TypeScale::DEFAULT;
const SP: crate::styles::Spacing = crate::styles::Spacing::DEFAULT;

/// The plane new sketch geometry goes on, as the caption's selector: the
/// first plane, Top when the sketch has none yet.
fn plane_key(editor: &FootprintDocument) -> &'static str {
    let first = editor
        .primitive()
        .sketch
        .as_ref()
        .and_then(|s| s.planes.first());
    match first.map(|p| &p.kind) {
        Some(PlaneKind::BodyTop { .. }) => "body",
        Some(PlaneKind::BoardTop) | None => "top",
    }
}

/// The caption and the Parameters button of `editor`, in a row.
fn caption_and_parameters<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let caption_id = match editor.gui.state.sketch_host() {
        SketchHost::Footprint => ids::SKETCH_INFO_FOOTPRINT,
        SketchHost::Board => ids::SKETCH_INFO_BOARD,
    };
    let (grid, _) = display_value(Quantity::length(editor.gui.state.snap_options.grid_step_mm));
    let caption = t!(
        i18n,
        caption_id,
        "plane" => plane_key(editor),
        "grid" => grid
    );
    let parameters = LibraryMessage::PrimitiveEditorEvent {
        path: editor.path.clone(),
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SketchParameters(
            SketchParametersMsg::TableToggled,
        )),
    };
    let table_open = editor.gui.state.parameters_table.is_some();
    let bar = row![
        text(caption)
            .size(TS.caption)
            .color(theme_ext::text_secondary(tokens)),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    // Mockup rows 179 and 219: Import DXF… beside Parameters, on a board and
    // a footprint sketch alike.
    let import = LibraryMessage::PrimitiveEditorEvent {
        path: editor.path.clone(),
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SketchImportDxfRequested),
    };
    bar.push(bar_button(
        t!(i18n, ids::BOARD_SKETCH_DXF_OPEN),
        false,
        import,
        tokens,
    ))
    .push(bar_button(
        t!(i18n, ids::SKETCH_INFO_PARAMETERS),
        table_open,
        parameters,
        tokens,
    ))
    .boxed()
}

/// A button of the bar, as tall as the bar's mode segments (mockup rows 179
/// and 187, `.btn.sm`), its caption-size label centred; accent while `on`.
fn bar_button<'a>(
    label: impl Into<Label<'a>>,
    on: bool,
    msg: LibraryMessage,
    tokens: &ThemeTokens,
) -> Element<'a, LibraryMessage> {
    type Style =
        Box<dyn Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style>;
    let style: Style = if on {
        Box::new(accent_button(tokens))
    } else {
        Box::new(outline_button(tokens))
    };
    let face = text(label)
        .size(TS.caption)
        .height(Length::Fill)
        .wrapping(iced::widget::text::Wrapping::None)
        .align_y(iced::alignment::Vertical::Center);
    button(face)
        .padding([0.0, SP.m])
        .height(Length::Fixed(EDITOR_BAR_CONTROL_HEIGHT))
        .on_press(msg)
        .style(style)
        .boxed()
}

/// The sketch half of a footprint's editor bar (mockup row 187): the caption and
/// Parameters in Sketch mode, nothing in the other modes.
pub fn editor_bar_items<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Option<Element<'a, LibraryMessage>> {
    (editor.gui.state.mode == EditorMode::Sketch)
        .then(|| caption_and_parameters(editor, tokens, i18n))
}

/// The framed bar of a board sketch, unplaced: the board sketch's chrome row
/// (`board_sketch`) puts it at the canvas's top right, under the Active Bar.
pub fn board_bar<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let fill = theme_ext::to_color(&tokens.panel_bg);
    let line = theme_ext::border_color(tokens);
    container(caption_and_parameters(editor, tokens, i18n))
        .padding([SP.xs, SP.m])
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(fill.into()),
            border: Border {
                width: 1.0,
                color: line,
                radius: Radii::GRAPHITE.card.into(),
                ..Border::default()
            },
            ..Default::default()
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::editor_bar_items;
    use crate::active_bar::ActiveBarSize;
    use crate::app::FootprintDocument;
    use crate::layout_probe::{LaidOutText, lay_out_texts};
    use crate::library::editor::footprint::pads_active_bar::mode_switcher_overlay;
    use crate::library::editor::footprint::parameters_table::view::TOP_CLEARANCE_EM;
    use crate::library::editor::footprint::state::EditorMode;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The footprint editor bar of an empty footprint in `mode`, laid out in
    /// a 1400 x 900 canvas, its texts without Fluent's isolation marks.
    fn bar_texts(mode: EditorMode) -> Vec<LaidOutText> {
        sized_bar_texts(mode, ActiveBarSize::Small)
    }

    /// [`bar_texts`] under an Active Bar drawn at `size`.
    fn sized_bar_texts(mode: EditorMode, size: ActiveBarSize) -> Vec<LaidOutText> {
        let path = std::path::PathBuf::from("bar.snxfpt");
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("bar"));
        let mut editor = FootprintDocument::new(path, file);
        editor.gui.state.mode = mode;
        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let i18n = signex_i18n::I18n::en_us();
        let trailing = editor_bar_items(&editor, &tokens, &i18n);
        lay_out_texts(
            mode_switcher_overlay(&editor, &tokens, &i18n, trailing, size),
            iced::Size::new(1400.0, 900.0),
        )
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            ..t
        })
        .collect()
    }

    fn find<'t>(texts: &'t [LaidOutText], label: &str) -> &'t LaidOutText {
        texts
            .iter()
            .find(|t| t.text == label)
            .unwrap_or_else(|| panic!("no {label:?} in {texts:?}"))
    }

    #[test]
    fn the_bar_reads_footprint_sketch_then_3d_left_to_right() {
        let texts = bar_texts(EditorMode::Normal);
        let footprint = find(&texts, "Footprint").bounds;
        let sketch = find(&texts, "Sketch").bounds;
        let three_d = find(&texts, "3D").bounds;
        assert!(footprint.x < sketch.x && sketch.x < three_d.x);
        assert!(!texts.iter().any(|t| t.text == "Pads"));
    }

    #[test]
    fn the_bar_sits_at_the_top_right_under_the_active_bar_band() {
        let band = crate::active_bar::bar_top_margin()
            + crate::active_bar::bar_height_for(&signex_widgets::active_bar::Metrics::GRAPHITE);
        for mode in [EditorMode::Normal, EditorMode::Sketch, EditorMode::View3d] {
            let texts = bar_texts(mode);
            assert!(!texts.is_empty(), "{mode:?}");
            for t in &texts {
                assert!(t.bounds.y >= band, "{mode:?}: {t:?} reaches the Active Bar");
                assert!(
                    t.bounds.x > 700.0,
                    "{mode:?}: {t:?} is not on the right half"
                );
            }
        }
    }

    /// #2710: the editor bar stays under the Active Bar's band at every
    /// Active bar size, and above the parameters table card, which moves
    /// down with it.
    #[test]
    fn the_bar_sits_under_the_band_of_every_active_bar_size() {
        use crate::library::editor::footprint::parameters_table::view::top_clearance;
        for size in ActiveBarSize::ALL {
            let band = crate::active_bar::bar_top_margin()
                + crate::active_bar::bar_height_for(&size.metrics());
            for mode in [EditorMode::Normal, EditorMode::Sketch, EditorMode::View3d] {
                let texts = sized_bar_texts(mode, size);
                assert!(!texts.is_empty(), "{size:?} {mode:?}");
                for t in &texts {
                    assert!(t.bounds.y >= band, "{size:?} {mode:?}: {t:?}");
                    assert!(
                        t.bounds.y + t.bounds.height <= top_clearance(size),
                        "{size:?} {mode:?}: {t:?} reaches the table"
                    );
                }
            }
        }
    }

    #[test]
    fn in_sketch_mode_the_caption_and_parameters_follow_the_3d_toggle() {
        let texts = bar_texts(EditorMode::Sketch);
        let three_d = find(&texts, "3D").bounds;
        let caption = texts
            .iter()
            .find(|t| t.text.starts_with("Footprint sketch"))
            .unwrap_or_else(|| panic!("no caption in {texts:?}"))
            .bounds;
        let parameters = find(&texts, "Parameters").bounds;
        assert!(three_d.x < caption.x && caption.x < parameters.x);
        // The open parameters table card starts lower down.
        let card_top = crate::styles::TypeScale::DEFAULT.body * TOP_CLEARANCE_EM;
        for t in &texts {
            assert!(
                t.bounds.y + t.bounds.height <= card_top,
                "{t:?} reaches the table"
            );
        }
    }

    /// Mockup rows 179 and 219 (#2818): Import DXF… sits before Parameters on
    /// a board sketch and on a footprint sketch.
    #[test]
    fn both_sketch_bars_offer_import_dxf_before_parameters() {
        let board: signex_types::pcb::PcbBoard =
            serde_json::from_value(serde_json::json!({ "uuid": uuid::Uuid::nil() }))
                .expect("a board");
        let session =
            crate::app::BoardSketchSession::open(std::path::Path::new("bar.snxpcb"), &board);
        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let i18n = signex_i18n::I18n::en_us();
        let texts = lay_out_texts(
            super::board_bar(&session.editor, &tokens, &i18n),
            iced::Size::new(1400.0, 900.0),
        );
        let import = find(&texts, "Import DXF…").bounds;
        let parameters = find(&texts, "Parameters").bounds;
        assert!(import.x < parameters.x);
        let footprint = bar_texts(EditorMode::Sketch);
        let import = find(&footprint, "Import DXF…").bounds;
        let parameters = find(&footprint, "Parameters").bounds;
        assert!(import.x < parameters.x);
    }

    /// Import DXF… in a footprint's sketch bar sends the message the
    /// footprint tab answers with the file dialog (mockup row 219).
    #[test]
    fn the_footprint_import_dxf_button_asks_the_tab_for_the_file() {
        let path = std::path::PathBuf::from("bar.snxfpt");
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("bar"));
        let mut editor = FootprintDocument::new(path.clone(), file);
        editor.gui.state.mode = EditorMode::Sketch;
        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let i18n = signex_i18n::I18n::en_us();
        let bar = super::editor_bar_items(&editor, &tokens, &i18n).expect("in sketch mode");
        let window = iced::Size::new(1400.0, 900.0);
        let sent = crate::layout_probe::messages_on_click(bar, window, "Import DXF…");
        assert!(matches!(
            sent.as_slice(),
            [crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
                path: sent_path,
                msg: crate::library::messages::PrimitiveEdit::Footprint(
                    crate::library::messages::FootprintEditorMsg::SketchImportDxfRequested
                ),
            }] if *sent_path == path
        ));
    }

    #[test]
    fn outside_sketch_mode_the_bar_has_no_caption_or_parameters() {
        for mode in [EditorMode::Normal, EditorMode::View3d] {
            let texts = bar_texts(mode);
            assert!(
                !texts.iter().any(|t| t.text == "Parameters"),
                "{mode:?}: {texts:?}"
            );
            assert!(!texts.iter().any(|t| t.text.starts_with("Footprint sketch")));
        }
    }
}
