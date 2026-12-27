//! #3626: the lane scope reads the nets of the project's closed sheets, as
//! ERC does. The read runs in a task, never in `update`; while it is
//! pending no binding flips; a save of a read sheet, or a change on disk
//! the poll sees, sends it back to be read; a branch switch neither
//! refuses nor reports them. Fixture: `tests_lanes_scope` (`top` holds the
//! diagram, lane CS bound to SPI_CS, a net only `child` names). Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Lanes and nets".

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};
use signex_erc::{ErcConfig, RuleKind};
use signex_i18n::RenderTranslatable as _;
use signex_net::LaneHow;
use signex_types::format::SnxSchematic;
use signex_types::schematic::SchematicSheet;

use super::TimingMsg;
use super::tests_lanes::run;
use super::tests_lanes_scope::{
    Scope, binding, diagram_id, how_and_net, scope_with, settle, write,
};
use crate::app::command::CommandOutcome;
use crate::app::handlers::document_files::save_async_tests::save_ended;
use crate::app::handlers::menu::export::tests::sheet_with_net;
use crate::app::{Message, Signex};

fn read_sheet(path: &Path) -> SchematicSheet {
    let text = std::fs::read_to_string(path).expect("read sheet");
    SnxSchematic::parse(&text).expect("parse sheet").sheet
}

/// ERC's `timing_lane_unmatched` messages on `top`, the project's names
/// read from every sheet on disk, as the ERC run reads them.
fn erc_unmatched(s: &Scope) -> Vec<String> {
    let (top, child) = (read_sheet(&s.top), read_sheet(&s.child));
    let names = Arc::new(signex_net::project_lane_nets([&top, &child]));
    let config = ErcConfig::default().with_project_net_names(names);
    let found = signex_erc::run_with_config(&top, &config);
    (found.into_iter())
        .filter(|v| v.rule == RuleKind::TimingLaneUnmatched)
        .map(|v| v.message)
        .collect()
}

/// A completed save of `path`, as the save task reports it.
fn saved(app: &Signex, path: &Path) -> Message {
    save_ended(
        app,
        crate::persist::DocumentSaveDone {
            path: path.to_path_buf(),
            revision: 0,
            save_as_from: None,
            bytes: Arc::new(std::fs::read(path).expect("read the saved file")),
            sequence: 0,
            result: Ok(crate::persist::SaveOutcome::Written),
            recovery_hold: None,
        },
    )
}

/// With the child closed and read, its nets are in scope: CS stays bound
/// to SPI_CS, checked, and SEL bound to GONE, a net no sheet names, is
/// unmatched in the query, Properties and the cross-probe, as in ERC.
#[test]
fn a_closed_sheets_nets_are_read_and_used_in_every_surface_as_in_erc() {
    let mut s = scope_with(vec![binding(1, "SEL", "GONE")]);
    s.close_child();

    let answer = s.query();
    assert_eq!(answer["closed_project_sheets"], 0, "child read: {answer}");
    let cs = s.lane("CS");
    assert_eq!(how_and_net(&cs), ("bound".into(), json!("SPI_CS")));
    assert!(cs["not_checked"].is_null(), "checked: {cs}");
    let sel = s.lane("SEL");
    assert_eq!(how_and_net(&sel), ("none".into(), Value::Null), "{sel}");
    assert!(sel["not_checked"].is_null(), "checked: {sel}");

    let row = s.row(0);
    assert_eq!(row.link.how, LaneHow::Bound);
    assert!(!row.link.unchecked, "Properties checked CS");
    let row = s.row(1);
    assert_eq!(row.link.how, LaneHow::None);
    assert_eq!(row.link.missing_net.as_deref(), Some("GONE"));

    let probe = s.probe(0);
    assert_eq!(probe.how, LaneHow::Bound);
    assert!(probe.is_on("SPI_CS"));
    assert_eq!(s.probe(1).how, LaneHow::None, "the cross-probe agrees");

    let erc = erc_unmatched(&s);
    let sel_line = |m: &String| m.starts_with("Lane SEL ") && m.contains("GONE");
    assert!(erc.iter().any(sel_line), "ERC names GONE: {erc:?}");
    let cs_line = |m: &String| m.starts_with("Lane CS ");
    assert!(!erc.iter().any(cs_line), "ERC finds SPI_CS: {erc:?}");
}

/// `bind_timing_lane` refuses a net no project sheet names while a sheet
/// is closed, once that sheet is read, and binds a net only it names.
#[test]
fn bind_timing_lane_refuses_a_net_no_sheet_names_with_a_sheet_closed() {
    let mut s = scope_with(Vec::new());
    s.close_child();
    let before = s.bindings();
    let refused = s.bind("lane=1", "net=NOPE");
    let CommandOutcome::Disabled { reason } = &refused else {
        panic!("not refused: {refused:?}");
    };
    let reason = reason.render_en_us();
    assert!(reason.contains("is not a net of this design"), "{reason}");
    assert_eq!(s.bindings(), before, "nothing was bound");

    let outcome = s.bind("lane=1", "net=SPI_CS");
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "accepted: {outcome:?}"
    );
    assert!(s.bindings().contains(&(1, "SEL".into(), "SPI_CS".into())));
}

/// The update after the close starts the read and returns it as a task:
/// nothing is read in `update`. Until the task lands no binding flips, the
/// query and Properties say "not checked", and `bind_timing_lane` binds a
/// net it cannot check, as before #3626. Once it lands, both are checked.
#[test]
fn nothing_flips_while_the_closed_sheet_read_is_pending() {
    let mut s = scope_with(vec![binding(1, "SEL", "GONE")]);
    let close = s.close_child_unread();
    let read = s.app.update(Message::noop());

    let answer = s.query();
    assert_eq!(answer["closed_project_sheets"], 1, "not read in update");
    let sel = s.lane("SEL");
    assert_eq!(how_and_net(&sel), ("bound".into(), json!("GONE")));
    let said = sel["not_checked"].as_str().unwrap_or_default();
    assert!(said.contains("Not checked"), "{sel}");
    let row = s.row(1);
    assert_eq!(row.link.how, LaneHow::Bound, "Properties keeps it bound");
    assert_eq!(row.link.missing_net, None);
    assert_eq!(s.probe(1).how, LaneHow::Bound, "the cross-probe too");

    let outcome = s.bind("lane=0", "net=NOPE");
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "bound unchecked while pending: {outcome:?}"
    );

    settle(&mut s.app, close);
    settle(&mut s.app, read);
    assert_eq!(s.query()["closed_project_sheets"], 0, "the task read it");
    let none: (String, Value) = ("none".into(), Value::Null);
    assert_eq!(how_and_net(&s.lane("SEL")), none, "GONE checked: missing");
    assert_eq!(how_and_net(&s.lane("CS")), none, "NOPE checked: missing");
    assert_eq!(s.row(1).link.missing_net.as_deref(), Some("GONE"));
}

/// A save of a read closed sheet drops its read: until the new read
/// lands the scope is not checked, then the saved nets count.
#[test]
fn a_save_sends_a_closed_sheet_back_to_be_read() {
    let mut s = scope_with(vec![binding(1, "SEL", "SPI_MISO")]);
    s.close_child();
    let sel = s.lane("SEL");
    assert_eq!(how_and_net(&sel), ("none".into(), Value::Null), "{sel}");

    let dir = s.child.parent().expect("dir").to_path_buf();
    let child = sheet_with_net("R2", "SPI_MISO", &[]);
    write(&dir, "child.snxsch", child);
    let read = s.app.update(saved(&s.app, &s.child));
    let answer = s.query();
    assert_eq!(answer["closed_project_sheets"], 1, "dropped: {answer}");
    let sel = s.lane("SEL");
    assert_eq!(how_and_net(&sel), ("bound".into(), json!("SPI_MISO")));
    assert!(sel["not_checked"].is_string(), "not checked yet: {sel}");

    settle(&mut s.app, read);
    assert_eq!(s.query()["closed_project_sheets"], 0);
    let sel = s.lane("SEL");
    assert_eq!(how_and_net(&sel), ("bound".into(), json!("SPI_MISO")));
    assert!(sel["not_checked"].is_null(), "checked: {sel}");
}

/// A closed sheet written on disk after its read is read again once the
/// disk poll sees its stamp change. The stat runs in the task the tick
/// returns, never in `update`.
#[test]
fn a_closed_sheet_changed_on_disk_is_read_again() {
    let mut s = scope_with(vec![binding(1, "SEL", "SPI_MISO")]);
    s.close_child();
    let sel = s.lane("SEL");
    assert_eq!(how_and_net(&sel), ("none".into(), Value::Null), "{sel}");

    let dir = s.child.parent().expect("dir").to_path_buf();
    let child = sheet_with_net("R2", "SPI_MISO", &[]);
    write(&dir, "child.snxsch", child);
    let poll = s.app.update(TimingMsg::ClosedNetsPollTicked.into());
    let sel = s.lane("SEL");
    assert_eq!(
        how_and_net(&sel),
        ("none".into(), Value::Null),
        "not statted in update: {sel}"
    );

    settle(&mut s.app, poll);
    assert_eq!(s.query()["closed_project_sheets"], 0);
    let sel = s.lane("SEL");
    assert_eq!(how_and_net(&sel), ("bound".into(), json!("SPI_MISO")));
    assert!(sel["not_checked"].is_null(), "checked: {sel}");
}

/// A read, a stat or a tick of the closed sheets that lands while a
/// branch switch's checkout runs is the app's own task, not the person's
/// action: it is held, not refused, and Messages says nothing. The poll
/// does not tick during the checkout, and what was read before it is
/// dropped, as the checkout rewrites files. Once it ends the closed sheet
/// is read again.
#[test]
fn closed_sheet_reads_during_a_branch_switch_are_held_and_say_nothing() {
    use crate::app::branch_checkout::{DuringCheckout, during_checkout};
    let mut s = scope_with(Vec::new());
    s.close_child();
    s.app.begin_checkout("other".to_string());
    assert_eq!(s.app.timing_closed_nets_subscription().units(), 0);
    let answer = s.query();
    assert_eq!(answer["closed_project_sheets"], 1, "dropped: {answer}");

    let landed = [
        Message::from(TimingMsg::ClosedNetsRead {
            reads: Arc::new(Vec::new()),
        }),
        Message::from(TimingMsg::ClosedNetsChanged {
            changed: Arc::new(Vec::new()),
        }),
        Message::from(TimingMsg::ClosedNetsPollTicked),
    ];
    let before = crate::diagnostics::said_on_this_thread();
    for message in landed {
        assert_eq!(during_checkout(&message), DuringCheckout::Hold);
        let task = s.app.update(message);
        settle(&mut s.app, task);
    }
    let said = crate::diagnostics::said_on_this_thread() - before;
    assert_eq!(said, 0, "no \"Not done: a branch switch was running\"");

    let held = s.app.end_checkout();
    settle(&mut s.app, held);
    s.read_scope();
    assert_eq!(s.query()["closed_project_sheets"], 0, "read again");
}

/// An update that changes none of the walk's inputs, as a pointer move
/// does, keeps the walk the last sync made; a save of the closed sheet,
/// which drops its read, makes it again.
#[test]
fn an_update_that_changes_no_input_keeps_the_walk() {
    let mut s = scope_with(Vec::new());
    s.close_child();
    let walk_of = |app: &Signex| {
        let docs = &app.document_state;
        docs.project_walk(&docs.projects[0])
    };
    let walk = walk_of(&s.app);
    s.read_scope();
    assert!(Arc::ptr_eq(&walk, &walk_of(&s.app)), "kept");

    let task = s.app.update(saved(&s.app, &s.child));
    assert!(!Arc::ptr_eq(&walk, &walk_of(&s.app)), "made again");
    settle(&mut s.app, task);
}

/// Whether no closed sheet is read or being read.
fn reads_nothing(s: &Scope) -> bool {
    let cache = &s.app.document_state.lane_nets.closed;
    cache.read.is_empty() && cache.reading.is_empty()
}

/// A diagram with no bound lane reads no closed sheet and does not poll,
/// even with a sheet of its project closed: only a bound net is checked
/// against the closed sheets (maintainer, #3626).
#[test]
fn a_diagram_with_no_bound_lane_reads_and_polls_nothing() {
    let mut s = scope_with(Vec::new());
    let document = format!("document={}", s.top.display());
    let id = format!("id={}", diagram_id());
    let unbound = run(&mut s.app, "bind_timing_lane", &[&document, &id, "lane=0"]);
    assert!(
        matches!(unbound, CommandOutcome::Answered(_)),
        "unbound: {unbound:?}"
    );
    assert!(s.bindings().is_empty(), "no lane is bound");

    s.close_child();
    assert!(reads_nothing(&s), "no closed sheet is read");
    assert_eq!(s.query()["closed_project_sheets"], 1, "unread");
    assert_eq!(s.app.timing_closed_nets_subscription().units(), 0);
}

/// With every sheet of the project open there is no closed sheet to read:
/// no read and no poll, a bound lane or not.
#[test]
fn a_project_with_every_sheet_open_reads_and_polls_nothing() {
    let mut s = scope_with(Vec::new());
    s.read_scope();
    assert!(reads_nothing(&s), "no closed sheet is read");
    assert_eq!(s.app.timing_closed_nets_subscription().units(), 0);
}
