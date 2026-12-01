//! The preview's zoom and the page map driven through `Signex::update`
//! (#3099, #3101, #3094): the preview follows the cursor's page until it
//! is stepped by hand, a click on the page moves the cursor to its line, a
//! reference under the pointer starts the hover wait and opens the
//! right-click menu, and the zoom draws the page at its scale with its
//! readout.

use iced::Size;
use iced::widget::text_editor::{Action, Motion};
use signex_notebook::{PagePoint, Reference, SourceSpot};

use super::tests::{app_with_notebook, send};
use super::{NotebookMsg, SidePanel, Zoom};
use crate::app::Signex;
use crate::app::state::ProjectId;
use crate::layout_probe::lay_out_texts;

/// Two pages: the references on the first, plain words on the second.
const TWO_PAGES: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Power stage\n\
    The divider #component(\"R7\") sets #net(\"+3V3\").\n\
    #pagebreak()\n\
    = Sensing\n\
    Plain words on the second page.\n";

/// The file line of the plain words, on page 2; the body line under the
/// three-line header.
const WORDS_LINE: u32 = 9;
const WORDS_BODY_LINE: usize = 5;

fn tab(app: &Signex, id: ProjectId) -> &super::NotebookTab {
    &app.ui_state.notebook_tabs[&id]
}

fn cursor_line(app: &Signex, id: ProjectId) -> usize {
    tab(app, id).text.as_ref().expect("text").cursor().0
}

fn shown_page(app: &Signex, id: ProjectId) -> usize {
    tab(app, id).compile.shown.as_ref().expect("a page").page
}

fn notebook(app: &Signex, id: ProjectId) -> std::sync::Arc<signex_notebook::CompiledNotebook> {
    let good = tab(app, id).compile.last_good.as_ref().expect("a compile");
    good.notebook.clone().expect("pages")
}

fn words_point(app: &Signex, id: ProjectId) -> PagePoint {
    let spot = SourceSpot {
        file: "design.snxnbk".to_string(),
        line: WORDS_LINE,
        column: 1,
    };
    let at = notebook(app, id).page_of(&spot).expect("the words print");
    // Inside the first glyph, above its baseline.
    PagePoint {
        page: at.page,
        x: at.x + 1.5,
        y: at.y - 3.0,
    }
}

#[test]
fn the_preview_follows_the_cursor_until_it_is_stepped_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), TWO_PAGES);
    assert_eq!(
        tab(&app, id)
            .compile
            .last_good
            .as_ref()
            .unwrap()
            .status
            .pages
            .len(),
        2
    );
    assert_eq!(shown_page(&app, id), 0, "the cursor starts on page 1");
    send(
        &mut app,
        NotebookMsg::LinePicked {
            project_id: id,
            line: WORDS_LINE,
        },
    );
    assert_eq!(
        (tab(&app, id).page, shown_page(&app, id)),
        (1, 1),
        "followed"
    );
    send(
        &mut app,
        NotebookMsg::PageStepped {
            project_id: id,
            forward: false,
        },
    );
    assert_eq!(shown_page(&app, id), 0);
    assert!(tab(&app, id).preview.held, "stepped by hand");
    // A compile that is not an edit (the Pages thumbnails) keeps the page.
    send(
        &mut app,
        NotebookMsg::PanelPicked {
            project_id: id,
            panel: SidePanel::Pages,
        },
    );
    assert_eq!(shown_page(&app, id), 0, "held through a compile");
    // The next cursor move follows again.
    send(
        &mut app,
        NotebookMsg::TextActed {
            project_id: id,
            action: Action::Move(Motion::Right),
        },
    );
    assert_eq!(shown_page(&app, id), 1, "a cursor move follows");
    assert!(!tab(&app, id).preview.held);
}

#[test]
fn a_click_on_the_page_moves_the_cursor_to_the_line_it_was_written_on() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), TWO_PAGES);
    assert_eq!(cursor_line(&app, id), 0);
    let at = words_point(&app, id);
    assert_eq!(at.page, 1);
    send(
        &mut app,
        NotebookMsg::PageHovered {
            project_id: id,
            at: Some(at),
        },
    );
    send(&mut app, NotebookMsg::PageClicked { project_id: id });
    assert_eq!(cursor_line(&app, id), WORDS_BODY_LINE);
    // Off the text: the cursor stays.
    let paper = PagePoint {
        page: 1,
        x: 2.0,
        y: 2.0,
    };
    send(
        &mut app,
        NotebookMsg::PageHovered {
            project_id: id,
            at: Some(paper),
        },
    );
    send(&mut app, NotebookMsg::PageClicked { project_id: id });
    assert_eq!(cursor_line(&app, id), WORDS_BODY_LINE);
}

#[test]
fn a_reference_under_the_pointer_waits_for_its_card_and_opens_its_menu() {
    // iced runs `update` inside its tokio runtime; the hover wait's timer
    // is made there, so the test enters one too.
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");
    let _in_runtime = runtime.enter();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), TWO_PAGES);
    let found = notebook(&app, id).references_on(0);
    let r7 = found
        .iter()
        .find(|found| found.reference == Reference::Component("R7".into()))
        .expect("R7 is on page 1");
    let on_r7 = PagePoint {
        page: 0,
        x: r7.rect.x + r7.rect.width / 2.0,
        y: r7.rect.y + r7.rect.height / 2.0,
    };
    send(
        &mut app,
        NotebookMsg::PageHovered {
            project_id: id,
            at: Some(on_r7),
        },
    );
    let (hovered, serial) = tab(&app, id).preview.hover.clone().expect("a wait");
    assert_eq!(hovered.reference, r7.reference);
    // Moving within the same reference starts no second wait.
    let nudged = PagePoint {
        x: on_r7.x + 0.5,
        ..on_r7
    };
    send(
        &mut app,
        NotebookMsg::PageHovered {
            project_id: id,
            at: Some(nudged),
        },
    );
    assert_eq!(
        tab(&app, id).preview.hover.as_ref().map(|h| h.1),
        Some(serial)
    );
    send(&mut app, NotebookMsg::PageMenuRequested { project_id: id });
    let menu = tab(&app, id).preview.menu.clone().expect("the menu opens");
    assert_eq!(menu.reference, r7.reference);
    send(&mut app, NotebookMsg::EscapePressed { project_id: id });
    assert!(tab(&app, id).preview.menu.is_none(), "Esc closes it");
    // Leaving the page ends the wait.
    send(
        &mut app,
        NotebookMsg::PageHovered {
            project_id: id,
            at: None,
        },
    );
    assert!(tab(&app, id).preview.hover.is_none());
    assert!(tab(&app, id).preview.pointer.is_none());
}

#[test]
fn a_zoom_draws_the_page_at_its_scale_and_the_readout_shows_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), TWO_PAGES);
    let width_pt = tab(&app, id)
        .compile
        .last_good
        .as_ref()
        .unwrap()
        .status
        .pages[0]
        .width_pt;
    for percent in [50_u16, 72, 100, 200] {
        let zoom = Zoom::Percent(percent);
        send(
            &mut app,
            NotebookMsg::ZoomPicked {
                project_id: id,
                zoom,
            },
        );
        assert_eq!(tab(&app, id).preview.zoom, zoom);
        let drawn = tab(&app, id)
            .compile
            .shown
            .as_ref()
            .expect("a page")
            .pixels
            .0;
        let expected = width_pt * zoom.render_pixels_per_pt();
        assert!(
            (f64::from(drawn) - expected).abs() <= 1.0,
            "{percent} %: {drawn} px for {expected}"
        );
        let texts: Vec<String> =
            lay_out_texts(app.view_notebook_tab(id), Size::new(1600.0, 1000.0))
                .into_iter()
                // Without the isolation marks round the number.
                .map(|shown| shown.text.replace(['\u{2068}', '\u{2069}'], ""))
                .collect();
        let readout = format!("{percent} %");
        assert!(texts.iter().any(|t| t == &readout), "{readout}: {texts:?}");
    }
    send(
        &mut app,
        NotebookMsg::ZoomPicked {
            project_id: id,
            zoom: Zoom::FitWidth,
        },
    );
    assert_eq!(tab(&app, id).preview.zoom, Zoom::FitWidth);
}

#[test]
fn the_zoom_steps_round_the_shown_percentage_and_stops_at_the_ends() {
    let full = super::page_map::FULL_SIZE_PX_PER_PT;
    // A pane that fits a 600 pt page at 72 %.
    let available = 600.0 * full * 0.72;
    let fit = Zoom::FitWidth;
    assert_eq!(fit.percent_text(available, 600.0), "72");
    assert_eq!(fit.stepped(available, 600.0, true), Zoom::Percent(75));
    assert_eq!(fit.stepped(available, 600.0, false), Zoom::Percent(67));
    let most = Zoom::Percent(400);
    assert_eq!(most.stepped(available, 600.0, true), most);
    let least = Zoom::Percent(25);
    assert_eq!(least.stepped(available, 600.0, false), least);
    assert_eq!(Zoom::Percent(100).percent_text(available, 600.0), "100");
    assert!((Zoom::Percent(100).shown_px_per_pt(available, 600.0) - full).abs() < 1e-6);
    assert!((Zoom::FitWidth.render_pixels_per_pt() - 2.0).abs() < 1e-9);
    assert!(
        (Zoom::Percent(400).render_pixels_per_pt() - 8.0).abs() < 1e-9,
        "capped"
    );
}
