//! Per-finding ERC waivers with a reason (#1285): the panel flow, reason
//! required, waived findings stay listed, lapse on an object edit, undo, and
//! a save + load round trip.

use signex_types::format::SnxSchematic;
use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};
use crate::panels::{ErcWaiverMsg, ErcWaiverStatus};

const RULE: &str = "user::net_check";

/// Top sheet `top` with net `NET_T` (part `R_T`), child with `NET_C`, and a
/// DSL rule that flags both nets.
fn app_with_two_failing_nets() -> (Signex, std::path::PathBuf, SchematicSheet) {
    let dir = std::env::temp_dir().join(format!("signex-erc-vwaiver-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).expect("tempdir");
    let text = SnxSchematic::new(sheet_with_net("R_C", "NET_C", &[]))
        .write_string()
        .expect("serialize");
    std::fs::write(dir.join("child.snxsch"), text).expect("write child");
    std::fs::write(
        dir.join("erc.dsl"),
        r#"rule net_check on net when net.name matches "^NET_" then error "bad net""#,
    )
    .expect("write dsl");
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let top_path = dir.join("top.snxsch");
    let top = sheet_with_net("R_T", "NET_T", &["child.snxsch"]);
    open_with(&mut app.document_state, &top_path, top.clone());
    app.document_state.active_path = Some(top_path);
    app.document_state.machine_rules.severity.clear();
    app.document_state.machine_rules.pin_matrix.clear();
    (app, dir, top)
}

fn flagged(app: &Signex) -> Vec<String> {
    let mut nets: Vec<String> = app
        .document_state
        .erc
        .violations_by_path
        .values()
        .flatten()
        .filter(|v| v.rule_id.to_string() == RULE)
        .filter_map(|v| v.net.as_ref().map(|n| n.name.clone()))
        .collect();
    nets.sort();
    nets.dedup();
    nets
}

fn send(app: &mut Signex, msg: ErcWaiverMsg) {
    let _ = app.handle_erc_waiver(&msg);
}

/// `reason` typed into the empty Reason field (the shared form's editor).
fn typed_reason(reason: String) -> ErcWaiverMsg {
    ErcWaiverMsg::ReasonActed(iced::widget::text_editor::Action::Edit(
        iced::widget::text_editor::Edit::Paste(std::sync::Arc::new(reason)),
    ))
}

/// Waive the `NET_T` finding through the panel flow with `reason`.
fn waive_net_t(app: &mut Signex, reason: &str) {
    let entry = app
        .build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| e.rule_id == RULE && e.net.as_ref().is_some_and(|n| n.name == "NET_T"))
        .expect("NET_T row");
    send(
        app,
        ErcWaiverMsg::Started {
            key: entry.waiver_key.expect("waivable"),
            message: entry.message,
            sheet: entry.sheet_path,
        },
    );
    send(app, typed_reason(reason.into()));
    app.handle_waiver_identity_resolved(Some("A. Designer".into()));
    send(app, ErcWaiverMsg::Confirmed);
    app.run_erc_blocking();
}

#[test]
fn a_waived_finding_is_hidden_from_results_but_listed_as_waived() {
    let (mut app, dir, _) = app_with_two_failing_nets();
    app.run_erc_blocking();
    assert_eq!(flagged(&app), ["NET_C", "NET_T"]);

    waive_net_t(&mut app, "pulled up off-board");
    assert_eq!(flagged(&app), ["NET_C"]);
    assert_eq!(app.document_state.erc.waived_findings.len(), 1);
    let entries = app.erc_violation_waiver_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].status, ErcWaiverStatus::Waiving(1));
    assert_eq!(entries[0].reason, "pulled up off-board");
    assert_eq!(entries[0].author, "A. Designer");
    assert!(app.ui_state.erc_waive_draft.is_none());

    send(
        &mut app,
        ErcWaiverMsg::Removed {
            rule_id: entries[0].rule_id.clone(),
            objects: entries[0].objects.clone(),
        },
    );
    app.run_erc_blocking();
    assert_eq!(flagged(&app), ["NET_C", "NET_T"]);
    std::fs::remove_dir_all(&dir).ok();
}

/// #3076: a held project file refuses Confirm: the form stays with the
/// reason typed and the lease line, and Messages says nothing was waived.
#[test]
fn confirm_on_a_held_project_file_keeps_the_form_and_its_reason() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host, release};
    // #4135: only this thread's lines, so another waiver test's line is not
    // read as this one's.
    let scope = crate::test_scope::TestScope::begin();
    let (app, dir, _) = app_with_two_failing_nets();
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    app.run_erc_blocking();
    hold(&book, &app.document_state.projects[0].path.clone());
    let since = crate::diagnostics::newest_entry_id();

    waive_net_t(&mut app, "pulled up off-board");

    let draft = app
        .ui_state
        .erc_waive_draft
        .as_ref()
        .expect("the form stays");
    let error = draft.error.clone().unwrap_or_default();
    assert!(error.contains(HELD_REASON), "{error}");
    assert_eq!(draft.reason.text().trim(), "pulled up off-board");
    assert_eq!(flagged(&app), ["NET_C", "NET_T"]);
    let waived = |scope: &crate::test_scope::TestScope| {
        (scope.lines_since(since).iter()).any(|e| e.message.starts_with("ERC: waived"))
    };
    assert!(!waived(&scope), "no line says it was waived");

    // The scope sees the line once the file is free and Confirm lands.
    release(&book);
    send(&mut app, ErcWaiverMsg::Confirmed);
    app.run_erc_blocking();
    assert!(waived(&scope), "the waiver line is seen");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_blank_reason_is_refused_and_keeps_the_editor_open() {
    let (mut app, dir, _) = app_with_two_failing_nets();
    app.run_erc_blocking();
    waive_net_t(&mut app, "   ");
    assert_eq!(flagged(&app), ["NET_C", "NET_T"]);
    let draft = app
        .ui_state
        .erc_waive_draft
        .as_ref()
        .expect("editor stays open");
    assert!(draft.error.is_some());
    assert!(app.erc_violation_waiver_entries().is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn editing_an_involved_part_lapses_the_waiver() {
    let (mut app, dir, top) = app_with_two_failing_nets();
    app.run_erc_blocking();
    waive_net_t(&mut app, "accepted");
    assert_eq!(flagged(&app), ["NET_C"]);

    // A value edit is outside what a net finding depends on.
    let top_path = dir.join("top.snxsch");
    let mut revalued = top.clone();
    revalued.symbols[0].value = "22k".into();
    open_with(&mut app.document_state, &top_path, revalued);
    app.run_erc_blocking();
    assert_eq!(flagged(&app), ["NET_C"], "a value edit keeps the waiver");

    // Renaming the part changes the net's pin set.
    let mut edited = top;
    edited.symbols[0].reference = "R_X".into();
    open_with(&mut app.document_state, &top_path, edited);
    app.run_erc_blocking();
    assert_eq!(flagged(&app), ["NET_C", "NET_T"], "the finding is back");
    assert_eq!(
        app.erc_violation_waiver_entries()[0].status,
        ErcWaiverStatus::Lapsed
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_waiver_persists_through_save_and_load_and_undoes() {
    let (mut app, dir, _) = app_with_two_failing_nets();
    app.run_erc_blocking();
    waive_net_t(&mut app, "accepted");
    let project = &app.document_state.projects[0];
    signex_types::project::write_project(&project.path, &project.data).expect("save");
    let loaded = signex_types::project::parse_project(&project.path).expect("load");
    assert_eq!(loaded.rules, project.data.rules);
    app.document_state.projects[0].data = loaded;
    app.run_erc_blocking();
    assert_eq!(flagged(&app), ["NET_C"]);

    assert!(app.undo_project_rules());
    assert!(app.erc_violation_waiver_entries().is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

/// Waive the first finding `pick` selects, through the panel flow.
fn waive_where(
    app: &mut Signex,
    pick: impl Fn(&crate::panels::ErcDiagnosticEntry) -> bool,
) -> crate::panels::ErcDiagnosticEntry {
    let entry = app
        .build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| pick(e))
        .expect("finding to waive");
    send(
        app,
        ErcWaiverMsg::Started {
            key: entry.waiver_key.clone().expect("waivable"),
            message: entry.message.clone(),
            sheet: entry.sheet_path.clone(),
        },
    );
    send(app, typed_reason("accepted".into()));
    app.handle_waiver_identity_resolved(Some("A. Designer".into()));
    send(app, ErcWaiverMsg::Confirmed);
    entry
}

/// The top sheet with a lone wire at y = 3.8100004 mm, finer than the file's
/// whole nm, so it reads back from its stored nm as 3.81.
fn top_with_drifting_wire(top: &SchematicSheet) -> (SchematicSheet, Uuid) {
    let mut sheet = top.clone();
    let id = Uuid::now_v7();
    sheet.wires.push(signex_types::schematic::Wire {
        uuid: id,
        start: signex_types::schematic::Point::new(25.4, 3.810_000_4),
        end: signex_types::schematic::Point::new(38.1, 3.810_000_4),
        ..Default::default()
    });
    (sheet, id)
}

fn dangling_on(app: &Signex, wire: Uuid) -> usize {
    app.document_state
        .erc
        .violations_by_path
        .values()
        .flatten()
        .filter(|v| v.builtin_kind() == Some(signex_erc::RuleKind::DanglingWire))
        .filter(|v| v.primary.is_some_and(|p| p.uuid == wire))
        .count()
}

#[test]
fn a_waiver_still_holds_after_the_sheet_is_saved_and_reloaded() {
    // A geometry finding, so the fingerprint hashes the drifting coordinate.
    let (mut app, dir, top) = app_with_two_failing_nets();
    let top_path = dir.join("top.snxsch");
    let (sheet, wire) = top_with_drifting_wire(&top);
    open_with(&mut app.document_state, &top_path, sheet.clone());
    app.run_erc_blocking();
    assert_eq!(dangling_on(&app, wire), 2);
    waive_where(&mut app, |e| {
        e.rule_kind == Some(signex_erc::RuleKind::DanglingWire)
            && e.select.is_some_and(|s| s.uuid == wire)
    });
    app.run_erc_blocking();
    // Each end of a wire is its own finding: waiving one leaves the other.
    assert_eq!(dangling_on(&app, wire), 1, "only the waived end is hidden");

    let text = SnxSchematic::new(sheet.clone())
        .write_string()
        .expect("save sheet");
    let reloaded = SnxSchematic::parse(&text).expect("load sheet").sheet;
    let y = |s: &SchematicSheet| {
        s.wires
            .iter()
            .find(|w| w.uuid == wire)
            .map(|w| w.start.y.to_bits())
    };
    assert_ne!(
        y(&reloaded),
        y(&sheet),
        "the coordinate must drift on reload"
    );
    open_with(&mut app.document_state, &top_path, reloaded);
    app.run_erc_blocking();
    assert_eq!(dangling_on(&app, wire), 1, "no edit, so the waiver holds");
    assert_eq!(
        app.erc_violation_waiver_entries()[0].status,
        ErcWaiverStatus::Waiving(1)
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_part_joining_a_waived_net_lapses_it_in_the_panel_and_the_report() {
    let (mut app, dir, top) = app_with_two_failing_nets();
    app.run_erc_blocking();
    waive_net_t(&mut app, "accepted");
    assert_eq!(flagged(&app), ["NET_C"]);

    let mut grown = top;
    let mut extra = grown.symbols[0].clone();
    extra.uuid = Uuid::now_v7();
    extra.reference = "R_U".into();
    grown.symbols.push(extra);
    open_with(&mut app.document_state, &dir.join("top.snxsch"), grown);
    app.run_erc_blocking();
    assert_eq!(flagged(&app), ["NET_C", "NET_T"], "the finding is back");
    assert_eq!(
        app.erc_violation_waiver_entries()[0].status,
        ErcWaiverStatus::Lapsed
    );
    let opts = app.erc_report_options(signex_output::ErcReportFormat::Json);
    assert_eq!(
        opts.waivers[0].status,
        signex_output::erc_report::ErcReportWaiverStatus::Lapsed
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn confirm_refuses_a_finding_whose_objects_changed_since_the_run() {
    let (mut app, dir, top) = app_with_two_failing_nets();
    let top_path = dir.join("top.snxsch");
    let (sheet, wire) = top_with_drifting_wire(&top);
    open_with(&mut app.document_state, &top_path, sheet.clone());
    app.run_erc_blocking();
    let entry = app
        .build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| e.select.is_some_and(|s| s.uuid == wire))
        .expect("dangling row");
    send(
        &mut app,
        ErcWaiverMsg::Started {
            key: entry.waiver_key.clone().expect("waivable"),
            message: entry.message.clone(),
            sheet: entry.sheet_path.clone(),
        },
    );
    // The wire moves after the run that drew the row, before Confirm.
    let mut moved = sheet.clone();
    if let Some(w) = moved.wires.iter_mut().find(|w| w.uuid == wire) {
        w.end.x = 50.8;
    }
    open_with(&mut app.document_state, &top_path, moved);
    send(&mut app, typed_reason("ok".into()));
    app.handle_waiver_identity_resolved(Some("me".into()));
    send(&mut app, ErcWaiverMsg::Confirmed);
    let draft = app
        .ui_state
        .erc_waive_draft
        .as_ref()
        .expect("editor stays open");
    assert!(
        draft
            .error
            .as_deref()
            .is_some_and(|e| e.contains("changed since the last ERC run")),
        "{:?}",
        draft.error
    );
    assert!(
        app.erc_violation_waiver_entries().is_empty(),
        "nothing stored"
    );

    // A wire deleted before Confirm is refused, with the editor kept open.
    let (mut app, dir2, top) = app_with_two_failing_nets();
    let (sheet, wire) = top_with_drifting_wire(&top);
    open_with(&mut app.document_state, &dir2.join("top.snxsch"), sheet);
    app.run_erc_blocking();
    let entry = app
        .build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| e.select.is_some_and(|s| s.uuid == wire))
        .expect("dangling row");
    send(
        &mut app,
        ErcWaiverMsg::Started {
            key: entry.waiver_key.clone().expect("waivable"),
            message: entry.message.clone(),
            sheet: entry.sheet_path.clone(),
        },
    );
    open_with(&mut app.document_state, &dir2.join("top.snxsch"), top);
    send(&mut app, typed_reason("ok".into()));
    app.handle_waiver_identity_resolved(Some("me".into()));
    send(&mut app, ErcWaiverMsg::Confirmed);
    let draft = app
        .ui_state
        .erc_waive_draft
        .as_ref()
        .expect("editor stays open");
    assert!(
        draft
            .error
            .as_deref()
            .is_some_and(|e| e.contains("no longer on its sheet"))
    );
    assert!(app.erc_violation_waiver_entries().is_empty());
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&dir2).ok();
}

#[test]
fn a_waive_started_before_a_rerun_still_targets_its_finding() {
    let (mut app, dir, _) = app_with_two_failing_nets();
    app.run_erc_blocking();
    let entry = app
        .build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| e.net.as_ref().is_some_and(|n| n.name == "NET_T"))
        .expect("NET_T row");
    // A run lands between render and click; the message carries the key.
    app.run_erc_blocking();
    send(
        &mut app,
        ErcWaiverMsg::Started {
            key: entry.waiver_key.clone().expect("waivable"),
            message: entry.message.clone(),
            sheet: entry.sheet_path.clone(),
        },
    );
    send(&mut app, typed_reason("ok".into()));
    app.handle_waiver_identity_resolved(Some("me".into()));
    send(&mut app, ErcWaiverMsg::Confirmed);
    app.run_erc_blocking();
    assert_eq!(flagged(&app), ["NET_C"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn undoing_a_waiver_reruns_erc() {
    use crate::app::contracts::{ErcMsg, Message};
    let (mut app, dir, _) = app_with_two_failing_nets();
    app.run_erc_blocking();
    waive_net_t(&mut app, "accepted");
    assert!(!app.document_state.erc.running);
    let _ = app.update(Message::Erc(ErcMsg::RulesUndone));
    assert!(app.document_state.erc.running, "undo starts a fresh run");
    std::fs::remove_dir_all(&dir).ok();
}

/// Paths whose `RULE` findings are still reported.
fn flagged_paths(app: &Signex) -> Vec<std::path::PathBuf> {
    let mut paths: Vec<std::path::PathBuf> = app
        .document_state
        .erc
        .violations_by_path
        .iter()
        .filter(|(_, list)| list.iter().any(|v| v.rule_id.to_string() == RULE))
        .map(|(p, _)| p.clone())
        .collect();
    paths.sort();
    paths
}

#[test]
fn one_global_net_on_two_open_sheets_is_waived_per_sheet() {
    let (mut app, dir, _) = app_with_two_failing_nets();
    // Both sheets open, both carrying the global net `NET_T`; distinct sheet
    // document ids, as two real files have.
    let (top_path, child_path) = (dir.join("top.snxsch"), dir.join("child.snxsch"));
    let mut child = sheet_with_net("R_C", "NET_T", &[]);
    child.uuid = Uuid::now_v7();
    open_with(&mut app.document_state, &child_path, child);
    app.run_erc_blocking();
    assert_eq!(flagged_paths(&app), [child_path.clone(), top_path.clone()]);

    let on = |path: &std::path::PathBuf| {
        let path = path.clone();
        move |e: &crate::panels::ErcDiagnosticEntry| e.rule_id == RULE && e.sheet_path == path
    };
    waive_where(&mut app, on(&top_path));
    app.run_erc_blocking();
    assert_eq!(
        flagged_paths(&app),
        std::slice::from_ref(&child_path),
        "only the top's is hidden"
    );
    let entries = app.erc_violation_waiver_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].status, ErcWaiverStatus::Waiving(1), "not lapsed");

    waive_where(&mut app, on(&child_path));
    app.run_erc_blocking();
    assert!(flagged_paths(&app).is_empty());
    let statuses: Vec<ErcWaiverStatus> = app
        .erc_violation_waiver_entries()
        .iter()
        .map(|e| e.status)
        .collect();
    assert_eq!(
        statuses,
        [ErcWaiverStatus::Waiving(1); 2],
        "neither replaced"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn reopening_the_same_finding_keeps_the_typed_reason() {
    let (mut app, dir, top) = app_with_two_failing_nets();
    let top_path = dir.join("top.snxsch");
    let (sheet, wire) = top_with_drifting_wire(&top);
    open_with(&mut app.document_state, &top_path, sheet.clone());
    app.run_erc_blocking();
    let start = |app: &mut Signex, pick: &dyn Fn(&crate::panels::ErcDiagnosticEntry) -> bool| {
        let entry = app
            .build_erc_diagnostic_entries()
            .into_iter()
            .find(|e| pick(e))
            .expect("row");
        send(
            app,
            ErcWaiverMsg::Started {
                key: entry.waiver_key.clone().expect("waivable"),
                message: entry.message.clone(),
                sheet: entry.sheet_path.clone(),
            },
        );
    };
    let on_wire = |e: &crate::panels::ErcDiagnosticEntry| e.select.is_some_and(|s| s.uuid == wire);
    start(&mut app, &on_wire);
    send(&mut app, typed_reason("test stub".into()));
    app.handle_waiver_identity_resolved(Some("A. Designer".into()));
    // The sheet changes, Confirm is refused, the user re-runs and waives again.
    let mut nudged = sheet;
    if let Some(w) = nudged.wires.iter_mut().find(|w| w.uuid == wire) {
        w.end.x = 50.8;
    }
    open_with(&mut app.document_state, &top_path, nudged);
    send(&mut app, ErcWaiverMsg::Confirmed);
    assert!(
        app.ui_state
            .erc_waive_draft
            .as_ref()
            .is_some_and(|d| d.error.is_some())
    );
    app.run_erc_blocking();
    start(&mut app, &on_wire);
    let draft = app.ui_state.erc_waive_draft.as_ref().expect("editor");
    assert_eq!(draft.reason, "test stub");
    assert_eq!(draft.author, "A. Designer");
    // A different finding starts with an empty reason.
    start(&mut app, &|e| e.rule_id == RULE);
    let draft = app.ui_state.erc_waive_draft.as_ref().expect("editor");
    assert!(draft.reason.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

/// AV-13: a new form's Author is the cached user identity; opening it reads
/// nothing itself (an identity already known is not asked again).
#[test]
fn a_new_form_starts_with_the_cached_identity_as_author() {
    let (mut app, dir, _) = app_with_two_failing_nets();
    app.run_erc_blocking();
    app.ui_state.validation_panels.identity = crate::panels::UserIdentity::Known("C. Alp".into());
    let entry = app
        .build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| e.rule_id == RULE)
        .expect("row");
    send(
        &mut app,
        ErcWaiverMsg::Started {
            key: entry.waiver_key.expect("waivable"),
            message: entry.message,
            sheet: entry.sheet_path,
        },
    );
    let draft = app.ui_state.erc_waive_draft.as_ref().expect("editor");
    assert_eq!(draft.author, "C. Alp");
    assert_eq!(
        app.ui_state.validation_panels.identity,
        crate::panels::UserIdentity::Known("C. Alp".into())
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Open the form on the first `RULE` finding.
fn start_on_rule(app: &mut Signex) {
    let entry = app
        .build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| e.rule_id == RULE)
        .expect("row");
    send(
        app,
        ErcWaiverMsg::Started {
            key: entry.waiver_key.expect("waivable"),
            message: entry.message,
            sheet: entry.sheet_path,
        },
    );
}

/// Mockup row 88: Waive waits for the git read, then stores its name.
#[test]
fn the_erc_form_waits_for_git_and_takes_its_author() {
    let (mut app, dir, _) = app_with_two_failing_nets();
    app.run_erc_blocking();
    start_on_rule(&mut app);
    send(&mut app, typed_reason("by design".into()));
    let draft = app.ui_state.erc_waive_draft.as_ref().expect("editor");
    assert!(draft.awaits_identity);
    send(&mut app, ErcWaiverMsg::Confirmed);
    assert!(
        app.erc_violation_waiver_entries().is_empty(),
        "waits for the author"
    );
    assert!(
        app.ui_state.erc_waive_draft.is_some(),
        "the form stays open"
    );

    app.handle_waiver_identity_resolved(Some("C. Alp".into()));
    send(&mut app, ErcWaiverMsg::Confirmed);
    let entries = app.erc_violation_waiver_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].reason, "by design");
    assert_eq!(entries[0].author, "C. Alp");
    std::fs::remove_dir_all(&dir).ok();
}

/// Mockup row 88: with no git identity the author is stored empty, the
/// waiver survives a save and load, and it still hides its finding.
#[test]
fn with_no_git_identity_the_author_is_stored_empty_and_the_waiver_holds() {
    let (mut app, dir, _) = app_with_two_failing_nets();
    app.run_erc_blocking();
    start_on_rule(&mut app);
    send(&mut app, typed_reason("by design".into()));
    app.handle_waiver_identity_resolved(None);
    send(&mut app, ErcWaiverMsg::Confirmed);
    app.run_erc_blocking();
    assert_eq!(flagged(&app).len(), 1, "one of the two nets is waived");

    let project = &app.document_state.projects[0];
    signex_types::project::write_project(&project.path, &project.data).expect("save");
    let loaded = signex_types::project::parse_project(&project.path).expect("load");
    let stored = &loaded.rules.as_ref().expect("rules").erc_waivers;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].author, "");
    app.document_state.projects[0].data = loaded;
    app.run_erc_blocking();
    assert_eq!(flagged(&app).len(), 1, "still waived after the reload");
    assert_eq!(
        app.erc_violation_waiver_entries()[0].status,
        ErcWaiverStatus::Waiving(1)
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// AV-13: a form opened before the identity is known starts empty and takes
/// the name when it lands.
#[test]
fn the_identity_fills_an_empty_author_when_it_lands() {
    let (mut app, dir, _) = app_with_two_failing_nets();
    app.run_erc_blocking();
    let entry = app
        .build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| e.rule_id == RULE)
        .expect("row");
    send(
        &mut app,
        ErcWaiverMsg::Started {
            key: entry.waiver_key.expect("waivable"),
            message: entry.message,
            sheet: entry.sheet_path,
        },
    );
    assert_eq!(
        app.ui_state.validation_panels.identity,
        crate::panels::UserIdentity::Asking
    );
    assert_eq!(
        app.ui_state
            .erc_waive_draft
            .as_ref()
            .expect("editor")
            .author,
        ""
    );
    app.handle_waiver_identity_resolved(Some("C. Alp".into()));
    assert_eq!(
        app.ui_state
            .erc_waive_draft
            .as_ref()
            .expect("editor")
            .author,
        "C. Alp"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// #2897 (mockup row 86): waiving an ERC finding on a part writes a Messages
/// row that names the finding's sheet and the part, and the row's Show
/// selects the part on that sheet.
#[test]
fn a_waived_part_finding_names_its_sheet_and_part_and_show_selects_it() {
    use crate::app::Message;
    use crate::dock::DockMessage;
    use crate::panels::{MessagesPanelMsg, PanelMsg};
    use signex_types::schematic::{Point, SelectedItem, SelectedKind};

    // The waiver's line is logged in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let dir = std::env::temp_dir().join(format!("signex-erc-vwaiver-part-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).expect("tempdir");
    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let top_path = dir.join("top.snxsch");
    let mut top = sheet_with_net("R_T", "NET_T", &[]);
    // A second resistor away from the wire: its pin is left unconnected.
    let mut loose = top.symbols[0].clone();
    loose.uuid = Uuid::now_v7();
    loose.reference = "R_LOOSE".into();
    loose.position = Point::new(50.8, 50.8);
    top.symbols.push(loose.clone());
    open_with(&mut app.document_state, &top_path, top);
    app.document_state.tabs.push(crate::app::TabInfo {
        title: "top".to_owned(),
        path: top_path.clone(),
        project_id: None,
        kind: crate::app::TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(top_path.clone());
    app.ui_state.first_run_tour_open = false;
    app.document_state.machine_rules.severity.clear();
    app.document_state.machine_rules.pin_matrix.clear();
    app.run_erc_blocking();

    let entry = app
        .build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| e.message.contains("R_LOOSE") && e.waiver_key.is_some())
        .expect("a waivable finding on R_LOOSE");
    assert_eq!(
        entry.sheet_path, top_path,
        "the finding is filed under its sheet"
    );
    let reason = format!("left open on purpose {}", loose.uuid);
    send(
        &mut app,
        ErcWaiverMsg::Started {
            key: entry.waiver_key.expect("waivable"),
            message: entry.message,
            sheet: entry.sheet_path,
        },
    );
    send(&mut app, typed_reason(reason.clone()));
    app.handle_waiver_identity_resolved(Some("A. Designer".into()));
    send(&mut app, ErcWaiverMsg::Confirmed);

    let rows: Vec<_> = (caught.lines().into_iter())
        .filter(|e| e.message.contains(&reason))
        .collect();
    assert_eq!(rows.len(), 1, "one waived line: {rows:?}");
    let part = SelectedItem::new(loose.uuid, SelectedKind::Symbol);
    assert_eq!(rows[0].document.as_deref(), Some(top_path.as_path()));
    assert_eq!(rows[0].object, Some(part));
    assert_eq!(
        crate::panels::MessageSource::of_code(&rows[0].code),
        crate::panels::MessageSource::Erc
    );

    app.interaction_state.active_canvas_mut().selected.clear();
    let show = MessagesPanelMsg::ShowPressed {
        document: top_path,
        object: rows[0].object,
    };
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::MessagesView(
        show,
    ))));
    assert_eq!(app.interaction_state.active_canvas().selected, vec![part]);
    std::fs::remove_dir_all(&dir).ok();
}
