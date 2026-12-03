//! Layout of the schematic Document Options General tab at the dock widths
//! it opens at, in both Graphite themes: one inset for every checkbox row of
//! Page Options, and General labels that fit their column on one line.

use super::view_properties_general;
use crate::panels::PanelContext;
use crate::layout_probe::{find, lay_out_texts, probe_points};
use iced::{Point, Size, Widget as _};
use signex_types::theme::{ThemeId, theme_tokens};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
/// Dock widths: the default right dock, and the 320 px dock it grows to.
const DOCK_WIDTHS: [f32; 2] = [300.0, 320.0];

fn context(theme: ThemeId) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(theme);
    ctx.theme_id = theme;
    ctx
}

fn window(width: f32) -> Size {
    Size::new(width, 4000.0)
}

/// Left edge of the control on the row of the text `label`: the first x,
/// scanning right from the panel edge, where a click publishes a message.
fn checkbox_left(ctx: &PanelContext, width: f32, label: &str) -> f32 {
    let texts = lay_out_texts(
        view_properties_general(ctx, iced::Color::BLACK).boxed(),
        window(width),
    );
    let y = find(&texts, label).bounds.center_y();
    let xs: Vec<f32> = (0..240).map(|step| step as f32 * 0.25).collect();
    let points: Vec<Point> = xs.iter().map(|&x| Point::new(x, y)).collect();
    let probes = probe_points(
        view_properties_general(ctx, iced::Color::BLACK).boxed(),
        window(width),
        &points,
    );
    xs.into_iter()
        .zip(probes)
        .find(|(_, probe)| !probe.clicked.is_empty())
        .map(|(x, _)| x)
        .unwrap_or_else(|| panic!("no checkbox on the {label:?} row"))
}

/// Every checkbox row of Page Options starts its box at one x: the row
/// inset the other Properties rows use.
#[test]
fn page_options_checkbox_rows_share_one_inset() {
    for theme in THEMES {
        let ctx = context(theme);
        for width in DOCK_WIDTHS {
            let border = checkbox_left(&ctx, width, "Show Border");
            let title_block = checkbox_left(&ctx, width, "Show Title Block");
            assert_eq!(border, title_block, "{theme:?} at {width}");
        }
    }
}

/// At the dock widths, every General label lays out on one line.
#[test]
fn general_labels_fit_on_one_line_at_the_dock_width() {
    for theme in THEMES {
        let ctx = context(theme);
        for width in DOCK_WIDTHS {
            let texts = lay_out_texts(
                view_properties_general(&ctx, iced::Color::BLACK).boxed(),
                window(width),
            );
            let line = find(&texts, "Units").bounds.height;
            for label in [
                "Units",
                "Visible Grid",
                "Snap Grid",
                "Snap to Hotspots",
                "Sheet Color",
            ] {
                let height = find(&texts, label).bounds.height;
                assert!(
                    height < line * 1.5,
                    "{label:?} wraps ({height} px, a line is {line}) in {theme:?} at {width}"
                );
            }
        }
    }
}
