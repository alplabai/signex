//! What Compare with board shows (mockup row 193d): the difference count
//! and the legend over the board, the layer-matching headers, the detail's
//! What and From → to rows, and the keep-out names the canvas prints.

use iced::Size;
use signex_gerber::{DifferenceKind, Figure};
use signex_i18n::I18n;

use super::update_tests::{compare, compared, open, send};
use super::{CompareMsg, notes};
use crate::app::Signex;

/// The size the mockup shows the tab at.
const TAB: Size = Size::new(1200.0, 760.0);

/// Every text the tab lays out, without the isolation marks round a value.
fn shown(app: &Signex) -> Vec<String> {
    crate::layout_probe::lay_out_texts(app.view_gerber_viewer_tab(), TAB)
        .into_iter()
        .map(|laid| laid.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn shows_exactly(app: &Signex, text: &str) -> bool {
    shown(app).iter().any(|laid| laid == text)
}

fn shows(app: &Signex, text: &str) -> bool {
    shown(app).iter().any(|laid| laid.contains(text))
}

/// The place of the first difference of `kind` whose object is a track or
/// arc (`track`), or is not.
fn place_of(app: &Signex, kind: DifferenceKind, track: bool) -> usize {
    compare(app)
        .differences()
        .iter()
        .position(|d| d.kind == kind && matches!(d.figure, Some(Figure::Track { .. })) == track)
        .expect("a difference of that kind")
}

#[test]
fn the_count_card_reads_every_difference() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _board) = compared(dir.path());
    let all = compare(&app).counts().all;
    assert!(all > 1, "the edited board differs in several places");
    let words = format!("{all} differences");
    assert!(shows_exactly(&app, &words), "{words}: {:?}", shown(&app));
}

/// The legend names the three marks, and Board and Keep-out only while the
/// board overlay shows.
#[test]
fn the_legend_keys_board_and_keepout_only_with_the_overlay() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    assert!(compare(&app).overlay);
    for key in [
        "Missing copper",
        "Extra copper",
        "Drill size mismatch",
        "Board",
        "Keep-out",
    ] {
        assert!(shows_exactly(&app, key), "{key}: {:?}", shown(&app));
    }
    send(&mut app, CompareMsg::OverlayToggled);
    assert!(!compare(&app).overlay);
    assert!(!shows_exactly(&app, "Board"), "{:?}", shown(&app));
    assert!(!shows_exactly(&app, "Keep-out"));
    assert!(shows_exactly(&app, "Missing copper"));
}

#[test]
fn the_layer_matching_table_has_its_headers() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _board) = compared(dir.path());
    for header in ["File", "Board layer", "Result"] {
        assert!(shows_exactly(&app, header), "{header}: {:?}", shown(&app));
    }
}

/// The new FB track is on the board and not in the file: its detail names
/// it a track with its width and length, and runs it between no pads.
#[test]
fn a_missing_track_reads_what_it_is_and_from_no_pad_to_no_pad() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let place = place_of(&app, DifferenceKind::MissingCopper, true);
    send(&mut app, CompareMsg::DifferencePicked(place));
    let d = compare(&app).selected_difference().expect("selected");
    assert_eq!(d.ends, [None, None], "no board pad under either end");
    for text in ["What", "From → to", "no pad → no pad"] {
        assert!(shows_exactly(&app, text), "{text}: {:?}", shown(&app));
    }
    assert!(
        shows(&app, "Track 0.250 wide, 4.000 mm long"),
        "{:?}",
        shown(&app)
    );
}

/// A drill hit is no track: What names the hole the file drills (J2 at
/// 1.1), and there is no From → to.
#[test]
fn a_drill_difference_has_no_from_to_row() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let place = place_of(&app, DifferenceKind::DrillSizeMismatch, false);
    send(&mut app, CompareMsg::DifferencePicked(place));
    assert!(shows_exactly(&app, "What"), "{:?}", shown(&app));
    assert!(shows_exactly(&app, "Hole 1.100 mm"), "{:?}", shown(&app));
    assert!(!shows_exactly(&app, "From → to"));
}

/// A file with no board layer reads its file, "no match" and "drawn, not
/// compared".
#[test]
fn an_unmatched_file_reads_file_board_layer_and_result() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let place = place_of(&app, DifferenceKind::UnmatchedLayer, false);
    send(&mut app, CompareMsg::DifferencePicked(place));
    for text in ["no match", "drawn, not compared"] {
        assert!(shows_exactly(&app, text), "{text}: {:?}", shown(&app));
    }
}

/// The words the canvas prints: the selected kind, and the board's one
/// keep-out by its place and the copper it keeps clear.
#[test]
fn the_canvas_names_the_selected_kind_and_each_keepout() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let place = place_of(&app, DifferenceKind::MissingCopper, true);
    send(&mut app, CompareMsg::DifferencePicked(place));
    let words = notes(I18n::en_us_ref(), open(&app));
    assert_eq!(words.selected.as_deref(), Some("Missing copper"));
    assert_eq!(words.keepouts, vec!["Keep-Out K1 · Bottom".to_string()]);
}

/// The hover tips over the tolerance field holding `typed`.
fn tolerance_tips(app: &mut Signex, typed: &str) -> Vec<String> {
    use crate::layout_probe::{lay_out_inputs, probe_points};
    send(app, CompareMsg::ToleranceEdited(typed.into()));
    let inputs = lay_out_inputs(app.view_gerber_viewer_tab(), TAB);
    let field = inputs
        .iter()
        .find(|input| input.text == typed)
        .unwrap_or_else(|| panic!("no field holding {typed:?} in {inputs:#?}"))
        .bounds;
    probe_points(app.view_gerber_viewer_tab(), TAB, &[field.center()])
        .into_iter()
        .flat_map(|probe| probe.tips)
        .map(|tip| tip.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// #2182 review: the tolerance field's hover tip says why a comma is
/// refused, in place of its usual tip; a good value keeps the usual one.
#[test]
fn a_comma_tolerance_says_why_on_hover() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let reason = "Use '.' as the decimal separator.".to_string();
    assert!(tolerance_tips(&mut app, "0,05").contains(&reason));
    assert!(!tolerance_tips(&mut app, "0.05").contains(&reason));
}

/// #2182 review: text with a comma that is no number (`abc,d`) gets the
/// field's own refusal, not the comma one: no reason in the tip, no refused
/// state, and Enter drops it as it drops any text that is not a length.
#[test]
fn a_comma_in_text_that_is_no_number_gets_the_plain_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    let reason = "Use '.' as the decimal separator.".to_string();
    assert!(!tolerance_tips(&mut app, "abc,d").contains(&reason));
    assert!(!compare(&app).is_tolerance_refused());
    send(&mut app, CompareMsg::ToleranceSubmitted);
    assert_eq!(compare(&app).tolerance_edit, None, "dropped");
    assert_eq!(compare(&app).tolerance_nm, 10_000);
}

/// #2182: on a comma layout the keypad's decimal key types `.` in the
/// tolerance field, through the app.
#[test]
fn the_keypad_decimal_key_types_a_point_in_the_tolerance() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board) = compared(dir.path());
    send(&mut app, CompareMsg::ToleranceEdited("77".into()));
    let messages =
        crate::keypad_probe::keypad_decimal_in(|| app.view_gerber_viewer_tab(), TAB, "77");
    assert!(!messages.is_empty(), "the field took the key");
    for message in messages {
        let _ = app.update(message);
    }
    let typed = compare(&app).tolerance_edit.clone().unwrap_or_default();
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}
