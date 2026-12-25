//! `preview_edits document=.. expect_revision=N edits=[..]` and
//! `clear_preview document=..`: an agent's edit list run on a throwaway copy
//! of one sheet, its result kept beside the sheet as a pending ghost the
//! canvas draws. Both are reads: the sheet, its history, its revision and
//! its files never change. The list is parsed and run by the code
//! `apply_edits` uses; only the engine under it differs. See
//! `docs/AGENT_EDITS.md`, "Previews".

use iced::Task;
use serde_json::{Value, json};
use signex_commands::agent::parse_edit_list;
use signex_engine::Engine;
use uuid::Uuid;

use super::apply::{file_name, project_of, refused, text};
use super::group_run::run_uncommitted;
use crate::app::Signex;
use crate::app::command::document_operands::named_sheet;
use crate::app::state::EditPreview;

use super::super::{CommandArgs, CommandOutcome, OperandValue};
use super::apply::{Prepared, Ran, prepare};

fn ids(ids: &[Uuid]) -> Vec<String> {
    ids.iter().map(Uuid::to_string).collect()
}

/// Run `edits` on a copy of the sheet at `path`, which stands in its place in
/// the engines for the length of the run. Whatever the run does to app state
/// besides the engine is what an edit list does before it commits.
fn run_on_copy(
    app: &mut Signex,
    path: &std::path::Path,
    edits: &[Prepared],
) -> Result<(Engine, Vec<Value>, super::item_nets::ListNets), String> {
    let Some(real) = app.document_state.take_engine(path) else {
        return Err(format!("{} is not loaded", path.display()));
    };
    let copy = Engine::new_with_path(real.document().clone(), real.path().map(Into::into));
    let copy = match copy {
        Ok(copy) => copy,
        Err(error) => {
            app.document_state.swap_engine(path, real);
            return Err(error.to_string());
        }
    };
    app.document_state.swap_engine(path, copy);
    // A timing edit lands the typed Source drafts of its sheet first; here
    // that sheet is the copy, so the drafts stay out of the run.
    let timing = app.set_timing_panels_aside();
    let ran = run_uncommitted(app, &[path.to_path_buf()], edits);
    app.put_timing_panels_back(timing);
    let copy = (app.document_state.swap_engine(path, real))
        .ok_or("the sheet's engine was lost during the preview")?;
    ran.map(|(results, nets)| (copy, results, nets))
}

pub(in crate::app::command) fn preview_edits(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_sheet(app, args, "`preview_edits`") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return refused("the operand `document` is needed");
    };
    let expected = match text(args, "expect_revision").map(str::parse::<u64>) {
        Some(Ok(revision)) => revision,
        _ => {
            return refused(
                "`expect_revision` must be the whole number `read_document` reports as `revision`",
            );
        }
    };
    let specs = match parse_edit_list(text(args, "edits").unwrap_or_default()) {
        Ok(specs) => specs,
        Err(reason) => return refused(reason),
    };
    let project = project_of(app, target);
    let document = target.to_string();
    let mut decided = Vec::new();
    let edits = match prepare(
        app,
        &specs,
        &document,
        &path,
        project.as_deref(),
        &mut decided,
        false,
    ) {
        Ok(edits) => edits,
        Err(reason) => return refused(reason),
    };
    if let Some(other) = edits.iter().find(|edit| edit.path != path) {
        return refused(format!(
            "an edit names {}: a preview shows one sheet",
            file_name(&other.path)
        ));
    }
    let Some(engine) = app.document_state.engines.get(&path) else {
        return refused(format!("{} is not loaded", path.display()));
    };
    if engine.revision() != expected {
        return refused(format!(
            "the document changed since revision {expected} (it is at {}); read it again and retry. No preview was made",
            engine.revision()
        ));
    }
    let base_revision = engine.revision();
    // What the person sees now is replaced, whatever comes of this call.
    app.document_state.clear_preview_at(&path);
    if edits.is_empty() {
        return answered(json!({
            "previewed": false, "base_revision": base_revision, "edits": 0, "results": [],
            "added": [], "changed": [], "removed": [],
        }));
    }
    let (copy, results, nets) = match run_on_copy(app, &path, &edits) {
        Ok(done) => done,
        Err(reason) => return refused(format!("{reason}. No preview was made")),
    };
    let Some(base) = app.document_state.engines.get(&path) else {
        return refused(format!("{} is not loaded", path.display()));
    };
    let diff = crate::canvas::preview_layer::ghost_diff(base.document(), copy.document());
    let mut answer = json!({
        "previewed": !(diff.added.is_empty() && diff.changed.is_empty() && diff.removed.is_empty()),
        "base_revision": base_revision,
        "edits": edits.len(),
        "results": results,
        "added": ids(&diff.added),
        "changed": ids(&diff.changed),
        "removed": ids(&diff.removed),
    });
    nets.add_to(&mut answer);
    if answer["previewed"] == json!(true) {
        app.document_state
            .show_preview(&path, EditPreview::of(base_revision, diff));
    }
    answered(answer)
}

pub(in crate::app::command) fn clear_preview(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_sheet(app, args, "`clear_preview`") {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let cleared = app.document_state.clear_preview_at(&path);
    answered(json!({"cleared": cleared}))
}

fn answered(answer: Value) -> Ran {
    (CommandOutcome::Answered(answer), Task::none())
}
