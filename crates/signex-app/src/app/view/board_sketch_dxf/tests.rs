//! #2852, mockup row 179c: the Import DXF card's three steps laid out. The
//! mapping ends in Next: check profiles; the check names each problem with
//! the heal tolerance and the two ways to import; the result names what
//! landed and closes with Done. The preview rings each problem.

use std::sync::Arc;

use iced::Size;
use signex_engine::pcb::dxf::DxfSource;
use signex_i18n::I18n;
use signex_sketch::plane::PlaneId;
use signex_types::pcb_origin::BoardOrigin;
use signex_types::theme::{ThemeId, theme_tokens};

use super::overlay;
use super::preview::{EXTENT_WALKS, PreviewCache, drawing, layer_caption, marks};
use crate::app::state::{DxfImportMode, DxfSketchTarget, SketchDxfDialog, SketchDxfMsg};
use crate::app::{DxfImportMsg, Message, PcbMsg};
use crate::layout_probe::{lay_out_inputs, lay_out_texts, messages_on_click};

const WINDOW: Size = Size::new(1400.0, 900.0);

/// The mockup's lid: a 60 x 40 outline open 0.04 mm at (57.00, 0.00), its
/// top edge drawn as two overlapping lines, four holes and a text layer.
const LID: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n8\nBOARD\n10\n0\n20\n0\n11\n56.96\n21\n0\n\
0\nLINE\n8\nBOARD\n10\n57\n20\n0\n11\n60\n21\n0\n\
0\nLINE\n8\nBOARD\n10\n60\n20\n0\n11\n60\n21\n40\n\
0\nLINE\n8\nBOARD\n10\n60\n20\n40\n11\n26\n21\n40\n\
0\nLINE\n8\nBOARD\n10\n30\n20\n40\n11\n0\n21\n40\n\
0\nLINE\n8\nBOARD\n10\n0\n20\n40\n11\n0\n21\n0\n\
0\nCIRCLE\n8\nHOLES\n10\n3.5\n20\n3.5\n40\n1.6\n\
0\nCIRCLE\n8\nHOLES\n10\n56.5\n20\n3.5\n40\n1.6\n\
0\nCIRCLE\n8\nHOLES\n10\n56.5\n20\n36.5\n40\n1.6\n\
0\nCIRCLE\n8\nHOLES\n10\n3.5\n20\n36.5\n40\n1.6\n\
0\nTEXT\n8\nTEXT\n10\n0\n20\n0\n\
0\nENDSEC\n0\nEOF\n";

fn lid() -> SketchDxfDialog {
    let source = Arc::new(DxfSource::read(LID).expect("the file reads"));
    SketchDxfDialog::open(
        "enclosure-lid.dxf".into(),
        source,
        BoardOrigin::default(),
        false,
    )
}

fn checking() -> SketchDxfDialog {
    let mut dialog = lid();
    dialog.apply(SketchDxfMsg::CheckRequested);
    dialog
}

/// The board the card in these tests sits over.
fn board() -> DxfSketchTarget {
    DxfSketchTarget::Board("enclosure.snxpcb".into())
}

/// Every laid-out text of the card, without the isolation marks.
fn texts(dialog: &SketchDxfDialog) -> Vec<String> {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    lay_out_texts(overlay(&board(), dialog, &tokens, &i18n), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn click_over(target: &DxfSketchTarget, dialog: &SketchDxfDialog, label: &str) -> Vec<Message> {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    messages_on_click(overlay(target, dialog, &tokens, &i18n), WINDOW, label)
}

fn click(dialog: &SketchDxfDialog, label: &str) -> Vec<Message> {
    click_over(&board(), dialog, label)
}

/// Whether `event` was sent to [`board`]'s card.
fn sent(messages: &[Message], event: &SketchDxfMsg) -> bool {
    sent_to(messages, &board(), event)
}

fn sent_to(messages: &[Message], target: &DxfSketchTarget, event: &SketchDxfMsg) -> bool {
    messages.iter().any(|m| {
        matches!(
            m,
            Message::Pcb(PcbMsg::DxfImport(DxfImportMsg::SketchDialog { target: t, event: e }))
                if t == target && e == event
        )
    })
}

/// #3316 review: the card's every button names the sketch it sits over, so
/// a footprint's card acts on that footprint from any window.
#[test]
fn every_button_names_the_sketch_the_card_sits_over() {
    let footprint = DxfSketchTarget::Footprint("lid.snxfpt".into());
    let dialog = lid();
    let next = click_over(&footprint, &dialog, "Next: check profiles");
    assert!(sent_to(&next, &footprint, &SketchDxfMsg::CheckRequested));
    assert!(
        !sent(&next, &SketchDxfMsg::CheckRequested),
        "not the board's"
    );
    let cancel = click_over(&footprint, &dialog, "Cancel");
    assert!(sent_to(&cancel, &footprint, &SketchDxfMsg::Cancelled));
    let heal = click_over(&footprint, &checking(), "Heal and merge");
    let confirmed = SketchDxfMsg::Confirmed(DxfImportMode::HealAndMerge);
    assert!(sent_to(&heal, &footprint, &confirmed));
}

#[test]
fn the_mapping_ends_in_next_check_profiles() {
    let dialog = lid();
    let shown = texts(&dialog);
    assert!(
        shown.iter().any(|t| t == "Next: check profiles"),
        "{shown:?}"
    );
    assert!(!shown.iter().any(|t| t == "Import"), "{shown:?}");
    let messages = click(&dialog, "Next: check profiles");
    assert!(sent(&messages, &SketchDxfMsg::CheckRequested));
}

#[test]
fn the_check_names_each_problem_and_the_closed_circles() {
    let shown = texts(&checking());
    for line in [
        "2 problems in 5 profiles",
        "Board outline open: gap 0.04 mm at (56.98, 0.00)",
        "2 overlapping segments at (28.00, 40.00)",
        "4 circles closed",
        "Heal under",
        "Heal and merge",
        "Import as is",
    ] {
        assert!(shown.iter().any(|t| t == line), "{line:?} in {shown:?}");
    }
}

#[test]
fn heal_under_shows_the_one_heal_tolerance() {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    let dialog = checking();
    let inputs = lay_out_inputs(overlay(&board(), &dialog, &tokens, &i18n), WINDOW);
    assert!(inputs.iter().any(|i| i.text == "0.05"), "{inputs:?}");
}

#[test]
fn the_check_buttons_import_healed_or_as_drawn() {
    let dialog = checking();
    let heal = click(&dialog, "Heal and merge");
    assert!(sent(
        &heal,
        &SketchDxfMsg::Confirmed(DxfImportMode::HealAndMerge)
    ));
    let as_is = click(&dialog, "Import as is");
    assert!(sent(&as_is, &SketchDxfMsg::Confirmed(DxfImportMode::AsIs)));
}

#[test]
fn the_result_names_what_landed_and_done_closes_it() {
    let mut dialog = checking();
    let import = dialog
        .build_as(PlaneId::new(), DxfImportMode::HealAndMerge)
        .expect("it builds");
    dialog.land(SketchDxfDialog::result_of(
        DxfImportMode::HealAndMerge,
        &import,
    ));
    let shown = texts(&dialog);
    for line in [
        "Imported: 1 outline, 4 holes",
        "1 gap closed (end points merged), 1 overlapping segment merged into one line.",
        "The DXF is not linked: a later change to the file does not reach this sketch.",
        "Done",
    ] {
        assert!(shown.iter().any(|t| t == line), "{line:?} in {shown:?}");
    }
    assert!(
        shown
            .iter()
            .any(|t| t.ends_with("constraints added; DOF 17 left.")),
        "{shown:?}"
    );
    assert!(sent(&click(&dialog, "Done"), &SketchDxfMsg::Dismissed));
}

#[test]
fn the_preview_rings_the_gap_and_the_overlap_and_names_the_layers() {
    let dialog = checking();
    let i18n = I18n::en_us();
    let labels: Vec<String> = marks(&dialog, &i18n)
        .into_iter()
        .map(|m| m.label.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert_eq!(labels, ["gap 0.04 mm", "2 overlapping segments"]);
    let caption = layer_caption(&dialog, &i18n).replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(
        caption,
        "layer BOARD → Board outline · HOLES → Mounting hole · TEXT ignored"
    );
}

/// A frame that changes nothing in the preview reuses its drawing, and a
/// drawing takes the bounds of its pieces once (#3739).
#[test]
fn the_preview_draws_again_only_when_what_it_shows_changes() {
    use iced::widget::canvas::Program;
    let i18n = I18n::en_us();
    let renderer = crate::layout_probe::headless_renderer();
    let state = PreviewCache::default();
    let draw = |dialog: &SketchDxfDialog| {
        let picture = drawing(dialog, 400.0, &i18n);
        let _ = Program::<Message>::draw(
            &picture,
            &state,
            &renderer,
            &iced::Theme::Dark,
            iced::Rectangle::with_size(WINDOW),
            iced::mouse::Cursor::Unavailable,
        );
    };
    let walks = || EXTENT_WALKS.with(std::cell::Cell::get);
    EXTENT_WALKS.with(|n| n.set(0));
    let shown = checking();
    for _ in 0..3 {
        draw(&shown);
    }
    assert_eq!(walks(), 1, "drawn once, its bounds taken once");
    draw(&lid());
    assert_eq!(walks(), 2, "the mapping's drawing is drawn anew");
}

/// The layer pickers share one wording of the targets, not one per layer
/// (#3739).
#[test]
fn the_layer_pickers_word_each_target_once() {
    let dialog = lid();
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    assert!(dialog.rows.len() > 1, "{:?}", dialog.rows);
    super::TARGET_LABELS.with(|n| n.set(0));
    let _ = super::layer_rows(&dialog, &tokens, &i18n);
    let worded = super::TARGET_LABELS.with(std::cell::Cell::get);
    assert_eq!(worded, dialog.target_choices().len());
}

/// #2182: on a comma layout the keypad's decimal key types `.` in Scale.
#[test]
fn the_keypad_decimal_key_types_a_point_in_the_scale() {
    let mut dialog = lid();
    dialog.scale = "77".into();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let messages =
        crate::keypad_probe::keypad_decimal_into(|| super::scale_input(&dialog, &tokens, &i18n));
    let typed = crate::keypad_probe::last_typed(messages, |m| match m {
        SketchDxfMsg::ScaleEdited(text) => Some(text),
        _ => None,
    });
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}
