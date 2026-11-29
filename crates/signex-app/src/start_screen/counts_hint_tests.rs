//! #2696: the Projects page's sheet and board counts (mockup row 1) and the
//! project hint's recent documents (mockup row 2), laid out.

use std::path::PathBuf;

use chrono::{TimeZone, Utc};

use super::tests::{Fixture, MOCK_WINDOW, paths, plain};
use super::*;
use crate::layout_probe::{lay_out_texts, messages_on_click};

fn counts(sheets: usize, boards: usize) -> Option<ProjectCounts> {
    Some(ProjectCounts { sheets, boards })
}

/// Each Projects page row shows its counts between the path and the time
/// column; Home shows none.
#[test]
fn the_projects_page_shows_each_projects_sheet_and_board_count() {
    let projects = paths(2);
    let mut fx = Fixture::new(&projects).on(StartPage::Projects);
    fx.state
        .project_counts
        .insert(projects[0].clone(), counts(6, 1));
    fx.state
        .project_counts
        .insert(projects[1].clone(), counts(4, 0));
    let texts = fx.texts(MOCK_WINDOW);
    let shown: Vec<String> = texts.iter().map(|t| plain(&t.text)).collect();
    for label in ["6 sheets · 1 board", "4 sheets"] {
        assert!(shown.iter().any(|t| t == label), "{label}: {shown:#?}");
    }
    let six = texts
        .iter()
        .find(|t| plain(&t.text) == "6 sheets · 1 board")
        .expect("counts")
        .bounds;
    let path = texts
        .iter()
        .filter(|t| t.text == "proj0.snxprj")
        .nth(1)
        .expect("the path line")
        .bounds;
    // The counts follow the path, on its row.
    assert!(six.x >= path.x + path.width - 0.5);
    assert!((six.center_y() - path.center_y()).abs() < projects_row_height());

    fx.state.page = StartPage::Home;
    let home = fx.texts(MOCK_WINDOW);
    assert!(
        home.iter().all(|t| plain(&t.text) != "6 sheets · 1 board"),
        "{home:#?}"
    );
}

/// A row is at most this tall, so the counts sit on the row of the path.
fn projects_row_height() -> f32 {
    crate::styles::TypeScale::DEFAULT.body * 4.0
}

fn recent_documents() -> Vec<RecentDocument> {
    let at = |day: u32, hour: u32| Utc.with_ymd_and_hms(2026, 11, day, hour, 0, 0).unwrap();
    vec![
        RecentDocument {
            kind: RecentDocumentKind::Schematic,
            path: PathBuf::from("/work/e1m/power.snxsch"),
            modified: at(15, 9).timestamp(),
        },
        RecentDocument {
            kind: RecentDocumentKind::Pcb,
            path: PathBuf::from("/work/e1m/e1m-carrier.snxpcb"),
            modified: at(10, 9).timestamp(),
        },
    ]
}

/// Mockup row 2: the project's recent documents under "<project> · recent
/// in this project", each with its kind code; a row opens its document as
/// File ▸ Open does. An empty project shows no list.
#[test]
fn the_hint_lists_the_recent_documents_and_a_row_opens_its_document() {
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let window = iced::Size::new(900.0, 600.0);
    let documents = recent_documents();
    let recent = HintRecent {
        project_name: "e1m-carrier",
        documents: &documents,
        now: Utc.with_ymd_and_hms(2026, 11, 29, 12, 0, 0).unwrap(),
    };
    let has = HintFacts {
        has_documents: true,
    };
    let view = || hint_view_with_recent(&tokens, &i18n, has, Some(recent));
    let texts: Vec<String> = lay_out_texts(view(), window)
        .iter()
        .map(|t| plain(&t.text))
        .collect();
    for label in [
        "e1m-carrier · recent in this project",
        "power.snxsch",
        "e1m-carrier.snxpcb",
        "SCH",
        "PCB",
        "No document selected",
    ] {
        assert!(texts.iter().any(|t| t == label), "{label}: {texts:#?}");
    }
    let sent = messages_on_click(view(), window, "power.snxsch");
    assert!(
        sent.iter().any(|m| matches!(
            m,
            Message::File(crate::app::FileMsg::Opened(Some(p))) if p == &documents[0].path
        )),
        "{sent:?}"
    );

    let empty = HintFacts {
        has_documents: false,
    };
    let texts = lay_out_texts(
        hint_view_with_recent(&tokens, &i18n, empty, Some(recent)),
        window,
    );
    assert!(texts.iter().all(|t| plain(&t.text) != "power.snxsch"));
    // No recent list at all keeps the hint as it was.
    let texts = lay_out_texts(hint_view(&tokens, &i18n, has), window);
    assert!(texts.iter().all(|t| plain(&t.text) != "power.snxsch"));
}
