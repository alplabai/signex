//! #3891: an extension view reads an open document through the read-only
//! access point (`ViewContext::documents`): the data the agent channel's
//! `read_document` answers with, and its revision, with no Command Log row,
//! with agent connections on or off, and with nothing on the point that can
//! change a document.

use iced::{Element, Widget as _};
use serde_json::{Value, json};
use signex_types::document_id::DocumentId;
use signex_widgets::text;

use super::{SHEET_B, app_at_work, call, revision, snapshot};
use crate::app::Signex;
use crate::app::command::queries::tests::{path, uid};
use crate::extension::{
    DocumentContent, DocumentKind, DocumentReader, DocumentSnapshot, Extension, ExtensionHost,
    ExtensionMsg, ExtensionPoints, ExtensionView, ViewContext,
};

const SURFACE: &str = "ext.reader.viewer";
const FOCUSED_SURFACE: &str = "ext.reader.focused";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;
/// What the surface shows when it reads nothing.
const NOTHING: &str = "nothing read";

/// The id stored in the fixture's sheet `b`.
fn sheet_b() -> DocumentId {
    DocumentId::from_uuid(uid(SHEET_B)).expect("a sheet id")
}

fn log_rows(app: &Signex) -> usize {
    app.ui_state.command_log.log.rows().count()
}

fn read(app: &Signex) -> DocumentSnapshot<'_> {
    DocumentReader::of(app)
        .read(sheet_b())
        .expect("the open sheet reads")
}

/// The agent channel's whole-document read of `b`, from its one page.
fn agent_read(app: &mut Signex) -> Value {
    let document = path("b.snxsch").display().to_string();
    let reply = call(app, "read_document", json!({ "document": document }));
    assert_eq!(reply["status"], "answered", "{reply}");
    let answer = reply["data"].clone();
    assert_eq!(
        answer["next_offset"],
        Value::Null,
        "one page holds the sheet"
    );
    answer
}

#[test]
fn a_read_through_the_point_is_the_agent_channels_read_and_logs_nothing() {
    let mut app = app_at_work();
    let answer = agent_read(&mut app);
    let rows = log_rows(&app);

    let seen = read(&app);

    assert!(matches!(seen.content, DocumentContent::Sheet(_)));
    assert_eq!(seen.id, sheet_b());
    assert_eq!(seen.kind, DocumentKind::Schematic);
    assert!(seen.revision.is_some());
    assert_eq!(seen.revision, answer["revision"].as_u64());
    // Through text, as the channel's reply travels, so both sides parse
    // their numbers the same way.
    let line = seen.content.to_json().expect("serialises").to_string();
    let Value::Object(data) = serde_json::from_str(&line).expect("parses") else {
        panic!("a sheet is a JSON object");
    };
    let header = answer["header"].as_object().expect("a header");
    let elements = answer["elements"].as_object().expect("elements");
    for (key, value) in &data {
        let agent = elements.get(key).or_else(|| header.get(key));
        assert_eq!(agent, Some(value), "`{key}` differs from the agent's read");
    }
    assert_eq!(header.len() + elements.len(), data.len());
    assert_eq!(log_rows(&app), rows, "the read wrote a Command Log row");
}

#[test]
fn the_point_reads_with_agent_connections_off() {
    let mut app = app_at_work();
    let on = read(&app).content.to_json().expect("serialises");

    app.ui_state.agent_connections_enabled = false;
    app.agent.endpoint = None;

    let off = read(&app);
    assert_eq!(off.content.to_json().expect("serialises"), on);
    assert_eq!(off.revision, Some(revision(&app, "b.snxsch")));
}

#[test]
fn the_revision_moves_with_an_edit_so_a_view_knows_to_read_again() {
    let mut app = app_at_work();
    let file = path("b.snxsch");
    let before = read(&app);
    let (revision_before, junctions_before) = match before.content {
        DocumentContent::Sheet(sheet) => (before.revision, sheet.junctions.len()),
        _ => panic!("a sheet"),
    };
    let reply = call(
        &mut app,
        "apply_edits",
        json!({
            "document": file.display().to_string(),
            "expect_revision": revision_before,
            "edits": [{"id": "place_junction", "args": {"at": [20, 20]}}],
        }),
    );
    assert_eq!(reply["status"], "answered", "{reply}");

    let after = read(&app);
    assert_ne!(after.revision, revision_before);
    assert_eq!(
        DocumentReader::of(&app).revision(sheet_b()),
        Some(revision(&app, "b.snxsch"))
    );
    let DocumentContent::Sheet(sheet) = after.content else {
        panic!("a sheet");
    };
    assert_eq!(sheet.junctions.len(), junctions_before + 1);
}

#[test]
fn an_id_no_open_document_has_reads_nothing() {
    let app = app_at_work();
    assert!(DocumentReader::of(&app).read(DocumentId::new()).is_none());
    assert!(DocumentReader::default().read(sheet_b()).is_none());
}

fn is_copy<T: Copy>() {}

/// Nothing on the point changes a document: the reader, a snapshot and its
/// data are `Copy` (a `Copy` type holds no `&mut` and owns nothing), no
/// method on them takes `&mut`, and a read leaves the model as it was.
#[test]
fn the_point_exposes_no_mutating_method() {
    is_copy::<DocumentReader<'static>>();
    is_copy::<DocumentSnapshot<'static>>();
    is_copy::<DocumentContent<'static>>();
    for source in [
        include_str!("../../../extension/documents.rs"),
        include_str!("../../document_ids/content.rs"),
    ] {
        assert!(!source.contains("&mut"), "a mutating method:\n{source}");
    }

    let app = app_at_work();
    let model = snapshot(&app);
    let revision_before = revision(&app, "b.snxsch");
    let dirty_before = app.document_state.has_dirty_documents();
    read(&app).content.to_json().expect("serialises");
    assert_eq!(snapshot(&app), model);
    assert_eq!(revision(&app, "b.snxsch"), revision_before);
    assert_eq!(app.document_state.has_dirty_documents(), dirty_before);
}

/// A full-window surface that shows how many wires the sheet `b` has, read
/// through its view context.
struct WireCount;

impl ExtensionView for WireCount {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let shown = match cx.documents.read(sheet_b()).map(|read| read.content) {
            Some(DocumentContent::Sheet(sheet)) => format!("{} wires", sheet.wires.len()),
            _ => NOTHING.to_string(),
        };
        text(signex_i18n::UserText::new(shown)).boxed()
    }
}

/// A full-window surface that reads the document the active context names,
/// as `docs/EXTENSION_API.md` shows a view taking an id.
struct FocusedRead;

impl ExtensionView for FocusedRead {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let read = cx
            .context
            .document
            .as_ref()
            .and_then(|focused| focused.id)
            .and_then(|id| cx.documents.read(id));
        let shown = read.map_or_else(|| NOTHING.to_string(), |read| focused_text(read.id));
        text(signex_i18n::UserText::new(shown)).boxed()
    }
}

fn focused_text(id: DocumentId) -> String {
    format!("read {id:?}")
}

struct Reader;

impl Extension for Reader {
    fn name(&self) -> &str {
        "reader"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .full_window
            .add(SURFACE, TITLE, WireCount)
            .expect("the surface registers");
        points
            .full_window
            .add(FOCUSED_SURFACE, TITLE, FocusedRead)
            .expect("the surface registers");
    }
}

fn drawn_texts(view: Element<'_, crate::app::Message>) -> Vec<String> {
    crate::layout_probe::lay_out_texts(view, iced::Size::new(800.0, 600.0))
        .into_iter()
        .map(|laid| laid.text)
        .collect()
}

#[test]
fn a_full_window_surface_reads_the_open_document_while_it_is_drawn() {
    let host = ExtensionHost::install(vec![Box::new(Reader)]).expect("installs");
    let mut app = app_at_work().with_extensions(host);
    let kind = app
        .extensions()
        .full_window_surface(SURFACE)
        .expect("registered");
    let _ = app.update(kind.enter_message());
    let wires = app.document_state.engines[&path("b.snxsch")]
        .document()
        .wires
        .len();
    let rows = log_rows(&app);

    let view = app.view_full_window_surface().expect("the surface is up");
    let texts = drawn_texts(view);

    assert!(texts.contains(&format!("{wires} wires")), "{texts:?}");
    assert_eq!(log_rows(&app), rows, "drawing wrote a Command Log row");
}

/// A full-window view gets the active context too, so it can take the id
/// of the document in front from it and read that document.
#[test]
fn a_full_window_surface_reads_the_document_its_context_names() {
    let host = ExtensionHost::install(vec![Box::new(Reader)]).expect("installs");
    let mut app = app_at_work().with_extensions(host);
    let kind = app
        .extensions()
        .full_window_surface(FOCUSED_SURFACE)
        .expect("registered");
    let _ = app.update(kind.enter_message());
    let focused = app
        .extensions()
        .context()
        .document
        .as_ref()
        .and_then(|focused| focused.id)
        .expect("the fixture has a document in front");

    let view = app.view_full_window_surface().expect("the surface is up");
    let texts = drawn_texts(view);

    assert!(texts.contains(&focused_text(focused)), "{texts:?}");
}
