//! Reading the project's designator numbers for Next free, off the UI thread.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::RenderTranslatable;
use signex_types::designator::seed_counters;

use crate::app::project_sheets::ProjectSheetSet;
use crate::app::state::PasteCounters;
use crate::app::{EditMsg, Message, PasteIntent, PasteRequest, Signex};

/// What the numbering read found.
#[derive(Debug, Default)]
pub struct PasteSeed {
    /// The highest number in use per prefix, across every project sheet.
    pub counters: HashMap<String, u32>,
    /// Every numbered designator in use across the project sheets.
    pub used: HashSet<String>,
    /// Every net name the project sheets write (#2744).
    pub net_names: HashSet<String>,
    /// Sheets that exist but could not be read, with why.
    pub unreadable: Vec<(PathBuf, String)>,
    /// Every sheet whose net names are unknown (`app::unread_sheets`): those
    /// and the missing or refused files a sheet symbol places.
    pub unread_sheets: Vec<PathBuf>,
    /// The read itself did not finish; `counters` says nothing.
    pub failed: bool,
    /// In a headless run, why the paste is refused whole: the project has a
    /// sheet outside the run's folders, so nothing was counted.
    pub outside: Option<String>,
}

impl PasteSeed {
    /// Read the project `plan` names and what it holds for a paste,
    /// keeping to a headless run's folders (`run`). Runs on a worker.
    pub(crate) fn read(
        plan: &crate::app::project_sheets::ProjectSheetPlan,
        run: Option<&crate::app::agent::RunFolders>,
    ) -> Self {
        match plan.assemble_within(run) {
            Ok(set) => Self::of(&set),
            Err(why) => Self {
                failed: true,
                outside: Some(why),
                ..Self::default()
            },
        }
    }

    /// What `set`, the project's sheets as read, holds for a paste.
    pub(crate) fn of(set: &ProjectSheetSet) -> Self {
        let references = || {
            set.sheets
                .values()
                .flat_map(|sheet| sheet.symbols.iter())
                .filter(|s| !s.is_power && !s.reference.starts_with('#'))
                .map(|s| s.reference.as_str())
        };
        Self {
            failed: false,
            outside: None,
            counters: seed_counters(references()),
            used: references().map(|r| r.trim().to_owned()).collect(),
            net_names: set
                .sheets
                .values()
                .flat_map(signex_net::sheet_net_names)
                .map(str::to_owned)
                .collect(),
            unreadable: set.unreadable.clone(),
            unread_sheets: crate::app::unread_sheets::unread_sheets(set),
        }
    }

    /// Every sheet whose net names are unknown, each once, sorted: the
    /// unreadable ones and [`Self::unread_sheets`].
    pub(crate) fn sheets_unread(&self) -> Vec<PathBuf> {
        let mut sheets: Vec<PathBuf> = self
            .unreadable
            .iter()
            .map(|(path, _)| path.clone())
            .chain(self.unread_sheets.iter().cloned())
            .collect();
        sheets.sort();
        sheets.dedup();
        sheets
    }

    /// Name in the Messages panel each sheet that could not be counted.
    pub(crate) fn report_unreadable(&self) {
        for (path, why) in &self.unreadable {
            crate::diagnostics::log_warning(format!(
                "Designators on paste: {} could not be read ({why}), so its designators and net names are not counted.",
                path.display()
            ));
        }
    }
}

impl Signex {
    /// The task that reads the numbers `request` will hand out from, or
    /// `None` when its numbering needs none (Keep and Reset) or there is no
    /// sheet. Paste Array reads them only when its dialog opens on Next free;
    /// a later choice of Next free asks for them with `ArraySeed`.
    pub(crate) fn paste_seed_task(&self, request: &PasteRequest) -> Option<Task<Message>> {
        // The Smart Paste dialog offers Next free whatever the preference.
        let needs = request.intent == PasteIntent::ArraySeed
            || (request.intent == PasteIntent::SmartPaste
                && self.smart_paste_opens_dialog(request))
            || self.ui_state.paste_designators.reads_project();
        if !needs {
            return None;
        }
        let target = request.path.clone()?;
        let plan =
            crate::app::project_sheets::plan_project_sheets_for(&self.document_state, &target);
        let request = request.clone();
        let run = self.run_folders().cloned();
        Some(Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || PasteSeed::read(&plan, run.as_ref()))
                    .await
                    .unwrap_or_else(|error| PasteSeed {
                        failed: true,
                        outside: None,
                        counters: HashMap::new(),
                        used: HashSet::new(),
                        net_names: HashSet::new(),
                        unreadable: vec![(target, format!("the numbering task failed: {error}"))],
                        unread_sheets: Vec::new(),
                    })
            },
            move |seed| {
                Message::Edit(EditMsg::PasteCountersSeeded {
                    request: request.clone(),
                    seed: Arc::new(seed),
                })
            },
        ))
    }

    /// A headless run refused a paste or a design block whole: its project
    /// has a sheet outside the run's folders (`why`). Nothing is placed or
    /// counted; the notice says why.
    pub(crate) fn refuse_paste_outside_run(&mut self, why: &str) {
        refuse_paste_outside_run(self, why)
    }

    /// Keep the numbers for the commits that follow, and name any sheet that
    /// could not be counted.
    pub(crate) fn store_paste_seed(&mut self, request: &PasteRequest, seed: &PasteSeed) {
        seed.report_unreadable();
        // Kept for a failed read too: its net names are just as unknown.
        self.interaction_state.paste_unread_sheets = request
            .path
            .clone()
            .map(|target| (target, seed.sheets_unread()));
        if let Some(target) = request.path.clone() {
            self.keep_paste_counters(target, seed);
        }
    }

    /// Keep `seed`'s numbers for the pastes onto `target` that follow; a
    /// design block read brings them too (#3552). A read that did not
    /// finish has no numbers: what an earlier read stored for this sheet
    /// stays, as it can only skip numbers.
    pub(crate) fn keep_paste_counters(&mut self, target: PathBuf, seed: &PasteSeed) {
        if seed.failed {
            return;
        }
        self.interaction_state.paste_counters = Some(PasteCounters {
            target,
            counters: seed.counters.clone(),
            used: seed.used.clone(),
            net_names: seed.net_names.clone(),
        });
    }
}

fn refuse_paste_outside_run(app: &mut Signex, why: &str) {
    let detail = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_RUN_REFUSED)
        .arg("label", "Paste")
        .arg("reason", why);
    crate::diagnostics::log_warning(detail.render_en_us());
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::new(
        signex_i18n::ids::NOTICE_PASTE_FAILED,
        detail,
    ));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::app::agent::RunFolders;
    use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
    use crate::app::handlers::menu::export::tests::sheet_with_net;
    use crate::app::project_sheets::ProjectSheetPlan;
    use crate::app::state::CaseFold;

    fn request(path: &str) -> PasteRequest {
        PasteRequest {
            intent: PasteIntent::Paste,
            epoch: 0,
            path: Some(PathBuf::from(path)),
            dialog: 0,
            from_agent: false,
        }
    }

    #[test]
    fn a_failed_read_keeps_the_numbers_an_earlier_read_stored() {
        let (mut app, _task) = Signex::new();
        let good = PasteSeed {
            counters: HashMap::from([("R".to_owned(), 4)]),
            ..PasteSeed::default()
        };
        app.store_paste_seed(&request("a.snxsch"), &good);
        let failed = PasteSeed {
            failed: true,
            unreadable: vec![(
                PathBuf::from("a.snxsch"),
                "the numbering task failed".into(),
            )],
            ..PasteSeed::default()
        };
        app.store_paste_seed(&request("a.snxsch"), &failed);
        let kept = app.interaction_state.paste_counters.as_ref().unwrap();
        assert_eq!(kept.counters.get("R"), Some(&4));
    }

    /// #2744: a missing or refused file a symbol places counts with the
    /// unreadable ones, each named once.
    #[test]
    fn placed_missing_and_refused_sheets_are_kept_for_smart_paste() {
        let (mut app, _task) = Signex::new();
        let (bad, gone) = (PathBuf::from("bad.snxsch"), PathBuf::from("gone.snxsch"));
        let seed = PasteSeed {
            unreadable: vec![(bad.clone(), "garbled".into())],
            unread_sheets: vec![bad.clone(), gone.clone()],
            ..PasteSeed::default()
        };
        app.store_paste_seed(&request("a.snxsch"), &seed);
        assert_eq!(
            app.interaction_state.paste_unread_sheets,
            Some((PathBuf::from("a.snxsch"), vec![bad, gone]))
        );
    }

    /// The open root `/w/top.snxsch` (R1, net `NET`) of a project whose
    /// child `z.snxsch` is closed, as a read plans it.
    fn plan_with_a_closed_child() -> ProjectSheetPlan {
        let root = PathBuf::from("/w/top.snxsch");
        let sheet = sheet_with_net("R1", "NET", &["z.snxsch"]);
        let open = HashMap::from([(root.clone(), sheet)]);
        ProjectSheetPlan::for_test(open, root, CaseFold::host_default())
    }

    /// A headless run's seed read that meets a sheet outside the run's
    /// folders counts nothing and says why; one whose folders hold every
    /// sheet counts as before.
    #[test]
    fn a_seed_meeting_a_sheet_outside_the_run_counts_nothing() {
        let plan = plan_with_a_closed_child();
        let outside = RunFolders::new(|path: &Path| !path.ends_with("z.snxsch"));
        let every = RunFolders::new(|_: &Path| true);

        let refused = PasteSeed::read(&plan, Some(&outside));
        let held = PasteSeed::read(&plan, Some(&every));

        let why = refused.outside.as_deref().unwrap_or_default();
        assert!(why.contains("z.snxsch is outside the folders"), "{why}");
        assert!(refused.failed);
        assert!(refused.used.is_empty() && refused.counters.is_empty());
        assert!(refused.net_names.is_empty());
        assert_eq!(held.outside, None);
        assert!(held.used.contains("R1"), "{:?}", held.used);
    }

    /// A paste whose seed was refused for a sheet outside the run places
    /// nothing, keeps no numbers and changes no open sheet; the notice says
    /// why.
    #[test]
    fn a_paste_seeded_outside_the_run_is_refused_and_changes_nothing() {
        let (mut app, _task) = Signex::new();
        let path = PathBuf::from("/w/top.snxsch");
        add_sheet_with(&mut app, &path, sheet_with_net("R1", "NET", &[]));
        let mut paste = request("/w/top.snxsch");
        paste.epoch = app.interaction_state.placement_epoch;
        let why = "/w/z.snxsch is outside the folders this run was given";
        let seed = PasteSeed {
            failed: true,
            outside: Some(why.to_owned()),
            ..PasteSeed::default()
        };
        let before = app.document_state.open_documents_snapshot();

        let _ = app.handle_paste_counters_seeded(paste, &seed);

        assert_eq!(app.document_state.open_documents_snapshot(), before);
        assert!(app.interaction_state.paste_counters.is_none());
        let notice = app.document_view.error_notice.as_ref().expect("a notice");
        let detail = notice.detail.render_en_us();
        assert!(detail.contains(why), "{detail}");
    }

    /// #2744: an unread sheet is remembered for Smart Paste, also when the
    /// read did not finish, and a clean read clears it.
    #[test]
    fn the_unread_sheets_of_the_last_read_are_kept_for_smart_paste() {
        let (mut app, _task) = Signex::new();
        let target = PathBuf::from("a.snxsch");
        let bad = PathBuf::from("bad.snxsch");
        for failed in [false, true] {
            let seed = PasteSeed {
                failed,
                unreadable: vec![(bad.clone(), "garbled".into())],
                ..PasteSeed::default()
            };
            app.store_paste_seed(&request("a.snxsch"), &seed);
            assert_eq!(
                app.interaction_state.paste_unread_sheets,
                Some((target.clone(), vec![bad.clone()]))
            );
        }
        app.store_paste_seed(&request("a.snxsch"), &PasteSeed::default());
        assert_eq!(
            app.interaction_state.paste_unread_sheets,
            Some((target, Vec::new()))
        );
    }
}
