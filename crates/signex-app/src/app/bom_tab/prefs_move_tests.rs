//! #3715 (Caner, 2026-12-09): the BOM Studio settings a build before kept
//! in `prefs.json` move into the project once. Opening the tab copies each
//! value the project lacks, never one it holds, as one undo step that
//! leaves the project unsaved, and writes nothing to the preferences. Only
//! a successful save drops the project's entries there, keeping every other
//! entry; after it nothing moves again, and a failed save keeps them all.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use signex_types::project::parse_project;

use super::settings_tests::{is_unsaved, studio_in};
use super::tests_data::tab;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, Signex};
use crate::bom_boards::{BomBoardsState, BomBoardsStore};
use crate::bom_overage::{BomOverageState, BomOverageStore};
use crate::persist::run_task::outputs;

/// The preferences writes, by key, in order. The next writes take the
/// `outcomes` queued, in order; after them, while `failing` holds a reason,
/// every write fails with it. A failed write records nothing.
#[derive(Default)]
struct Recorder {
    boards: Mutex<Vec<Value>>,
    overage: Mutex<Vec<Value>>,
    failing: Mutex<Option<String>>,
    outcomes: Mutex<std::collections::VecDeque<Result<(), String>>>,
}

impl Recorder {
    fn refusal(&self) -> Result<(), String> {
        if let Some(outcome) = self.outcomes.lock().unwrap().pop_front() {
            return outcome;
        }
        match self.failing.lock().unwrap().clone() {
            Some(why) => Err(why),
            None => Ok(()),
        }
    }
}

impl BomBoardsStore for Recorder {
    fn write(&self, value: &Value) -> Result<(), String> {
        self.refusal()?;
        self.boards.lock().unwrap().push(value.clone());
        Ok(())
    }
}

impl BomOverageStore for Recorder {
    fn write(&self, value: &Value) -> Result<(), String> {
        self.refusal()?;
        self.overage.lock().unwrap().push(value.clone());
        Ok(())
    }
}

impl Recorder {
    fn is_untouched(&self) -> bool {
        self.boards.lock().unwrap().is_empty() && self.overage.lock().unwrap().is_empty()
    }
}

const OTHER: &str = "/w/other/Other.snxprj";

/// The project of `app`, its key in the preferences, and preferences that
/// keep a project overage, three line overrides and a Build quantity for
/// it, beside another project's entries.
fn kept_prefs(app: &Signex) -> (String, Value) {
    let key = crate::bom_boards::project_key(&app.document_state.projects[0].path);
    let prefs = json!({
        "bom_overage": {
            key.clone(): { "project": 350, "lines": {
                "mpn:P-1": 500, "refs:R1,R2": 800, "mpn:Q-1": 100,
            } },
            OTHER: { "lines": { "mpn:X-1": 900 } },
            "/w/c/C.snxprj": "much",
        },
        "bom_boards": { key.clone(): 25, OTHER: 4 },
    });
    (key, prefs)
}

fn with_prefs(app: &mut Signex, prefs: &Value) -> Arc<Recorder> {
    let recorder = Arc::new(Recorder::default());
    app.document_view.bom_overage = BomOverageState::boot(Some(prefs), recorder.clone());
    app.document_view.bom_boards = BomBoardsState::boot(Some(prefs), recorder.clone());
    recorder
}

fn line_overages(app: &Signex) -> BTreeMap<String, u32> {
    app.document_state.projects[0].data.bom_line_overages()
}

fn save(app: &mut Signex, id: ProjectId) {
    let task = app.begin_project_save(id).expect("the save starts");
    crate::app::path_ops::settle_task(app, task);
}

#[test]
fn opening_the_tab_moves_what_the_project_lacks_as_one_unsaved_step() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    // The project already keeps its own overage for one line.
    app.document_state.projects[0]
        .data
        .set_bom_line_overage("mpn:Q-1", Some(900))
        .unwrap();
    let (key, prefs) = kept_prefs(&app);
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    let data = &app.document_state.projects[0].data;
    assert_eq!(data.bom_overage(), 350);
    assert_eq!(data.bom_build_quantity(), 25);
    assert_eq!(
        line_overages(&app),
        BTreeMap::from([
            ("mpn:P-1".to_string(), 500),
            ("mpn:Q-1".to_string(), 900),
            ("refs:R1,R2".to_string(), 800),
        ]),
        "the project's own value stays"
    );
    assert_eq!(tab(&app, id).boards, 25);
    assert_eq!(tab(&app, id).overage_text, "3.5");
    assert_eq!(tab(&app, id).line_overage.len(), 3);
    assert!(is_unsaved(&app), "the project shows unsaved changes");
    assert!(recorder.is_untouched(), "nothing is written to prefs.json");
    assert!(app.document_view.bom_overage.kept.contains_key(&key));
    assert!(app.document_view.bom_boards.kept.contains_key(&key));

    // One undo step takes the whole move back.
    assert!(app.step_project_tab_history(id, true));
    assert!(!app.document_state.projects[0].data.holds_bom_settings());
    assert_eq!(
        line_overages(&app),
        BTreeMap::from([("mpn:Q-1".to_string(), 900)])
    );
    assert!(!app.step_project_tab_history(id, true), "one step");
}

#[test]
fn values_the_project_holds_are_not_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let data = &mut app.document_state.projects[0].data;
    data.set_bom_overage(600).unwrap();
    data.set_bom_build_quantity(3).unwrap();
    let (key, _) = kept_prefs(&app);
    let prefs = json!({
        "bom_overage": { key.clone(): 350 },
        "bom_boards": { key: 25 },
    });
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    let data = &app.document_state.projects[0].data;
    assert_eq!((data.bom_overage(), data.bom_build_quantity()), (600, 3));
    assert!(!is_unsaved(&app), "nothing to move: no step");
    assert_eq!(app.project_tab_history_available(id), (false, false));
    assert!(recorder.is_untouched());
}

#[test]
fn a_successful_save_drops_the_moved_entries_and_nothing_moves_again() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let (key, prefs) = kept_prefs(&app);
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    assert!(recorder.is_untouched(), "nothing before the save");
    save(&mut app, id);
    assert!(!is_unsaved(&app), "saved");

    // The project file holds the moved values.
    let path = app.document_state.projects[0].path.clone();
    let read = parse_project(&path).expect("the saved project reads");
    assert_eq!(read.bom_overage(), 350);
    assert_eq!(read.bom_build_quantity(), 25);
    assert_eq!(read.bom_line_overage("refs:R1,R2"), Some(800));

    // The preferences lose this project's entries; the others stay as read.
    assert_eq!(
        recorder.overage.lock().unwrap().last(),
        Some(&json!({
            OTHER: { "lines": { "mpn:X-1": 900 } },
            "/w/c/C.snxprj": "much",
        }))
    );
    assert_eq!(
        recorder.boards.lock().unwrap().last(),
        Some(&json!({ OTHER: 4 }))
    );
    assert!(!app.document_view.bom_overage.kept.contains_key(&key));
    assert!(!app.document_view.bom_boards.kept.contains_key(&key));

    // A second open, and a launch on the preferences as written, move
    // nothing.
    let position = |app: &Signex| app.document_state.general_history[&id].position();
    let saved_at = position(&app);
    app.document_view.bom_studio_tabs.remove(&id);
    let _ = app.open_bom_studio_tab(id);
    assert!(!is_unsaved(&app));
    let written = json!({
        "bom_overage": recorder.overage.lock().unwrap().last().cloned(),
        "bom_boards": recorder.boards.lock().unwrap().last().cloned(),
    });
    let again = with_prefs(&mut app, &written);
    app.document_view.bom_studio_tabs.remove(&id);
    let _ = app.open_bom_studio_tab(id);
    assert!(!is_unsaved(&app));
    assert_eq!(position(&app), saved_at, "no step");
    assert!(again.is_untouched());
}

#[test]
fn a_failed_save_leaves_the_preferences_as_they_were() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let (key, prefs) = kept_prefs(&app);
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    let task = app.begin_project_save(id).expect("the save starts");
    let mut done = outputs(task);
    assert_eq!(done.len(), 1, "one completion");
    let Message::Project(ProjectMsg::FileSaved(mut saved)) = done.remove(0) else {
        panic!("a project save completion");
    };
    saved.result = Err("the disk is full".into());
    let after = app.update(Message::Project(ProjectMsg::FileSaved(saved)));
    crate::app::path_ops::settle_task(&mut app, after);
    assert!(is_unsaved(&app), "still unsaved");
    assert!(recorder.is_untouched(), "prefs.json as it was");
    assert!(app.document_view.bom_overage.kept.contains_key(&key));
    assert!(app.document_view.bom_boards.kept.contains_key(&key));

    // The next save that lands drops them.
    save(&mut app, id);
    assert!(!app.document_view.bom_overage.kept.contains_key(&key));
    assert!(!app.document_view.bom_boards.kept.contains_key(&key));
}

#[test]
fn a_project_without_an_entry_moves_nothing_and_leaves_the_others_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let prefs = json!({
        "bom_overage": { OTHER: 700 },
        "bom_boards": { OTHER: 4 },
    });
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    assert!(!is_unsaved(&app));
    assert!(!app.document_state.projects[0].data.holds_bom_settings());
    let path = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&path);
    save(&mut app, id);
    assert!(recorder.is_untouched(), "no entry of this project to drop");
    assert_eq!(app.document_view.bom_overage.kept.len(), 1);
    assert_eq!(app.document_view.bom_boards.kept.len(), 1);
}

/// An override the project cannot take (a key it refuses, a value out of
/// range) is not moved, so the save must not drop it from the preferences:
/// the entry is rewritten to hold only those, and what could be moved is in
/// the project.
#[test]
fn an_entry_the_project_cannot_take_whole_stays_in_the_preferences() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let key = crate::bom_boards::project_key(&app.document_state.projects[0].path);
    let prefs = json!({
        "bom_overage": { key.clone(): { "lines": {
            "mpn:P-1": 500, "R9": 50, "mpn:Q-1": 999_999,
        } } },
        "bom_boards": { key.clone(): 25 },
    });
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(
        line_overages(&app),
        BTreeMap::from([("mpn:P-1".to_string(), 500)])
    );
    save(&mut app, id);
    let leftover = json!({ "lines": { "R9": 50, "mpn:Q-1": 999_999 } });
    assert_eq!(
        recorder.overage.lock().unwrap().last(),
        Some(&json!({ key.clone(): leftover.clone() })),
        "only what the project could not take stays"
    );
    assert_eq!(
        app.document_view.bom_overage.kept.get(&key),
        Some(&leftover)
    );
    // The Build quantity moved whole, so its entry goes.
    assert_eq!(recorder.boards.lock().unwrap().last(), Some(&json!({})));
    assert!(!app.document_view.bom_boards.kept.contains_key(&key));
}

/// The project's position in its General history: unchanged means no step.
fn position(app: &Signex, id: ProjectId) -> usize {
    app.document_state
        .general_history
        .get(&id)
        .map_or(0, |history| history.position())
}

/// Close and open the BOM Studio tab again.
fn reopen(app: &mut Signex, id: ProjectId) {
    app.document_view.bom_studio_tabs.remove(&id);
    let _ = app.open_bom_studio_tab(id);
}

fn line_edit(app: &mut Signex, id: ProjectId, line: &str, text: &str) {
    super::tests_data::send(
        app,
        id,
        super::msg::TabEvent::Sourcing(super::sourcing::SourcingEvent::LineOverageEdited {
            line: line.into(),
            text: text.into(),
        }),
    );
}

/// #3715 review: values the project cannot take, unreadable ones
/// included, stay in the preferences as leftovers; the save writes the
/// entry with only them, and a later open or session finds nothing to move.
#[test]
fn unreadable_and_refused_values_stay_as_leftovers_and_move_nothing_later() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let key = crate::bom_boards::project_key(&app.document_state.projects[0].path);
    let prefs = json!({
        "bom_overage": { key.clone(): { "project": "much", "lines": {
            "mpn:P-1": 500, "R9": 50, "x": "much",
        } } },
        "bom_boards": { key.clone(): "ten" },
    });
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(
        line_overages(&app),
        BTreeMap::from([("mpn:P-1".to_string(), 500)])
    );
    save(&mut app, id);
    let leftover = json!({ "project": "much", "lines": { "R9": 50, "x": "much" } });
    assert_eq!(
        recorder.overage.lock().unwrap().last(),
        Some(&json!({ key.clone(): leftover }))
    );
    assert!(
        recorder.boards.lock().unwrap().is_empty(),
        "an unreadable quantity stays as it is"
    );
    assert_eq!(
        app.document_view.bom_boards.kept.get(&key),
        Some(&json!("ten"))
    );
    // A new session on the preferences as written moves nothing.
    let written = json!({
        "bom_overage": recorder.overage.lock().unwrap().last().cloned(),
        "bom_boards": { key: "ten" },
    });
    let at = position(&app, id);
    let again = with_prefs(&mut app, &written);
    reopen(&mut app, id);
    assert_eq!(position(&app, id), at, "no step");
    assert!(!is_unsaved(&app));
    let path = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&path);
    save(&mut app, id);
    assert!(again.is_untouched(), "the leftovers are not rewritten");
}

/// #3715 review: after a partial move the person clears the moved line and
/// puts the overage back to the default, then saves. Nothing comes back on
/// a reopen or in a new session, and the leftovers stay in the preferences.
#[test]
fn a_value_cleared_after_a_partial_move_does_not_come_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let key = crate::bom_boards::project_key(&app.document_state.projects[0].path);
    let prefs = json!({
        "bom_overage": { key.clone(): { "project": 350, "lines": {
            "mpn:P-1": 500, "R9": 50,
        } } },
    });
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(app.document_state.projects[0].data.bom_overage(), 350);
    line_edit(&mut app, id, "mpn:P-1", " ");
    super::tests_data::send(
        &mut app,
        id,
        super::msg::TabEvent::OverageEdited("2".into()),
    );
    assert!(line_overages(&app).is_empty());
    assert!(!app.document_state.projects[0].data.holds_bom_overage());
    save(&mut app, id);
    let leftover = json!({ "lines": { "R9": 50 } });
    assert_eq!(
        recorder.overage.lock().unwrap().last(),
        Some(&json!({ key.clone(): leftover.clone() }))
    );
    // Reopened: nothing comes back.
    let at = position(&app, id);
    reopen(&mut app, id);
    assert_eq!(position(&app, id), at, "no step");
    assert!(line_overages(&app).is_empty());
    assert!(!app.document_state.projects[0].data.holds_bom_overage());
    // A new session on the preferences as written: nothing either.
    let written = json!({ "bom_overage": { key.clone(): leftover } });
    with_prefs(&mut app, &written);
    reopen(&mut app, id);
    assert_eq!(position(&app, id), at, "no step");
    assert!(!is_unsaved(&app));
    assert!(line_overages(&app).is_empty());
}

/// #3715 review: a Ctrl+Z that undoes the move, then a save, leaves the
/// preferences as they were; the next open moves the values again.
#[test]
fn an_undone_move_is_not_forgotten_by_a_save() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let (key, prefs) = kept_prefs(&app);
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    assert!(app.step_project_tab_history(id, true), "the move undone");
    let path = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&path);
    save(&mut app, id);
    assert!(recorder.is_untouched(), "prefs.json as it was");
    assert!(app.document_view.bom_overage.kept.contains_key(&key));
    assert!(app.document_view.bom_boards.kept.contains_key(&key));
    reopen(&mut app, id);
    let data = &app.document_state.projects[0].data;
    assert_eq!((data.bom_overage(), data.bom_build_quantity()), (350, 25));
    assert!(is_unsaved(&app), "moved again");
}

/// #3715 review: undoing a later edit leaves the move applied, so the save
/// drops the preferences; so does a redo of an undone move.
#[test]
fn an_applied_move_is_forgotten_after_undoing_a_later_edit_or_a_redo() {
    for redo in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let (mut app, id) = studio_in(tmp.path());
        let (key, prefs) = kept_prefs(&app);
        let recorder = with_prefs(&mut app, &prefs);
        let _ = app.open_bom_studio_tab(id);
        if redo {
            assert!(app.step_project_tab_history(id, true));
            assert!(app.step_project_tab_history(id, false));
        } else {
            super::tests_data::send(
                &mut app,
                id,
                super::msg::TabEvent::BuildQtyEdited("40".into()),
            );
            assert!(app.step_project_tab_history(id, true), "the edit undone");
        }
        save(&mut app, id);
        assert!(!recorder.is_untouched(), "redo {redo}");
        assert!(!app.document_view.bom_overage.kept.contains_key(&key));
        assert!(!app.document_view.bom_boards.kept.contains_key(&key));
    }
}

/// #3715 review: a read-only project (read from a newer minor) takes no
/// move: no step, nothing unsaved, the preferences kept.
#[test]
fn a_read_only_project_takes_no_move() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    app.document_state.projects[0]
        .data
        .unknown
        .newer_minor_source = Some("snxprj/1.99".into());
    let (key, prefs) = kept_prefs(&app);
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    assert!(!is_unsaved(&app));
    assert_eq!(app.project_tab_history_available(id), (false, false));
    assert!(!app.document_state.projects[0].data.holds_bom_settings());
    assert!(recorder.is_untouched());
    assert!(app.document_view.bom_overage.kept.contains_key(&key));
}

/// #3715 review: the move undone, a new edit that cuts it, then more edits
/// than the undo depth keeps: the save still leaves the preferences as they
/// were (a cut move is not taken for one the depth cap pushed off).
#[test]
fn a_cut_move_past_the_undo_depth_is_not_forgotten_by_a_save() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let (key, prefs) = kept_prefs(&app);
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    app.document_state
        .general_history
        .get_mut(&id)
        .expect("the move's history")
        .set_undo_depth(2);
    assert!(app.step_project_tab_history(id, true), "the move undone");
    // Each box in turn, so each edit is a step of its own.
    for n in 0..6 {
        let event = if n % 2 == 0 {
            super::msg::TabEvent::BuildQtyEdited(format!("{}", 40 + n))
        } else {
            super::msg::TabEvent::OverageEdited(format!("{n}"))
        };
        super::tests_data::send(&mut app, id, event);
    }
    save(&mut app, id);
    assert!(recorder.is_untouched(), "prefs.json as it was");
    assert!(app.document_view.bom_overage.kept.contains_key(&key));
    assert!(app.document_view.bom_boards.kept.contains_key(&key));
}

/// A project edit made through the app, as a person's would be.
fn edit_project(app: &mut Signex, id: ProjectId, command: signex_engine::ProjectBomCommand) {
    let refused = signex_i18n::ids::BOM_STUDIO_SETTING_REFUSED;
    assert_eq!(app.bom_project_edit(id, &command, refused), Some(true));
}

fn save_dirty(app: &mut Signex, id: ProjectId) {
    let path = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&path);
    save(app, id);
}

/// Open the BOM dialog on the project's sheet.
fn open_dialog(app: &mut Signex, dir: &std::path::Path) {
    let _ = app.update(Message::BomPreview(crate::app::BomPreviewMsg::Close));
    app.document_state.active_path = Some(dir.join("top.snxsch"));
    let _ = app.handle_bom_preview_open();
    assert!(app.document_view.bom_preview.is_some(), "the dialog opened");
}

/// #3715 review: the move skips a Build quantity the project holds, but
/// that value is an unsaved edit the person then undoes. The save holds no
/// quantity, so the preferences keep theirs, and the next open moves it.
#[test]
fn a_held_quantity_undone_before_the_save_keeps_the_preferences() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let key = crate::bom_boards::project_key(&app.document_state.projects[0].path);
    let recorder = with_prefs(&mut app, &json!({ "bom_boards": { key.clone(): 25 } }));
    edit_project(
        &mut app,
        id,
        signex_engine::ProjectBomCommand::SetBuildQuantity(10),
    );
    open_dialog(&mut app, tmp.path());
    assert_eq!(
        app.document_state.projects[0].data.bom_build_quantity(),
        10,
        "the project's value wins"
    );
    assert!(app.step_project_tab_history(id, true), "the edit undone");
    save_dirty(&mut app, id);
    assert!(recorder.is_untouched(), "the entry is not written");
    assert_eq!(
        app.document_view.bom_boards.kept.get(&key),
        Some(&json!(25))
    );
    open_dialog(&mut app, tmp.path());
    assert_eq!(app.document_state.projects[0].data.bom_build_quantity(), 25);
}

/// The same for a line's overage the project held when the tab opened.
#[test]
fn a_held_line_overage_undone_before_the_save_keeps_the_preferences() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let key = crate::bom_boards::project_key(&app.document_state.projects[0].path);
    let entry = json!({ "lines": { "mpn:P-1": 500 } });
    let recorder = with_prefs(
        &mut app,
        &json!({ "bom_overage": { key.clone(): entry.clone() } }),
    );
    let line = signex_engine::ProjectBomCommand::SetLineOverage {
        line: "mpn:P-1".into(),
        overage: Some(900),
    };
    edit_project(&mut app, id, line);
    let _ = app.open_bom_studio_tab(id);
    assert_eq!(
        line_overages(&app)["mpn:P-1"],
        900,
        "the project's value wins"
    );
    assert!(app.step_project_tab_history(id, true), "the edit undone");
    save_dirty(&mut app, id);
    assert!(recorder.is_untouched(), "the entry is not written");
    assert_eq!(app.document_view.bom_overage.kept.get(&key), Some(&entry));
    reopen(&mut app, id);
    assert_eq!(line_overages(&app)["mpn:P-1"], 500);
}

/// #3715 review: a preferences rewrite that fails leaves the entries as
/// they were, in memory too, says so in Messages, and a later save with a
/// working store cuts them.
#[test]
fn a_failed_preferences_write_is_retried_by_the_next_save() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(tmp.path());
    let (key, prefs) = kept_prefs(&app);
    let recorder = with_prefs(&mut app, &prefs);
    let _ = app.open_bom_studio_tab(id);
    let why = format!(
        "no room for {}",
        tmp.path().file_name().unwrap().to_string_lossy()
    );
    let before = crate::diagnostics::logged_count(&why);
    *recorder.failing.lock().unwrap() = Some(why.clone());
    save(&mut app, id);
    assert!(recorder.is_untouched());
    assert_eq!(
        app.document_view.bom_overage.kept.get(&key),
        prefs["bom_overage"].get(&key),
        "kept as read"
    );
    assert_eq!(
        app.document_view.bom_boards.kept.get(&key),
        prefs["bom_boards"].get(&key)
    );
    assert!(
        crate::diagnostics::logged_count(&why) > before,
        "Messages says why"
    );
    *recorder.failing.lock().unwrap() = None;
    save_dirty(&mut app, id);
    assert!(!app.document_view.bom_overage.kept.contains_key(&key));
    assert!(!app.document_view.bom_boards.kept.contains_key(&key));
    assert_eq!(
        recorder.boards.lock().unwrap().last(),
        Some(&json!({ OTHER: 4 }))
    );
}

/// Save project `id`, marked unsaved first, and deliver the save's
/// completion; what that starts (the preferences writes) is handed back,
/// not run, so another save can come before its writes land.
fn save_queued(app: &mut Signex, id: ProjectId) -> iced::Task<Message> {
    let path = app.document_state.projects[0].path.clone();
    app.document_state.mark_document_dirty(&path);
    let mut done = outputs(app.begin_project_save(id).expect("the save starts"));
    assert_eq!(done.len(), 1, "one completion");
    app.update(done.remove(0))
}

fn land(app: &mut Signex, writes: iced::Task<Message>) {
    crate::app::path_ops::settle_task(app, writes);
}

fn outcomes(recorder: &Recorder, outcomes: &[bool]) {
    let mut queued = recorder.outcomes.lock().unwrap();
    for &ok in outcomes {
        queued.push_back(if ok { Ok(()) } else { Err("disk full".into()) });
    }
}

/// A project in a temp dir with its preferences, kept alive together.
struct Overlap {
    _dir: tempfile::TempDir,
    app: Signex,
    id: ProjectId,
    key: String,
    recorder: Arc<Recorder>,
}

/// Save 1 drops the entry (the project holds an unsaved 10); the 10 is
/// undone and save 2 comes before save 1's write lands, so the 25 must go
/// back. `write_outcomes`: the writes, in order.
fn held_value_overlap(write_outcomes: &[bool]) -> Overlap {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(dir.path());
    let key = crate::bom_boards::project_key(&app.document_state.projects[0].path);
    let prefs = json!({ "bom_boards": { key.clone(): 25, OTHER: 4 } });
    let recorder = with_prefs(&mut app, &prefs);
    edit_project(
        &mut app,
        id,
        signex_engine::ProjectBomCommand::SetBuildQuantity(10),
    );
    open_dialog(&mut app, dir.path());
    let w1 = save_queued(&mut app, id);
    assert!(app.step_project_tab_history(id, true), "the 10 undone");
    let w2 = save_queued(&mut app, id);
    outcomes(&recorder, write_outcomes);
    land(&mut app, w1);
    land(&mut app, w2);
    Overlap {
        _dir: dir,
        app,
        id,
        key,
        recorder,
    }
}

/// Save 1 drops a moved entry; save 2, of the same content, comes before
/// that write lands. `write_outcomes`: the writes, in order.
fn same_cut_overlap(write_outcomes: &[bool]) -> Overlap {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(dir.path());
    let key = crate::bom_boards::project_key(&app.document_state.projects[0].path);
    let prefs = json!({ "bom_boards": { key.clone(): 25, OTHER: 4 } });
    let recorder = with_prefs(&mut app, &prefs);
    open_dialog(&mut app, dir.path());
    assert_eq!(app.document_state.projects[0].data.bom_build_quantity(), 25);
    let w1 = save_queued(&mut app, id);
    let w2 = save_queued(&mut app, id);
    outcomes(&recorder, write_outcomes);
    land(&mut app, w1);
    land(&mut app, w2);
    Overlap {
        _dir: dir,
        app,
        id,
        key,
        recorder,
    }
}

/// #3715 review: in the held-value overlap, save 1's write lands and save
/// 2's fails. The 25 is not lost: it is still owed, and the next save puts
/// it back.
#[test]
fn a_failed_second_write_of_overlapping_saves_is_retried() {
    let mut f = held_value_overlap(&[true, false]);
    assert_eq!(
        f.recorder.boards.lock().unwrap().last(),
        Some(&json!({ OTHER: 4 })),
        "save 1's write landed"
    );
    save_dirty(&mut f.app, f.id);
    let back = json!({ f.key.clone(): 25, OTHER: 4 });
    assert_eq!(f.recorder.boards.lock().unwrap().last(), Some(&back));
    assert_eq!(
        f.app.document_view.bom_boards.kept.get(&f.key),
        Some(&json!(25))
    );
}

/// #3715 review: both writes of the held-value overlap land: the
/// preferences and `kept` end as the last save left them.
#[test]
fn overlapping_saves_end_as_the_last_save() {
    let f = held_value_overlap(&[true, true]);
    let last = json!({ f.key.clone(): 25, OTHER: 4 });
    assert_eq!(f.recorder.boards.lock().unwrap().last(), Some(&last));
    assert_eq!(
        f.app.document_view.bom_boards.kept.get(&f.key),
        Some(&json!(25))
    );
}

/// #3715 review: save 2 finds save 1's cut still being written and must not
/// take it as landed. Both writes fail: the entry stays, in memory too, and
/// the next save cuts it.
#[test]
fn a_cut_still_being_written_is_not_taken_as_landed() {
    let mut f = same_cut_overlap(&[false, false]);
    assert!(f.recorder.boards.lock().unwrap().is_empty());
    assert_eq!(
        f.app.document_view.bom_boards.kept.get(&f.key),
        Some(&json!(25))
    );
    save_dirty(&mut f.app, f.id);
    assert_eq!(
        f.recorder.boards.lock().unwrap().last(),
        Some(&json!({ OTHER: 4 }))
    );
    assert!(!f.app.document_view.bom_boards.kept.contains_key(&f.key));
}

/// #3715 review: save 1's write fails and save 2's lands: the entry is cut.
#[test]
fn a_failed_first_write_is_made_good_by_the_second() {
    let f = same_cut_overlap(&[false, true]);
    assert_eq!(
        f.recorder.boards.lock().unwrap().last(),
        Some(&json!({ OTHER: 4 }))
    );
    assert!(!f.app.document_view.bom_boards.kept.contains_key(&f.key));
}

/// #3715 review: save 1 drops the entry while save 2, whose file lost the
/// held 10, is noted; then a BOM setting changes and nothing is saved
/// again. The 25 goes back into the preferences on save 2's bytes alone,
/// so the next launch still has it.
#[test]
fn a_held_value_a_noted_save_lost_goes_back_though_the_project_moved_on() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = studio_in(dir.path());
    let key = crate::bom_boards::project_key(&app.document_state.projects[0].path);
    let prefs = json!({ "bom_boards": { key.clone(): 25, OTHER: 4 } });
    let recorder = with_prefs(&mut app, &prefs);
    edit_project(
        &mut app,
        id,
        signex_engine::ProjectBomCommand::SetBuildQuantity(10),
    );
    open_dialog(&mut app, dir.path());
    let w1 = save_queued(&mut app, id);
    assert!(app.step_project_tab_history(id, true), "the 10 undone");
    let w2 = save_queued(&mut app, id);
    edit_project(
        &mut app,
        id,
        signex_engine::ProjectBomCommand::SetOverage(500),
    );
    land(&mut app, w1);
    land(&mut app, w2);
    let back = json!({ key.clone(): 25, OTHER: 4 });
    assert_eq!(recorder.boards.lock().unwrap().last(), Some(&back));
    assert_eq!(
        app.document_view.bom_boards.kept.get(&key),
        Some(&json!(25))
    );
    assert!(
        !app.document_view.bom_boards.moved.contains_key(&id),
        "unmarked: the next open moves it"
    );
}
