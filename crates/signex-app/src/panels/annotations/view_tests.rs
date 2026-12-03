//! Mockup row 165, laid out in Light and Dark. #3187: the live New
//! annotation, the empty card's New Notebook and Import .typ…, and Open in
//! notebook, live or greyed with its reason (decision 2026-11-27). #3188: at the
//! narrowest dock and the left and right docks' defaults, nothing runs past the
//! panel: the title and snippet give way, the date, the file's count and
//! the + stay whole.

use std::path::PathBuf;
use std::sync::Arc;

use iced::{Size, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::text;

use super::*;
use crate::layout_probe::{find, lay_out_texts, messages_on_click, messages_on_click_at, natural};

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
/// The narrowest dock, the left dock's and the right dock's default width.
const WIDTHS: [f32; 3] = [
    crate::dock::MIN_SIDE_DOCK_WIDTH,
    crate::dock::DEFAULT_LEFT_DOCK_WIDTH,
    crate::dock::DEFAULT_RIGHT_DOCK_WIDTH,
];
/// Short enough that the list scrolls, so its scrollbar shows.
const HEIGHT: f32 = 320.0;
/// The default scrollbar's width; the rows end before it.
const BAR_WIDTH: f32 = 10.0;
const ROWS: usize = 7;

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

fn row_of(n: usize, in_notebook_file: bool) -> AnnotationRow {
    let file = PathBuf::from("/p/notebook/design.snxnbk");
    AnnotationRow {
        key: RowKey {
            file,
            line: 10 + n as u32,
        },
        kind: AnnotationKind::Measurement,
        id: Some(format!("MEAS-{n:03}")),
        title: format!("Output ripple at full load on the buck converter, take {n}"),
        snippet: "Ripple on VOUT_BUCK_CONVERTER_OUTPUT_NODE_WITH_A_LONG_NAME: 18 mV at U1 \
                  with the scope at 20 MHz bandwidth."
            .to_string(),
        chips: vec![
            RefChip {
                reference: Reference::Component("U1".into()),
                label: "U1".into(),
                gone: false,
            },
            RefChip {
                reference: Reference::Net("VOUT".into()),
                label: "VOUT".into(),
                gone: false,
            },
        ],
        status: Some(Status::Done),
        verdict: None,
        fields: Vec::new(),
        date: IsoDate::new(2026, 11, 25),
        expanded: n == 0,
        source: "#annotation(kind: \"measurement\")[Ripple.]".to_string(),
        file_name: "design.snxnbk".to_string(),
        line: 10 + n as u32,
        jump: Some(Reference::Component("U1".into())),
        in_notebook_file,
    }
}

/// The panel with seven rows of the notebook file, the first expanded, in
/// `theme`, the notebook tab as `notebook`.
fn listed(theme: ThemeId, notebook: NotebookReach, in_notebook_file: bool) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(theme);
    ctx.annotations = Arc::new(AnnotationsView {
        status: ListStatus::Ready,
        date: DateWindow::Last7Days,
        groups: vec![FileGroup {
            label: "notebook/design-notes-for-the-power-stage.snxnbk".to_string(),
            rows: (0..ROWS).map(|n| row_of(n, in_notebook_file)).collect(),
        }],
        shown: ROWS,
        total: ROWS,
        files: 1,
        notebook,
        ..AnnotationsView::default()
    });
    ctx
}

fn empty(theme: ThemeId) -> PanelContext {
    let mut ctx = listed(theme, NotebookReach::NotOpen, true);
    ctx.annotations = Arc::new(AnnotationsView {
        status: ListStatus::NoNotebook,
        ..AnnotationsView::default()
    });
    ctx
}

fn whole(label: &str, mono: bool) -> f32 {
    let mut face = text(UserText::new(label)).size(TS.caption);
    if mono {
        face = face.font(rows::mono());
    }
    natural::<PanelMsg>(face.boxed(), label).width
}

#[test]
fn nothing_runs_past_the_panel_and_the_date_and_count_stay_whole() {
    for theme in THEMES {
        for width in WIDTHS {
            let ctx = listed(theme, NotebookReach::Editable, true);
            let texts = lay_out_texts(view(&ctx), Size::new(width, HEIGHT));
            for laid in &texts {
                let right = laid.bounds.x + laid.bounds.width;
                assert!(
                    right <= width + 0.5,
                    "{theme:?} {width} px: {:?} ends at {right}",
                    laid.text
                );
            }
            let date = find(&texts, "11-25").bounds;
            assert!(
                date.width + 1.0 >= whole("11-25", true),
                "{theme:?} {width} px: the date is cut: {date:?}"
            );
            assert!(
                date.x + date.width <= width - BAR_WIDTH,
                "{theme:?} {width} px: the date runs under the scrollbar: {date:?}"
            );
            let count = texts
                .iter()
                .find(|laid| plain(&laid.text) == ROWS.to_string())
                .expect("the file's count")
                .bounds;
            assert!(
                count.width + 1.0 >= whole(&ROWS.to_string(), false),
                "{theme:?} {width} px: the count is cut: {count:?}"
            );
            assert!(
                count.x + count.width <= width - BAR_WIDTH,
                "{theme:?} {width} px: the count runs under the scrollbar: {count:?}"
            );
        }
    }
}

#[test]
fn the_live_plus_sits_inside_the_panel_and_asks_for_a_note() {
    for theme in THEMES {
        for width in WIDTHS {
            let ctx = listed(theme, NotebookReach::Editable, true);
            let window = Size::new(width, HEIGHT);
            let texts = lay_out_texts(filters::tools(&ctx, &ctx.annotations), window);
            let date = find(&texts, "Last 7 days").bounds;
            let plus = iced::Point::new(width - PAD - METRICS.row / 2.0, date.center_y());
            let pressed =
                messages_on_click_at(filters::tools(&ctx, &ctx.annotations), window, None, plus);
            assert!(
                matches!(
                    pressed.as_slice(),
                    [PanelMsg::Annotations(AnnotationsMsg::NewAnnotationPressed)]
                ),
                "{theme:?} {width} px: {pressed:?}"
            );
        }
    }
}

#[test]
fn the_plus_on_a_read_only_notebook_is_greyed() {
    let ctx = listed(ThemeId::GraphiteLight, NotebookReach::ReadOnly, true);
    let window = Size::new(300.0, HEIGHT);
    let texts = lay_out_texts(filters::tools(&ctx, &ctx.annotations), window);
    let date = find(&texts, "Last 7 days").bounds;
    let plus = iced::Point::new(300.0 - PAD - METRICS.row / 2.0, date.center_y());
    let pressed = messages_on_click_at(filters::tools(&ctx, &ctx.annotations), window, None, plus);
    assert!(pressed.is_empty(), "{pressed:?}");
}

#[test]
fn the_empty_card_offers_new_notebook_and_import() {
    for theme in THEMES {
        let ctx = empty(theme);
        let new = t!(ctx.i18n, ids::ANNOTATIONS_EMPTY_NEW).into_string();
        let import = t!(ctx.i18n, ids::ANNOTATIONS_EMPTY_IMPORT).into_string();
        assert_eq!(
            (new.as_str(), import.as_str()),
            ("New Notebook", "Import .typ…")
        );
        let window = Size::new(300.0, HEIGHT);
        let pressed = messages_on_click(view(&ctx), window, &new);
        assert!(
            matches!(
                pressed.as_slice(),
                [PanelMsg::Annotations(AnnotationsMsg::NewNotebookPressed)]
            ),
            "{theme:?}: {pressed:?}"
        );
        let pressed = messages_on_click(view(&ctx), window, &import);
        assert!(
            matches!(
                pressed.as_slice(),
                [PanelMsg::Annotations(AnnotationsMsg::ImportPressed)]
            ),
            "{theme:?}: {pressed:?}"
        );
    }
}

/// Decision 2026-12-01 (Caner): with no notebook and a placed note, the
/// placed notes are listed under a compact "No notebook" row whose New
/// Notebook and Import .typ… send the empty card's messages; the full
/// card is not shown.
#[test]
fn placed_notes_list_under_a_compact_no_notebook_row() {
    for theme in THEMES {
        let mut ctx = empty(theme);
        ctx.annotations = Arc::new(AnnotationsView {
            status: ListStatus::NoNotebook,
            placed: vec![PlacedGroup {
                label: "a.snxsch".into(),
                kind: DesignNoteKind::Sheet,
                rows: vec![PlacedRow {
                    key: PlacedKey {
                        document: PathBuf::from("/p/a.snxsch"),
                        kind: DesignNoteKind::Sheet,
                        object: uuid::Uuid::from_u128(7),
                    },
                    title: "Check the LDO".into(),
                    snippet: String::new(),
                }],
            }],
            placed_shown: 1,
            placed_total: 1,
            ..AnnotationsView::default()
        });
        let new = t!(ctx.i18n, ids::ANNOTATIONS_EMPTY_NEW).into_string();
        let import = t!(ctx.i18n, ids::ANNOTATIONS_EMPTY_IMPORT).into_string();
        let compact = t!(ctx.i18n, ids::ANNOTATIONS_NO_NOTEBOOK_ROW).into_string();
        let card = t!(ctx.i18n, ids::ANNOTATIONS_EMPTY_TITLE).into_string();
        let window = Size::new(300.0, HEIGHT);
        let texts = lay_out_texts(view(&ctx), window);
        let at = |label: &str| {
            texts
                .iter()
                .find(|t| plain(&t.text).contains(label))
                .map(|t| t.bounds)
        };
        let row = at(&compact).expect("the compact row");
        let note = at("Check the LDO").expect("the placed note");
        assert!(row.y < note.y, "{theme:?}: the row sits above the list");
        assert!(
            at(&new).is_some_and(|b| b.y < note.y),
            "{theme:?}: {texts:#?}"
        );
        assert!(
            at(&import).is_some_and(|b| b.y < note.y),
            "{theme:?}: {texts:#?}"
        );
        assert!(at(&card).is_none(), "{theme:?}: no full card: {texts:#?}");
        let pressed = messages_on_click(view(&ctx), window, &new);
        assert!(
            matches!(
                pressed.as_slice(),
                [PanelMsg::Annotations(AnnotationsMsg::NewNotebookPressed)]
            ),
            "{theme:?}: {pressed:?}"
        );
        let pressed = messages_on_click(view(&ctx), window, &import);
        assert!(
            matches!(
                pressed.as_slice(),
                [PanelMsg::Annotations(AnnotationsMsg::ImportPressed)]
            ),
            "{theme:?}: {pressed:?}"
        );
    }
}

/// The expanded row's Open in notebook with the tab showing the file.
#[test]
fn open_in_notebook_is_live_while_the_tab_shows_the_notebook_file() {
    for theme in THEMES {
        let ctx = listed(theme, NotebookReach::Editable, true);
        let label = t!(ctx.i18n, ids::ANNOTATIONS_OPEN_IN_NOTEBOOK).into_string();
        assert_eq!(label, "Open in notebook");
        let pressed = messages_on_click(view(&ctx), Size::new(300.0, 900.0), &label);
        let key = ctx.annotations.groups[0].rows[0].key.clone();
        assert!(
            matches!(
                pressed.as_slice(),
                [PanelMsg::Annotations(AnnotationsMsg::OpenInNotebookPressed(at))] if *at == key
            ),
            "{theme:?}: {pressed:?}"
        );
    }
}

#[test]
fn open_in_notebook_is_greyed_with_its_reason() {
    let cases = [
        (
            NotebookReach::NotOpen,
            true,
            ids::ANNOTATIONS_OPEN_IN_NOTEBOOK_NOT_OPEN,
            "Open in notebook · open the notebook tab first",
        ),
        (
            NotebookReach::Editable,
            false,
            ids::ANNOTATIONS_OPEN_IN_NOTEBOOK_CHAPTER,
            "Open in notebook · this block is in a chapter file, which the notebook tab does not show",
        ),
    ];
    for (notebook, in_notebook_file, reason, english) in cases {
        let ctx = listed(ThemeId::GraphiteDark, notebook, in_notebook_file);
        let item = &ctx.annotations.groups[0].rows[0];
        let (press, tip) = rows::open_in_notebook(&ctx, item);
        assert!(press.is_none(), "{notebook:?} {in_notebook_file}");
        assert_eq!(tip, reason);
        assert_eq!(t!(ctx.i18n, tip).into_string(), english);
        let label = t!(ctx.i18n, ids::ANNOTATIONS_OPEN_IN_NOTEBOOK).into_string();
        let pressed = messages_on_click(view(&ctx), Size::new(300.0, 900.0), &label);
        assert!(
            !pressed.iter().any(|m| matches!(
                m,
                PanelMsg::Annotations(AnnotationsMsg::OpenInNotebookPressed(_))
            )),
            "{notebook:?} {in_notebook_file}: {pressed:?}"
        );
        // The greyed button takes the click itself: the row does not fold,
        // so its tooltip with the reason stays.
        assert!(
            !pressed
                .iter()
                .any(|m| matches!(m, PanelMsg::Annotations(AnnotationsMsg::RowToggled(_)))),
            "{notebook:?} {in_notebook_file}: {pressed:?}"
        );
    }
}
