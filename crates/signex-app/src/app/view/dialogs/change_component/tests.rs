//! Layout probes of Change Component's two steps (mockup row 129, #3018):
//! the pick and the comparison Next leads to.

use std::collections::HashMap;
use std::path::PathBuf;

use iced::Size;
use signex_i18n::{Arg, I18n, ids};
use signex_library::{ComponentSummary, InternalPn, LifecycleState, PrimitiveRef};
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::view;
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::library::browser::PreviewLook;
use crate::library::messages::{
    LibraryMessage, PlacedPartMsg, PlacedPartTarget, ResolvedPlacement,
};
use crate::library::state::{
    ChangePreview, ChangeScope, ChangeSession, ChangeStep, CompareField, CompareKind, CompareRow,
    LibraryState, OpenLibrary, PickerMode, PickerState,
};

fn look() -> PreviewLook {
    PreviewLook::for_tests()
}

const LIB: Uuid = Uuid::from_u128(0x11);
const SAME: Uuid = Uuid::from_u128(0x21);
const WIDE: Uuid = Uuid::from_u128(0x22);
const WINDOW: Size = Size::new(1400.0, 900.0);

fn summary(row_id: Uuid, mpn: &str, description: &str) -> ComponentSummary {
    ComponentSummary {
        row_id,
        internal_pn: InternalPn::new(mpn),
        mpn: mpn.into(),
        state: LifecycleState::Released,
        description: description.into(),
    }
}

/// Two listed parts: one with the placed part's 2 pins, one with 4.
fn state() -> LibraryState {
    let rows = [SAME, WIDE].map(|row_id| {
        let mut row = crate::library::component_preview::test_row();
        row.row_id = row_id;
        row.symbol_ref = PrimitiveRef::new(LIB, Uuid::from_u128(0x31));
        row
    });
    let mut state = LibraryState::default();
    state.open_libraries.push(OpenLibrary {
        root: PathBuf::from("/libs/passives.snxlib"),
        display_name: "passives".into(),
        library_id: LIB,
        tables: HashMap::from([("R".to_string(), rows.to_vec())]),
        cached_components: vec![
            summary(SAME, "RC0603FR-0731K6L", "31.6k · 1% · 0603"),
            summary(WIDE, "YC164-FR-0731K6L", "31.6k · 4 × array · 0612"),
        ],
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        own_edit_stamp: None,
        display: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        provenance: Default::default(),
    });
    state.touch_data();
    let target = PlacedPartTarget {
        sheet: PathBuf::from("/p/buck_channel.snxsch"),
        engine_instance: 1,
        symbol_id: Uuid::from_u128(1),
    };
    let mut session = ChangeSession::new(target, "R5".into());
    session.placed.part = "RC0402FR-0731K6L".into();
    session.placed.footprint = "R_0402".into();
    session.placed.pins = Some(2);
    session.row_pins = HashMap::from([(SAME, 2), (WIDE, 4)]);
    state.picker = Some(PickerState {
        mode: PickerMode::ChangeComponent(Box::new(session)),
        ..PickerState::default()
    });
    state.sync_view_caches();
    state
}

fn resolved() -> ResolvedPlacement {
    let lib_symbol = serde_json::from_value(serde_json::json!({ "id": "L:NEW" })).unwrap();
    ResolvedPlacement {
        lib_id: "L:NEW".into(),
        lib_symbol,
        library_id: LIB,
        row_id: SAME,
        library_version: "1".into(),
        stamp: signex_types::schematic::RowStamp::new(SAME),
        internal_pn: "R-0603-31K6".into(),
        value: "31.6k".into(),
        is_power: false,
        net_tie: false,
        prefix: "R".into(),
        class: "resistor".into(),
        prefix_override: None,
        footprint: "R_0603".into(),
        datasheet: String::new(),
        fields: vec![("MPN".into(), "RC0603FR-0731K6L".into())],
        field_anchors: Default::default(),
        pictures: Vec::new(),
    }
}

/// The state with SAME picked, read and shown on the compare step.
fn compared() -> LibraryState {
    let mut state = state();
    let picker = state.picker.as_mut().unwrap();
    let PickerMode::ChangeComponent(session) = &picker.mode else {
        unreachable!()
    };
    let session = (**session).clone();
    let row = |field, now: &str, after: &str, kind| CompareRow {
        field,
        now: now.into(),
        after: after.into(),
        kind,
    };
    picker.selected = Some((
        PathBuf::from("/libs/passives.snxlib"),
        summary(SAME, "RC0603FR-0731K6L", "31.6k · 1% · 0603"),
    ));
    picker.mode = PickerMode::ChangePreview(Box::new(ChangePreview {
        session,
        resolved: resolved(),
        preview: Default::default(),
        rows: vec![
            row(CompareField::Value, "31.6k", "31.6k", CompareKind::Same),
            row(
                CompareField::Footprint,
                "R_0402",
                "R_0603",
                CompareKind::Replaced,
            ),
            row(
                CompareField::Named("Note".into()),
                "FB divider",
                "",
                CompareKind::User,
            ),
        ],
        dropped: Vec::new(),
        scope: ChangeScope::ThisPart,
        pin_map: None,
        pins: Vec::new(),
        pin_choices: Vec::new(),
        step: ChangeStep::Compare,
    }));
    state
}

/// [`compared`] with `edit` applied to its comparison.
fn compared_with(edit: impl FnOnce(&mut ChangePreview)) -> LibraryState {
    let mut state = compared();
    if let Some(picker) = state.picker.as_mut()
        && let PickerMode::ChangePreview(change) = &mut picker.mode
    {
        edit(change);
    }
    state
}

/// The state with SAME picked and read, still on the pick step.
fn picked() -> LibraryState {
    compared_with(|change| change.step = ChangeStep::Pick)
}

/// R5's two pins mapped by number, on VOUT_3V3 and FB (mockup row 155).
fn on_two_nets(change: &mut ChangePreview) {
    use signex_types::schematic::{PinMatchedBy, PinPair};
    let row = |pin: &str, net: &str| signex_engine::PinMapRow {
        old: pin.into(),
        old_name: String::new(),
        new: Some((pin.into(), String::new())),
        net: Some(net.into()),
        unnamed: false,
    };
    change.pins = vec![row("1", "VOUT_3V3"), row("2", "FB")];
    change.preview.mapping.pairs = ["1", "2"]
        .map(|pin| PinPair {
            old: pin.into(),
            new: pin.into(),
            by: PinMatchedBy::Number,
        })
        .to_vec();
}

/// The laid-out texts, without the bidi isolates the catalog puts around
/// arguments.
fn texts(state: &LibraryState) -> Vec<String> {
    let i18n = I18n::en_us_ref();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let card = view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).expect("a card");
    lay_out_texts(card, WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn clicks(state: &LibraryState, label: &str) -> Vec<LibraryMessage> {
    let i18n = I18n::en_us_ref();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let card = view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).expect("a card");
    messages_on_click(card, WINDOW, label)
}

#[test]
fn the_list_has_the_three_chips_and_a_pin_tag_on_every_row() {
    let shown = texts(&state());
    for label in [
        "Same symbol",
        "Same value",
        "In stock",
        "RC0603FR-0731K6L",
        "31.6k · 1% · 0603",
        "same pins",
        "4 pins, not 2",
        "Pick a part in the list to compare it with R5.",
        "R5 · buck_channel.snxsch",
    ] {
        assert!(shown.iter().any(|t| t == label), "{label:?} in {shown:#?}");
    }
}

#[test]
fn a_row_with_the_same_pins_is_picked_and_one_whose_pins_differ_is_not() {
    let state = state();
    let picked = clicks(&state, "RC0603FR-0731K6L");
    assert!(
        picked.iter().any(|m| matches!(
            m,
            LibraryMessage::PlacedPart(PlacedPartMsg::ChangeRowClicked(id)) if *id == SAME
        )),
        "{picked:?}"
    );
    assert!(clicks(&state, "YC164-FR-0731K6L").is_empty());
}

#[test]
fn the_comparison_shows_both_parts_the_table_kept_and_apply_to() {
    let shown = texts(&compared());
    let i18n = I18n::en_us_ref();
    let upper = |id| i18n.upper_for_display(&i18n.message_plain(id, &[]));
    for label in [
        "Placed now".to_string(),
        "Replace with".into(),
        "RC0402FR-0731K6L".into(),
        "R_0603".into(),
        "Keep now".into(),
        "not in part".into(),
        "user".into(),
        upper(ids::LIBRARY_CHANGE_COMPONENT_PARAMETERS),
        upper(ids::LIBRARY_CHANGE_COMPONENT_KEPT),
        upper(ids::LIBRARY_CHANGE_COMPONENT_APPLY_TO),
        "Change 1 part".into(),
        "One undo step. The PCB footprint changes on Update PCB.".into(),
    ] {
        assert!(shown.contains(&label), "{label:?} in {shown:#?}");
    }
    // A radio draws its own label, which the text probe does not list: the
    // Apply to option is the radio under the heading, labelled from the
    // catalog with the part's reference.
    let only = i18n
        .message(
            ids::LIBRARY_CHANGE_COMPONENT_SCOPE_THIS,
            &[("reference", Arg::from("R5"))],
        )
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(only, "Only R5 on this sheet");
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let state = compared();
    let card = || view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).unwrap();
    let laid = lay_out_texts(card(), WINDOW);
    let apply_to = upper(ids::LIBRARY_CHANGE_COMPONENT_APPLY_TO);
    let heading = crate::layout_probe::find(&laid, &apply_to).bounds;
    let radio = super::TS.heading;
    let at = iced::Point::new(
        heading.x + radio / 2.0,
        heading.y + heading.height + crate::styles::Spacing::DEFAULT.s + radio / 2.0,
    );
    let picked = crate::layout_probe::messages_on_click_at(card(), WINDOW, None, at);
    assert!(
        picked.iter().any(|m| matches!(
            m,
            LibraryMessage::PlacedPart(PlacedPartMsg::ChangeScopePicked(ChangeScope::ThisPart))
        )),
        "{picked:?}"
    );
}

#[test]
fn apply_to_offers_only_this_part_until_the_drawn_scopes_are_decided() {
    let shown = texts(&compared());
    assert!(
        !shown
            .iter()
            .any(|t| t.starts_with("Every ") || t.contains(" in all ")),
        "no scope beyond Only R5 in {shown:#?}"
    );
}

#[test]
fn change_confirms_only_while_the_list_shows_the_compared_part() {
    let i18n = I18n::en_us_ref();
    let label = i18n
        .message(
            ids::LIBRARY_CHANGE_COMPONENT_APPLY,
            &[("count", Arg::from(1_usize))],
        )
        .into_string();
    let state = compared();
    let confirmed = |messages: &[LibraryMessage]| {
        messages.iter().any(|m| {
            matches!(
                m,
                LibraryMessage::PlacedPart(PlacedPartMsg::ChangeConfirmed)
            )
        })
    };
    assert!(confirmed(&clicks(&state, &label)));

    let mut hidden = compared();
    if let Some(picker) = hidden.picker.as_mut()
        && let PickerMode::ChangePreview(change) = &mut picker.mode
    {
        change.session.hidden.insert(SAME);
    }
    assert!(!confirmed(&clicks(&hidden, &label)), "a hidden part");
}

#[test]
fn a_user_parameter_box_toggles_its_keep() {
    let mut state = compared();
    if let Some(picker) = state.picker.as_mut()
        && let PickerMode::ChangePreview(change) = &mut picker.mode
    {
        change.rows.retain(|r| r.kind == CompareKind::User);
    }
    let i18n = I18n::en_us_ref();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let card = view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).unwrap();
    let laid = lay_out_texts(card, WINDOW);
    let note = crate::layout_probe::find(&laid, "Note").bounds;
    let keep = crate::layout_probe::find(&laid, "Keep now").bounds;
    // The box sits in the Keep now column, on the Note row.
    let at = iced::Point::new(keep.x + keep.height / 2.0, note.center_y());
    let card = view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).unwrap();
    let toggled = crate::layout_probe::messages_on_click_at(card, WINDOW, None, at);
    assert!(
        toggled.iter().any(|m| matches!(
            m,
            LibraryMessage::PlacedPart(PlacedPartMsg::ChangeKeepToggled(name)) if name == "Note"
        )),
        "{toggled:?}"
    );
}

/// #3482: a replaced row's Keep box, which cannot be ticked, says
/// "replaced" beside it, and hovering it gives the reason.
#[test]
fn a_replaced_rows_keep_box_says_why_it_cannot_be_kept() {
    let i18n = I18n::en_us_ref();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let state = compared();
    let card = || view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).unwrap();
    let replaced = i18n.message_plain(ids::LIBRARY_CHANGE_COMPONENT_REPLACED, &[]);
    let laid = lay_out_texts(card(), WINDOW);
    let at = crate::layout_probe::find(&laid, &replaced).bounds.center();
    let mut capture = crate::layout_probe::Capture::new(card(), WINDOW);
    let _moved = capture.move_to(at);
    let shown: Vec<String> = capture
        .overlay_texts()
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    let why = i18n.message_plain(ids::LIBRARY_CHANGE_COMPONENT_REPLACED_REASON, &[]);
    assert!(shown.contains(&why), "{why:?} in {shown:#?}");
}

#[test]
fn kept_names_the_net_each_pin_keeps() {
    let shown = texts(&compared_with(on_two_nets));
    let line = "Designator R5 · position and rotation · pin 1 on VOUT_3V3, pin 2 on FB \
                (pins matched by number, 2 of 2)";
    assert!(shown.iter().any(|t| t == line), "{line:?} in {shown:#?}");
}

#[test]
fn kept_says_the_pins_are_mapped_by_hand() {
    let shown = texts(&compared_with(|change| {
        on_two_nets(change);
        change.pin_map = Some(change.preview.mapping.clone());
    }));
    let line = "Designator R5 · position and rotation · pin 1 on VOUT_3V3, pin 2 on FB \
                (pins as mapped, 2 of 2)";
    assert!(shown.iter().any(|t| t == line), "{line:?} in {shown:#?}");
}

#[test]
fn a_mapping_that_cannot_be_followed_says_why_and_change_does_nothing() {
    let i18n = I18n::en_us_ref();
    let label = i18n
        .message(
            ids::LIBRARY_CHANGE_COMPONENT_APPLY,
            &[("count", Arg::from(1_usize))],
        )
        .into_string();
    let why = "the carried wires of R5 would join another net; rewire them by hand";
    let state = compared_with(|change| {
        change.pin_map = Some(Default::default());
        change.preview.carried = vec!["2".into()];
        change.preview.refused = Some(why.into());
    });
    let shown = texts(&state);
    for line in [
        format!("The pin mapping cannot be followed: {why}"),
        "The wire of pin 2 moves with it to its new pin.".to_string(),
    ] {
        assert!(shown.contains(&line), "{line:?} in {shown:#?}");
    }
    let confirmed = clicks(&state, &label).into_iter().any(|m| {
        matches!(
            m,
            LibraryMessage::PlacedPart(PlacedPartMsg::ChangeConfirmed)
        )
    });
    assert!(!confirmed, "Change is inert while the mapping is refused");
}

#[test]
fn the_dialog_builds_on_every_theme() {
    let i18n = I18n::en_us_ref();
    for state in [state(), picked(), compared()] {
        for id in ThemeId::BUILTINS {
            let tokens = theme_tokens(*id);
            assert!(view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).is_some());
        }
    }
}

fn next_pressed(messages: &[LibraryMessage]) -> bool {
    messages.iter().any(|m| {
        matches!(
            m,
            LibraryMessage::PlacedPart(PlacedPartMsg::ChangeNextPressed)
        )
    })
}

/// Mockup row 129, step 1: the list with the picked row, the Symbol and
/// Footprint tiles and Next as primary; no comparison and no Change yet.
#[test]
fn the_pick_step_shows_the_tiles_and_next_and_no_comparison() {
    let shown = texts(&picked());
    for label in [
        "Same symbol",
        "RC0603FR-0731K6L",
        "SYMBOL",
        "FOOTPRINT",
        "Next",
        "Cancel",
        "Pick a part in the list to compare it with R5.",
    ] {
        assert!(shown.iter().any(|t| t == label), "{label:?} in {shown:#?}");
    }
    for label in ["Placed now", "Replace with", "Change 1 part", "Back"] {
        assert!(!shown.iter().any(|t| t == label), "{label:?} in {shown:#?}");
    }
    assert!(next_pressed(&clicks(&picked(), "Next")));
}

/// Next waits for the read of the row the list shows picked: nothing read
/// yet, or the read row hidden by a chip, leaves it inert.
#[test]
fn next_acts_only_on_the_read_row_the_list_shows() {
    assert!(!next_pressed(&clicks(&state(), "Next")), "nothing read");
    let mut hidden = picked();
    if let Some(picker) = hidden.picker.as_mut()
        && let PickerMode::ChangePreview(change) = &mut picker.mode
    {
        change.session.hidden.insert(SAME);
    }
    assert!(!next_pressed(&clicks(&hidden, "Next")), "a hidden part");
}

/// Caner (2026-11-27), DECISIONS: a default pin mapping the sheet cannot
/// follow leaves Next enabled, since the pins are remapped on the compare
/// step, while Change there stays inert until the mapping can be followed.
#[test]
fn next_leads_on_from_a_refused_default_mapping_and_change_waits() {
    let refuse = |change: &mut ChangePreview| {
        change.pin_map = None;
        change.preview.refused = Some("old pin 1 has no new pin".into());
    };
    let pick = compared_with(|change| {
        refuse(change);
        change.step = ChangeStep::Pick;
    });
    assert!(next_pressed(&clicks(&pick, "Next")), "Next leads on");
    let compare = compared_with(refuse);
    let shown = texts(&compare);
    assert!(shown.iter().any(|t| t == "Change 1 part"), "{shown:#?}");
    // The laid-out label keeps the catalog's isolation marks round the count.
    let confirmed = clicks(&compare, "Change \u{2068}1\u{2069} part")
        .into_iter()
        .any(|m| {
            matches!(
                m,
                LibraryMessage::PlacedPart(PlacedPartMsg::ChangeConfirmed)
            )
        });
    assert!(!confirmed, "Change waits for a mapping it can follow");
}

/// Mockup row 129, step 2: the comparison with Back, Cancel and Change;
/// the list, its chips and the tiles are gone, and Back says so.
#[test]
fn the_compare_step_has_back_and_no_list() {
    let shown = texts(&compared());
    for label in ["Placed now", "Replace with", "Back", "Change 1 part"] {
        assert!(shown.iter().any(|t| t == label), "{label:?} in {shown:#?}");
    }
    for label in ["Same symbol", "SYMBOL", "FOOTPRINT", "Next"] {
        assert!(!shown.iter().any(|t| t == label), "{label:?} in {shown:#?}");
    }
    let back = clicks(&compared(), "Back");
    assert!(
        back.iter().any(|m| matches!(
            m,
            LibraryMessage::PlacedPart(PlacedPartMsg::ChangeBackPressed)
        )),
        "{back:?}"
    );
}

/// Both steps lay out on the same 880 × 600 card; on the pick step the
/// tiles sit in the right-hand 250 px column, the symbol over the
/// footprint, as on Place Component.
#[test]
fn both_steps_share_the_card_and_the_pick_step_has_the_preview_column() {
    let i18n = I18n::en_us_ref();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    for state in [picked(), compared()] {
        let card = view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).unwrap();
        let size = crate::layout_probe::root_size(card, WINDOW);
        assert!(
            (size.width - super::CARD_W).abs() < 0.5 && (size.height - super::CARD_H).abs() < 0.5,
            "{size:?}"
        );
    }
    let state = picked();
    let card = view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).unwrap();
    let laid = lay_out_texts(card, WINDOW);
    let sp = crate::styles::Spacing::DEFAULT;
    let tag_x = super::CARD_W - 250.0 + sp.m + crate::styles::HAIRLINE + sp.m;
    for tag in ["SYMBOL", "FOOTPRINT"] {
        let bounds = crate::layout_probe::find(&laid, tag).bounds;
        assert!((bounds.x - tag_x).abs() < 0.5, "{tag} at {bounds:?}");
    }
    let symbol = crate::layout_probe::find(&laid, "SYMBOL").bounds;
    let footprint = crate::layout_probe::find(&laid, "FOOTPRINT").bounds;
    assert!(symbol.y < footprint.y);
}

// Pin mapping (mockup row 214, #3143).

/// [`on_two_nets`] with the new part's two pins offered and pin 2 left
/// unconnected by hand, as mockup row 214 draws it.
fn pin_2_unconnected(change: &mut ChangePreview) {
    on_two_nets(change);
    change.pin_choices = ["1", "2"]
        .map(|key| signex_engine::PinChoice {
            key: key.into(),
            name: String::new(),
        })
        .to_vec();
    change.pins[1].new = None;
    let mut mapping = change.preview.mapping.clone();
    mapping.pairs.truncate(1);
    mapping.unmatched = vec!["2".into()];
    change.preview.mapping = mapping.clone();
    change.pin_map = Some(mapping);
}

fn reset_pressed(messages: &[LibraryMessage]) -> bool {
    messages.iter().any(|m| {
        matches!(
            m,
            LibraryMessage::PlacedPart(PlacedPartMsg::ChangePinMappingResetPressed)
        )
    })
}

#[test]
fn the_pin_mapping_lists_each_old_pin_its_net_and_the_counts() {
    let shown = texts(&compared_with(pin_2_unconnected));
    let i18n = I18n::en_us_ref();
    let heading =
        i18n.upper_for_display(&i18n.message_plain(ids::LIBRARY_CHANGE_COMPONENT_PIN_MAPPING, &[]));
    for label in [
        heading.as_str(),
        "Old pin",
        "Net",
        "New pin",
        "1",
        "2",
        "VOUT_3V3",
        "FB",
        "net dropped",
        "1 pin mapped, 1 left unconnected",
        "Reset to match by number",
        "Pins start matched by number. Pick another pin of the new part, or leave a pin \
         unconnected; a net that would lose its only connection to this part is marked.",
    ] {
        assert!(shown.iter().any(|t| t == label), "{label:?} in {shown:#?}");
    }
    assert_eq!(
        shown.iter().filter(|t| *t == "net dropped").count(),
        1,
        "only FB loses R5"
    );
}

#[test]
fn the_kept_line_follows_the_mapping_and_names_the_lost_net() {
    let shown = texts(&compared_with(pin_2_unconnected));
    let line = "Designator R5 · position and rotation · pin 1 on VOUT_3V3 \
                (pins as mapped, 1 of 2) · pin 2 left unconnected: FB loses R5";
    assert!(shown.iter().any(|t| t == line), "{line:?} in {shown:#?}");
}

#[test]
fn no_pin_mapping_section_without_pins() {
    let shown = texts(&compared());
    for label in ["Old pin", "New pin", "Reset to match by number"] {
        assert!(!shown.iter().any(|t| t == label), "{label:?} in {shown:#?}");
    }
}

#[test]
fn reset_acts_only_on_a_hand_mapping() {
    let label = "Reset to match by number";
    assert!(reset_pressed(&clicks(
        &compared_with(pin_2_unconnected),
        label
    )));
    let by_number = compared_with(on_two_nets);
    assert!(texts(&by_number).iter().any(|t| t == label));
    assert!(
        !reset_pressed(&clicks(&by_number, label)),
        "nothing to reset"
    );
}

#[test]
fn the_pin_mapping_builds_on_every_theme() {
    let i18n = I18n::en_us_ref();
    let state = compared_with(pin_2_unconnected);
    for id in ThemeId::BUILTINS {
        let tokens = theme_tokens(*id);
        assert!(view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).is_some());
    }
}

// The kit shell and the Keep now box of a replaced row (#3482, #3480).

const GRAPHITE: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// A replaced row's Keep now box is off and cannot be turned on, and the
/// cell says "replaced" beside it (its tooltip gives the reason); a kept
/// user parameter's box still toggles. Light and Dark.
#[test]
fn a_replaced_row_cannot_be_kept_and_says_so() {
    let i18n = I18n::en_us_ref();
    let state = compared();
    for id in GRAPHITE {
        let tokens = theme_tokens(id);
        let card = || view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).unwrap();
        let laid = lay_out_texts(card(), WINDOW);
        let caption = crate::layout_probe::find(&laid, "replaced").bounds;
        // The replacement footprint is shown twice: in the "Replace with"
        // card above the table and in the After column of the replaced row.
        // The row's is the one on the caption's line.
        let footprint = laid
            .iter()
            .filter(|t| t.text == "R_0603")
            .map(|t| t.bounds)
            .min_by(|a, b| {
                let (da, db) = (
                    (a.center_y() - caption.center_y()).abs(),
                    (b.center_y() - caption.center_y()).abs(),
                );
                da.total_cmp(&db)
            })
            .expect("the footprint in the table");
        assert!(
            (caption.center_y() - footprint.center_y()).abs() < TS_BODY,
            "{id:?}: the caption is on the replaced row"
        );
        let keep = crate::layout_probe::find(&laid, "Keep now").bounds;
        assert!(caption.x >= keep.x, "{id:?}: in the Keep now column");
        // The box is left of its caption, one body size wide.
        let at = iced::Point::new(caption.x - TS_BODY, caption.center_y());
        let pressed = crate::layout_probe::messages_on_click_at(card(), WINDOW, None, at);
        assert!(pressed.is_empty(), "{id:?}: nothing to keep {pressed:?}");
        let same = crate::layout_probe::find(&laid, "same").bounds;
        assert!(same.y < caption.y, "{id:?}: the unchanged row is above it");
    }
}

const TS_BODY: f32 = crate::styles::TypeScale::DEFAULT.body;

/// The shell on both steps: the title and the note in the 44 px title bar,
/// the body under it, the footer buttons inside the card, Cancel before the
/// primary. Light and Dark.
#[test]
fn the_shell_has_a_title_bar_a_body_and_a_footer_inside_the_card() {
    use crate::kit::metrics::DIALOG_HEAD_HEIGHT;
    let i18n = I18n::en_us_ref();
    for id in GRAPHITE {
        let tokens = theme_tokens(id);
        for (state, primary) in [(picked(), "Next"), (compared(), "Change 1 part")] {
            let card = view(state.picker.as_ref().unwrap(), &tokens, i18n, false, look()).unwrap();
            let laid: Vec<_> = lay_out_texts(card, WINDOW)
                .into_iter()
                .map(|mut t| {
                    t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
                    t
                })
                .collect();
            let title = crate::layout_probe::find(&laid, "Change Component").bounds;
            assert!(
                title.y + title.height <= DIALOG_HEAD_HEIGHT,
                "{id:?} {title:?}"
            );
            let note = laid
                .iter()
                .find(|t| t.text.contains(" · ") && t.bounds.y < DIALOG_HEAD_HEIGHT)
                .expect("the note in the title bar");
            assert!(
                note.bounds.x > title.x + title.width,
                "{id:?}: after the title"
            );
            let cancel = crate::layout_probe::find(&laid, "Cancel").bounds;
            let main = crate::layout_probe::find(&laid, primary).bounds;
            assert!(cancel.x < main.x, "{id:?} {primary}: Cancel before it");
            for b in [cancel, main] {
                assert!(b.y > DIALOG_HEAD_HEIGHT, "{id:?}: under the bar");
                assert!(
                    b.y + b.height <= super::CARD_H && b.x + b.width <= super::CARD_W,
                    "{id:?} {primary}: inside the card {b:?}"
                );
            }
        }
    }
}

/// In an OS window of its own there is no title bar (the window's carries
/// the title), the note stays as one line above the body, cut with an
/// ellipsis even for a sheet name wider than the card (#3529), and the
/// footer is still there.
#[test]
fn a_windowed_card_has_no_title_bar_and_keeps_the_note_and_the_footer() {
    let i18n = I18n::en_us_ref();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let state = compared_with(|change| {
        change.step = ChangeStep::Pick;
        change.session.sheet_name = "power supply channel ".repeat(20) + "sheet.snxsch";
    });
    let card = view(state.picker.as_ref().unwrap(), &tokens, i18n, true, look()).unwrap();
    let laid = lay_out_texts(card, WINDOW);
    assert!(laid.iter().all(|t| t.text != "Change Component"));
    let note = laid
        .iter()
        .find(|t| t.text.contains(" · ") && t.bounds.y < 40.0)
        .expect("the note, above the body")
        .bounds;
    let line = crate::styles::TypeScale::DEFAULT.caption * signex_widgets::theme_ext::LINE_HEIGHT;
    assert!(note.height < 1.5 * line, "the note on one line: {note:?}");
    let next = crate::layout_probe::find(&laid, "Next").bounds;
    assert!(next.y + next.height <= WINDOW.height);
}

// Mockup audit #3465 (row 214).

/// The comparison of a state built by [`compared_with`].
fn change_of(state: &LibraryState) -> &ChangePreview {
    match &state.picker.as_ref().unwrap().mode {
        PickerMode::ChangePreview(change) => change,
        _ => unreachable!("compared_with builds a comparison"),
    }
}

/// "~" is the library's "no name"; the Old pin and New pin read the number.
#[test]
fn an_unnamed_pin_shows_its_number_and_never_the_tilde() {
    assert_eq!(super::pin_map::pin_label("1", "~"), "1");
    assert_eq!(super::pin_map::pin_label("1", ""), "1");
    assert_eq!(super::pin_map::pin_label("1", "1"), "1");
    assert_eq!(super::pin_map::pin_label("1", "VIN"), "1 · VIN");
    let shown = texts(&compared_with(|change| {
        pin_2_unconnected(change);
        for row in &mut change.pins {
            row.old_name = "~".into();
        }
    }));
    assert!(!shown.iter().any(|t| t.contains('~')), "{shown:#?}");
}

/// The net-dropped row's tooltip names the net and the part.
#[test]
fn a_dropped_row_has_a_tooltip_naming_the_dropped_net() {
    let i18n = I18n::en_us_ref();
    let state = compared_with(pin_2_unconnected);
    let change = change_of(&state);
    let tip = super::pin_map::dropped_tip(&change.pins[1], change, i18n)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(tip, "FB is dropped from R5");
    let mut unnamed = change.pins[1].clone();
    unnamed.unnamed = true;
    let tip = super::pin_map::dropped_tip(&unnamed, change, i18n)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(tip, "An unnamed net is dropped from R5");
}

/// No warning ends in a bare pin number: each names the pin as a pin, and
/// a dangling pin the table marks net dropped is left to the table.
#[test]
fn pin_warnings_name_pins_as_pins_and_skip_what_the_table_marks() {
    let shown = texts(&compared_with(|change| {
        pin_2_unconnected(change);
        change.preview.unmatched_connected = vec!["2".into()];
        change.preview.gained = vec!["2".into()];
    }));
    assert!(
        shown
            .iter()
            .any(|t| t == "New pin 2 lands on a wire it was not mapped to."),
        "{shown:#?}"
    );
    assert!(
        !shown.iter().any(|t| t.contains("will dangle")),
        "pin 2 is marked net dropped in the table: {shown:#?}"
    );
    assert!(
        !shown.iter().any(|t| t.ends_with(": 2")),
        "no line ends in a bare pin: {shown:#?}"
    );
    let two = texts(&compared_with(|change| {
        on_two_nets(change);
        change.preview.unmatched_connected = vec!["1".into(), "2".into()];
    }));
    let line =
        "Pins 1, 2 are connected and have no match on the new part; their wires will dangle.";
    assert!(two.iter().any(|t| t == line), "{line:?} in {two:#?}");
}
