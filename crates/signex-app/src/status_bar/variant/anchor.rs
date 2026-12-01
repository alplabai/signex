//! Where the Variant popover opens: above the Variant segment, the card's
//! left edge at the segment's (#3374, mockup row 59 a), as the board
//! popovers open above theirs (`board/anchor.rs`).
//!
//! The segment is the first of the bar's right side. Every segment after it
//! up to the Panels button is measured from the texts the bar draws, so the
//! card follows the segment when the selection, the zoom or a warning chip
//! moves it.

use signex_i18n::{I18n, ids, t};
use signex_types::schematic::SelectedItem;

use super::super::board::{
    BAR_GLYPH, counters_width, drawn_width, panels_width, ui_font, view_angle_width,
};
use super::super::graphite::{BAR_GAP, BAR_PADDING, SP, TS, mono_font, zoom_text};
use super::super::{BoardReadout, ViewAngleReadout, selection_summary};
use super::{SEGMENT_PADDING, VariantReadout, segment_label};
use crate::styles::HAIRLINE;

/// What the bar of one window shows from the Variant segment rightwards, as
/// far as the anchor needs it. The same values the bar is drawn from.
pub(crate) struct VariantAnchorBar<'a> {
    pub variant: &'a VariantReadout,
    /// The board counters, on a board tab; they stand in for the selection.
    pub board: Option<&'a BoardReadout>,
    /// The selection and the pin a click picked on it, off a board.
    pub selected: &'a [SelectedItem],
    pub focused_pin: Option<&'a str>,
    pub view_angle: Option<&'a ViewAngleReadout>,
    pub missing_libraries: usize,
    pub missing_assets: usize,
    pub zoom: f64,
    pub window_width: f32,
}

fn mono_width(s: &str) -> f32 {
    drawn_width(s, TS.body, mono_font())
}

/// Width of a pill holding a mono text: the selection and the two warning
/// chips.
fn pill_width(s: &str) -> f32 {
    2.0 * SEGMENT_PADDING + mono_width(s)
}

/// Width of the Variant segment: its padding, the glyph, the text and the
/// chevron.
fn segment_width(variant: &VariantReadout, i18n: &I18n) -> f32 {
    let label = segment_label(variant, i18n).to_string();
    2.0 * SEGMENT_PADDING
        + BAR_GLYPH
        + SP.s
        + drawn_width(&label, TS.body, ui_font(iced::font::Weight::Normal))
        + SP.s
        + BAR_GLYPH
}

/// Widths of the segments after the Variant segment on the right side, in
/// the bar's order (`clusters::segments`): the board counters or the
/// selection, the angle, the two warning chips, the rule and the zoom.
fn widths_after(bar: &VariantAnchorBar<'_>, i18n: &I18n) -> Vec<f32> {
    let mut widths = Vec::new();
    if let Some(board) = bar.board {
        widths.push(counters_width(board, i18n));
    } else if let Some(selection) = selection_summary(bar.selected, bar.focused_pin, i18n) {
        widths.push(pill_width(&selection.to_string()));
    }
    if let Some(angle) = bar.view_angle {
        widths.push(view_angle_width(angle));
    }
    if bar.missing_libraries > 0 {
        let chip = t!(i18n, ids::LIBRARY_RECOVERY_MISSING_CHIP, "count" => bar.missing_libraries);
        widths.push(pill_width(&chip.to_string()));
    }
    if bar.missing_assets > 0 {
        let chip = t!(i18n, ids::IMAGES_STATUS_MISSING, "count" => bar.missing_assets);
        widths.push(pill_width(&chip.to_string()));
    }
    widths.push(HAIRLINE);
    widths.push(mono_width(&zoom_text(i18n, bar.zoom).to_string()));
    widths
}

/// Where the Variant segment starts, from the window's left edge.
fn segment_left(bar: &VariantAnchorBar<'_>, i18n: &I18n) -> f32 {
    let after: f32 = widths_after(bar, i18n)
        .iter()
        .map(|width| BAR_GAP + width)
        .sum();
    bar.window_width
        - BAR_PADDING.right
        - panels_width(i18n)
        - BAR_GAP
        - after
        - segment_width(bar.variant, i18n)
}

/// The left edge of the Variant card, at the segment's left edge and kept
/// inside the window.
pub(crate) fn popover_left(bar: &VariantAnchorBar<'_>, i18n: &I18n) -> f32 {
    let most =
        (bar.window_width - crate::status_bar::POPUP_WIDTH - crate::status_bar::POPUP_RIGHT_MARGIN)
            .max(0.0);
    segment_left(bar, i18n).clamp(0.0, most)
}

#[cfg(test)]
mod tests {
    use super::super::super::{
        ConnectionTally, DrcTally, Readout, SurfaceReadout, ViewAngleReadout, clusters,
    };
    use super::*;
    use signex_types::schematic::SelectedKind;
    use signex_types::theme::{ThemeId, theme_tokens};

    const WINDOW: f32 = 1440.0;

    fn lite() -> VariantReadout {
        VariantReadout {
            active: Some("Lite".into()),
        }
    }

    fn readout<'r>(surface: SurfaceReadout, selected: &[SelectedItem], zoom: f64) -> Readout<'r> {
        Readout {
            x: 0.0,
            y: 40.0,
            grid_visible: true,
            snap_enabled: true,
            zoom,
            unit: signex_types::coord::Unit::Mm,
            tool: "Select".into(),
            grid_size_mm: 1.27,
            selection: selection_summary(selected, None, &I18n::en_us()),
            pending_git_commits: 0,
            board_import: None,
            step_export: None,
            activity: None,
            surface,
        }
    }

    /// Where the laid-out bar starts the Variant segment: its text, less
    /// the padding, the glyph and the gap before the text.
    fn laid_out_segment_left(r: &Readout<'_>) -> f32 {
        let i18n = I18n::en_us();
        let tokens = theme_tokens(ThemeId::GraphiteLight);
        let texts = crate::layout_probe::lay_out_texts(
            clusters::view(r, &tokens, &i18n),
            iced::Size::new(WINDOW, 28.0),
        );
        let text = texts
            .iter()
            .find(|t| t.text.replace(['\u{2068}', '\u{2069}'], "") == "Variant: Lite")
            .expect("the Variant segment is drawn");
        text.bounds.x - SEGMENT_PADDING - BAR_GLYPH - SP.s
    }

    /// #3374, mockup row 59 a: on a sheet with a selection and a missing
    /// library chip after the segment, the card's left edge is the
    /// segment's left edge as the real bar lays it out.
    #[test]
    fn the_card_opens_at_the_laid_out_segment_on_a_sheet() {
        let i18n = I18n::en_us();
        let variant = lite();
        let selected = [
            SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Symbol),
            SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Wire),
        ];
        let surface = SurfaceReadout {
            variant: Some(variant.clone()),
            missing_libraries: 1,
            ..SurfaceReadout::default()
        };
        let drawn = laid_out_segment_left(&readout(surface, &selected, 250.0));
        let bar = VariantAnchorBar {
            variant: &variant,
            board: None,
            selected: &selected,
            focused_pin: None,
            view_angle: None,
            missing_libraries: 1,
            missing_assets: 0,
            zoom: 250.0,
            window_width: WINDOW,
        };
        let left = popover_left(&bar, &i18n);
        assert!((left - drawn).abs() <= 1.0, "card {left}, segment {drawn}");
    }

    /// #3374: on a board the counters and the view angle sit after the
    /// segment; the card still opens at the segment.
    #[test]
    fn the_card_opens_at_the_laid_out_segment_on_a_board() {
        let i18n = I18n::en_us();
        let variant = lite();
        let board = BoardReadout {
            connections: Some(ConnectionTally {
                routed: 38,
                total: 46,
                unrouted: 8,
            }),
            drc: DrcTally::NotRun,
            selected: 2,
            open: None,
            grid_extra: false,
        };
        let angle = ViewAngleReadout {
            caption: signex_i18n::t!(i18n, signex_i18n::ids::PCB_STATUS_VIEW_ANGLE),
            value: "0°".into(),
            tooltip: signex_i18n::t!(i18n, signex_i18n::ids::PCB_STATUS_VIEW_ANGLE_TIP),
            placeholder: signex_i18n::t!(i18n, signex_i18n::ids::PCB_STATUS_VIEW_ANGLE_PLACEHOLDER),
            entry: None,
        };
        let surface = SurfaceReadout {
            variant: Some(variant.clone()),
            board: Some(board.clone()),
            view_angle: Some(angle.clone()),
            ..SurfaceReadout::default()
        };
        let drawn = laid_out_segment_left(&readout(surface, &[], 400.0));
        let bar = VariantAnchorBar {
            variant: &variant,
            board: Some(&board),
            selected: &[],
            focused_pin: None,
            view_angle: Some(&angle),
            missing_libraries: 0,
            missing_assets: 0,
            zoom: 400.0,
            window_width: WINDOW,
        };
        let left = popover_left(&bar, &i18n);
        assert!((left - drawn).abs() <= 1.0, "card {left}, segment {drawn}");
    }

    /// A longer selection summary pushes the segment, and its card, left.
    #[test]
    fn the_card_follows_the_segment_as_the_bar_after_it_grows() {
        let i18n = I18n::en_us();
        let variant = lite();
        let bar = |selected: &[SelectedItem]| {
            popover_left(
                &VariantAnchorBar {
                    variant: &variant,
                    board: None,
                    selected,
                    focused_pin: None,
                    view_angle: None,
                    missing_libraries: 0,
                    missing_assets: 0,
                    zoom: 100.0,
                    window_width: WINDOW,
                },
                &i18n,
            )
        };
        let one = [SelectedItem::new(
            uuid::Uuid::now_v7(),
            SelectedKind::Symbol,
        )];
        let mixed = [
            SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Symbol),
            SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Label),
            SelectedItem::new(uuid::Uuid::now_v7(), SelectedKind::Drawing),
        ];
        assert!(bar(&[]) > bar(&one));
        assert!(bar(&one) > bar(&mixed));
    }

    /// A window too narrow for the card keeps it inside: never past the
    /// left edge, never over the right margin.
    #[test]
    fn the_card_stays_inside_a_narrow_window() {
        let i18n = I18n::en_us();
        let variant = lite();
        for width in [120.0, 300.0, 400.0] {
            let bar = VariantAnchorBar {
                variant: &variant,
                board: None,
                selected: &[],
                focused_pin: None,
                view_angle: None,
                missing_libraries: 3,
                missing_assets: 2,
                zoom: 100.0,
                window_width: width,
            };
            let left = popover_left(&bar, &i18n);
            assert!(left >= 0.0, "{width}: {left}");
            if width >= crate::status_bar::POPUP_WIDTH + crate::status_bar::POPUP_RIGHT_MARGIN {
                assert!(
                    left + crate::status_bar::POPUP_WIDTH
                        <= width - crate::status_bar::POPUP_RIGHT_MARGIN,
                    "{width}: {left}"
                );
            }
        }
    }
}
