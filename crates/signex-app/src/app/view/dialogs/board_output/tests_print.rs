//! Mockup row 116 on screen: the page plan's cards follow `page_plan`, an empty plan
//! disables Export PDF, the Pages control keeps one line, and Mirror the
//! Bottom Side takes clicks only while a bottom set is ticked.

use std::path::PathBuf;

use iced::Size;
use signex_i18n::{I18n, ids, t};
use signex_output::{BoardLayerSet, BoardPrintOptions, BoardPrintPages};
use signex_types::pcb::PcbBoard;
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

use super::print::parts;
use super::print_art::art_x;
use super::print_plan::{page_cards, unticked_sets};
use crate::app::{BoardOutputMsg, BoardPrintFlag, BoardPrintState, Message, PcbMsg};
use crate::layout_probe::{find, lay_out_texts, messages_on_click, messages_on_click_at};

const WINDOW: Size = Size::new(780.0, 600.0);

fn state(sets: &[BoardLayerSet]) -> BoardPrintState {
    BoardPrintState {
        board: PathBuf::from("dcdc.snxpcb"),
        board_name: "dcdc.snxpcb".into(),
        options: BoardPrintOptions {
            sets: sets.to_vec(),
            ..BoardPrintOptions::default()
        },
    }
}

fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": uuid::Uuid::nil(),
        "layers": [
            {"id": 0, "name": "TopCopper", "layer_type": "signal"},
            {"id": 1, "name": "BottomCopper", "layer_type": "signal"},
            {"id": 2, "name": "TopSilkscreen", "layer_type": "user"},
            {"id": 3, "name": "EdgeCuts", "layer_type": "user"}
        ]
    }))
    .expect("a board")
}

/// The dialog's kit card at the probe window's size, under `tokens`.
fn card<'a>(
    state: &'a BoardPrintState,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> iced::Element<'a, Message> {
    let (spec, body) = parts(state, None, i18n, tokens);
    crate::kit::modal_card(
        tokens,
        spec.sized(WINDOW.width, Some(WINDOW.height)),
        body,
        None,
    )
}

/// What clicking `label` (or the point `at`) in the dialog sends.
fn clicks(
    state: &BoardPrintState,
    i18n: &I18n,
    label: Option<&str>,
    at: iced::Point,
) -> Vec<Message> {
    let tokens = theme_tokens(ThemeId::BUILTINS[0]);
    let element = card(state, i18n, &tokens);
    match label {
        Some(label) => messages_on_click(element, WINDOW, label),
        None => messages_on_click_at(element, WINDOW, None, at),
    }
}

fn texts(state: &BoardPrintState, i18n: &I18n) -> Vec<crate::layout_probe::LaidOutText> {
    let tokens = theme_tokens(ThemeId::BUILTINS[0]);
    lay_out_texts(card(state, i18n, &tokens), WINDOW)
}

/// The card builds in both Graphite themes: the title is in the kit title
/// bar and the footer's buttons are inside the card, under it.
#[test]
fn the_card_builds_in_both_graphite_themes() {
    let i18n = I18n::en_us();
    let words = |id: signex_i18n::MessageId| t!(i18n, id).into_string();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let laid = lay_out_texts(
            card(&state(&[BoardLayerSet::Top]), &i18n, &tokens),
            WINDOW,
        );
        let title = find(&laid, &words(ids::BOARD_PRINT_TITLE)).bounds;
        assert!(
            title.y + title.height <= crate::kit::metrics::DIALOG_HEAD_HEIGHT,
            "{id:?}: the title is in the title bar {title:?}"
        );
        for button in [
            ids::BOARD_PRINT_EXPORT_SVG,
            ids::BOARD_PRINT_CANCEL,
            ids::BOARD_PRINT_EXPORT,
        ] {
            let b = find(&laid, &words(button)).bounds;
            assert!(
                b.y > title.y + title.height
                    && b.y + b.height <= WINDOW.height
                    && b.x + b.width <= WINDOW.width,
                "{id:?}: {button:?} inside the card {b:?}"
            );
        }
    }
}

fn sent_export(sent: &[Message]) -> bool {
    sent.iter().any(|m| {
        matches!(
            m,
            Message::Pcb(PcbMsg::Output(BoardOutputMsg::PdfExportRequested))
        )
    })
}

#[test]
fn the_cards_follow_the_page_plan() {
    let i18n = I18n::en_us();
    let board = board();
    let mut options = state(&[
        BoardLayerSet::Top,
        BoardLayerSet::Bottom,
        BoardLayerSet::AssemblyTop,
    ])
    .options;
    let cards = page_cards(&options, Some(&board), &i18n);
    let plan = options.page_plan();
    assert_eq!(cards.len(), plan.len());
    for (card, (sets, mirrored)) in cards.iter().zip(&plan) {
        assert_eq!(card.mirrored, *mirrored);
        let first = t!(i18n, crate::app::board_output::set_label(sets[0])).into_string();
        assert!(card.title.starts_with(&first), "{card:?}");
    }
    assert!(cards[1].mirrored, "the bottom page is mirrored");
    assert!(
        !cards[0].mirrored && !cards[2].mirrored,
        "only bottom pages"
    );
    let top_copper = crate::pcb_canvas::layer_style::layer_name(
        &i18n,
        &board.copper_order(),
        signex_types::pcb_layer::PcbLayer::Copper(signex_types::pcb_layer::CopperLayer::Top),
    )
    .into_string();
    assert_eq!(top_copper, "L1 (Top)", "#2569: the stack name");
    assert!(cards[0].layers.contains(&top_copper), "{:?}", cards[0]);
    assert!(
        unticked_sets(&options, &i18n).is_some(),
        "three sets are left for the last card"
    );

    options.pages = BoardPrintPages::Composite;
    let cards = page_cards(&options, Some(&board), &i18n);
    assert_eq!(cards.len(), options.page_plan().len());
    assert_eq!(
        cards.len(),
        2,
        "the layer sets on one page, the drawing alone"
    );

    options.mirror_bottom = false;
    options.pages = BoardPrintPages::PerSet;
    assert!(
        page_cards(&options, None, &i18n)
            .iter()
            .all(|c| !c.mirrored),
        "no mirrored tag when mirroring is off"
    );
}

/// Mockup row 116: each card's sketch takes its set's colour, flips on a
/// mirrored page, goes black with the Black ink and follows the Show options.
#[test]
fn the_card_art_follows_the_options() {
    let i18n = I18n::en_us();
    let mut options = state(&[BoardLayerSet::Top, BoardLayerSet::Bottom]).options;
    let cards = page_cards(&options, None, &i18n);
    assert_ne!(cards[0].art.ink, cards[1].art.ink, "one colour per set");
    assert_eq!(cards[0].art.ink.a, 1.0, "opaque on the paper");
    assert!(!cards[0].art.mirrored && cards[1].art.mirrored);
    assert_eq!(art_x(35.0, false), 35.0);
    assert_eq!(art_x(35.0, true), 115.0);
    assert!(cards[0].art.outline && cards[0].art.drills && cards[0].art.title_block);

    options.monochrome = true;
    options.outline = false;
    options.drill_marks = false;
    options.title_block = false;
    for card in page_cards(&options, None, &i18n) {
        assert_eq!(card.art.ink, iced::Color::BLACK);
        assert!(!card.art.outline && !card.art.drills && !card.art.title_block);
    }
}

#[test]
fn an_empty_plan_disables_export_pdf() {
    let i18n = I18n::en_us();
    let export = t!(i18n, ids::BOARD_PRINT_EXPORT).into_string();
    let ticked = state(&[BoardLayerSet::Top]);
    assert!(sent_export(&clicks(
        &ticked,
        &i18n,
        Some(&export),
        iced::Point::ORIGIN
    )));
    let empty = state(&[]);
    assert!(page_cards(&empty.options, None, &i18n).is_empty());
    assert!(
        !sent_export(&clicks(&empty, &i18n, Some(&export), iced::Point::ORIGIN)),
        "nothing to print, Export PDF… is disabled"
    );
    let laid = texts(&empty, &i18n);
    find(&laid, &t!(i18n, ids::BOARD_PRINT_NO_SETS).into_string());
}

/// Mockup row 116: the Pages control keeps its two segments on one line
/// beside its label in the options column, as Scale and Ink do.
#[test]
fn the_pages_control_keeps_one_line() {
    let i18n = I18n::en_us();
    let laid = texts(&state(&[BoardLayerSet::Top]), &i18n);
    let words = |id: signex_i18n::MessageId| t!(i18n, id).into_string();
    let per_set = find(&laid, &words(ids::BOARD_PRINT_PAGES_PER_SET)).bounds;
    let composite = find(&laid, &words(ids::BOARD_PRINT_PAGES_COMPOSITE)).bounds;
    let label = find(&laid, &words(ids::BOARD_PRINT_PAGES)).bounds;
    assert!(
        (per_set.center_y() - composite.center_y()).abs() < 1.0,
        "one line: {per_set:?} {composite:?}"
    );
    assert!(
        (per_set.center_y() - label.center_y()).abs() < 1.0,
        "beside its label: {per_set:?} {label:?}"
    );
    assert!(composite.x > per_set.x + per_set.width, "side by side");
}

#[test]
fn mirror_takes_clicks_only_with_a_bottom_set() {
    let i18n = I18n::en_us();
    let mirror = t!(i18n, ids::BOARD_PRINT_MIRROR_BOTTOM).into_string();
    let live = state(&[BoardLayerSet::Top, BoardLayerSet::Bottom]);
    let at = find(&texts(&live, &i18n), &mirror).bounds.center();
    let toggled = |sent: &[Message]| {
        sent.iter().any(|m| {
            matches!(
                m,
                Message::Pcb(PcbMsg::Output(BoardOutputMsg::PrintFlagToggled(
                    BoardPrintFlag::MirrorBottom
                )))
            )
        })
    };
    assert!(toggled(&clicks(&live, &i18n, None, at)));
    let deaf = state(&[BoardLayerSet::Top]);
    assert!(
        !toggled(&clicks(&deaf, &i18n, None, at)),
        "greyed while no bottom set is ticked"
    );
}
