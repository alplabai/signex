//! The tab's chrome and editor, laid out (#3099, #3100, #3101, mockup row
//! 195): the panes fold on a narrow tab, the Block menu drops down under
//! Block, the footer counts each kind once, the picker opens at the cursor,
//! the error peek sits under its line, Find selects its matches, and the
//! Outline shows the page each row prints on.

use iced::Size;
use signex_notebook::{Insertion, Reference};
use signex_types::theme::{ThemeId, theme_tokens};

use super::tests::{NOTEBOOK, app_with_notebook, body, send};
use super::{NotebookMsg, SidePanel};
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, Signex};
use crate::layout_probe::{
    LaidOutText, lay_out_overlay_texts, lay_out_texts, messages_on_click, messages_on_overlay_click,
};

/// The tab at 1440 x 900 with the default docks open (240 px left, 300 px
/// right) and the window's chrome above and below it.
const DEFAULT_TAB: Size = Size::new(900.0, 780.0);
/// The tab of a window at its narrowest.
const NARROW_TAB: Size = Size::new(600.0, 700.0);
/// A tab with room for every pane.
const WIDE_TAB: Size = Size::new(1600.0, 1000.0);

/// Two ripple readings of `+3V3`, for a timeline in the margin lane.
const MEASURED: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Bring-up\n\
    #measurement(id: \"MEAS-001\", target: net(\"+3V3\"), quantity: \"ripple\", \
    value: 27.0, unit: \"mV\", limit: (max: 30), timestamp: \"2026-10-09\")\n\
    #measurement(id: \"MEAS-002\", target: net(\"+3V3\"), quantity: \"ripple\", \
    value: 18.0, unit: \"mV\", limit: (max: 30), timestamp: \"2026-11-24\")\n";

/// Two sections, one per page.
const TWO_PAGES: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Power stage\n\
    The divider #component(\"R7\") sets #net(\"+3V3\").\n\
    #pagebreak()\n\
    = Sensing\n\
    Plain words on the second page.\n";

fn plain(texts: Vec<LaidOutText>) -> Vec<LaidOutText> {
    texts
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            ..t
        })
        .collect()
}

fn laid_out(app: &Signex, id: ProjectId, window: Size) -> Vec<LaidOutText> {
    plain(lay_out_texts(app.view_notebook_tab(id), window))
}

fn exact<'t>(texts: &'t [LaidOutText], label: &str) -> Option<&'t LaidOutText> {
    texts.iter().find(|t| t.text == label)
}

fn containing<'t>(texts: &'t [LaidOutText], part: &str) -> Option<&'t LaidOutText> {
    texts.iter().find(|t| t.text.contains(part))
}

fn clicked(app: &Signex, id: ProjectId, window: Size, label: &str) -> Vec<NotebookMsg> {
    notebook_messages(messages_on_click(app.view_notebook_tab(id), window, label))
}

fn notebook_messages(messages: Vec<Message>) -> Vec<NotebookMsg> {
    messages
        .into_iter()
        .filter_map(|message| match message {
            Message::Project(ProjectMsg::Notebook(msg)) => Some(msg),
            _ => None,
        })
        .collect()
}

fn set_theme(app: &mut Signex, theme: ThemeId) {
    app.document_view.panel_ctx.tokens = theme_tokens(theme);
}

fn open_timeline(app: &mut Signex, id: ProjectId) {
    send(
        app,
        NotebookMsg::TimelineOpened {
            project_id: id,
            reference: Reference::Net("+3V3".to_string()),
        },
    );
}

#[test]
fn at_the_default_layout_the_lane_folds_and_editor_and_page_keep_apart() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), MEASURED);
    open_timeline(&mut app, id);
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        set_theme(&mut app, theme);
        let texts = laid_out(&app, id, DEFAULT_TAB);
        assert!(exact(&texts, "Hide margin lane").is_some(), "{texts:#?}");
        assert!(exact(&texts, "Outline").is_some(), "the side panel stays");
        let recompiles = exact(&texts, "Recompiles as you type").expect("the editor strip");
        let next = containing(&texts, "Next page").expect("the navigator");
        assert!(
            recompiles.bounds.x + recompiles.bounds.width <= next.bounds.x,
            "the editor's strip ends before the page's navigator: {recompiles:?} {next:?}"
        );
        let wide = laid_out(&app, id, WIDE_TAB);
        assert!(
            exact(&wide, "Hide margin lane").is_none(),
            "beside the page"
        );
    }
}

#[test]
fn the_folded_lane_hides_with_its_toggle_and_shows_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), MEASURED);
    open_timeline(&mut app, id);
    let hide = clicked(&app, id, DEFAULT_TAB, "Hide margin lane");
    assert!(
        matches!(hide.as_slice(), [NotebookMsg::LaneFoldToggled { .. }]),
        "{hide:?}"
    );
    send(&mut app, NotebookMsg::LaneFoldToggled { project_id: id });
    let texts = laid_out(&app, id, DEFAULT_TAB);
    assert!(exact(&texts, "Show margin lane").is_some(), "{texts:#?}");
    send(&mut app, NotebookMsg::LaneFoldToggled { project_id: id });
    assert!(exact(&laid_out(&app, id, DEFAULT_TAB), "Hide margin lane").is_some());
}

fn bottom(text: &LaidOutText) -> f32 {
    text.bounds.y + text.bounds.height
}

fn overlaps(a: &LaidOutText, b: &LaidOutText) -> bool {
    let (a, b) = (a.bounds, b.bounds);
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

/// #3388 (Q5): the folded lane's toggle sits in the preview's header row
/// and the lane starts under the header, so neither covers the page
/// navigator nor a failed compile's banner.
#[test]
fn the_folded_lane_leaves_the_navigator_and_the_failed_banner_clear() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), MEASURED);
    open_timeline(&mut app, id);
    // `#x` names no variable: the compile fails and its banner shows.
    for c in ['#', 'x'] {
        send(
            &mut app,
            NotebookMsg::TextActed {
                project_id: id,
                action: super::edit::typed(c),
            },
        );
    }
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        set_theme(&mut app, theme);
        let texts = laid_out(&app, id, DEFAULT_TAB);
        let banner = containing(&texts, "Compile failed").expect("the banner");
        let next = containing(&texts, "Next page").expect("the navigator");
        let at = containing(&texts, "page 1 of").expect("the page readout");
        let hide = exact(&texts, "Hide margin lane").expect("the toggle");
        let lane = exact(&texts, "Timeline").expect("the lane's timeline");
        for covered in [banner, next, at] {
            assert!(!overlaps(hide, covered), "{hide:?} over {covered:?}");
        }
        assert!(
            hide.bounds.y >= bottom(banner),
            "the toggle is in the navigator row, under the banner: {hide:?} {banner:?}"
        );
        let header = bottom(next).max(bottom(at)).max(bottom(hide));
        assert!(
            lane.bounds.y >= header,
            "the lane starts under the header: {lane:?} {header}"
        );
    }
}

/// #3386 (Q3, Q4): Annotations on the toolbar opens the Annotations panel
/// as View ▸ Panels ▸ Annotations does, on a read-only notebook too.
#[test]
fn the_toolbar_annotations_entry_opens_the_annotations_panel() {
    use crate::menu_bar::MenuMessage;
    for text in [
        NOTEBOOK.to_string(),
        NOTEBOOK.replace("snxnbk/1", "snxnbk/1.2"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (app, id) = app_with_notebook(dir.path(), &text);
        let texts = laid_out(&app, id, DEFAULT_TAB);
        assert!(exact(&texts, "Annotations").is_some(), "{texts:#?}");
        let pressed = messages_on_click(app.view_notebook_tab(id), DEFAULT_TAB, "Annotations");
        assert!(
            matches!(
                pressed.as_slice(),
                [Message::Menu(MenuMessage::OpenAnnotationsPanel)]
            ),
            "{pressed:?}"
        );
    }
}

#[test]
fn a_narrow_tab_folds_the_side_panel_to_its_strip_which_opens_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    let texts = laid_out(&app, id, NARROW_TAB);
    assert!(exact(&texts, "Sections").is_none(), "folded: {texts:#?}");
    assert!(exact(&texts, "≡").is_some(), "the strip");
    let picked = clicked(&app, id, NARROW_TAB, "≡");
    assert!(
        matches!(
            picked.as_slice(),
            [NotebookMsg::SideStripPicked {
                panel: SidePanel::Outline,
                ..
            }]
        ),
        "{picked:?}"
    );
    send(&mut app, picked.into_iter().next().unwrap());
    assert!(exact(&laid_out(&app, id, NARROW_TAB), "Sections").is_some());
    send(&mut app, NotebookMsg::EscapePressed { project_id: id });
    assert!(!app.ui_state.notebook_tabs[&id].panes.side_open);
    assert!(exact(&laid_out(&app, id, NARROW_TAB), "Sections").is_none());
}

#[test]
fn the_block_menu_drops_down_under_block_and_inserts_a_python_cell() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    send(&mut app, NotebookMsg::BlockMenuToggled { project_id: id });
    let block = exact(&laid_out(&app, id, WIDE_TAB), "Block")
        .expect("the Block button")
        .bounds;
    let rows = plain(lay_out_overlay_texts(app.view_notebook_tab(id), WIDE_TAB));
    // The dropdown is centred under Block (`DropAlignment::Bottom`) and its
    // rows start at its left edge, so a short row such as Note can end left
    // of Block's label; the list as a whole spans it.
    let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
    for row in ["Note", "Issue", "Decision", "Python cell"] {
        let at = exact(&rows, row).unwrap_or_else(|| panic!("{row} in {rows:#?}"));
        left = left.min(at.bounds.x);
        right = right.max(at.bounds.x + at.bounds.width);
        assert!(at.bounds.y >= block.y + block.height, "{row} under Block");
        assert!(
            (at.bounds.x - block.x).abs() < block.width * 2.0,
            "{row} under Block, not across the tab: {at:?} {block:?}"
        );
    }
    assert!(
        left < block.x + block.width && right > block.x,
        "the list spans Block: {left}..{right} {block:?}"
    );
    let inserted = notebook_messages(messages_on_overlay_click(
        app.view_notebook_tab(id),
        WIDE_TAB,
        "Python cell",
        &rows,
    ));
    assert!(
        matches!(
            inserted.as_slice(),
            [NotebookMsg::InsertPressed {
                insertion: Insertion::PythonCell,
                ..
            }]
        ),
        "{inserted:?}"
    );
    send(&mut app, inserted.into_iter().next().unwrap());
    assert!(
        body(&app, id).contains("#python(label: \"cell-"),
        "{}",
        body(&app, id)
    );
    assert!(
        !app.ui_state.notebook_tabs[&id].block_menu,
        "the insert closes it"
    );
}

#[test]
fn the_footer_counts_each_kind_once_on_one_line() {
    let text = "+++\nformat = \"snxnbk/1\"\n+++\n\
        #import \"@signex/notebook:0.1.0\": *\n\
        = Bring-up\n\
        #measurement(id: \"MEAS-009\", title: [Rails])[\n\
        \x20 #measurement(quantity: \"+3V3 DC\", value: 3.31, unit: \"V\", nominal: 3.3, tolerance: 2%)\n\
        \x20 #measurement(quantity: \"ripple\", value: 41.0, unit: \"mV\", limit: (max: 30))\n\
        ]\n\
        #issue(id: \"ISS-001\", title: [Ripple], status: \"open\")[x]\n\
        #issue(id: \"ISS-002\", title: [Old], status: \"resolved\")[x]\n";
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_notebook(dir.path(), text);
    let texts = laid_out(&app, id, DEFAULT_TAB);
    let status = containing(&texts, "open issue").expect("the footer's status");
    assert!(status.text.contains("1 measurement ·"), "{}", status.text);
    assert_eq!(
        status.text.matches("measurement").count(),
        1,
        "{}",
        status.text
    );
    assert!(status.text.contains("1 open issue"), "{}", status.text);
    assert!(!status.text.contains(" pass"), "{}", status.text);
    let cursor = containing(&texts, "Ln ").expect("the cursor note").bounds;
    assert!(status.bounds.height < cursor.height * 1.5, "one line");
    let outline = exact(&texts, "measurement");
    assert!(outline.is_none(), "no unnamed block row: {outline:?}");
}

#[test]
fn the_picker_opens_under_the_cursor_line() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    // File line 6, the second body line.
    send(
        &mut app,
        NotebookMsg::LinePicked {
            project_id: id,
            line: 6,
        },
    );
    send(&mut app, NotebookMsg::PickerOpened { project_id: id });
    let texts = laid_out(&app, id, WIDE_TAB);
    let line = exact(&texts, "6").expect("the gutter's 6").bounds;
    let hint = containing(&texts, "Enter inserts")
        .expect("the picker")
        .bounds;
    // "0 of 0": the picker's count, not the navigator's "page 1 of 1".
    let count = texts
        .iter()
        .find(|t| t.text.contains(" of ") && !t.text.starts_with("page"))
        .expect("the picker's count")
        .bounds;
    assert!(
        count.y >= line.y + line.height - 1.0,
        "{count:?} under {line:?}"
    );
    assert!(
        count.y < line.y + line.height * 4.0,
        "{count:?} near {line:?}"
    );
    assert!(hint.y > count.y);
}

#[test]
fn the_error_peek_sits_under_its_line_and_the_strip_stays() {
    let broken = NOTEBOOK.replace("= Power stage", "#(1 + \n= Power stage");
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_notebook(dir.path(), &broken);
    let texts = laid_out(&app, id, WIDE_TAB);
    let line = exact(&texts, "5").expect("the gutter's 5").bounds;
    let go = exact(&texts, "Go to error").expect("the peek").bounds;
    assert!(go.y >= line.y + line.height - 1.0, "{go:?} under {line:?}");
    assert!(go.y < line.y + line.height * 4.0, "{go:?} near {line:?}");
    assert!(
        // `file line:column`, as notebook-tab-problem-at writes it.
        containing(&texts, "design.snxnbk 5:").is_some(),
        "the Problems row: {texts:#?}"
    );
}

#[test]
fn find_selects_its_matches_in_turn_and_esc_closes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    send(&mut app, NotebookMsg::FindOpened { project_id: id });
    send(
        &mut app,
        NotebookMsg::FindQueryChanged {
            project_id: id,
            query: "ET".to_string(),
        },
    );
    let find = app.ui_state.notebook_tabs[&id].find.clone().expect("open");
    assert_eq!(find.matches.len(), 2, "sets, #net: {find:?}");
    assert!(containing(&laid_out(&app, id, WIDE_TAB), "1 of 2").is_some());
    send(
        &mut app,
        NotebookMsg::FindStepped {
            project_id: id,
            forward: true,
        },
    );
    let tab = &app.ui_state.notebook_tabs[&id];
    let selected = tab.find.as_ref().and_then(|find| find.selected()).unwrap();
    assert_eq!(selected, find.matches[1]);
    let cursor = tab.text.as_ref().unwrap().content.cursor();
    assert_eq!(
        (cursor.position.line, cursor.position.index),
        (selected.line, selected.end)
    );
    assert_eq!(
        cursor.selection.map(|at| (at.line, at.index)),
        Some((selected.line, selected.start))
    );
    assert!(containing(&laid_out(&app, id, WIDE_TAB), "2 of 2").is_some());
    send(&mut app, NotebookMsg::EscapePressed { project_id: id });
    assert!(app.ui_state.notebook_tabs[&id].find.is_none());
}

/// DECISIONS 2026-11-29: Enter in the find field steps to the next match,
/// Shift+Enter there to the previous one.
#[test]
fn shift_enter_in_the_find_field_steps_back() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), NOTEBOOK);
    send(&mut app, NotebookMsg::FindOpened { project_id: id });
    send(
        &mut app,
        NotebookMsg::FindQueryChanged {
            project_id: id,
            query: "ET".to_string(),
        },
    );
    let current = |app: &Signex| {
        app.ui_state.notebook_tabs[&id]
            .find
            .as_ref()
            .unwrap()
            .current
    };
    assert_eq!(current(&app), Some(0));
    send(&mut app, NotebookMsg::FindSubmitted { project_id: id });
    assert_eq!(current(&app), Some(1), "Enter: the next");
    app.ui_state.notebook_tabs.shift_held = true;
    send(&mut app, NotebookMsg::FindSubmitted { project_id: id });
    assert_eq!(current(&app), Some(0), "Shift+Enter: the previous");
    send(&mut app, NotebookMsg::FindSubmitted { project_id: id });
    assert_eq!(current(&app), Some(1), "Shift+Enter wraps to the last");
}

#[test]
fn the_outline_shows_the_page_of_each_section_and_keeps_it_on_a_failed_compile() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), TWO_PAGES);
    let texts = laid_out(&app, id, WIDE_TAB);
    let sensing = exact(&texts, "Sensing").expect("the row").bounds;
    // The row reads number, title, page: the section's own number is a
    // "2" too, left of the title, so the page is the text after the title.
    let title = texts
        .iter()
        .position(|t| t.text == "Sensing")
        .expect("the row");
    let page = texts
        .get(title + 1)
        .filter(|t| t.text == "2" && (t.bounds.center_y() - sensing.center_y()).abs() < 4.0)
        .expect("page 2 on the Sensing row");
    assert!(page.bounds.x > sensing.x + sensing.width, "at its right");
    let tab = &app.ui_state.notebook_tabs[&id];
    let at = tab.text.as_ref().unwrap().outline.sections[1].at.clone();
    assert_eq!(tab.outline_pages.page(&at), Some(2));
    // `#nosuch ` at the start of the first line: the same lines and headings,
    // a failed compile (an unknown variable). The outline is read from the
    // source, so the edit must leave the headings parsing; an unclosed `#(`
    // would swallow them (docs/DESIGN_NOTEBOOK_TAB.md, "Side panel").
    for c in "#nosuch ".chars() {
        let typed = NotebookMsg::TextActed {
            project_id: id,
            action: super::edit::typed(c),
        };
        send(&mut app, typed);
    }
    let tab = &app.ui_state.notebook_tabs[&id];
    assert!(tab.compile.failed(), "the compile fails");
    assert_eq!(tab.outline_pages.page(&at), Some(2), "the last good pages");
    let texts = laid_out(&app, id, WIDE_TAB);
    let sensing = exact(&texts, "Sensing")
        .unwrap_or_else(|| panic!("the row: {texts:#?}"))
        .bounds;
    let title = texts
        .iter()
        .position(|t| t.text == "Sensing")
        .expect("the row");
    assert!(
        texts.get(title + 1).is_some_and(|t| t.text == "2"
            && (t.bounds.center_y() - sensing.center_y()).abs() < 4.0
            && t.bounds.x > sensing.x + sensing.width),
        "still shown, greyed"
    );
}

/// #3469 (mockup row 199): the Outline lists the `#attachment` figures in
/// their own group, numbered with the figures, each with its page.
#[test]
fn the_outline_lists_the_attachments_with_their_pages() {
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_attachment(dir.path());
    let texts = laid_out(&app, id, WIDE_TAB);
    assert!(exact(&texts, "Attachments · 1").is_some(), "{texts:#?}");
    let row = exact(&texts, "Figure 2 · Ripple capture")
        .unwrap_or_else(|| panic!("the attachment row: {texts:#?}"))
        .bounds;
    let tab = &app.ui_state.notebook_tabs[&id];
    let at = tab.text.as_ref().unwrap().outline.attachments[0].at.clone();
    assert_eq!(tab.outline_pages.page(&at), Some(2));
    assert!(
        texts.iter().any(|t| t.text == "2"
            && (t.bounds.center_y() - row.center_y()).abs() < 4.0
            && t.bounds.x > row.x + row.width),
        "page 2 at the row's right: {texts:#?}"
    );
}

/// A notebook in `dir` with a figure on page 1 and an `#attachment` of a
/// scope capture on page 2, its tab open.
fn app_with_attachment(dir: &std::path::Path) -> (Signex, ProjectId) {
    let scope = dir.join("notebook/attachments/scope");
    std::fs::create_dir_all(&scope).unwrap();
    std::fs::write(scope.join("ripple.csv"), "t,v\n0,1\n").unwrap();
    let text = "+++\nformat = \"snxnbk/1\"\n+++\n\
        #import \"@signex/notebook:0.1.0\": *\n\
        = Bring-up\n\
        #figure(rect(width: 1cm), caption: [Test set-up])\n\
        #pagebreak()\n\
        #attachment(\"scope/ripple.csv\", caption: \"Ripple capture\")\n";
    app_with_notebook(dir, text)
}

/// #3469 (mockup row 199): under the Attachments group the Outline's foot
/// says where the files are, "Files in notebook/attachments/", the folder
/// in mono, one line with its space; a notebook with no attachment has no
/// such foot. A layout test: the foot's ink is not checked.
#[test]
fn the_outline_foot_names_the_attachments_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_attachment(dir.path());
    let texts = laid_out(&app, id, WIDE_TAB);
    let row = exact(&texts, "Figure 2 · Ripple capture")
        .unwrap_or_else(|| panic!("the attachment row: {texts:#?}"));
    let foot = exact(&texts, "Files in notebook/attachments/")
        .unwrap_or_else(|| panic!("the foot, one line: {texts:#?}"));
    assert!(foot.bounds.y >= bottom(row), "{foot:?} under {row:?}");
    // The space between the words takes room: the same spans without it
    // lay out narrower.
    use iced::Widget as _;
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let caption = crate::styles::TypeScale::DEFAULT.caption;
    let unspaced: iced::Element<'_, Message> =
        signex_widgets::rich_text::<(), Message, iced::Theme>(vec![
            signex_widgets::span::<()>(signex_i18n::UserText::new("Files in")),
            signex_widgets::span::<()>(signex_i18n::UserText::new("notebook/attachments/"))
                .font(mono),
        ])
        .size(caption)
        .boxed();
    let tight = lay_out_texts(unspaced, WIDE_TAB);
    let tight = tight.first().expect("the unspaced line").bounds.width;
    assert!(
        foot.bounds.width > tight + 1.0,
        "a gap between the words: {} vs {tight}",
        foot.bounds.width
    );
    let bare = tempfile::tempdir().unwrap();
    let (app, id) = app_with_notebook(bare.path(), NOTEBOOK);
    let texts = laid_out(&app, id, WIDE_TAB);
    assert!(
        exact(&texts, "Power stage").is_some(),
        "the Outline: {texts:#?}"
    );
    assert!(
        containing(&texts, "notebook/attachments/").is_none(),
        "no attachment, no foot: {texts:#?}"
    );
}
