//! The Pin table document tab (mockup row 122b), laid out headless: its
//! seven columns and the Check column, the issue pills, the Hidden box, the
//! bulk bar that waits for a tick, the issues-only view and Paste rows.

use iced::widget::text_editor;
use iced::{Point, Size};
use signex_i18n::{ids, t};

use super::super::super::{PanelMsg, SymbolEditorSelection};
use super::super::tests::{Fixture, ctx, opamp_pins};
use super::*;
use crate::layout_probe::{find, lay_out_texts, messages_on_click, messages_on_click_at};
use crate::library::editor::symbol::{PasteDraft, PinTableMsg, PinTableUi, SymbolPropsMsg};

/// A document area: wide enough for every column.
const TAB: Size = Size::new(1400.0, 900.0);

fn tab_view<'a>(
    sym: &'a SymbolEditorPanelContext,
    ui: &'a PinTableUi,
    fx: &'a Fixture,
) -> Element<'a, PanelMsg> {
    view_pin_table(sym, ui, &fx.toggled, None, &fx.tokens, &fx.i18n)
}

fn layout_texts(sym: &SymbolEditorPanelContext, ui: &PinTableUi, fx: &Fixture) -> Vec<String> {
    lay_out_texts(tab_view(sym, ui, fx), TAB)
        .into_iter()
        .map(|t| t.text)
        .collect()
}

fn word(fx: &Fixture, id: signex_i18n::MessageId) -> String {
    t!(fx.i18n, id).into_string()
}

fn is_table(msg: &PanelMsg, wanted: &PinTableMsg) -> bool {
    matches!(msg, PanelMsg::SymbolProps(SymbolPropsMsg::PinTable(m)) if m == wanted)
}

#[test]
fn the_table_has_all_seven_columns_and_the_check_column() {
    let fx = Fixture::new();
    let sym = ctx(opamp_pins(), SymbolEditorSelection::None);
    let texts = layout_texts(&sym, &PinTableUi::default(), &fx);
    for id in [
        ids::EDITORS_PINS_COLUMN_NUMBER,
        ids::EDITORS_PINS_COLUMN_NAME,
        ids::EDITORS_PINS_COLUMN_ELECTRICAL,
        ids::EDITORS_PINS_COLUMN_PART,
        ids::EDITORS_PINS_COLUMN_HIDDEN,
        ids::EDITORS_PINS_COLUMN_LENGTH,
        ids::EDITORS_PINS_COLUMN_ORIENTATION,
        ids::EDITORS_PIN_TABLE_COLUMN_CHECK,
    ] {
        let heading = word(&fx, id);
        assert!(texts.contains(&heading), "{heading} in {texts:?}");
    }
    let ok = word(&fx, ids::EDITORS_PIN_TABLE_OK);
    assert_eq!(
        texts.iter().filter(|t| **t == ok).count(),
        8,
        "every row is OK"
    );
    assert!(texts.contains(&word(&fx, ids::EDITORS_PIN_TABLE_NO_ISSUES)));
}

#[test]
fn a_duplicate_number_and_an_empty_name_are_checked() {
    let fx = Fixture::new();
    let mut pins = opamp_pins();
    pins[5].number = "5".into();
    pins[6].name = String::new();
    let sym = ctx(pins, SymbolEditorSelection::None);
    let texts = layout_texts(&sym, &PinTableUi::default(), &fx);
    let duplicate = t!(fx.i18n, ids::EDITORS_PIN_TABLE_DUPLICATE, "number" => "5").into_string();
    assert_eq!(texts.iter().filter(|t| **t == duplicate).count(), 2);
    assert!(texts.contains(&word(&fx, ids::EDITORS_PIN_TABLE_NO_NAME)));
    let issues = t!(fx.i18n, ids::EDITORS_PIN_TABLE_ISSUES, "count" => 3usize).into_string();
    assert!(texts.contains(&issues), "{texts:?}");
}

#[test]
fn the_issues_only_view_lists_only_rows_with_an_issue() {
    let fx = Fixture::new();
    let mut pins = opamp_pins();
    pins[2].name = String::new();
    let sym = ctx(pins, SymbolEditorSelection::None);
    let issues = pin_issues(&sym.pins);
    let ui = PinTableUi {
        issues_only: true,
        ..PinTableUi::default()
    };
    let listed: Vec<usize> = listed_rows(&sym, &issues, &ui, &fx.i18n)
        .iter()
        .map(|p| p.idx)
        .collect();
    assert_eq!(listed, [2]);
    let ui = PinTableUi {
        filter: "inb".into(),
        ..PinTableUi::default()
    };
    let listed: Vec<usize> = listed_rows(&sym, &issues, &ui, &fx.i18n)
        .iter()
        .map(|p| p.idx)
        .collect();
    assert_eq!(listed, [4, 5]);
}

/// The Hidden box of a row sends the Pin properties' toggle for that pin.
/// The box sits at the start of its cell, under the HIDDEN heading.
#[test]
fn a_rows_hidden_box_toggles_that_pin() {
    let fx = Fixture::new();
    let sym = ctx(opamp_pins(), SymbolEditorSelection::None);
    let ui = PinTableUi::default();
    let texts = lay_out_texts(tab_view(&sym, &ui, &fx), TAB);
    let hidden = find(&texts, &word(&fx, ids::EDITORS_PINS_COLUMN_HIDDEN)).bounds;
    let ok = word(&fx, ids::EDITORS_PIN_TABLE_OK);
    let first_ok = texts
        .iter()
        .find(|t| t.text == ok)
        .map(|t| t.bounds)
        .expect("a Check pill");
    let at = Point::new(hidden.x + TS.heading / 2.0, first_ok.center_y());
    let messages = messages_on_click_at(tab_view(&sym, &ui, &fx), TAB, None, at);
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, PanelMsg::SymEditorTogglePinHidden(0))),
        "{messages:?}"
    );
}

#[test]
fn the_bulk_bar_waits_for_a_ticked_row() {
    let fx = Fixture::new();
    let sym = ctx(opamp_pins(), SymbolEditorSelection::None);
    let apply = word(&fx, ids::EDITORS_PIN_TABLE_APPLY);
    let click = |ui: &PinTableUi| messages_on_click(tab_view(&sym, ui, &fx), TAB, &apply);
    let idle = PinTableUi::default();
    assert!(
        layout_texts(&sym, &idle, &fx).contains(&word(&fx, ids::EDITORS_PIN_TABLE_NONE_SELECTED))
    );
    assert!(click(&idle).is_empty());
    let mut ticked = PinTableUi::default();
    ticked.checked.extend([1, 2]);
    let selected = t!(fx.i18n, ids::EDITORS_PIN_TABLE_SELECTED, "count" => 2usize).into_string();
    assert!(layout_texts(&sym, &ticked, &fx).contains(&selected));
    let messages = click(&ticked);
    assert!(
        messages
            .iter()
            .any(|m| is_table(m, &PinTableMsg::BulkApplied)),
        "{messages:?}"
    );
}

#[test]
fn the_selected_count_and_the_actions_follow_the_listed_ticked_rows() {
    let fx = Fixture::new();
    let sym = ctx(opamp_pins(), SymbolEditorSelection::None);
    let mut ui = PinTableUi {
        filter: "inb".into(),
        ..PinTableUi::default()
    };
    ui.checked.extend([1, 4, 5]);
    assert_eq!(
        pin_table_acted_rows(&sym, &ui, &fx.i18n)
            .into_iter()
            .collect::<Vec<_>>(),
        [4, 5]
    );
    let two = t!(fx.i18n, ids::EDITORS_PIN_TABLE_SELECTED, "count" => 2usize).into_string();
    assert!(layout_texts(&sym, &ui, &fx).contains(&two));

    // Only a ticked row the filter hides: nothing to act on.
    ui.checked = [1].into_iter().collect();
    assert!(pin_table_acted_rows(&sym, &ui, &fx.i18n).is_empty());
    assert!(
        layout_texts(&sym, &ui, &fx).contains(&word(&fx, ids::EDITORS_PIN_TABLE_NONE_SELECTED))
    );
    let delete = word(&fx, ids::EDITORS_PIN_TABLE_DELETE);
    assert!(messages_on_click(tab_view(&sym, &ui, &fx), TAB, &delete).is_empty());
}

#[test]
fn delete_selected_needs_a_tick_and_paste_rows_opens_the_box() {
    let fx = Fixture::new();
    let sym = ctx(opamp_pins(), SymbolEditorSelection::None);
    let delete = word(&fx, ids::EDITORS_PIN_TABLE_DELETE);
    let paste = word(&fx, ids::EDITORS_PIN_TABLE_PASTE);
    let idle = PinTableUi::default();
    assert!(messages_on_click(tab_view(&sym, &idle, &fx), TAB, &delete).is_empty());
    let messages = messages_on_click(tab_view(&sym, &idle, &fx), TAB, &paste);
    assert!(
        messages
            .iter()
            .any(|m| is_table(m, &PinTableMsg::PasteToggled)),
        "{messages:?}"
    );
    let mut ticked = PinTableUi::default();
    ticked.checked.insert(3);
    let messages = messages_on_click(tab_view(&sym, &ticked, &fx), TAB, &delete);
    assert!(
        messages
            .iter()
            .any(|m| is_table(m, &PinTableMsg::DeleteSelectedPressed)),
        "{messages:?}"
    );
}

#[test]
fn the_paste_box_counts_what_apply_paste_does() {
    let fx = Fixture::new();
    let sym = ctx(opamp_pins(), SymbolEditorSelection::None);
    let ui = PinTableUi {
        paste: Some(PasteDraft {
            content: text_editor::Content::with_text("1\tOUTA\tO\n9\tNC\tP"),
            ..PasteDraft::default()
        }),
        ..PinTableUi::default()
    };
    let texts = layout_texts(&sym, &ui, &fx);
    let counted = t!(
        fx.i18n,
        ids::EDITORS_PIN_TABLE_PREVIEW_UPDATE,
        "rows" => 2usize,
        "updated" => 1usize,
        "added" => 1usize
    )
    .into_string();
    assert!(texts.contains(&counted), "{texts:?}");
    let column = t!(fx.i18n, ids::EDITORS_PIN_TABLE_PASTE_COLUMN, "number" => 4usize).into_string();
    assert!(texts.contains(&column), "four columns at least");
    let apply = word(&fx, ids::EDITORS_PIN_TABLE_PASTE_APPLY);
    let messages = messages_on_click(tab_view(&sym, &ui, &fx), TAB, &apply);
    assert!(
        messages
            .iter()
            .any(|m| is_table(m, &PinTableMsg::PasteApplied)),
        "{messages:?}"
    );
}

/// #3529 (K2): the grid's header band reaches both edges of the tab, as the
/// full-width strips above and below it do; a dock panel's side insets do
/// not apply to a document tab. Light and Dark.
#[test]
fn the_header_band_spans_the_tab() {
    use signex_types::theme::{ThemeId, theme_tokens};
    let sym = ctx(opamp_pins(), SymbolEditorSelection::None);
    let ui = PinTableUi::default();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut fx = Fixture::new();
        fx.tokens = theme_tokens(id);
        let check = word(&fx, ids::EDITORS_PIN_TABLE_COLUMN_CHECK);
        let laid = lay_out_texts(tab_view(&sym, &ui, &fx), TAB);
        // The grid's header comes after the bars above it in the tree.
        let heading = laid
            .iter()
            .rev()
            .find(|t| t.text == check)
            .expect("the Check heading")
            .bounds;
        let y = (heading.y + heading.height / 2.0) as usize;
        let pixels = crate::layout_probe::draw_pixels(tab_view(&sym, &ui, &fx), TAB);
        let [r, g, b, _] = Look::of(&fx.tokens).sunken.into_rgba8();
        for x in [2, TAB.width as usize - 3] {
            let at = (y * TAB.width as usize + x) * 4;
            let got = [pixels[at], pixels[at + 1], pixels[at + 2]];
            let near = got.iter().zip([r, g, b]).all(|(p, w)| p.abs_diff(w) <= 1);
            assert!(near, "{id:?} x {x}: {got:?}, want {:?}", [r, g, b]);
        }
    }
}

#[test]
fn an_empty_paste_box_offers_nothing_to_apply() {
    let fx = Fixture::new();
    let sym = ctx(opamp_pins(), SymbolEditorSelection::None);
    let ui = PinTableUi {
        paste: Some(PasteDraft::default()),
        ..PinTableUi::default()
    };
    let texts = layout_texts(&sym, &ui, &fx);
    assert!(texts.contains(&word(&fx, ids::EDITORS_PIN_TABLE_PREVIEW_EMPTY)));
    let apply = word(&fx, ids::EDITORS_PIN_TABLE_PASTE_APPLY);
    assert!(messages_on_click(tab_view(&sym, &ui, &fx), TAB, &apply).is_empty());
}

/// #2182: on a comma layout the keypad's decimal key types `.` in the bulk
/// bar's Length.
#[test]
fn the_keypad_decimal_key_types_a_point_in_the_bulk_length() {
    use crate::keypad_probe::{keypad_decimal_in, last_typed};
    let fx = Fixture::new();
    let sym = ctx(opamp_pins(), SymbolEditorSelection::None);
    let mut ui = PinTableUi::default();
    ui.checked.extend([1]);
    ui.bulk.length = "77".into();
    let messages = keypad_decimal_in(|| tab_view(&sym, &ui, &fx), TAB, "77");
    let typed = last_typed(messages, |m| match m {
        PanelMsg::SymbolProps(SymbolPropsMsg::PinTable(PinTableMsg::BulkLengthChanged(text))) => {
            Some(text)
        }
        _ => None,
    });
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}
