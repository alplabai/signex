//! Caner (2026-12-02), #3401 Q1 and Q6: a missing font's notice is one per
//! family across the project and counts its texts and sheets; Replace with
//! another font... changes every sheet of the project as one undo step, or,
//! when a sheet is held, none.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use signex_engine::font_uses::texts_asking_for;
use signex_types::format::SnxSchematic;
use signex_types::project::{FontEmbedding, ProjectFontFamily, ProjectFontFile};
use signex_types::schematic::SchematicSheet;

use crate::app::document_lease::tests::{hold, holder_host};
use crate::app::handlers::menu::export::tests::current_placement::placed_twice_on_disk;
use crate::app::project_tab::{font_collection, spare_font};
use crate::app::{EditMsg, Message, MissingFontMsg, ProjectMsg, Signex};
use crate::diagnostics::{DiagnosticEntry, MessageLink};
use crate::dock::DockMessage;
use crate::panels::{MissingFontAction, PanelMsg};
use crate::test_scope::OwnLines;

fn read_sheet(path: &Path) -> SchematicSheet {
    let text = std::fs::read_to_string(path).expect("read sheet");
    SnxSchematic::parse(&text).expect("parse sheet").sheet
}

fn write_sheet(path: &Path, sheet: SchematicSheet) {
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(path, text).expect("write sheet");
}

/// A project whose open `top` and closed `child` both default to `family`,
/// so every text on them is drawn in the stand-in; the font scan has landed.
fn ghost_project(dir: &tempfile::TempDir, family: &str) -> (Signex, PathBuf, PathBuf) {
    crate::fonts::catalog::install(crate::fonts::catalog::FontCatalog::from_families([
        "Fira Mono",
    ]));
    let (mut app, top, child) = placed_twice_on_disk(dir);
    let mut child_sheet = read_sheet(&child);
    child_sheet.font_family = Some(family.to_string());
    write_sheet(&child, child_sheet);
    let set = signex_engine::Command::SetDocumentFontFamily {
        font_family: Some(family.to_string()),
    };
    assert!(app.apply_engine_command(set, true, true));
    assert!(!app.document_state.engines.contains_key(&child), "closed");
    (app, top, child)
}

fn family_of(app: &Signex, sheet: &Path) -> Option<String> {
    app.document_state.engines[sheet]
        .document()
        .font_family
        .clone()
}

/// Press the notice's Replace with another font... for `family` on `top`
/// and run its reads.
fn replace(app: &mut Signex, top: &Path, family: &str, with: &str) {
    let acted = PanelMsg::MissingFontActed {
        document: top.to_path_buf(),
        family: family.to_string(),
        action: MissingFontAction::Replace {
            with: with.to_string(),
        },
    };
    crate::task_driver::TaskDriver::new()
        .send(app, Message::Dock(DockMessage::Panel(acted)))
        .expect("the replace settled");
}

/// The notices about `family`, their text without isolation marks.
fn notices(caught: &OwnLines, family: &str) -> Vec<(DiagnosticEntry, String)> {
    caught
        .lines()
        .into_iter()
        .filter(|entry| {
            matches!(&entry.link, Some(MessageLink::MissingFont { family: f, .. }) if f == family)
        })
        .map(|entry| {
            let text = entry.message.replace(['\u{2068}', '\u{2069}'], "");
            (entry, text)
        })
        .collect()
}

#[test]
fn replace_across_two_sheets_is_one_undo_step_and_undo_restores_both() {
    const GHOST: &str = "Ghost Sans 3401 replace";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = ghost_project(&dir, GHOST);
    let on_disk = std::fs::read(&child).expect("child");

    replace(&mut app, &top, GHOST, "Roboto");

    assert_eq!(family_of(&app, &top).as_deref(), Some("Roboto"));
    assert_eq!(
        family_of(&app, &child).as_deref(),
        Some("Roboto"),
        "the closed sheet is changed in a tabless engine"
    );
    assert!(app.document_state.is_document_dirty(&child));
    assert_eq!(
        std::fs::read(&child).expect("child"),
        on_disk,
        "no disk write"
    );

    let _ = app.update(Message::Edit(EditMsg::Undo));

    assert_eq!(
        family_of(&app, &top).as_deref(),
        Some(GHOST),
        "one undo takes the whole replace back, and only it"
    );
    assert!(
        !app.document_state.engines.contains_key(&child),
        "the closed sheet is back to its file"
    );
    assert_eq!(std::fs::read(&child).expect("child"), on_disk);
}

#[test]
fn a_held_sheet_refuses_the_whole_replace_and_nothing_is_written() {
    const GHOST: &str = "Ghost Sans 3401 held";
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, top, child) = ghost_project(&dir, GHOST);
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    let on_disk = std::fs::read(&child).expect("child");
    let steps = app.document_state.engines[&top].undo_position();
    hold(&book, &child);
    let caught = OwnLines::begin();

    replace(&mut app, &top, GHOST, "Roboto");

    assert_eq!(
        family_of(&app, &top).as_deref(),
        Some(GHOST),
        "top unchanged"
    );
    assert_eq!(app.document_state.engines[&top].undo_position(), steps);
    assert!(
        !app.document_state.engines.contains_key(&child),
        "the held sheet is not loaded"
    );
    assert_eq!(std::fs::read(&child).expect("child"), on_disk);
    let refused = caught.lines().into_iter().any(|entry| {
        let text = entry.message.replace(['\u{2068}', '\u{2069}'], "");
        text.starts_with(&format!(
            "{GHOST} was not replaced with Roboto on any sheet"
        ))
    });
    assert!(refused, "the refusal is said in Messages");
}

#[test]
fn the_notice_counts_texts_and_sheets_across_the_project_once_per_family() {
    const GHOST: &str = "Ghost Sans 3401 count";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = ghost_project(&dir, GHOST);
    let on_top = texts_asking_for(app.document_state.engines[&top].document(), GHOST).len();
    let on_child = texts_asking_for(&read_sheet(&child), GHOST).len();
    assert!(on_top > 0 && on_child > 0, "{on_top} {on_child}");

    // The notice is logged by `update` and direct calls, on this thread.
    let caught = OwnLines::begin();
    app.report_missing_fonts(&top);
    assert!(
        notices(&caught, GHOST).is_empty(),
        "a project notice waits for its count"
    );
    let mut driver = crate::task_driver::TaskDriver::new();
    let count = app.start_missing_font_counts();
    driver.settle(&mut app, count).expect("the count settled");

    let said = notices(&caught, GHOST);
    let [(entry, text)] = said.as_slice() else {
        panic!("one notice for the family: {said:?}");
    };
    assert_eq!(
        entry.link,
        Some(MessageLink::MissingFont {
            document: top.clone(),
            family: GHOST.to_string(),
        })
    );
    let counted = format!(
        "{} texts on 2 sheets are drawn with Iosevka",
        on_top + on_child
    );
    assert!(
        text.starts_with(&format!("Font “{GHOST}” is missing")),
        "{text}"
    );
    assert!(text.contains(&counted), "{text}");

    // Another sheet of the project opened, or the same one checked again,
    // does not repeat it.
    app.report_missing_fonts(&top);
    assert!(app.open_or_focus_sheet_path(child.clone()));
    let count = app.start_missing_font_counts();
    driver.settle(&mut app, count).expect("nothing to count");
    let said = notices(&caught, GHOST);
    assert_eq!(said.len(), 1, "once per family in the project");
}

/// Whether Messages holds a refusal of replacing `family` with Roboto that
/// says `why`.
fn refused_because(caught: &OwnLines, family: &str, why: &str) -> bool {
    caught.lines().into_iter().any(|entry| {
        let text = entry.message.replace(['\u{2068}', '\u{2069}'], "");
        text.starts_with(&format!(
            "{family} was not replaced with Roboto on any sheet"
        )) && text.contains(why)
    })
}

fn is_replace_read(message: &Message) -> bool {
    matches!(
        message,
        Message::Project(ProjectMsg::MissingFont(MissingFontMsg::ReplaceRead { .. }))
    )
}

/// A closed sheet written on disk after each read is read again, a bounded
/// number of times, then the Replace is refused: a stale read is never
/// applied.
#[test]
fn a_closed_sheet_written_on_disk_after_every_read_refuses_the_replace() {
    const GHOST: &str = "Ghost Sans 3401 disk";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = ghost_project(&dir, GHOST);
    let acted = PanelMsg::MissingFontActed {
        document: top.clone(),
        family: GHOST.to_string(),
        action: MissingFontAction::Replace {
            with: "Roboto".to_string(),
        },
    };
    let mut driver = crate::task_driver::TaskDriver::new();
    let caught = OwnLines::begin();
    let first = app.update(Message::Dock(DockMessage::Panel(acted)));
    let mut queue: std::collections::VecDeque<Message> =
        driver.outputs(first).expect("the first read").into();
    let mut writes = 0_usize;
    while let Some(message) = queue.pop_front() {
        if is_replace_read(&message) {
            // Someone writes the closed sheet just after it was read.
            let mut sheet = read_sheet(&child);
            sheet.labels[0].text.push('x');
            write_sheet(&child, sheet);
            writes += 1;
        }
        let task = app.update(message);
        queue.extend(driver.outputs(task).expect("the step settles"));
        assert!(writes <= 10, "the Replace keeps reading");
    }

    assert_eq!(writes, usize::from(super::replace::MAX_READS));
    assert_eq!(
        family_of(&app, &top).as_deref(),
        Some(GHOST),
        "top unchanged"
    );
    assert!(
        !app.document_state.engines.contains_key(&child),
        "the stale copy is not loaded"
    );
    assert_eq!(
        read_sheet(&child).labels[0].text.matches('x').count(),
        writes
    );
    assert!(refused_because(
        &caught,
        GHOST,
        "changed while they were read"
    ));
}

/// A sheet of the project that cannot be read may hold texts in the family:
/// the whole Replace is refused.
#[test]
fn an_unreadable_sheet_refuses_the_whole_replace() {
    const GHOST: &str = "Ghost Sans 3401 unreadable";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = ghost_project(&dir, GHOST);
    std::fs::write(&child, "not a sheet").expect("break the child");
    let steps = app.document_state.engines[&top].undo_position();
    let caught = OwnLines::begin();

    replace(&mut app, &top, GHOST, "Roboto");

    assert_eq!(family_of(&app, &top).as_deref(), Some(GHOST));
    assert_eq!(app.document_state.engines[&top].undo_position(), steps);
    assert!(!app.document_state.engines.contains_key(&child));
    assert_eq!(std::fs::read(&child).expect("child"), b"not a sheet");
    assert!(refused_because(&caught, GHOST, "could not be read"));
}

/// A sheet open in a second tab with unsaved edits is replaced through its
/// live document, so the edits stay; nothing is written to disk.
#[test]
fn an_open_sheet_with_unsaved_edits_is_replaced_in_its_live_document() {
    const GHOST: &str = "Ghost Sans 3401 live";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = ghost_project(&dir, GHOST);
    assert!(app.open_or_focus_sheet_path(child.clone()));
    let label = app.document_state.engines[&child].document().labels[0].uuid;
    let edit = signex_engine::Command::UpdateText {
        target: signex_engine::TextTarget::Label(label),
        value: "EDITED_3401".to_string(),
    };
    assert!(app.apply_engine_command(edit, true, true));
    assert!(app.open_or_focus_sheet_path(top.clone()));
    let on_disk = std::fs::read(&child).expect("child");

    replace(&mut app, &top, GHOST, "Roboto");

    let live = app.document_state.engines[&child].document();
    assert_eq!(live.font_family.as_deref(), Some("Roboto"));
    assert_eq!(live.labels[0].text, "EDITED_3401", "the unsaved edit stays");
    assert_eq!(family_of(&app, &top).as_deref(), Some("Roboto"));
    assert_eq!(
        std::fs::read(&child).expect("child"),
        on_disk,
        "no disk write"
    );
}

/// Inside a project, forgetting a sheet's reports forgets nothing: the
/// project's notice stands. A project opened again has a new id (ids are
/// never reused), so it is a new scope and reports again.
#[test]
fn a_projects_notices_stand_until_it_is_opened_again() {
    const GHOST: &str = "Ghost Sans 3401 reopen";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = ghost_project(&dir, GHOST);

    app.report_missing_fonts(&top);
    app.forget_missing_font_reports(&top);
    app.report_missing_fonts(&top);
    let pending = app.document_view.missing_fonts.take_pending();
    assert_eq!(pending.len(), 1, "reported once: {pending:?}");

    let scope = app.font_scope(&top);
    let id = app
        .document_state
        .document_project(&top)
        .expect("a project")
        .id;
    assert_eq!(scope, id.to_string());
    let reopened = crate::app::state::ProjectId::test_id(u32::MAX).to_string();
    assert_ne!(reopened, scope);
    let catalog = crate::fonts::catalog::installed().expect("the catalog");
    let sheet = app.document_state.engines[&top].document();
    let again = (app.document_view.missing_fonts).claim(&reopened, sheet, catalog);
    assert_eq!(again.len(), 1, "a project opened again reports again");
}

/// A count whose worker died says the notice with the raising sheet's own
/// count.
#[test]
fn a_failed_count_says_the_raising_sheets_own_count() {
    const GHOST: &str = "Ghost Sans 3401 failed count";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = ghost_project(&dir, GHOST);
    let on_top = texts_asking_for(app.document_state.engines[&top].document(), GHOST).len();

    // Both calls are direct, so the notice is logged on this thread.
    let caught = OwnLines::begin();
    app.report_missing_fonts(&top);
    let mut pending = app.document_view.missing_fonts.take_pending();
    let request = pending.pop().expect("the queued count");
    app.missing_font_counted(&request, Err("the worker died".to_string()));

    let said = notices(&caught, GHOST);
    let [(_, text)] = said.as_slice() else {
        panic!("one notice: {said:?}");
    };
    let own = format!("{on_top} texts on 1 sheet are drawn with Iosevka");
    assert!(text.contains(&own), "{text}");
}

/// Caner (2026-12-02), #3401 Q11: a sheet of the Replace that a second open
/// project also holds refuses the whole Replace before any write, as the
/// rail rename does; the line names the sheet and the other project. The
/// second project lists and roots only the child sheet, so the notice's
/// sheet `top` has one owner and the other project is the second one.
#[test]
fn a_sheet_shared_with_another_open_project_refuses_the_whole_replace() {
    const GHOST: &str = "Ghost Sans 3401 shared";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = ghost_project(&dir, GHOST);
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = dir.path().join("Other3401.snxprj");
    second.data.name = "Other 3401".to_string();
    let mut page = second.data.sheets[0].clone();
    page.filename = "child.snxsch".to_string();
    second.data.sheets = vec![page];
    second.data.schematic_root = Some("child.snxsch".to_string());
    let first = app.document_state.projects[0].id;
    app.document_state.projects.push(second);
    assert_eq!(
        app.document_state.document_project(&top).map(|p| p.id),
        Some(first),
        "top has one owner"
    );
    let steps = app.document_state.engines[&top].undo_position();
    let on_disk = std::fs::read(&child).expect("child");
    let caught = OwnLines::begin();

    replace(&mut app, &top, GHOST, "Roboto");

    assert_eq!(
        family_of(&app, &top).as_deref(),
        Some(GHOST),
        "top unchanged"
    );
    assert_eq!(app.document_state.engines[&top].undo_position(), steps);
    assert!(
        !app.document_state.engines.contains_key(&child),
        "not loaded"
    );
    assert_eq!(std::fs::read(&child).expect("child"), on_disk);
    let line = caught
        .lines()
        .into_iter()
        .map(|entry| entry.message.replace(['\u{2068}', '\u{2069}'], ""))
        .find(|text| text.starts_with(&format!("{GHOST} was not replaced with Roboto")))
        .expect("the refusal");
    let expected = format!(
        "{} is also part of the open project Other 3401",
        child.display()
    );
    assert!(line.contains(&expected), "{line}");
}

/// #3453: a collection of Foo and Bar listed for Foo registers Foo only, so
/// a text naming Bar resolves to the fallback and the notice names Bar,
/// while Foo resolves as a project font. The collection is a real file in
/// the project, read by the project's font load (`project_tab::fonts`), so
/// the face cutting in `collection.rs` decides what is registered.
#[test]
fn an_unlisted_family_of_a_partly_listed_collection_is_missing_and_noticed() {
    const FOO: &str = "Robotk";
    const BAR: &str = "Robotl";
    // The notice is logged on this thread, once per family, and may come
    // as soon as the project opens, so collect from before it opens.
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = ghost_project(&dir, BAR);
    let project_dir = app.document_state.projects[0].dir().to_path_buf();
    let both = font_collection(&[spare_font('k'), spare_font('l')]);
    let path = format!("assets/fonts/{:x}.ttc", Sha256::digest(&both));
    std::fs::create_dir_all(project_dir.join("assets/fonts")).expect("fonts folder");
    std::fs::write(project_dir.join(&path), &both).expect("the collection");
    let foo = ProjectFontFamily {
        family: FOO.into(),
        files: vec![ProjectFontFile {
            path,
            style: String::new(),
            embedding: FontEmbedding::Installable,
            unknown: Default::default(),
        }],
        license: None,
        unknown: Default::default(),
    };
    let listing = serde_json::to_value(vec![foo]).expect("the font list");
    let project = &mut app.document_state.projects[0];
    project.data.restore_project_fonts_raw(Some(listing));
    let project_id = project.id;
    let load = app.load_project_fonts_task(project_id);
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, load)
        .expect("the font load settled");
    assert_eq!(
        crate::fonts::project_fonts::of_project(&project_dir),
        [FOO],
        "only the listed face is registered"
    );

    assert!(crate::fonts::resolve::resolve_installed(Some(FOO), None).is_some());
    assert!(
        crate::fonts::resolve::resolve_installed(Some(BAR), None).is_none(),
        "the unlisted sibling draws with the fallback"
    );

    app.report_missing_fonts(&top);
    let count = app.start_missing_font_counts();
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, count)
        .expect("the count settled");

    let said = notices(&caught, BAR);
    let [(_, text)] = said.as_slice() else {
        panic!("one notice naming the unlisted family: {said:?}");
    };
    assert!(
        text.starts_with(&format!("Font “{BAR}” is missing")) && text.contains("Iosevka"),
        "{text}"
    );
    let listed = notices(&caught, FOO);
    assert!(listed.is_empty(), "the listed family is not missing");
    crate::fonts::project_fonts::forget(&project_dir);
}

/// Give the body of `sheet`'s first part a text in `family` (#4401): the
/// changed body is embedded under its own ref and the part draws with it.
fn add_body_text(sheet: &mut SchematicSheet, family: &str) {
    use signex_types::schematic::{Graphic, HAlign, LibGraphic, Point, VAlign};
    let part = &sheet.symbols[0];
    let mut body = sheet.body_of(part).expect("the part's body").clone();
    body.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Text {
            text: "VREF".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            font_size: 1.27,
            bold: false,
            italic: false,
            font_family: Some(family.to_string()),
            justify_h: HAlign::Left,
            justify_v: VAlign::Bottom,
        },
        authored_fill: None,
    });
    let body_ref = sheet.embed_body(body).expect("a new version of the body");
    sheet.symbols[0].body_ref = body_ref;
}

/// Give the part on the open sheet `top` a body text in `family`.
fn add_body_text_on_open(app: &mut Signex, top: &Path, family: &str) {
    let engine = app.document_state.engines.get_mut(top).expect("top open");
    let mut sheet = engine.document().clone();
    add_body_text(&mut sheet, family);
    engine.set_document(sheet);
}

/// The Messages lines naming `family`, without isolation marks.
fn lines_naming(caught: &OwnLines, family: &str) -> Vec<String> {
    caught
        .lines()
        .into_iter()
        .map(|entry| entry.message.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|text| text.contains(family))
        .collect()
}

/// #4403 review: when a symbol body text is the only text in the missing
/// family, Replace changes nothing and says that the body text keeps it,
/// never that no text uses it.
#[test]
fn a_replace_leaving_only_a_body_text_says_the_body_text_keeps_the_font() {
    const DEFAULT: &str = "Ghost Sans 4403 sheet default";
    const BODY: &str = "Ghost Sans 4403 body";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = ghost_project(&dir, DEFAULT);
    add_body_text_on_open(&mut app, &top, BODY);
    let caught = OwnLines::begin();

    replace(&mut app, &top, BODY, "Roboto");

    let still = texts_asking_for(app.document_state.engines[&top].document(), BODY).len();
    assert_eq!(still, 1, "Replace leaves the body text");
    let lines = lines_naming(&caught, BODY);
    assert!(
        !lines.iter().any(|line| line.starts_with("No text")),
        "{lines:?}"
    );
    let kept = format!("1 symbol body text still uses {BODY}");
    assert!(
        lines.iter().any(|line| line.starts_with(&kept)),
        "{lines:?}"
    );
}

/// #4403 review: a Replace that changes labels and leaves a body text says
/// both.
#[test]
fn a_replace_beside_a_body_text_says_the_body_text_keeps_the_font() {
    const GHOST: &str = "Ghost Sans 4403 mixed";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = ghost_project(&dir, GHOST);
    add_body_text_on_open(&mut app, &top, GHOST);
    let caught = OwnLines::begin();

    replace(&mut app, &top, GHOST, "Roboto");

    assert_eq!(family_of(&app, &top).as_deref(), Some("Roboto"));
    let still = texts_asking_for(app.document_state.engines[&top].document(), GHOST).len();
    assert_eq!(still, 1, "Replace leaves the body text");
    let lines = lines_naming(&caught, GHOST);
    let replaced = format!("Texts in {GHOST} now use Roboto on 2 sheets");
    assert!(
        lines.iter().any(|line| line.starts_with(&replaced)),
        "{lines:?}"
    );
    let kept = format!("1 symbol body text still uses {GHOST}");
    assert!(
        lines.iter().any(|line| line.starts_with(&kept)),
        "{lines:?}"
    );
}

/// #4403 review: a closed sheet whose only text in the family is a body
/// text is counted, not dropped, and is not loaded.
#[test]
fn a_closed_sheet_holding_only_a_body_text_is_counted_by_the_replace() {
    const DEFAULT: &str = "Ghost Sans 4403 closed default";
    const BODY: &str = "Ghost Sans 4403 closed body";
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = ghost_project(&dir, DEFAULT);
    let mut child_sheet = read_sheet(&child);
    add_body_text(&mut child_sheet, BODY);
    write_sheet(&child, child_sheet);
    let on_disk = std::fs::read(&child).expect("child");
    let caught = OwnLines::begin();

    replace(&mut app, &top, BODY, "Roboto");

    assert!(
        !app.document_state.engines.contains_key(&child),
        "a sheet with nothing to replace is not loaded"
    );
    assert_eq!(std::fs::read(&child).expect("child"), on_disk);
    assert_eq!(texts_asking_for(&read_sheet(&child), BODY).len(), 1);
    let lines = lines_naming(&caught, BODY);
    assert!(
        !lines.iter().any(|line| line.starts_with("No text")),
        "{lines:?}"
    );
    let kept = format!("1 symbol body text still uses {BODY}");
    assert!(
        lines.iter().any(|line| line.starts_with(&kept)),
        "{lines:?}"
    );
}
