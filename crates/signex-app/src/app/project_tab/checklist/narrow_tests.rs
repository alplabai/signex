//! #3939: the Design Checklist in a narrow window. The Item column keeps a
//! floor, Owner and then Updated leave the table before Item goes under it,
//! the bar takes more lines instead of squeezing its buttons, and the stage
//! cards keep their counts on one line. A wide window shows what it did.

use iced::Size;
use signex_types::project::ChecklistTemplate;

use super::ChecklistMsg;
use super::library_tests::app_as_jberg;
use super::tests::{send, start};
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::layout_probe::{LaidOutText, lay_out_inputs, lay_out_texts};

/// The narrowest window the checklist is checked at.
const NARROW: Size = Size::new(800.0, 500.0);
/// A wide window: everything on its line, every column shown.
const WIDE: Size = Size::new(1600.0, 1000.0);
/// The item pane's width (`detail::PANE_W`, 320 px).
const PANE: f32 = 320.0;
/// The Item column's floor (`columns::ITEM_MIN`, 144 px).
const ITEM_MIN: f32 = 144.0;
/// The longest title of the Prototype build template.
const LONG_TITLE: &str = "Board outline matches the enclosure";
/// The filter box's width (`bar::SEARCH_EMS` of the body size).
const SEARCH_W: f32 = 12.0 * 16.7;
/// Less than this is float rounding.
const ROUNDING: f32 = 0.5;

/// A checklist started from Prototype build.
pub(super) fn started() -> (Signex, ProjectId, tempfile::TempDir) {
    let (mut app, id, dir) = app_as_jberg();
    start(&mut app, id, ChecklistTemplate::PrototypeBuild);
    (app, id, dir)
}

/// The tab laid out in `window`, without Fluent's isolation marks.
fn laid_out(app: &Signex, id: ProjectId, window: Size) -> Vec<LaidOutText> {
    let mut texts = lay_out_texts(app.view_design_checklist_tab(id), window);
    for text in &mut texts {
        text.text = text.text.replace(['\u{2068}', '\u{2069}'], "");
    }
    texts
}

/// The text `label` left of `edge` (the list, not the item pane).
fn in_list<'t>(texts: &'t [LaidOutText], label: &str, edge: f32) -> Option<&'t LaidOutText> {
    texts
        .iter()
        .find(|text| text.text == label && text.bounds.x < edge)
}

fn shown<'t>(texts: &'t [LaidOutText], label: &str, edge: f32) -> &'t LaidOutText {
    in_list(texts, label, edge).unwrap_or_else(|| panic!("no {label:?} in {texts:#?}"))
}

/// The width the Item column gives its title: from the Item heading to
/// the Linked to heading, less one gap at most.
fn item_room(texts: &[LaidOutText], edge: f32) -> f32 {
    let item = shown(texts, "Item", edge).bounds;
    let link = shown(texts, "Linked to", edge).bounds;
    link.x - item.x
}

/// The height of `label` on one line, laid out in the wide window.
fn one_line(app: &Signex, id: ProjectId, label: &str) -> f32 {
    let wide = laid_out(app, id, WIDE);
    shown(&wide, label, WIDE.width).bounds.height
}

#[test]
fn a_narrow_window_with_the_pane_open_keeps_item_and_link_and_drops_owner_and_updated() {
    let (mut app, id, _dir) = started();
    let line = one_line(&app, id, LONG_TITLE);
    let _ = send(&mut app, id, ChecklistMsg::ItemSelected("1".into()));
    let texts = laid_out(&app, id, NARROW);
    let edge = NARROW.width - PANE;
    assert!(
        item_room(&texts, edge) >= ITEM_MIN,
        "the Item column is {} px",
        item_room(&texts, edge)
    );
    let title = shown(&texts, LONG_TITLE, edge).bounds;
    assert!(
        title.height <= 2.0 * line + ROUNDING,
        "{title:?} takes more than two lines of {line}"
    );
    assert!(in_list(&texts, "Owner", edge).is_none(), "Owner left");
    assert!(in_list(&texts, "Updated", edge).is_none(), "Updated left");
    shown(&texts, "State", edge);
    shown(&texts, "Linked to", edge);
}

#[test]
fn a_narrow_window_without_the_pane_drops_only_owner() {
    let (app, id, _dir) = started();
    let line = one_line(&app, id, LONG_TITLE);
    let texts = laid_out(&app, id, NARROW);
    let edge = NARROW.width;
    assert!(item_room(&texts, edge) >= ITEM_MIN);
    let title = shown(&texts, LONG_TITLE, edge).bounds;
    assert!(title.height <= 2.0 * line + ROUNDING, "{title:?}");
    assert!(in_list(&texts, "Owner", edge).is_none(), "Owner left");
    for kept in ["State", "Item", "Linked to", "Updated"] {
        shown(&texts, kept, edge);
    }
}

#[test]
fn a_wide_window_shows_every_column_with_or_without_the_pane() {
    let (mut app, id, _dir) = started();
    for selected in [false, true] {
        if selected {
            let _ = send(&mut app, id, ChecklistMsg::ItemSelected("1".into()));
        }
        let texts = laid_out(&app, id, WIDE);
        let edge = if selected {
            WIDE.width - PANE
        } else {
            WIDE.width
        };
        for column in ["State", "Item", "Owner", "Linked to", "Updated"] {
            shown(&texts, column, edge);
        }
        let title = shown(&texts, LONG_TITLE, edge).bounds;
        let line = one_line(&app, id, LONG_TITLE);
        assert!(title.height <= line + ROUNDING, "one line: {title:?}");
    }
}

/// Is `text` one of the bar's buttons?
fn bar_button(text: &str) -> bool {
    let chips = ["All ", "Open ", "Done ", "Waived ", "Mine "];
    let is_chip = chips.iter().any(|chip| {
        text.strip_prefix(chip)
            .is_some_and(|count| count.chars().all(|c| c.is_ascii_digit()))
    });
    is_chip || ["Run checks", "Add item", "More"].contains(&text)
}

#[test]
fn the_bar_keeps_every_button_whole_in_a_narrow_window() {
    let (mut app, id, _dir) = started();
    let wide = laid_out(&app, id, WIDE);
    let whole: Vec<&LaidOutText> = wide.iter().filter(|t| bar_button(&t.text)).collect();
    assert_eq!(whole.len(), 8, "{whole:#?}");
    for selected in [false, true] {
        if selected {
            let _ = send(&mut app, id, ChecklistMsg::ItemSelected("1".into()));
        }
        let texts = laid_out(&app, id, NARROW);
        for full in &whole {
            let label = &full.text;
            let narrow = shown(&texts, label, NARROW.width).bounds;
            assert!(
                narrow.width + ROUNDING >= full.bounds.width
                    && narrow.height <= full.bounds.height + ROUNDING,
                "{label:?} squeezed to {narrow:?} from {:?} (pane open: {selected})",
                full.bounds
            );
        }
        let inputs = lay_out_inputs(app.view_design_checklist_tab(id), NARROW);
        let search = inputs
            .iter()
            .find(|input| input.text == "Filter items, owners, links")
            .unwrap_or_else(|| panic!("no filter box in {inputs:#?}"));
        assert!(
            search.bounds.width + ROUNDING >= SEARCH_W,
            "the filter box squeezed to {:?}",
            search.bounds
        );
    }
}

#[test]
fn the_stage_cards_keep_their_counts_on_one_line_in_a_narrow_window() {
    let (mut app, id, _dir) = started();
    let is_counts = |text: &LaidOutText| text.text.contains(" done · ");
    let wide = laid_out(&app, id, WIDE);
    let line = wide
        .iter()
        .find(|text| is_counts(text))
        .expect("a stage card's counts")
        .bounds
        .height;
    let _ = send(&mut app, id, ChecklistMsg::ItemSelected("1".into()));
    let texts = laid_out(&app, id, NARROW);
    let counts: Vec<&LaidOutText> = texts.iter().filter(|text| is_counts(text)).collect();
    assert_eq!(counts.len(), 4, "three stages and the release");
    for text in counts {
        assert!(text.bounds.height <= line + ROUNDING, "{text:?} wraps");
    }
}

/// A window where three stage cards fit at their floor but four do not.
const THREE_NOT_FOUR: Size = Size::new(670.0, 500.0);

/// The stored checklist made of `done`, `waived` and `open` copies of its
/// first item (a Schematic one), so the cards show large counts.
pub(super) fn set_counts(app: &mut Signex, done: usize, waived: usize, open: usize) {
    use std::iter::repeat_n;
    let data = &mut app.document_state.projects[0].data;
    let mut value = data
        .design_checklist_value()
        .cloned()
        .expect("a started checklist");
    let first = value["items"][0].clone();
    let states = repeat_n("done", done)
        .chain(repeat_n("waived", waived))
        .chain(repeat_n("open", open));
    let items: Vec<serde_json::Value> = states
        .enumerate()
        .map(|(n, state)| {
            let mut item = first.clone();
            item["id"] = serde_json::json!((n + 1).to_string());
            item["state"] = serde_json::json!(state);
            item
        })
        .collect();
    value["items"] = serde_json::Value::Array(items);
    data.restore_design_checklist_value(Some(value));
}

/// The stage cards' counts lines, in tree order.
fn card_counts(texts: &[LaidOutText]) -> Vec<&LaidOutText> {
    texts
        .iter()
        .filter(|text| text.text.contains(" done · "))
        .collect()
}

/// How many cards each line of cards holds, top line first.
fn card_lines(texts: &[LaidOutText]) -> Vec<usize> {
    let mut lines: Vec<(f32, usize)> = Vec::new();
    for text in card_counts(texts) {
        match lines
            .iter_mut()
            .find(|(y, _)| (y - text.bounds.y).abs() < ROUNDING)
        {
            Some((_, n)) => *n += 1,
            None => lines.push((text.bounds.y, 1)),
        }
    }
    lines.into_iter().map(|(_, n)| n).collect()
}

#[test]
fn four_stage_cards_share_one_line_at_800_px_without_the_pane() {
    let (app, id, _dir) = started();
    let texts = laid_out(&app, id, NARROW);
    assert_eq!(card_lines(&texts), [4], "{:#?}", card_counts(&texts));
}

#[test]
fn the_stage_cards_go_two_by_two_with_the_pane_open() {
    let (mut app, id, _dir) = started();
    let _ = send(&mut app, id, ChecklistMsg::ItemSelected("1".into()));
    let texts = laid_out(&app, id, NARROW);
    assert_eq!(card_lines(&texts), [2, 2], "{:#?}", card_counts(&texts));
}

#[test]
fn where_three_cards_fit_but_not_four_they_go_two_by_two() {
    let (app, id, _dir) = started();
    let texts = laid_out(&app, id, THREE_NOT_FOUR);
    assert_eq!(card_lines(&texts), [2, 2], "{:#?}", card_counts(&texts));
}

/// Large counts at 800 px without the pane: the four cards keep one line,
/// and a counts line stays inside its card, on two lines at most.
#[test]
fn large_counts_are_not_cut_at_800_px_without_the_pane() {
    let (mut app, id, _dir) = started();
    set_counts(&mut app, 12, 3, 18);
    let big = "12 done · 3 waived · 18 open";
    let line = one_line(&app, id, big);
    let texts = laid_out(&app, id, NARROW);
    assert_eq!(card_lines(&texts), [4]);
    let counts = card_counts(&texts);
    let bigs = counts.iter().filter(|text| text.text == big).count();
    assert_eq!(bigs, 2, "Schematic and the release total: {counts:#?}");
    for (n, text) in counts.iter().enumerate() {
        let edge = counts.get(n + 1).map_or(NARROW.width, |next| next.bounds.x);
        let b = text.bounds;
        assert!(
            b.x + b.width <= edge + ROUNDING,
            "{text:?} runs past its card"
        );
        assert!(b.height <= 2.0 * line + ROUNDING, "{text:?} over two lines");
    }
}
