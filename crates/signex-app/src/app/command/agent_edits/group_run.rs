//! The edits of one `apply_edits` call, run inside one engine transaction on
//! each sheet they touch and committed under one undo group (#2178). All or
//! nothing: a refusal rolls every sheet back, and a commit that fails after
//! another sheet's landed takes that one back too. The core opens, lands and
//! rolls back (`state/sheet_change/step.rs`). See `docs/AGENT_EDITS.md`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_engine::{DocumentPatch, Engine, SubStep};

use super::apply::{Prepared, Ran, file_name, refused};
use super::end_cuts::Cuts;
use super::final_state::{ListedRun, open_end_refusal, sheet_of};
use super::item_nets::{ItemWatch, ListNets, Touched, settle_list_nets};
use super::land::{record_served_step, revision_now};
use super::placed_run::AskedRun;
use super::sub_steps::{Recorder, edit_steps_json, keep_sub_steps};
use crate::app::command::core_route::{RunBy, run_route};
use crate::app::command::window_values::with_window_values;
use crate::app::core::ports::admission::RunRight;
use crate::app::projector::{RefreshScope, log_notice};
use crate::app::state::copy_run::{CopyRun, WRITES_ANOTHER_SHEET};
use crate::app::state::sheet_change::{LandedStep, StepLanding, StepRefused};
use crate::app::{Message, Signex};
use crate::extension::EditKind;

use super::super::CommandOutcome;

/// What the edits of a list run by.
#[derive(Clone, Copy)]
enum ListBy<'a> {
    /// Each by its own right, in the order of the edits.
    Rights(&'a [RunRight]),
    /// All by the copy of a preview.
    Copy(&'a CopyRun),
}

impl<'a> ListBy<'a> {
    fn of_edit(self, index: usize) -> RunBy<'a> {
        match self {
            Self::Rights(rights) => RunBy::Right(&rights[index]),
            Self::Copy(copy) => RunBy::Copy(copy),
        }
    }
}

/// Run `edits`, each by the right beside it, on `sheets` (the call's own
/// sheet is `call_path`), each at the revision `expected` names. What their
/// handlers say in Messages is true only if the list lands, so those Info
/// lines are held once the checks have passed ([`run_listed`]) and shown after
/// the commit, or dropped with the rollback.
pub(super) fn run_group(
    app: &mut Signex,
    call_path: &Path,
    sheets: &[PathBuf],
    expected: &HashMap<PathBuf, u64>,
    edits: (&[Prepared], &[RunRight]),
    label: String,
) -> Ran {
    let ran = run_listed(app, call_path, sheets, expected, edits, label);
    crate::diagnostics::release_held_info(matches!(ran.0, CommandOutcome::Answered(_)));
    ran
}

/// Run `edits` on `sheets` as a list runs them, judged as the list is, and
/// stop before the commit: what each answered, or why the list is refused.
/// The engine they run on is the one of `copy`, the caller's to throw away.
/// The Info lines the handlers raised are dropped, as are their tasks; a
/// sheet an edit brings in unnamed refuses the preview.
pub(super) fn run_uncommitted(
    app: &mut Signex,
    copy: &CopyRun,
    sheets: &[PathBuf],
    edits: &[Prepared],
) -> Result<(Vec<Value>, ListNets), String> {
    crate::diagnostics::hold_info();
    let ran = run_judged(app, copy, sheets, edits);
    crate::diagnostics::release_held_info(false);
    ran
}

fn run_judged(
    app: &mut Signex,
    copy: &CopyRun,
    sheets: &[PathBuf],
    edits: &[Prepared],
) -> Result<(Vec<Value>, ListNets), String> {
    app.document_state.begin_sheets(sheets)?;
    let mut ran = run_edits(app, sheets, edits, ListBy::Copy(copy));
    let refusal = ran
        .failure
        .take()
        .or_else(|| open_end_refusal(&*app, edits, &ran.runs, &ran.cuts))
        .or_else(|| {
            (!app.document_state.agent_edits.joined.is_empty())
                .then(|| WRITES_ANOTHER_SHEET.to_string())
        });
    if let Some(reason) = refusal {
        app.document_state.roll_back_sheets(sheets);
        return Err(reason);
    }
    let nets = settle_list_nets(app, &ran.runs, &ran.touched, &mut ran.results);
    Ok((ran.results, nets))
}

/// What the edits answered and what they owe the screen.
struct Executed {
    tasks: Vec<Task<Message>>,
    /// What each edit answered, by index; `null` for one that only ran.
    results: Vec<Value>,
    owed: HashMap<PathBuf, DocumentPatch>,
    failure: Option<String>,
    /// The wires the edits placed, judged once every edit has run.
    runs: Vec<ListedRun>,
    /// Which edit cut off an end of those wires that met something.
    cuts: Cuts,
    /// The labels, power ports and junctions the edits placed or renamed.
    touched: Vec<Touched>,
    /// The list's `nets` and `warnings`, settled once every edit has run.
    nets: ListNets,
    /// What each edit changed, as a sub-step of the call's group (#4132).
    sub_steps: Vec<SubStep>,
}

/// Run every edit with the target set to the sheet it acts on. The refresh a
/// handler would do is owed per sheet until the group lands. The sheets an
/// edit wrote without the call naming them (#2501) stay in
/// `agent_edits.joined`: they commit and roll back with the named ones.
fn run_edits(app: &mut Signex, sheets: &[PathBuf], edits: &[Prepared], by: ListBy<'_>) -> Executed {
    app.document_state.agent_edits.touched = sheets.to_vec();
    app.document_state.agent_edits.listing = true;
    let mut ran = Executed {
        tasks: Vec::new(),
        results: Vec::new(),
        owed: HashMap::new(),
        failure: None,
        runs: Vec::new(),
        cuts: Cuts::default(),
        touched: Vec::new(),
        nets: ListNets::default(),
        sub_steps: Vec::new(),
    };
    let mut watch = ItemWatch::default();
    let mut recorder = Recorder::start(app, sheets);
    for (index, edit) in edits.iter().enumerate() {
        let state = &mut app.document_state.agent_edits;
        state.target = Some(edit.path.clone());
        state.owed = DocumentPatch::NONE;
        watch.before(app, &edit.path);
        let args = with_window_values(app, &edit.id, &edit.args);
        let asked = AskedRun::of(app, &edit.path, &edit.id, &args);
        let asked_by = (&edit.id, by.of_edit(index));
        let done = run_route(app, asked_by, edit.handler.clone(), &args);
        recorder.after_edit(app, sheets, index, edit.id.as_str());
        let taken = std::mem::take(&mut app.document_state.agent_edits.owed);
        (ran.touched).extend(watch.after(app, index, &edit.path, taken));
        *ran.owed.entry(edit.path.clone()).or_default() |= taken;
        if matches!(done.0, CommandOutcome::Answered(_))
            && let (Some(asked), Some(sheet)) = (asked, sheet_of(app, &edit.path))
        {
            ran.runs.push(ListedRun {
                index,
                path: edit.path.clone(),
                run: asked.landed_on(sheet),
            });
        }
        ran.cuts.note(app, &ran.runs, index);
        match done {
            (CommandOutcome::Ran, task) => {
                ran.tasks.push(task);
                ran.results.push(Value::Null);
            }
            (CommandOutcome::Answered(answer), task) => {
                ran.tasks.push(task);
                ran.results.push(answer);
            }
            (CommandOutcome::Disabled { reason }, _) => {
                let why = signex_i18n::RenderTranslatable::render_en_us(&reason);
                // Said of the whole preview, as `run_judged` says it.
                ran.failure = Some(if why == WRITES_ANOTHER_SHEET {
                    why
                } else {
                    format!("edit {} (`{}`): {why}", index + 1, edit.id.as_str())
                });
                break;
            }
            (other, _) => {
                ran.failure = Some(format!(
                    "edit {} (`{}`) did not run: {other:?}",
                    index + 1,
                    edit.id.as_str()
                ));
                break;
            }
        }
    }
    ran.sub_steps = recorder.steps;
    let state = &mut app.document_state.agent_edits;
    state.target = None;
    state.listing = false;
    state.touched.clear();
    ran
}

/// Why the list may not run on `sheet` as it is now: it is not loaded, or it
/// is no longer at the revision `expected` names.
fn stale_sheet(
    app: &Signex,
    call_path: &Path,
    sheet: &Path,
    expected: &HashMap<PathBuf, u64>,
) -> Option<String> {
    let Some(engine) = app.document_state.engines.get(sheet) else {
        return Some(format!("{} is not loaded", sheet.display()));
    };
    let (wanted, revision) = (expected[sheet], engine.revision());
    let which = if sheet == call_path {
        String::new()
    } else {
        format!("{}: ", file_name(sheet))
    };
    (revision != wanted).then(|| {
        format!(
            "{which}the document changed since revision {wanted} (it is at {revision}); read it again and retry. Nothing was applied"
        )
    })
}

/// What the person is typing lands before the list's transactions open: the
/// timing Source drafts of every sheet, from every Properties, each as its
/// own undo step outside the agent's group, kept when the list refuses
/// (#3577, as #3522 does for one command). After the revision checks, as a
/// request checks `if_revision` before its own settle. Those steps are not
/// the request's: its undo group is looked for after them (#3615).
fn land_person_drafts(app: &mut Signex) {
    app.commit_timing_drafts_where(&|_| true);
    app.mark_person_drafts_landed();
}

fn run_listed(
    app: &mut Signex,
    call_path: &Path,
    sheets: &[PathBuf],
    expected: &HashMap<PathBuf, u64>,
    (edits, rights): (&[Prepared], &[RunRight]),
    label: String,
) -> Ran {
    // The call's own sheet is always checked, and first; the others when an
    // edit touches them. For each: read-only, then leased, then stale.
    let others = sheets.iter().map(PathBuf::as_path);
    let others = others.filter(|sheet| *sheet != call_path);
    for sheet in std::iter::once(call_path).chain(others) {
        if let Err(refusal) = app.document_state.admit_sheet(sheet) {
            if let Some(notice) = &refusal.notice {
                log_notice(&app.ui_state.i18n, notice);
            }
            return refused(refusal.reason);
        }
        let barred = app
            .refuse_if_leased(sheet, EditKind::Edit)
            .or_else(|| stale_sheet(app, call_path, sheet, expected));
        if let Some(reason) = barred {
            return refused(reason);
        }
    }
    // A call that changed nothing answers `edit_steps: []`, an empty list
    // included (#4208, docs/AGENT_EDITS.md).
    if edits.is_empty() {
        let revision = revision_now(app, call_path);
        let answer = json!({"changed": false, "revision": revision, "group": null, "edits": 0, "results": [], "edit_steps": []});
        return (CommandOutcome::Answered(answer), Task::none());
    }
    land_person_drafts(app);
    crate::diagnostics::hold_info();
    if let Err(reason) = app.document_state.begin_sheets(sheets) {
        return refused(reason);
    }
    let mut ran = run_edits(app, sheets, edits, ListBy::Rights(rights));
    // A wire's open end is judged on the document the whole list leaves.
    if let Some(reason) = ran
        .failure
        .take()
        .or_else(|| open_end_refusal(&*app, edits, &ran.runs, &ran.cuts))
    {
        app.document_state.roll_back_sheets(sheets);
        return refused(format!("{reason}. Nothing was applied"));
    }
    ran.nets = settle_list_nets(app, &ran.runs, &ran.touched, &mut ran.results);
    let landed = app.document_state.land_step(StepLanding {
        sheets,
        owed: std::mem::take(&mut ran.owed),
        // The notices the edits raised were held until now: they are real.
        says_notices: true,
    });
    match landed {
        Ok(landed) => finish(app, call_path, landed, ran, edits.len(), &label),
        Err(refusal) => refuse_landing(app, refusal),
    }
}

/// Nothing of the list landed: say why.
fn refuse_landing(app: &mut Signex, refusal: StepRefused) -> Ran {
    app.project_events(refusal.events, RefreshScope::Sheet);
    let why = refusal.reason;
    if refusal.after_ready {
        // Past the readiness check this does not happen.
        crate::diagnostics::log_error(
            "Command client edit: a commit failed after every sheet was ready; sheets already committed were taken back and may have lost their redo history",
            &anyhow::anyhow!(why.clone()),
        );
        debug_assert!(false, "a commit failed after the readiness check: {why}");
    }
    refused(format!("{why}. Nothing was applied"))
}

/// The group landed: keep its edits, show what changed, answer.
fn finish(
    app: &mut Signex,
    call_path: &Path,
    step: LandedStep,
    mut ran: Executed,
    count: usize,
    label: &str,
) -> Ran {
    // A joined sheet the edits left unchanged is not listed: the call did not
    // name it.
    let (group, landed, changed) = (step.group, step.sheets, step.changed);
    let revision_of = |app: &Signex, path: &Path| {
        app.document_state
            .engines
            .get(path)
            .map_or(0, Engine::revision)
    };
    let revision = revision_of(app, call_path);
    // #4132: each edit with its step id and objects; `edits` stays the count.
    let edit_steps = if changed.is_empty() {
        Value::Array(Vec::new())
    } else {
        let steps = edit_steps_json(&ran.sub_steps, group, call_path);
        record_served_step(app, group, label.to_string());
        keep_sub_steps(app, group, std::mem::take(&mut ran.sub_steps));
        steps
    };
    app.project_events(step.events, RefreshScope::Sheet);
    let mut answer = if changed.is_empty() {
        json!({"changed": false, "revision": revision, "group": null, "edits": count, "results": ran.results})
    } else {
        let names: Vec<String> = changed.iter().map(|path| file_name(path)).collect();
        crate::diagnostics::log_info(format!(
            "{label}: {count} edit(s) applied to {} (undo group {})",
            names.join(", "),
            group.get()
        ));
        json!({"changed": true, "revision": revision, "group": group.get(), "label": label, "edits": count, "results": ran.results})
    };
    // A call that touched anything but its own sheet lists what it did: its
    // `revision` is the call's sheet's, and a step that landed elsewhere is
    // taken back by naming those sheets (`docs/AGENT_EDITS.md`).
    let own_only = landed.len() == 1 && landed[0].0 == call_path;
    if !own_only && let Some(object) = answer.as_object_mut() {
        let sheets: Vec<Value> = landed
            .iter()
            .map(|(path, changed)| {
                json!({"document": file_name(path), "path": path.display().to_string(), "revision": revision_of(app, path), "changed": changed})
            })
            .collect();
        object.insert("sheets".to_string(), Value::Array(sheets));
    }
    if let Some(object) = answer.as_object_mut() {
        object.insert("edit_steps".to_string(), edit_steps);
    }
    ran.nets.add_to(&mut answer);
    (CommandOutcome::Answered(answer), Task::batch(ran.tasks))
}
