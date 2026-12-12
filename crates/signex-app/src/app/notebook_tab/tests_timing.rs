//! #3522, mockup row 230: timing blocks in the notebook tab. The Block ▾ ▸
//! Timing diagram ▸ cascade lists the crate's 18 templates in its five
//! groups and inserts one, `#wav…` completes to the two skeletons, a block
//! that does not read or has no label shows in the gutter, the peek and the
//! footer, a timing figure's right-click menu copies, saves and shows its
//! source, `notebook_timing_svg` answers or writes, and the PDF export takes
//! the tab's drawings.

use iced::Size;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::text_editor::Action;
use signex_i18n::RenderTranslatable as _;
use signex_notebook::{Insertion, PagePoint};
use signex_types::theme::{ThemeId, theme_tokens};

use super::keys::{KeySituation, RoutedKey, TabKey, route_key};
use super::tests::{answer, app_with_notebook, body, notebook_file, send};
use super::view::{Mark, marks};
use super::{NotebookMsg, TimingMsg};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, Signex};
use crate::keymap::AppCommandId;
use crate::layout_probe::{
    LaidOutText, lay_out_overlay_texts, lay_out_texts, messages_on_overlay_click,
};

const HEADER: &str = "+++\nformat = \"snxnbk/1.1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Timing\n";

/// The `#wavedrom` call is on file line 6, its WaveJSON on line 8.
fn notebook(call: &str, source: &str) -> String {
    format!("{HEADER}#wavedrom({call})[\n```json\n{source}\n```\n]\n")
}

const GOOD: &str = r#"{ "signal": [ { "name": "clk", "wave": "p..." } ] }"#;
/// The comma after `"clk"` is missing.
const BROKEN: &str = r#"{ "signal": [ { "name": "clk" "wave": "p..." } ] }"#;

/// A tab with room for the menus, and the tab at the default layout.
const WIDE_TAB: Size = Size::new(1600.0, 1000.0);
const DEFAULT_TAB: Size = Size::new(900.0, 780.0);

/// The cascade's lines in the crate's order: each group head, then its
/// templates (`signex_wavedrom::templates()`).
const CASCADE: [&str; 23] = [
    "Basic",
    "SPI transaction",
    "I2C start/stop",
    "UART byte",
    "Handshake",
    "Bus protocols",
    "AXI4 read",
    "AXI4 write",
    "CAN frame",
    "I2S audio",
    "SDIO CMD",
    "Memory",
    "DDR read",
    "DDR4 write",
    "Debug and test",
    "JTAG TAP",
    "PWM output",
    "Annotations",
    "Arrows",
    "Sharp lines",
    "Grouped signals",
    "Head/foot ticks",
    "Threshold levels",
];

fn plain(texts: Vec<LaidOutText>) -> Vec<LaidOutText> {
    texts
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            ..t
        })
        .collect()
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

fn timing(app: &mut Signex, msg: TimingMsg) {
    send(app, NotebookMsg::Timing(msg));
}

fn open_cascade(app: &mut Signex, id: ProjectId) {
    send(app, NotebookMsg::BlockMenuToggled { project_id: id });
    timing(app, TimingMsg::CascadeToggled { project_id: id });
}

fn overlay(app: &Signex, id: ProjectId, window: Size) -> Vec<LaidOutText> {
    plain(lay_out_overlay_texts(app.view_notebook_tab(id), window))
}

fn texts(app: &Signex, id: ProjectId) -> Vec<String> {
    plain(lay_out_texts(app.view_notebook_tab(id), WIDE_TAB))
        .into_iter()
        .map(|t| t.text)
        .collect()
}

fn run(app: &mut Signex, command: &str, operands: &[&str]) -> CommandOutcome {
    let project = app.document_state.projects[0].path.clone();
    let document = format!("document={}", project.display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let command = AppCommandId::new(command).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    let (outcome, task) = app.run_operands_settled(&command, &args);
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
    outcome
}

/// What a message leaves on the clipboard as the runtime runs it.
fn clipboard_after(app: &mut Signex, msg: NotebookMsg) -> Option<String> {
    let task = app.update(Message::from(msg));
    let mut driver = crate::task_driver::TaskDriver::new();
    driver.settle(app, task).expect("the task settles");
    driver.clipboard_text().map(str::to_owned)
}

fn typed(app: &mut Signex, id: ProjectId, text: &str) {
    for c in text.chars() {
        send(
            app,
            NotebookMsg::TextActed {
                project_id: id,
                action: super::edit::typed(c),
            },
        );
    }
}

#[test]
fn the_cascade_lists_the_eighteen_templates_in_their_five_groups_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    open_cascade(&mut app, id);
    let shown = overlay(&app, id, WIDE_TAB);
    let mut at = 0;
    for line in CASCADE {
        let found = shown[at..]
            .iter()
            .position(|t| t.text == line)
            .unwrap_or_else(|| panic!("{line} after line {at} in {shown:#?}"));
        at += found + 1;
    }
    assert_eq!(signex_wavedrom::templates().len(), 18);
    let heads = [
        "Basic",
        "Bus protocols",
        "Memory",
        "Debug and test",
        "Annotations",
    ];
    let rows = CASCADE.iter().filter(|line| !heads.contains(line)).count();
    assert_eq!(rows, 18, "every template has its catalog name");
    for template in signex_wavedrom::templates() {
        assert!(
            super::view::timing::template_label(template.id).is_some(),
            "{} has a catalog name",
            template.id
        );
    }
}

/// The cascade opens beside the Block menu and every line of it stays in the
/// tab, on one line, in Graphite Light and Dark.
#[test]
fn the_cascade_fits_in_the_tab_in_light_and_dark() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    open_cascade(&mut app, id);
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        app.document_view.panel_ctx.tokens = theme_tokens(theme);
        let shown = overlay(&app, id, DEFAULT_TAB);
        let timing = shown
            .iter()
            .find(|t| t.text == "Timing diagram")
            .expect("the Block menu's row");
        let one_line = timing.bounds.height * 1.5;
        for line in CASCADE {
            let at = shown
                .iter()
                .find(|t| t.text == line)
                .unwrap_or_else(|| panic!("{line} in {shown:#?}"));
            let b = at.bounds;
            assert!(b.x >= 0.0 && b.y >= 0.0, "{theme:?} {line}: {b:?}");
            assert!(
                b.x + b.width <= DEFAULT_TAB.width,
                "{theme:?} {line} clipped: {b:?}"
            );
            assert!(
                b.y + b.height <= DEFAULT_TAB.height,
                "{theme:?} {line} clipped: {b:?}"
            );
            assert!(b.height <= one_line, "{theme:?} {line} wraps: {b:?}");
            assert!(b.x > timing.bounds.x, "{line} beside the Block menu");
        }
    }
}

#[test]
fn picking_a_template_inserts_a_new_block_holding_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    open_cascade(&mut app, id);
    let shown = overlay(&app, id, WIDE_TAB);
    let picked = notebook_messages(messages_on_overlay_click(
        app.view_notebook_tab(id),
        WIDE_TAB,
        "AXI4 write",
        &shown,
    ));
    assert!(
        matches!(
            picked.as_slice(),
            [NotebookMsg::InsertPressed {
                insertion: Insertion::Timing {
                    template: Some("axi4_write")
                },
                ..
            }]
        ),
        "{picked:?}"
    );
    send(&mut app, picked.into_iter().next().unwrap());
    let source = signex_wavedrom::templates()
        .iter()
        .find(|t| t.id == "axi4_write")
        .expect("the template")
        .source;
    let typed = body(&app, id);
    assert!(typed.contains("#wavedrom(label: \"timing-"), "{typed}");
    assert!(typed.contains(source), "the template's copy: {typed}");
    let tab = &app.ui_state.notebook_tabs[&id];
    assert!(
        !tab.block_menu && !tab.timing.cascade,
        "the insert closes both"
    );
}

#[test]
fn notebook_insert_takes_a_template_by_name_and_refuses_an_unknown_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    let value = answer(
        &mut app,
        "notebook_insert",
        &["kind=timing", "name=jtag_tap"],
    );
    let source = signex_wavedrom::templates()
        .iter()
        .find(|t| t.id == "jtag_tap")
        .expect("the template")
        .source;
    assert!(
        value["inserted"].as_str().unwrap().contains(source),
        "{value}"
    );
    assert!(body(&app, id).contains(source));
    let refused = run(&mut app, "notebook_insert", &["kind=timing", "name=morse"]);
    match refused {
        CommandOutcome::Disabled { reason } => {
            let why = reason.render_en_us();
            assert!(why.contains("morse") && why.contains("jtag_tap"), "{why}");
        }
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn wav_completes_to_the_two_skeletons_and_enter_writes_the_highlighted_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    typed(&mut app, id, "#w");
    assert!(
        app.ui_state.notebook_tabs[&id].timing.completion.is_none(),
        "one letter does not open it"
    );
    typed(&mut app, id, "a");
    let open = app.ui_state.notebook_tabs[&id]
        .timing
        .completion
        .clone()
        .expect("#wa opens it");
    assert_eq!(open.rows.len(), 2);
    let shown = texts(&app, id);
    for part in [
        "#wavedrom",
        "Timing diagram (WaveJSON) block",
        "Register diagram (reg) block",
    ] {
        assert!(
            shown.iter().any(|t| t.contains(part)),
            "{part} in {shown:#?}"
        );
    }
    timing(
        &mut app,
        TimingMsg::CompletionMoved {
            project_id: id,
            down: true,
        },
    );
    timing(
        &mut app,
        TimingMsg::CompletionAccepted {
            project_id: id,
            row: None,
        },
    );
    let typed = body(&app, id);
    assert!(typed.contains("#wavedrom(label: \"register-"), "{typed}");
    assert!(typed.contains("\"reg\""), "the register skeleton: {typed}");
    assert!(
        !typed.contains("#wa#"),
        "what was typed is replaced: {typed}"
    );
    assert!(app.ui_state.notebook_tabs[&id].timing.completion.is_none());
}

#[test]
fn a_cursor_move_closes_the_completion_and_esc_does_too() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    typed(&mut app, id, "#wav");
    assert!(app.ui_state.notebook_tabs[&id].timing.completion.is_some());
    send(&mut app, NotebookMsg::EscapePressed { project_id: id });
    assert!(app.ui_state.notebook_tabs[&id].timing.completion.is_none());
    typed(&mut app, id, "e");
    assert!(app.ui_state.notebook_tabs[&id].timing.completion.is_some());
    send(
        &mut app,
        NotebookMsg::TextActed {
            project_id: id,
            action: Action::Move(iced::widget::text_editor::Motion::Down),
        },
    );
    assert!(app.ui_state.notebook_tabs[&id].timing.completion.is_none());
}

#[test]
fn while_the_completion_is_open_its_keys_are_its_own() {
    let none = Modifiers::empty();
    let open = KeySituation {
        completion: true,
        closable: true,
        ..KeySituation::default()
    };
    let key = |named| Key::Named(named);
    assert_eq!(
        route_key(&key(Named::ArrowDown), none, open),
        Some(RoutedKey::Tab(TabKey::CompletionDown))
    );
    assert_eq!(
        route_key(&key(Named::ArrowUp), none, open),
        Some(RoutedKey::Tab(TabKey::CompletionUp))
    );
    assert_eq!(
        route_key(&key(Named::Enter), none, open),
        Some(RoutedKey::Tab(TabKey::CompletionAccept))
    );
    assert_eq!(
        route_key(&key(Named::Escape), none, open),
        Some(RoutedKey::Tab(TabKey::Escape))
    );
    let closed = KeySituation::default();
    assert_eq!(
        route_key(&key(Named::ArrowDown), none, closed),
        None,
        "the editor's"
    );
    assert_eq!(
        route_key(&key(Named::Enter), none, closed),
        None,
        "the editor's"
    );
}

#[test]
fn a_block_that_does_not_read_shows_a_red_dot_a_peek_and_the_status() {
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", BROKEN));
    let doc = &app.document_state.notebooks[&id];
    let tab = &app.ui_state.notebook_tabs[&id];
    let last = tab.compile.last.as_ref().expect("a compile");
    assert!(
        last.status.compiled,
        "the page compiles: {:?}",
        last.status.problems
    );
    let note = last.timing.notes.first().expect("the block's error");
    assert!(note.is_error());
    assert_eq!(note.line, 8, "the WaveJSON's line in the file");
    let line = doc.body_line(8).expect("a body line");
    assert!(
        marks(doc, tab).contains(&(line, Mark::Error)),
        "the red dot"
    );
    let shown = texts(&app, id);
    assert!(
        shown
            .iter()
            .any(|t| t.starts_with("JSON error, line 8, column")),
        "the peek: {shown:#?}"
    );
    assert!(
        shown
            .iter()
            .any(|t| t.contains("1 timing block does not parse · line 8")),
        "the footer: {shown:#?}"
    );
}

#[test]
fn a_block_with_no_label_is_an_amber_warning_with_the_catalog_text() {
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_notebook(dir.path(), &notebook("", GOOD));
    let doc = &app.document_state.notebooks[&id];
    let tab = &app.ui_state.notebook_tabs[&id];
    let last = tab.compile.last.as_ref().expect("a compile");
    assert!(
        last.status.compiled,
        "nothing fails: {:?}",
        last.status.problems
    );
    let note = last.timing.notes.first().expect("the block's problem");
    assert!(note.is_unlabelled() && !note.is_error());
    let line = doc.body_line(6).expect("the #wavedrom line");
    assert!(marks(doc, tab).contains(&(line, Mark::Warning)), "amber");
    let shown = texts(&app, id);
    assert!(
        shown
            .iter()
            .any(|t| t == "Not drawn: give the block a label."),
        "the peek: {shown:#?}"
    );
    assert!(
        shown
            .iter()
            .any(|t| t.contains("1 timing block not drawn: no label · line 6")),
        "the footer: {shown:#?}"
    );
}

/// Right-click the timing figure `label` on the first page.
fn right_click_figure(app: &mut Signex, id: ProjectId, label: &str) {
    let tab = &app.ui_state.notebook_tabs[&id];
    let notebook = tab.compile.last_good.as_ref().expect("a page");
    let notebook = notebook.notebook.as_ref().expect("compiled");
    let (_, rect) = notebook
        .timings_on(0)
        .into_iter()
        .find(|(found, _)| found == label)
        .expect("the figure on page 1");
    let at = PagePoint {
        page: 0,
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    };
    send(
        app,
        NotebookMsg::PageHovered {
            project_id: id,
            at: Some(at),
        },
    );
    send(app, NotebookMsg::PageMenuRequested { project_id: id });
}

#[test]
fn a_timing_figure_right_click_copies_saves_and_shows_its_source() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    right_click_figure(&mut app, id, "rd");
    let menu = app.ui_state.notebook_tabs[&id].timing.figure_menu.clone();
    assert_eq!(menu.map(|menu| menu.label), Some("rd".to_string()));
    let shown = texts(&app, id);
    for row in ["Copy as SVG", "Save SVG…", "Show in source"] {
        assert!(shown.iter().any(|t| t == row), "{row} in {shown:#?}");
    }
    let copied = clipboard_after(
        &mut app,
        NotebookMsg::Timing(TimingMsg::CopySvgPicked { project_id: id }),
    )
    .expect("the SVG on the clipboard");
    assert!(copied.contains("<svg"), "{copied}");
    assert!(app.ui_state.notebook_tabs[&id].timing.figure_menu.is_none());

    let out = dir.path().join("rd.svg");
    timing(
        &mut app,
        TimingMsg::SvgPathPicked {
            project_id: id,
            label: "rd".to_string(),
            path: Some(out.clone()),
        },
    );
    let saved = std::fs::read_to_string(&out).expect("Save SVG wrote it");
    assert_eq!(saved, copied, "the same drawing");

    right_click_figure(&mut app, id, "rd");
    timing(&mut app, TimingMsg::ShowInSourcePicked { project_id: id });
    let doc = &app.document_state.notebooks[&id];
    let tab = &app.ui_state.notebook_tabs[&id];
    let (line, _) = tab.text.as_ref().expect("text").cursor();
    assert_eq!(doc.file_line(line), 6, "the #wavedrom line");
}

#[test]
fn notebook_timing_svg_answers_with_the_svg_or_writes_it_to_path() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    let value = answer(&mut app, "notebook_timing_svg", &["label=rd"]);
    let svg = value["svg"].as_str().expect("the SVG text").to_string();
    assert!(svg.contains("<svg"), "{value}");
    assert_eq!(value["label"], "rd");

    let out = dir.path().join("rd.svg");
    let path = format!("path={}", out.display());
    let written = answer(
        &mut app,
        "notebook_timing_svg",
        &["label=rd", path.as_str()],
    );
    assert_eq!(written["path"], out.display().to_string());
    assert!(
        written.get("svg").is_none(),
        "written, not answered: {written}"
    );
    assert_eq!(std::fs::read_to_string(&out).expect("written"), svg);

    let refused = run(&mut app, "notebook_timing_svg", &["label=nope"]);
    assert!(
        matches!(&refused, CommandOutcome::Disabled { reason } if reason.render_en_us().contains("nope")),
        "{refused:?}"
    );
    std::fs::write(&out, "old").expect("a file there");
    let again = answer(
        &mut app,
        "notebook_timing_svg",
        &["label=rd", path.as_str()],
    );
    assert_eq!(again["path"], out.display().to_string());
    assert_eq!(
        std::fs::read_to_string(&out).expect("written"),
        svg,
        "the file there is replaced"
    );
    let not_svg = format!("path={}", dir.path().join("rd.txt").display());
    let refused = run(
        &mut app,
        "notebook_timing_svg",
        &["label=rd", not_svg.as_str()],
    );
    assert!(
        matches!(&refused, CommandOutcome::Disabled { reason } if reason.render_en_us().contains(".svg")),
        "only an .svg: {refused:?}"
    );
}

/// Q-N7: the export draws with the tab's timing drawings and lists a block
/// whose saved source does not read.
#[test]
fn the_export_takes_the_tabs_drawings_and_lists_a_broken_block() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    let cache = app.notebook_timing_cache(id).expect("the tab's drawings");
    assert!(cache.renders() >= 1, "the compile drew the block");
    std::fs::write(notebook_file(dir.path()), notebook("label: \"rd\"", BROKEN))
        .expect("a broken source saved");
    let out = dir.path().join("nb.pdf");
    let path = format!("path={}", out.display());
    let value = answer(&mut app, "export_notebook_pdf", &[path.as_str()]);
    let broken = &value["broken_timing_blocks"];
    assert_eq!(broken[0]["label"], "rd", "{value}");
    assert_eq!(broken[0]["line"], 8, "{value}");
    assert!(out.exists());
}

/// ADR-0006 N12 (2026-12-12): `signex-cli run a/a.snxprj` opening a project
/// `b` inside `a`. A timing SVG `path` the caller names may land in the
/// run's folder `a` outside `b`, the set `signex-cli` checks, and nowhere
/// else.
#[test]
fn a_headless_named_timing_svg_path_reaches_the_run_folder_and_nothing_else() {
    let run_folder = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir_in(run_folder.path()).unwrap();
    let (mut app, _id) = app_with_notebook(dir.path(), &notebook("label: \"rd\"", GOOD));
    // The rule the headless boot builds for a run in `run_folder`.
    let rule = signex_commands::admission::ConfineRule::project_only([])
        .with_run_folder(run_folder.path().to_path_buf());
    app.document_state.admission = crate::app::core::ports::admission::Admission::new(
        signex_commands::admission::unrestricted().0,
        rule,
    )
    .0;
    app.configure_headless(Default::default());

    let kept = run_folder.path().join("rd.svg");
    let path = format!("path={}", kept.display());
    let written = answer(
        &mut app,
        "notebook_timing_svg",
        &["label=rd", path.as_str()],
    );
    assert_eq!(written["path"], kept.display().to_string());
    assert!(
        kept.is_file(),
        "written in the run folder outside the project"
    );

    let elsewhere = tempfile::tempdir().unwrap();
    let barred = elsewhere.path().join("rd.svg");
    let path = format!("path={}", barred.display());
    let refused = run(
        &mut app,
        "notebook_timing_svg",
        &["label=rd", path.as_str()],
    );
    assert!(
        matches!(&refused, CommandOutcome::Disabled { .. }),
        "refused: {refused:?}"
    );
    assert!(!barred.exists(), "nothing written outside");
}
