//! Match by name on the General tab (mockup row 227, #3507), driven through
//! the messages its buttons publish: one click sets every exact match as one
//! undo step, near matches are listed and only applied when accepted, and
//! the result survives a save and a read of the row.

use std::path::PathBuf;

use iced::Size;
use signex_i18n::I18n;
use signex_library::{
    Footprint, LayerId, LibraryAdapter, Pad, PadKind, PadShape, PinPadOverride, PrimitiveRef,
    RowId, Symbol, SymbolPin,
};
use signex_types::theme::{ThemeId, canvas_colors, theme_tokens};

use super::super::general;
use super::report_lines;
use crate::layout_probe::{LaidOutText, lay_out_texts, messages_on_click};
use crate::library::component_preview::{apply_inline_edit, test_row};
use crate::library::messages::{EditorMsg, LibraryMessage};
use crate::library::state::{ComponentPreviewState, EditorAddress, LibraryState};
use crate::panels::components_panel::details::symbol_canvas::SheetGrid;

/// The USB-C receptacle of mockup row 227: pins numbered 1-8, pads numbered
/// by name (GND twice), pin 8 overridden by hand to SBU2.
const PINS: [(&str, &str); 8] = [
    ("1", "VBUS"),
    ("2", "CC1"),
    ("3", "CC2"),
    ("4", "GND"),
    ("5", "SHIELD"),
    ("6", "GND"),
    ("7", "SBU1_A"),
    ("8", "SB2"),
];
const PADS: [&str; 8] = ["VBUS", "CC1", "CC2", "GND", "GND", "SH", "SBU1", "SBU2"];

fn window() -> Size {
    Size::new(980.0, 620.0)
}

fn symbol(pins: &[(&str, &str)]) -> Symbol {
    let mut symbol = Symbol::empty("U");
    symbol.pins = pins
        .iter()
        .map(|(number, name)| SymbolPin::new(*number, *name))
        .collect();
    symbol
}

fn footprint(pads: &[&str]) -> Footprint {
    let mut footprint = Footprint::empty("U");
    footprint.pads = pads
        .iter()
        .map(|number| Pad {
            number: (*number).into(),
            kind: PadKind::Smd,
            shape: PadShape::Rect,
            size: [1.0, 1.0],
            layers: vec![LayerId::new("F.Cu")],
            ..Pad::default()
        })
        .collect();
    footprint
}

/// `row` opened with the receptacle's symbol and footprint loaded.
fn opened(mut row: signex_library::ComponentRow) -> ComponentPreviewState {
    row.pin_map_overrides = vec![PinPadOverride::new("8", "SBU2")];
    let mut state = ComponentPreviewState::from_row(row);
    state.gui.symbol = Some(symbol(&PINS));
    state.gui.set_footprint(Some(footprint(&PADS)));
    state
}

fn usb_c() -> ComponentPreviewState {
    opened(test_row())
}

fn overrides(pairs: &[(&str, &str)]) -> Vec<PinPadOverride> {
    pairs
        .iter()
        .map(|(pin, pad)| PinPadOverride::new(*pin, *pad))
        .collect()
}

fn address(state: &ComponentPreviewState) -> EditorAddress {
    EditorAddress::new(
        PathBuf::from("/tmp/test.snxlib"),
        "t".into(),
        RowId::from(state.draft.row.row_id),
    )
}

fn grid() -> SheetGrid {
    SheetGrid {
        visible: true,
        pitch_mm: 1.27,
        style: crate::render_config::GridStyle::Dots,
    }
}

/// The General tab's texts in theme `id`, isolation marks dropped.
fn laid_out(state: &ComponentPreviewState, id: ThemeId) -> Vec<LaidOutText> {
    let tokens = theme_tokens(id);
    let library = LibraryState::default();
    let canvas = canvas_colors(id);
    let view = general::view(
        state.editor(),
        &library,
        &tokens,
        &canvas,
        grid(),
        1.0,
        address(state),
        &I18n::en_us(),
    );
    lay_out_texts(view, window())
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

/// The editor message a click on the text `label` of the General tab sends.
fn click(state: &ComponentPreviewState, label: &str) -> EditorMsg {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let library = LibraryState::default();
    let canvas = canvas_colors(ThemeId::GraphiteLight);
    let view = general::view(
        state.editor(),
        &library,
        &tokens,
        &canvas,
        grid(),
        1.0,
        address(state),
        &I18n::en_us(),
    );
    let messages = messages_on_click(view, window(), label);
    let [LibraryMessage::EditorEvent { msg, .. }] = messages.as_slice() else {
        panic!(
            "{label:?}: one editor event, got {} messages",
            messages.len()
        );
    };
    msg.clone()
}

/// Click `label` and apply what it sends, as the dispatcher does.
fn press(state: &mut ComponentPreviewState, label: &str) {
    let msg = click(state, label);
    apply_inline_edit(&mut state.editor_mut(), msg);
}

#[test]
fn one_click_sets_every_exact_match_as_one_undo_step() {
    let mut state = usb_c();
    let msg = click(&state, "Match by name");
    assert!(
        matches!(
            msg,
            EditorMsg::PinMapAutoMatchByName {
                replace_overrides: false
            }
        ),
        "{msg:?}"
    );
    apply_inline_edit(&mut state.editor_mut(), msg);
    assert_eq!(
        state.draft.row.pin_map_overrides,
        overrides(&[("8", "SBU2"), ("1", "VBUS"), ("2", "CC1"), ("3", "CC2")])
    );
    assert!(state.draft.dirty);

    assert!(state.editor_mut().step_history(true));
    assert_eq!(
        state.draft.row.pin_map_overrides,
        overrides(&[("8", "SBU2")])
    );
    assert!(!state.draft.history.can_undo(), "the run was one step");
    assert!(
        state.gui.pin_map_state.name_match.is_none(),
        "the undo drops the report of the undone run"
    );
}

#[test]
fn suggestions_are_listed_and_not_applied() {
    let mut state = usb_c();
    press(&mut state, "Match by name");
    for pin in ["4", "5", "6", "7"] {
        assert!(
            !state
                .draft
                .row
                .pin_map_overrides
                .iter()
                .any(|o| o.symbol_pin_number == pin),
            "pin {pin} was guessed"
        );
    }
    let texts: Vec<String> = laid_out(&state, ThemeId::GraphiteLight)
        .into_iter()
        .map(|t| t.text)
        .collect();
    for want in [
        "SUGGESTED MATCHES · 2",
        "SHIELD",
        "SH",
        "abbreviation",
        "SBU1_A",
        "SBU1",
        "prefix",
        "Accept all",
        "The matched pads are stored as overrides. Suggestions are not filled until accepted.",
        "Replace my overrides too",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want:?} in {texts:?}");
    }
}

#[test]
fn the_report_names_what_matched_what_is_left_and_why() {
    let mut state = usb_c();
    press(&mut state, "Match by name");
    let run = state
        .gui
        .pin_map_state
        .name_match
        .as_ref()
        .expect("a report");
    let lines: Vec<String> = report_lines(run, &I18n::en_us())
        .into_iter()
        .map(|l| l.to_string().replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert_eq!(
        lines,
        [
            "3 pins matched exactly by name.",
            "4 left without a pad.",
            "Pins 4 and 6 are all named GND, so each needs its pad picked by hand.",
            "2 pins have suggested matches below.",
            "1 override kept (pin 8 → SBU2).",
        ]
    );
}

#[test]
fn the_report_names_a_pad_another_pin_stays_on() {
    let run =
        signex_library::match_pins_by_name(&[("1", "2"), ("2", "X")], &["1", "2"], &[], false);
    let lines: Vec<String> = report_lines(&run, &I18n::en_us())
        .into_iter()
        .map(|l| l.to_string().replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert_eq!(
        lines.get(1).map(String::as_str),
        Some("Pin 1 (2) equals pad 2, but pin 2 stays on it, so its pad is picked by hand."),
        "{lines:?}"
    );
}

#[test]
fn accepting_a_suggestion_applies_it_as_its_own_undo_step() {
    let mut state = usb_c();
    press(&mut state, "Match by name");
    let msg = click(&state, "Accept");
    assert!(
        matches!(&msg, EditorMsg::PinMapSuggestionAccepted { pin } if pin == "5"),
        "{msg:?}"
    );
    apply_inline_edit(&mut state.editor_mut(), msg);
    assert!(
        state
            .draft
            .row
            .pin_map_overrides
            .contains(&PinPadOverride::new("5", "SH"))
    );
    let run = state
        .gui
        .pin_map_state
        .name_match
        .as_ref()
        .expect("a report");
    assert_eq!(run.suggestions.len(), 1, "pin 7's suggestion still waits");

    assert!(state.editor_mut().step_history(true));
    assert_eq!(
        state.draft.row.pin_map_overrides,
        overrides(&[("8", "SBU2"), ("1", "VBUS"), ("2", "CC1"), ("3", "CC2")]),
        "the undo takes back the accept only"
    );
}

#[test]
fn accept_all_applies_every_suggestion_as_one_undo_step() {
    let mut state = usb_c();
    press(&mut state, "Match by name");
    press(&mut state, "Accept all");
    let row = &state.draft.row.pin_map_overrides;
    assert!(row.contains(&PinPadOverride::new("5", "SH")));
    assert!(row.contains(&PinPadOverride::new("7", "SBU1")));
    let run = state
        .gui
        .pin_map_state
        .name_match
        .as_ref()
        .expect("a report");
    assert!(run.suggestions.is_empty());

    assert!(state.editor_mut().step_history(true));
    assert_eq!(
        state.draft.row.pin_map_overrides.len(),
        4,
        "both go together"
    );
}

#[test]
fn replace_my_overrides_too_replaces_only_where_a_name_matches() {
    let mut row = test_row();
    row.pin_map_overrides = vec![PinPadOverride::new("1", "CC2")];
    let mut state = ComponentPreviewState::from_row(row);
    state.gui.symbol = Some(symbol(&[("1", "VBUS"), ("2", "X")]));
    state.gui.set_footprint(Some(footprint(&["VBUS", "CC2"])));
    press(&mut state, "Match by name");
    assert_eq!(
        state.draft.row.pin_map_overrides,
        overrides(&[("1", "CC2")]),
        "a typed override is kept"
    );
    press(&mut state, "Replace my overrides too");
    assert_eq!(
        state.draft.row.pin_map_overrides,
        overrides(&[("1", "VBUS")])
    );
}

#[test]
fn a_run_that_matches_nothing_makes_no_undo_step() {
    let mut state = ComponentPreviewState::from_row(test_row());
    state.gui.symbol = Some(symbol(&[("1", "OUTA"), ("2", "-INA")]));
    state.gui.set_footprint(Some(footprint(&["1", "2"])));
    press(&mut state, "Match by name");
    assert!(state.draft.row.pin_map_overrides.is_empty());
    assert!(!state.draft.dirty);
    assert!(!state.draft.history.can_undo());
    let texts = laid_out(&state, ThemeId::GraphiteLight);
    crate::layout_probe::find(
        &texts,
        "No pin name equals a pad name. Nothing changed, and no undo step was made.",
    );
}

#[test]
fn the_toolbar_and_the_report_lay_out_inside_the_tab_in_light_and_dark() {
    let mut state = usb_c();
    press(&mut state, "Match by name");
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let texts = laid_out(&state, id);
        for label in [
            "Match by number",
            "Match by name",
            "Clear overrides",
            "3 pins matched exactly by name.",
            "SUGGESTED MATCHES · 2",
            "Accept all",
            "Replace my overrides too",
        ] {
            let at = crate::layout_probe::find(&texts, label).bounds;
            assert!(
                at.x >= 0.0 && at.x + at.width <= window().width,
                "{id:?}: {label:?} is cut: {at:?}"
            );
            assert!(
                at.y + at.height <= window().height,
                "{id:?}: {label:?} is below the tab: {at:?}"
            );
        }
    }
}

/// #3550: pins 1 GND and 2 SH over pads 1 and SHIELD; the run suggests
/// 2 → SHIELD.
fn shield_run() -> ComponentPreviewState {
    let mut state = ComponentPreviewState::from_row(test_row());
    state.gui.symbol = Some(symbol(&[("1", "GND"), ("2", "SH")]));
    state.gui.set_footprint(Some(footprint(&["1", "SHIELD"])));
    press(&mut state, "Match by name");
    let run = state.gui.pin_map_state.name_match.as_ref().expect("a run");
    assert_eq!(run.suggestions.len(), 1, "{run:?}");
    state
}

fn apply(state: &mut ComponentPreviewState, msg: EditorMsg) {
    apply_inline_edit(&mut state.editor_mut(), msg);
}

/// The report's sentences, isolation marks dropped.
fn report_texts(state: &ComponentPreviewState) -> Vec<String> {
    let run = state.gui.pin_map_state.name_match.as_ref().expect("a run");
    report_lines(run, &I18n::en_us())
        .into_iter()
        .map(|l| l.to_string().replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

const REFUSED: &str =
    "Pin 2 (SH) was not set to pad SHIELD: pin 1 is on it now, so its pad is picked by hand.";

/// #3550: a pad typed by hand after the run is not given to a second pin by
/// Accept; the refusal is reported and no undo step is made.
#[test]
fn accept_never_puts_a_second_pin_on_a_pad_typed_since_the_run() {
    let mut state = shield_run();
    apply(
        &mut state,
        EditorMsg::PinMapAddOverride {
            pin: "1".into(),
            pad: "SHIELD".into(),
        },
    );
    apply(
        &mut state,
        EditorMsg::PinMapSuggestionAccepted { pin: "2".into() },
    );
    assert_eq!(
        state.draft.row.pin_map_overrides,
        overrides(&[("1", "SHIELD")])
    );
    assert!(report_texts(&state).contains(&REFUSED.to_string()));
    assert!(state.editor_mut().step_history(true), "the typed pad");
    assert!(!state.draft.history.can_undo(), "the refusal made no step");
}

/// #3550: Accept all checks each suggestion against the map as it is now.
#[test]
fn accept_all_leaves_a_suggestion_whose_pad_was_typed_since_the_run() {
    let mut state = shield_run();
    apply(
        &mut state,
        EditorMsg::PinMapAddOverride {
            pin: "1".into(),
            pad: "SHIELD".into(),
        },
    );
    apply(&mut state, EditorMsg::PinMapSuggestionsAllAccepted);
    assert_eq!(
        state.draft.row.pin_map_overrides,
        overrides(&[("1", "SHIELD")])
    );
    assert!(report_texts(&state).contains(&REFUSED.to_string()));
}

/// #3550: a removed override puts its pin back on the pad of its own
/// number, which Accept then does not give to another pin.
#[test]
fn accept_never_puts_a_second_pin_on_a_pad_freed_override_returned_to() {
    let mut row = test_row();
    row.pin_map_overrides = vec![PinPadOverride::new("P1", "SHIELD")];
    let mut state = ComponentPreviewState::from_row(row);
    state.gui.symbol = Some(symbol(&[("P1", "GND"), ("2", "P01")]));
    state.gui.set_footprint(Some(footprint(&["P1", "SHIELD"])));
    press(&mut state, "Match by name");
    let run = state.gui.pin_map_state.name_match.as_ref().expect("a run");
    assert_eq!(run.suggestions.len(), 1, "2 → P1: {run:?}");
    apply(
        &mut state,
        EditorMsg::PinMapRemoveOverride { pin: "P1".into() },
    );
    apply(
        &mut state,
        EditorMsg::PinMapSuggestionAccepted { pin: "2".into() },
    );
    assert!(state.draft.row.pin_map_overrides.is_empty());
}

/// #3550 (#3549 item 2): binding or re-reading another symbol or footprint
/// drops the report, so no Accept stores the old primitive's pad names.
#[test]
fn a_new_symbol_or_footprint_drops_the_report() {
    let mut state = shield_run();
    state.gui.set_footprint(Some(footprint(&["A", "B"])));
    assert!(state.gui.pin_map_state.name_match.is_none(), "footprint");

    let mut state = shield_run();
    state.gui.set_symbol(Some(symbol(&[("1", "A")])));
    assert!(state.gui.pin_map_state.name_match.is_none(), "symbol");
}

#[test]
fn the_matched_pins_survive_a_save_and_a_read_of_the_row() {
    use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
    use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
    use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};

    let dir = tempfile::tempdir().expect("tempdir");
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: "parts".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    let path = dir.path().join("parts.snxlib");
    let adapter = LocalGitAdapter::init(&path, manifest, options).expect("init library");
    let mut row = test_row();
    row.symbol_ref = PrimitiveRef::new(adapter.library_id(), uuid::Uuid::now_v7());
    let id = RowId::from_uuid(row.row_id);
    adapter.insert_row("t", row, "seed").expect("insert row");

    let stored = adapter.read_row("t", id).expect("read the row");
    let mut state = opened(stored);
    press(&mut state, "Match by name");
    press(&mut state, "Accept all");
    let saved = state.draft.row.pin_map_overrides.clone();
    adapter
        .update_row("t", state.draft.row.clone(), "match by name")
        .expect("save the row");

    let back = adapter.read_row("t", id).expect("read it back");
    assert_eq!(back.pin_map_overrides, saved);
    assert_eq!(saved.len(), 6, "three exact, two accepted, one typed");
}
