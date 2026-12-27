//! Reading the project's designator numbers for Next free, off the UI thread.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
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
}

impl PasteSeed {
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
            || self
                .document_state
                .settings
                .paste_designators
                .reads_project();
        if !needs {
            return None;
        }
        let target = request.path.clone()?;
        let plan =
            crate::app::project_sheets::plan_project_sheets_for(&self.document_state, &target);
        let request = request.clone();
        Some(Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || PasteSeed::of(&plan.assemble()))
                    .await
                    .unwrap_or_else(|error| PasteSeed {
                        failed: true,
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

#[cfg(test)]
mod tests {
    use super::*;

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
