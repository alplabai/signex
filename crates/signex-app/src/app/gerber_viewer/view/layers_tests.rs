//! Mockup row 193: the layer list's rows are one line each, the eye is a
//! toggle button, and the toolbar ends in the zoom readout. Light and Dark.

use std::path::PathBuf;
use std::sync::Arc;

use iced::{Point, Size};
use signex_gerber::{Package, ReadFile, assemble, read_file};
use signex_types::theme::{ThemeId, theme_tokens};

use super::{Look, TS, layers, toolbar};
use crate::app::gerber_viewer::GerberViewerMsg;
use crate::app::gerber_viewer::state::OpenPackage;
use crate::layout_probe::{find, lay_out_texts, messages_on_click_at};
use crate::styles::LINE_HEIGHT;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WINDOW: Size = Size::new(320.0, 400.0);

fn copper(function: &str) -> String {
    format!(
        "%FSLAX46Y46*%\n%MOMM*%\n%TF.FileFunction,{function}*%\n%ADD10C,1.000000*%\nD10*\nX0Y0D03*\n%TD*%\nM02*\n"
    )
}

fn opened() -> OpenPackage {
    let files: Vec<ReadFile> = [("b-L1.gbr", "Copper,L1,Top"), ("b-L2.gbr", "Copper,L2,Bot")]
        .iter()
        .map(|(name, function)| read_file(name, copper(function).as_bytes()))
        .collect();
    let package: Arc<Package> = Arc::new(assemble(files));
    OpenPackage::new(package, vec![PathBuf::from("b")])
}

/// Each layer is one line: the file names of two rows sit one row apart,
/// not a name line and a file line apart.
#[test]
fn a_layer_row_is_one_line_in_both_themes() {
    let open = opened();
    let i18n = signex_i18n::I18n::en_us_ref();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let look = Look {
            tokens: &tokens,
            i18n,
        };
        let texts = lay_out_texts(layers::view(look, &open), WINDOW);
        let (first, second) = (find(&texts, "b-L1.gbr"), find(&texts, "b-L2.gbr"));
        let stride = (second.bounds.center_y() - first.bounds.center_y()).abs();
        let one_line = TS.dense * LINE_HEIGHT + 4.0 * crate::styles::Spacing::DEFAULT.xs;
        assert!(
            stride < one_line + TS.caption * LINE_HEIGHT / 2.0,
            "{id:?}: {stride}"
        );
    }
}

/// The eye is a button: a click on it, left of the row's name, hides or
/// shows the layer.
#[test]
fn the_eye_is_a_toggle_button_in_both_themes() {
    let open = opened();
    let i18n = signex_i18n::I18n::en_us_ref();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let look = Look {
            tokens: &tokens,
            i18n,
        };
        let texts = lay_out_texts(layers::view(look, &open), WINDOW);
        let y = find(&texts, "b-L1.gbr").bounds.center_y();
        let toggled = (0..60).step_by(3).any(|x| {
            messages_on_click_at(
                layers::view(look, &open),
                WINDOW,
                None,
                Point::new(x as f32, y),
            )
            .iter()
            .any(|m| matches!(m, GerberViewerMsg::LayerVisibilityToggled(_)))
        });
        assert!(toggled, "{id:?}: no eye toggles a layer");
    }
}

/// Mockup row 193 (#3479 T11): every tool of the bar leads with its 12 px
/// glyph, so each label starts at least a glyph in from the face around it
/// (a bare label starts only the button's padding in).
#[test]
fn every_toolbar_tool_leads_with_its_glyph_in_both_themes() {
    use crate::app::gerber_viewer::state::GerberViewerState;
    use crate::kit::metrics::BUTTON_GLYPH;
    use crate::layout_probe::{frame_around, lay_out_frames};
    use signex_widgets::doc_tab_shell::{DocTabShell, DocTabShellStyle};
    let viewer = GerberViewerState {
        open: Some(opened()),
        ..GerberViewerState::default()
    };
    let i18n = signex_i18n::I18n::en_us_ref();
    let window = Size::new(1600.0, 200.0);
    for id in THEMES {
        let tokens = theme_tokens(id);
        let look = Look {
            tokens: &tokens,
            i18n,
        };
        let shell = || {
            use iced::Widget as _;
            let body = iced::widget::Space::new();
            DocTabShell::new(
                body.boxed(),
                DocTabShellStyle::from_tokens(&tokens, TS.body),
            )
            .toolbar(toolbar::view(look, &viewer))
            .view()
        };
        let texts = lay_out_texts(shell(), window);
        let frames = lay_out_frames(shell(), window);
        for label in [
            "Open",
            "Flip",
            "Drills",
            "Highlight net",
            "Measure",
            "Compare with board",
        ] {
            let words = find(&texts, label).bounds;
            let face = frame_around(&frames, words);
            assert!(
                words.x - face.x >= BUTTON_GLYPH,
                "{id:?}: {label} starts {} in from its face",
                words.x - face.x
            );
        }
    }
}

/// The toolbar's zoom readout shows the camera as a percent of the fit.
#[test]
fn the_zoom_readout_shows_a_percent_in_both_themes() {
    let i18n = signex_i18n::I18n::en_us_ref();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let look = Look {
            tokens: &tokens,
            i18n,
        };
        let texts = lay_out_texts(toolbar::zoom_readout(look, 1.5), WINDOW);
        find(&texts, "150%");
    }
}
