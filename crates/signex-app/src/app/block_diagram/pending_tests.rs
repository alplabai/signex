//! #3227: the connections a pending Re-sync would add or remove are drawn on
//! the canvas in the banner's amber (an add dashed, a remove faded and
//! slashed), hovered for the change list's line and clicked for the banner's
//! list. Pure view state: the file is untouched until Re-sync, an export
//! draws the saved diagram, and Re-sync takes every mark away. Read from the
//! pixels the headless renderer draws, in Graphite Light and Dark.

use std::path::{Path, PathBuf};

use iced::{Color, Point, Size};
use signex_types::block_diagram::{Connection, DiagramChange, Endpoint, Interface};
use signex_types::theme::{ThemeId, theme_tokens};
use uuid::Uuid;

use super::canvas::Fit;
use super::canvas_pending::{PendingKind, PendingMarks};
use super::{BlockDiagramMsg, TabEvent};
use crate::app::block_diagram_sync::tests::{app_on, write_hierarchy};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::layout_probe::{Capture, draw_pixels, lay_out_texts, messages_on_click_at};
use crate::styles::{PillTone, pill_colors};
use crate::task_driver::TaskDriver;

const CANVAS: Size = Size::new(1000.0, 700.0);
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    TaskDriver::new().settle(app, task).expect("settles");
}

fn send(app: &mut Signex, path: &Path, event: TabEvent) {
    let task = app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event,
    }));
    settle(app, task);
}

/// Alpha and Beta generated to `ProjectA.snxblk` and opened in its tab.
fn opened(dir: &Path) -> (Signex, PathBuf, [Uuid; 2]) {
    write_hierarchy(dir, &[("Alpha", "a.snxsch"), ("Beta", "b.snxsch")]);
    let mut app = app_on(dir);
    let project = format!("document={}", dir.join("ProjectA.snxprj").display());
    let command = AppCommandId::new("generate_block_diagram").expect("catalog id");
    let args = CommandArgs::parse_operands(&command, &[&project]).expect("operands parse");
    let (outcome, task) = app.run_headless_command_in_test(&command, args);
    settle(&mut app, task);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    let file = dir.join("ProjectA.snxblk");
    let task = app.open_block_diagram_file(file.clone());
    settle(&mut app, task);
    let diagram = &app.document_state.block_diagrams.editors[&file].diagram;
    let id_of = |name: &str| {
        diagram
            .blocks
            .iter()
            .find(|b| b.name == name)
            .expect(name)
            .id
    };
    let ends = [id_of("Alpha"), id_of("Beta")];
    (app, file, ends)
}

/// The check found a net joining Alpha and Beta that the diagram lacks.
fn pend_add(app: &mut Signex, file: &Path, [from, to]: [Uuid; 2]) {
    let change = DiagramChange::ConnectionAdded {
        connection: Uuid::now_v7(),
        derived_from: "EN".into(),
        from,
        to,
    };
    app.diagram_view_mut(file).sync.changes = vec![change];
}

/// The diagram holds a connection the check found the hierarchy no longer
/// makes.
fn pend_remove(app: &mut Signex, file: &Path, [from, to]: [Uuid; 2]) -> Uuid {
    let id = Uuid::now_v7();
    let end = |block| Endpoint { block, port: None };
    let editor = app.document_state.block_diagrams.editors.get_mut(file);
    editor.expect("open").diagram.connections.push(Connection {
        id,
        from: end(from),
        to: end(to),
        interface: Interface::Signal,
        label: "EN".into(),
        derived_from: Some("EN".into()),
    });
    let change = DiagramChange::ConnectionRemoved {
        connection: id,
        derived_from: "EN".into(),
    };
    app.diagram_view_mut(file).sync.changes = vec![change];
    id
}

fn marks(app: &Signex, file: &Path) -> PendingMarks {
    let editor = app.open_diagram(file).expect("open");
    PendingMarks::of(&editor.doc.diagram, &editor.tab.sync.changes, &|_| true)
}

fn amber(app: &Signex) -> Color {
    pill_colors(&app.document_view.panel_ctx.tokens, PillTone::Warn).1
}

fn is_amber(pixel: &[u8], ink: Color) -> bool {
    let want = [ink.r, ink.g, ink.b].map(|c| (c * 255.0).round() as i32);
    (0..3).all(|i| (i32::from(pixel[i]) - want[i]).abs() <= 24)
}

fn amber_count(pixels: &[u8], ink: Color) -> usize {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| is_amber(*p, ink))
        .count()
}

/// Whether an amber pixel lies within a pixel of `at`.
fn amber_at(pixels: &[u8], at: Point, ink: Color) -> bool {
    let width = CANVAS.width as i64;
    let (x, y) = (at.x.round() as i64, at.y.round() as i64);
    (-1..=1).any(|dy| {
        (-1..=1).any(|dx| {
            let i = (((y + dy) * width + x + dx) * 4) as usize;
            pixels.get(i..i + 4).is_some_and(|p| is_amber(p, ink))
        })
    })
}

fn canvas(app: &Signex, file: &Path) -> Vec<u8> {
    draw_pixels(app.block_diagram_canvas_in_test(file, true), CANVAS)
}

/// The screen points of `file`'s diagram, as its canvas places them.
fn fit(app: &Signex, file: &Path) -> Fit {
    let editor = app.open_diagram(file).expect("open");
    Fit::of(&editor.doc.diagram, editor.tab.camera, CANVAS)
}

/// Where the longest run of the first mark's route starts and ends, px.
fn longest_run(app: &Signex, file: &Path) -> (Point, Point) {
    let fit = fit(app, file);
    let marks = marks(app, file);
    let points: Vec<Point> = (marks.0[0].routed.points.iter())
        .map(|p| fit.to_screen(*p))
        .collect();
    let length = |w: &[Point]| (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
    let run = (points.windows(2)).max_by(|a, b| length(a).total_cmp(&length(b)));
    let run = run.expect("a route has a run");
    (run[0], run[1])
}

#[test]
fn an_added_connection_is_drawn_dashed_in_amber_until_re_sync() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file, ends) = opened(dir.path());
    for id in THEMES {
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let ink = amber(&app);
        let plain = canvas(&app, &file);
        assert_eq!(amber_count(&plain, ink), 0, "{id:?}: in step, no amber");

        pend_add(&mut app, &file, ends);
        let shown = marks(&app, &file);
        assert_eq!(shown.0.len(), 1, "{id:?}: one mark");
        assert_eq!(shown.0[0].kind, PendingKind::Add);
        let pending = canvas(&app, &file);
        assert_ne!(pending, plain, "{id:?}: the connection is drawn");

        // Along its longest run the line is broken: amber and gaps.
        let (from, to) = longest_run(&app, &file);
        let steps = (to.x - from.x).hypot(to.y - from.y).floor() as i32;
        let (mut inked, mut gaps) = (0, 0);
        for step in (steps / 8)..(steps - steps / 8) {
            let t = step as f32 / steps as f32;
            let at = Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            if amber_at(&pending, at, ink) {
                inked += 1;
            } else {
                gaps += 1;
            }
        }
        assert!(inked >= 8 && gaps >= 2, "{id:?}: dashed: {inked} / {gaps}");

        // Re-sync clears it: nothing to add once the check lands again.
        app.diagram_view_mut(&file).sync.changes.clear();
        assert_eq!(canvas(&app, &file), plain, "{id:?}: no amber after");
    }
}

#[test]
fn a_removed_connection_is_drawn_faded_and_slashed_until_re_sync() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file, ends) = opened(dir.path());
    for id in THEMES {
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let ink = amber(&app);
        let link = pend_remove(&mut app, &file, ends);
        let shown = marks(&app, &file);
        assert_eq!(shown.0.len(), 1, "{id:?}: one mark");
        assert_eq!(
            (shown.0[0].kind, shown.0[0].connection),
            (PendingKind::Remove, link)
        );
        assert!(shown.removes(link));

        let pixels = canvas(&app, &file);
        let slash = fit(&app, &file).to_screen(shown.0[0].routed.label);
        assert!(amber_at(&pixels, slash, ink), "{id:?}: the slash is drawn");
        // The line itself is faded: its middle pixel is not the full ink.
        let (from, to) = longest_run(&app, &file);
        let near = Point::new(
            from.x + (to.x - from.x) * 0.2,
            from.y + (to.y - from.y) * 0.2,
        );
        assert!(!amber_at(&pixels, near, ink), "{id:?}: faded, not solid");

        // Re-sync takes the connection out and every mark with it.
        send(&mut app, &file, TabEvent::ResyncPressed);
        let editor = app.open_diagram(&file).expect("open");
        assert!(editor.doc.diagram.connection(link).is_none());
        assert!(editor.tab.sync.changes.is_empty(), "{id:?}: back in step");
        assert_eq!(amber_count(&canvas(&app, &file), ink), 0, "{id:?}");
    }
}

#[test]
fn a_pending_change_writes_nothing_and_an_export_draws_the_saved_diagram() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file, ends) = opened(dir.path());
    crate::app::handlers::menu::export::tests::bind_projects(&mut app);
    let bytes = std::fs::read(&file).expect("bytes");
    let export = |app: &mut Signex, name: &str| {
        let operands = [
            format!("document={}", file.display()),
            format!("path={}", dir.path().join(name).display()),
            "kind=svg".to_string(),
        ];
        let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
        let command = AppCommandId::new("export_block_diagram").expect("catalog id");
        let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
        let (outcome, task) = app.run_operands(&command, &args);
        let outcome = match outcome {
            CommandOutcome::Deferred { ticket } => app.settle_deferred(ticket, task).0,
            other => other,
        };
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        std::fs::read_to_string(dir.path().join(name)).expect("written")
    };
    let in_step = export(&mut app, "in-step.svg");

    pend_add(&mut app, &file, ends);
    let _ = canvas(&app, &file);
    let history = app.document_state.block_diagrams.editors[&file].undo.len();
    let pending = export(&mut app, "pending.svg");
    assert_eq!(pending, in_step, "the export is of the saved diagram");
    let ink = amber(&app);
    let hex = |c: f32| format!("{:02x}", (c * 255.0).round() as u8);
    let amber_hex = format!("#{}{}{}", hex(ink.r), hex(ink.g), hex(ink.b));
    assert!(!pending.to_lowercase().contains(&amber_hex), "{amber_hex}");

    let editor = app.open_diagram(&file).expect("open");
    assert!(!editor.doc.is_dirty(), "nothing edited");
    assert_eq!(editor.doc.undo.len(), history);
    assert!(editor.doc.diagram.connections.is_empty(), "nothing added");
    assert_eq!(
        std::fs::read(&file).expect("bytes"),
        bytes,
        "nothing written"
    );
}

#[test]
fn hovering_a_mark_shows_its_line_and_clicking_it_names_its_change() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file, ends) = opened(dir.path());
    let bytes = std::fs::read(&file).expect("bytes");
    pend_add(&mut app, &file, ends);
    let (from, to) = longest_run(&app, &file);
    let over = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    let away = Point::new(2.0, 2.0);

    // Hover: the line of the list, with the two blocks, in a pill; it
    // goes with the pointer.
    {
        let mut probe = Capture::new(app.block_diagram_canvas_in_test(&file, true), CANVAS);
        let before = probe.pixels();
        probe.move_to(over);
        let hovered = probe.pixels();
        assert_ne!(hovered, before, "the line shows");
        probe.move_to(away);
        assert_eq!(probe.pixels(), before, "and leaves with the pointer");
    }

    // Click: the change is named, not an item picked.
    let canvas = app.block_diagram_canvas_in_test(&file, true);
    let events = messages_on_click_at(canvas, CANVAS, None, over);
    assert!(events.contains(&TabEvent::ChangeClicked(0)), "{events:?}");
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, TabEvent::ItemPicked { .. })),
        "{events:?}"
    );

    // The banner opens its list on that line.
    let tab = app.open_diagram_view(&file).expect("open");
    assert!(!tab.sync.expanded);
    let _ = app.update(Message::from(BlockDiagramMsg::Tab {
        path: file.clone(),
        event: TabEvent::ChangeClicked(0),
    }));
    let tab = app.open_diagram_view(&file).expect("open");
    assert!(tab.sync.expanded);
    assert_eq!(tab.sync.focused, Some(0));
    let shown: Vec<String> = lay_out_texts(
        app.view_block_diagram_tab(file.clone()),
        Size::new(1600.0, 900.0),
    )
    .into_iter()
    .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
    .collect();
    assert!(shown.iter().any(|t| t == "New connection EN"), "{shown:?}");
    assert_eq!(
        std::fs::read(&file).expect("bytes"),
        bytes,
        "nothing written"
    );
}

#[test]
fn a_change_with_no_block_to_draw_it_between_has_no_mark() {
    let dir = tempfile::tempdir().expect("dir");
    let (mut app, file, [from, _]) = opened(dir.path());
    pend_add(&mut app, &file, [from, Uuid::now_v7()]);
    assert!(
        marks(&app, &file).0.is_empty(),
        "the block comes with Re-sync"
    );
}
