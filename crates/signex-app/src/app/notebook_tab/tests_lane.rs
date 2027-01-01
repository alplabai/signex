//! Mockup rows 196 and 199: the notebook tab's margin lane. A timeline
//! opens beside the preview with its target as a tab, is read with the
//! compile, closes, and exports as CSV; Re-measure… inserts a Measurement
//! block.

use super::tests::{app_with_notebook, body, send};
use super::{NotebookMsg, ViewMode};
use signex_notebook::Reference;

/// A notebook with two ripple readings of `+3V3`.
const MEASURED: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Bring-up\n\
    #measurement(id: \"MEAS-001\", target: net(\"+3V3\"), quantity: \"ripple\", \
    value: 27.0, unit: \"mV\", limit: (max: 30), timestamp: \"2026-10-09\")\n\
    #measurement(id: \"MEAS-002\", target: net(\"+3V3\"), quantity: \"ripple\", \
    value: 18.0, unit: \"mV\", limit: (max: 30), timestamp: \"2026-11-24\")\n";

fn rail() -> Reference {
    Reference::Net("+3V3".to_string())
}

/// #3080: the tab's own preview reads an attachment only inside the
/// project, as the PDF does: one linked out (a cell or a received project
/// can plant the link) is shown missing, its outside file never read.
#[cfg(unix)]
#[test]
fn the_preview_does_not_read_an_attachment_linked_out_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.csv"), "t,v\n0,1\n").unwrap();
    let scope = dir.path().join("notebook/attachments/scope");
    std::fs::create_dir_all(&scope).unwrap();
    std::fs::write(scope.join("in.csv"), "t,v\n0,1\n").unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret.csv"), scope.join("out.csv")).unwrap();
    let text = "+++\nformat = \"snxnbk/1\"\n+++\n\
        #import \"@signex/notebook:0.1.0\": *\n\
        = Bring-up\n\
        #attachment(\"scope/in.csv\", caption: \"Inside\")\n\
        #attachment(\"scope/out.csv\", caption: \"Outside\")\n";
    let (app, id) = app_with_notebook(dir.path(), text);
    let lane = (app.ui_state.notebook_tabs[&id].compile.lane()).expect("a compile ran");
    let present: Vec<(&str, bool)> = (lane.attachments.iter())
        .map(|state| (state.attachment.file.as_str(), state.present))
        .collect();
    assert_eq!(present, [("scope/in.csv", true), ("scope/out.csv", false)]);
}

#[test]
fn a_timeline_opens_beside_the_preview_with_its_readings() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), MEASURED);
    send(
        &mut app,
        NotebookMsg::ViewPicked {
            project_id: id,
            view: ViewMode::Source,
        },
    );
    send(
        &mut app,
        NotebookMsg::TimelineOpened {
            project_id: id,
            reference: rail(),
        },
    );
    let tab = &app.ui_state.notebook_tabs[&id];
    assert_eq!(tab.view, ViewMode::Split, "the lane needs the preview");
    let open = tab.timeline.as_ref().expect("a timeline is open");
    assert_eq!(open.targets, [rail()]);
    assert_eq!(open.shown, rail());
    let lane = tab.compile.lane().expect("a compile ran");
    let timeline = lane.timeline.as_ref().expect("the compile read it");
    assert_eq!(timeline.reference, rail());
    assert_eq!(timeline.entries.len(), 2, "{timeline:?}");
    assert_eq!(lane.summary.readings, 2);

    send(&mut app, NotebookMsg::TimelineClosed { project_id: id });
    assert!(app.ui_state.notebook_tabs[&id].timeline.is_none());
}

#[test]
fn the_timeline_exports_as_csv_to_the_picked_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), MEASURED);
    send(
        &mut app,
        NotebookMsg::TimelineOpened {
            project_id: id,
            reference: rail(),
        },
    );
    let path = dir.path().join("ripple.csv");
    send(
        &mut app,
        NotebookMsg::TimelineExportChosen {
            project_id: id,
            path: Some(crate::io_ports::SavePick::for_test(path.clone())),
        },
    );
    let csv = std::fs::read_to_string(&path).expect("the CSV was written");
    assert!(csv.contains("MEAS-001"), "{csv}");
    assert!(csv.contains("MEAS-002"), "{csv}");

    let cancelled = dir.path().join("none.csv");
    send(
        &mut app,
        NotebookMsg::TimelineExportChosen {
            project_id: id,
            path: None,
        },
    );
    assert!(!cancelled.exists());
}

/// A timeline CSV that could not be written is a warning in Messages, not
/// an info line (#3748).
#[test]
fn a_failed_timeline_export_is_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), MEASURED);
    open_rail(&mut app, id);
    // A file where the CSV's folder should be: the write fails.
    let blocker = dir.path().join("blocker-3748-timeline");
    std::fs::write(&blocker, "a file").unwrap();
    // The write's answer is mapped by `send`'s driver, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    send(
        &mut app,
        NotebookMsg::TimelineExportChosen {
            project_id: id,
            path: Some(crate::io_ports::SavePick::for_test(
                blocker.join("ripple.csv"),
            )),
        },
    );
    let said: Vec<_> = caught
        .lines()
        .into_iter()
        .filter(|entry| entry.message.contains("blocker-3748-timeline"))
        .map(|entry| entry.level)
        .collect();
    assert_eq!(
        said,
        [crate::diagnostics::DiagnosticLevel::Warning],
        "the failure is said once, as a warning"
    );
}

/// [`MEASURED`] with an older DC reading of `+3V3`: two quantities.
fn two_quantities() -> String {
    format!(
        "{MEASURED}#measurement(id: \"MEAS-003\", target: net(\"+3V3\"), quantity: \"DC\", \
         value: 3.31, unit: \"V\", timestamp: \"2026-09-01\")\n"
    )
}

fn open_rail(app: &mut crate::app::Signex, id: crate::app::state::ProjectId) {
    send(
        app,
        NotebookMsg::TimelineOpened {
            project_id: id,
            reference: rail(),
        },
    );
}

/// #3390: the lane shows one quantity, the newest reading's, offers the
/// others, and a pick shows that one; Export CSV writes the one shown.
#[test]
fn the_timeline_shows_one_quantity_and_a_pick_shows_another() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &two_quantities());
    open_rail(&mut app, id);
    let lane = app.ui_state.notebook_tabs[&id]
        .compile
        .lane()
        .expect("a compile");
    let timeline = lane.timeline.as_ref().expect("the compile read it");
    assert_eq!(timeline.quantity, "ripple", "the newest reading's");
    assert_eq!(timeline.entries.len(), 2, "{timeline:?}");
    assert_eq!(lane.timeline_quantities, ["ripple", "DC"]);

    send(
        &mut app,
        NotebookMsg::TimelineQuantityPicked {
            project_id: id,
            quantity: "DC".to_string(),
        },
    );
    let lane = app.ui_state.notebook_tabs[&id]
        .compile
        .lane()
        .expect("a compile");
    let timeline = lane.timeline.as_ref().expect("the compile read it");
    assert_eq!(timeline.quantity, "DC");
    assert_eq!(timeline.entries.len(), 1);
    assert_eq!(timeline.unit, "V");

    let path = dir.path().join("dc.csv");
    send(
        &mut app,
        NotebookMsg::TimelineExportChosen {
            project_id: id,
            path: Some(crate::io_ports::SavePick::for_test(path.clone())),
        },
    );
    let csv = std::fs::read_to_string(&path).expect("the CSV was written");
    assert!(csv.contains("MEAS-003"), "{csv}");
    assert!(!csv.contains("MEAS-001"), "the shown quantity only: {csv}");
}

/// #3390, Q10: an Export CSV pressed after a quantity pick and before the
/// compile reading it lands writes nothing (the lane still holds the old
/// quantity's readings) and says so in Messages.
#[test]
fn an_export_before_the_picked_quantity_is_read_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &two_quantities());
    open_rail(&mut app, id);
    // The pick's compile is started and never lands.
    let _in_flight = app.update(crate::app::Message::from(
        NotebookMsg::TimelineQuantityPicked {
            project_id: id,
            quantity: "DC".to_string(),
        },
    ));
    let lane = app.ui_state.notebook_tabs[&id]
        .compile
        .lane()
        .expect("a compile");
    let timeline = lane.timeline.as_ref().expect("the first compile read it");
    assert_eq!(timeline.quantity, "ripple", "the compile has not landed");
    assert_export_refused(&mut app, id, &dir.path().join("early.csv"));
}

/// Export CSV to `path` writes nothing and says in Messages that the
/// timeline is still being read.
fn assert_export_refused(
    app: &mut crate::app::Signex,
    id: crate::app::state::ProjectId,
    path: &std::path::Path,
) {
    // Fluent isolates the arguments, so the needle is the fixed text.
    let needle = "is still being read; export again when it shows";
    let before = crate::diagnostics::logged_count(needle);
    let said = crate::diagnostics::said_on_this_thread();
    send(
        app,
        NotebookMsg::TimelineExportChosen {
            project_id: id,
            path: Some(crate::io_ports::SavePick::for_test(path.to_path_buf())),
        },
    );
    assert!(!path.exists(), "a timeline not shown was written");
    assert_eq!(crate::diagnostics::said_on_this_thread(), said + 1);
    assert!(crate::diagnostics::logged_count(needle) > before);
}

/// #3390, Q10: another target's tab pressed, Export CSV before the compile
/// reading it lands writes nothing: the lane still holds the first
/// target's readings.
#[test]
fn an_export_before_the_picked_target_is_read_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let text = format!(
        "{MEASURED}#measurement(id: \"MEAS-004\", target: net(\"+5V\"), quantity: \"ripple\", \
         value: 40.0, unit: \"mV\", timestamp: \"2026-11-01\")\n"
    );
    let (mut app, id) = app_with_notebook(dir.path(), &text);
    let five = Reference::Net("+5V".to_string());
    send(
        &mut app,
        NotebookMsg::TimelineOpened {
            project_id: id,
            reference: five.clone(),
        },
    );
    open_rail(&mut app, id);
    // The +5V tab is pressed; its compile is started and never lands.
    let _in_flight = app.update(crate::app::Message::from(NotebookMsg::TimelineOpened {
        project_id: id,
        reference: five,
    }));
    let lane = app.ui_state.notebook_tabs[&id]
        .compile
        .lane()
        .expect("a compile");
    let timeline = lane.timeline.as_ref().expect("the last compile read it");
    assert_eq!(timeline.reference, rail(), "the compile has not landed");
    assert_export_refused(&mut app, id, &dir.path().join("five.csv"));
}

/// #3390, Q8: opened from the lane's card, the timeline shows the quantity
/// of the measurement the card names.
#[test]
fn a_timeline_opened_from_the_card_shows_its_measurement_quantity() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &two_quantities());
    let mention = signex_notebook::BlockMention {
        kind: signex_notebook::AnnotationKind::Measurement,
        id: signex_notebook::BlockId::parse("MEAS-003"),
        title: String::new(),
        status: None,
        date: None,
        file: String::new(),
        line: 1,
        failing: false,
        verdict: None,
        superseded: false,
        owner: None,
        result: None,
    };
    let card = signex_notebook::ReferenceCard {
        reference: rail(),
        facts: signex_notebook::CardFacts::Net {
            pin_count: 0,
            parts: Vec::new(),
            sheets: Vec::new(),
        },
        blocks: vec![mention.clone()],
        last_measurement: Some(mention),
        uses: 1,
        actions: Vec::new(),
    };
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        tab.card = Some((card, 0));
    }
    open_rail(&mut app, id);
    let lane = app.ui_state.notebook_tabs[&id]
        .compile
        .lane()
        .expect("a compile");
    let timeline = lane.timeline.as_ref().expect("the compile read it");
    assert_eq!(timeline.quantity, "DC", "the card's measurement's");
}

#[test]
fn remeasure_inserts_a_measurement_block_at_the_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), MEASURED);
    let before = body(&app, id).matches("#measurement(").count();
    send(&mut app, NotebookMsg::RemeasurePressed { project_id: id });
    let after = body(&app, id).matches("#measurement(").count();
    assert_eq!(after, before + 1);
}

/// A notebook file with a stale attachment, and a chapter with another.
const ATTACHED: &str = "+++\nformat = \"snxnbk/1\"\n+++\n= Bring-up\n\
    #attachment(\"scope/a.csv\", taken-with: (\"L1\": \"3.3 µH\"))\n\
    #include \"chapters/b.snxnbk\"\n";
const CHAPTER: &str = "= Bench\n#attachment(\"scope/b.csv\", taken-with: (\"L1\": \"3.3 µH\"))\n";

fn attached_doc(main: &str) -> signex_notebook::NotebookDocument {
    let mut doc = signex_notebook::NotebookDocument::reading("design.snxnbk".into());
    doc.open_text(main).expect("opens");
    assert!(doc.sources.insert("chapters/b.snxnbk", CHAPTER));
    doc
}

fn l1_now() -> signex_notebook::attachment::DesignValues {
    [("L1", "4.7 µH")].into_iter().collect()
}

/// Mark still valid is found again where the attachment is now, after an
/// edit moved it since the card was drawn.
#[test]
fn mark_still_valid_finds_an_attachment_that_moved() {
    let moved = ATTACHED.replace("= Bring-up\n", "= Bring-up\nA new line.\n\n");
    let doc = attached_doc(&moved);
    let marked =
        super::lane::marked_valid(&doc, "scope/a.csv", "design.snxnbk", &l1_now()).expect("marked");
    assert!(
        marked.contains("#attachment(\"scope/a.csv\", taken-with: (\"L1\": \"4.7 µH\"))"),
        "{marked}"
    );
    assert!(marked.contains("A new line."), "the rest is kept: {marked}");
}

/// The tab holds the notebook file only: an attachment in a chapter, or
/// one no longer there, is refused.
#[test]
fn mark_still_valid_refuses_a_chapter_or_a_gone_attachment() {
    use signex_i18n::RenderTranslatable as _;
    let doc = attached_doc(ATTACHED);
    let chapter = super::lane::marked_valid(&doc, "scope/b.csv", "chapters/b.snxnbk", &l1_now())
        .expect_err("in a chapter");
    assert!(chapter.render_en_us().contains("chapters/b.snxnbk"));
    let moved_there = super::lane::marked_valid(&doc, "scope/b.csv", "design.snxnbk", &l1_now())
        .expect_err("now in a chapter");
    assert!(moved_there.render_en_us().contains("chapters/b.snxnbk"));
    let gone = super::lane::marked_valid(&doc, "scope/c.csv", "design.snxnbk", &l1_now())
        .expect_err("gone");
    assert!(gone.render_en_us().contains("scope/c.csv"));
}
