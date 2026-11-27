//! Rotated text on the CPU canvas is laid out once and reused (#2128): an idle
//! frame lays out no rotated text and draws it in a constant number of runs,
//! however many rotated labels the sheet has.
//!
//! The counters need no GPU: they count what the retained layers hand to the
//! frame when they build (`RetainedContent::outline_texts`, `text_runs`).

use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};

use super::gpu_mount_tests::slot_with;
use super::tests::test_prefs;
use super::*;

fn bounds() -> Rectangle {
    Rectangle::with_size(iced::Size::new(800.0, 600.0))
}

/// `n` horizontal and `n` vertical net labels in a grid on screen.
fn labelled_sheet(n: usize) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    for i in 0..n {
        let (x, y) = (5.0 + (i % 10) as f64 * 9.0, 5.0 + (i / 10) as f64 * 6.0);
        sheet.labels.push(Label::new(
            format!("H{i}"),
            Point::new(x, y),
            LabelType::Net,
        ));
        sheet.labels.push(Label {
            rotation: 90.0,
            ..Label::new(format!("V{i}"), Point::new(x + 4.0, y), LabelType::Net)
        });
    }
    sheet
}

/// One frame of `slot`, drawn as the widget draws it.
fn draw_frame(slot: &CanvasSlot, renderer: &iced::Renderer) {
    let (overrides, filters) = (Default::default(), Default::default());
    let prefs = test_prefs(&overrides, &filters);
    SchematicCanvas::new(slot, prefs).draw_surface(
        &CanvasState::default(),
        renderer,
        bounds(),
        mouse::Cursor::Unavailable,
        true,
    );
}

/// The retained layers that draw scene text on the CPU canvas.
fn text_layers(slot: &CanvasSlot) -> [std::cell::Ref<'_, draw::RetainedContent>; 1] {
    [slot.content_surface.borrow()]
}

/// Rotated texts laid out so far, over every layer.
fn outline_texts(slot: &CanvasSlot) -> u32 {
    text_layers(slot).iter().map(|l| l.outline_texts()).sum()
}

/// Runs of one text kind in the last build of every layer.
fn text_runs(slot: &CanvasSlot) -> u32 {
    text_layers(slot).iter().map(|l| l.text_runs()).sum()
}

/// How often the layers were built.
fn rebuilds(slot: &CanvasSlot) -> u32 {
    text_layers(slot).iter().map(|l| l.rebuilds()).sum()
}

/// The measurement #2128 asks for first: the second of two identical idle
/// frames does no rotated-text work, and the runs (renderer sections) of text
/// do not grow with the number of rotated labels.
#[test]
fn an_idle_frame_lays_out_no_rotated_text_and_its_text_runs_do_not_grow() {
    let renderer = crate::layout_probe::headless_renderer();
    let mut runs = Vec::new();
    for n in [8_usize, 64] {
        let slot = slot_with(&labelled_sheet(n));
        draw_frame(&slot, &renderer);
        let (built, laid_out) = (rebuilds(&slot), outline_texts(&slot));
        assert_eq!(
            laid_out, n as u32,
            "{n} labels: the first frame lays out each"
        );
        draw_frame(&slot, &renderer);
        assert_eq!(rebuilds(&slot), built, "{n} labels: the idle frame rebuilt");
        assert_eq!(
            outline_texts(&slot),
            laid_out,
            "{n} labels: the idle frame laid out rotated text again"
        );
        runs.push(text_runs(&slot));
    }
    assert_eq!(
        runs[0], runs[1],
        "the text runs grow with the rotated labels"
    );
    assert_eq!(
        runs[0], 2,
        "atlas texts in one run, rotated texts in one more"
    );
}
