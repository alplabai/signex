//! Per-project path-key rules, probed once per loaded project (#694).
//!
//! The probe is disk IO, so it runs on a worker thread started where the
//! project is loaded and reports back with `ProjectMsg::CaseProbed`; `update`
//! only stores the answer on `LoadedProject::case_fold`. Until it arrives (and
//! when it cannot decide) the project keys paths by the host default.
//!
//! The fallback here (host default, warned) deliberately differs from
//! `volume_case`'s identity probe, which answers "ignores case" when it cannot
//! decide: a wrong KEY only mis-stitches a netlist and is reported, whereas a
//! wrong IDENTITY could discard another project's unsaved sheet, so identity
//! takes the data-loss-safe side.
//!
//! One fold per project: whoever picks the project reads `case_fold` once and
//! passes it down; nothing downstream re-derives it from a path. The probe
//! itself is started in `app/handlers/document_files/dir_case.rs`.

use std::path::Path;

use super::{CaseFold, DocumentState, LoadedProject, ProjectId};
use crate::app::core::dir_case::{FoldAnswer, IdentityRule};
use crate::app::core::project::paths::{path_is_under, path_key_with};

pub use crate::app::core::case_probe::CaseProbeOutcome;

/// The one answer for a directory nobody could decide: its case variants are
/// one file. Two documents for one file can lose edits; one document for two
/// files only costs a tab.
pub(crate) fn undecided_identity_fold() -> CaseFold {
    CaseFold::from_probe(true)
}

/// The Messages-panel line for a project whose volume could not be probed:
/// the reason first, the path last, since the panel truncates near 157 bytes.
pub(crate) fn undecided_message(
    outcome: &CaseProbeOutcome,
    project_dir: &Path,
    assumed: CaseFold,
) -> String {
    let assumed = if assumed.fold_case {
        "case-insensitive"
    } else {
        "case-sensitive"
    };
    let reason = match outcome {
        CaseProbeOutcome::Failed(error) => format!("Volume check failed ({error})"),
        CaseProbeOutcome::StatFailed(error) => {
            format!("Could not tell if this volume ignores case ({error})")
        }
        _ => "Could not tell if this volume ignores case".to_string(),
    };
    format!("{reason}; assuming {assumed}: {}", project_dir.display())
}

/// The key rules of `project`, or the host default for no project (a loose
/// document). The one place a caller that already picked its project reads
/// the fold.
pub(crate) fn fold_of(project: Option<&LoadedProject>) -> CaseFold {
    project.map_or_else(CaseFold::host_default, |p| p.case_fold)
}

/// The one of `projects` whose directory holds `path`; the deepest one when
/// directories nest (the inner volume is the one the file lives on). An
/// empty dir would claim every path, so it is skipped.
pub(crate) fn project_owning<'a>(
    projects: &'a [LoadedProject],
    path: &Path,
) -> Option<&'a LoadedProject> {
    projects
        .iter()
        .filter(|p| !p.dir().as_os_str().is_empty() && path_is_under(path, p.dir(), p.case_fold))
        .max_by_key(|p| p.dir().components().count())
}

impl DocumentState {
    /// [`project_owning`] of the open projects.
    pub(crate) fn project_owning(&self, path: &Path) -> Option<&LoadedProject> {
        project_owning(&self.projects, path)
    }

    /// The volume rule of the project that owns `path`. A loose document has
    /// no probe, so it keys by the host default.
    pub(crate) fn fold_for_path(&self, path: &Path) -> CaseFold {
        fold_of(self.project_owning(path))
    }

    /// Would moving the document at `from` to `to` meet one of `held`? Paths
    /// compare by keys under the case rule of the project that owns `to`, as
    /// `free_diagram_path` does, so on a volume that ignores case a held
    /// "Spare" meets "spare". Only the moving document itself is left out, so
    /// a case-only rename goes ahead, but another document held at a spelling
    /// of `to` is still met. The rename clash checks ask it when a rename
    /// starts and when it lands (#4372).
    pub(crate) fn rename_meets_held<'a>(
        &self,
        held: impl IntoIterator<Item = &'a Path>,
        from: &Path,
        to: &Path,
    ) -> bool {
        let fold = self.fold_for_path(to);
        let to = path_key_with(to, fold);
        (held.into_iter()).any(|path| path != from && path_key_with(path, fold) == to)
    }

    /// Store a probe answer on project `id`; true when it CHANGED the fold, so
    /// the caller knows derived net-class styling and navigator state is stale.
    ///
    /// The first answer for a project wins, which is also what makes the
    /// fallback warning fire at most once per project. An undecided probe
    /// keeps the host default and says so in the Messages panel. A project
    /// closed while the worker ran is ignored.
    pub(crate) fn apply_case_probe(&mut self, id: ProjectId, outcome: CaseProbeOutcome) -> bool {
        let Some(project) = self.projects.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        if std::mem::replace(&mut project.case_probed, true) {
            return false;
        }
        let before = project.case_fold;
        match outcome {
            CaseProbeOutcome::Decided(ignores) => {
                project.case_fold = CaseFold::from_probe(ignores);
                project.case_decided = true;
            }
            undecided => {
                project.case_fold = CaseFold::host_default();
                crate::diagnostics::log_warning(undecided_message(
                    &undecided,
                    project.dir(),
                    project.case_fold,
                ));
            }
        }
        project.case_fold != before
    }

    /// The key rules for project `id`; the host default when it is not loaded.
    pub(crate) fn fold_for_project(&self, id: ProjectId) -> CaseFold {
        fold_of(self.project_by_id(id))
    }

    /// The one lookup behind every identity answer: the owning project's
    /// rule once its own probe decided, else the directory's probe.
    pub(crate) fn identity_rule(&self, path: &Path) -> IdentityRule {
        if let Some(project) = self.project_owning(path)
            && project.case_decided
        {
            return IdentityRule::Decided(project.case_fold);
        }
        let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) else {
            return IdentityRule::Assumed;
        };
        match self.dir_case.answer(dir) {
            None => IdentityRule::Unknown,
            Some(CaseProbeOutcome::Decided(ignores_case)) => {
                IdentityRule::Decided(CaseFold::from_probe(*ignores_case))
            }
            // Same fact as `undecided_identity_fold()`, which the Assumed
            // arm of `Signex::identity_answer` and `identity_decision` returns.
            Some(_) => IdentityRule::Assumed,
        }
    }

    /// The rule that says whether two spellings of `path` are one file, and
    /// whether a probe decided it; see [`crate::app::Signex::identity_decision`].
    pub(crate) fn identity_decision(&self, path: &Path) -> FoldAnswer {
        match self.identity_rule(path) {
            IdentityRule::Decided(fold) => FoldAnswer {
                fold,
                decided: true,
            },
            _ => FoldAnswer {
                fold: undecided_identity_fold(),
                decided: false,
            },
        }
    }

    /// The key every spelling of one document's file shares under the
    /// identity rule ([`crate::app::Signex::identity_fold_for`]).
    pub(crate) fn document_path_key(&self, path: &Path) -> String {
        path_key_with(path, self.identity_decision(path).fold)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use signex_types::project::{ProjectData, SheetEntry};

    use super::*;
    use crate::app::state::LoadedProject;
    use crate::app::state::scope::project_owning_sheet;

    fn state_with_project(dir: &str, listed: &str) -> (DocumentState, ProjectId) {
        let (mut app, _task) = crate::app::Signex::new();
        let id = app.document_state.mint_project_id();
        app.document_state.projects.push(LoadedProject {
            id,
            path: PathBuf::from(dir).join("P.snxprj"),
            data: ProjectData {
                document_id: None,
                description: None,
                name: "P".to_string(),
                dir: dir.to_string(),
                schematic_root: Some(listed.to_string()),
                pcb_file: None,
                sheets: vec![SheetEntry {
                    name: listed.to_string(),
                    filename: listed.to_string(),
                    symbols_count: 0,
                    wires_count: 0,
                    labels_count: 0,
                    unknown: Default::default(),
                }],
                variant_definitions: Vec::new(),
                active_variant: None,
                variant_settings: Default::default(),
                libraries: Vec::new(),
                enable_git: false,
                net_classes: Vec::new(),
                rules: None,
                annotation: None,
                schematic_defaults: Default::default(),
                project_defaults: Default::default(),
                agent_journal: Default::default(),
                schematic_design: Default::default(),
                fab_outputs: None,
                router_tool_diameter: None,
                bom_alternates: Vec::new(),
                layout: None,
                extensions: Default::default(),
                lib_symbols: Default::default(),
                requirements: Default::default(),
                parameters: Default::default(),
                unknown: Default::default(),
            },
            pending_libraries: HashMap::new(),
            case_fold: CaseFold::default(),
            case_probed: false,
            case_decided: false,
        });
        (app.document_state, id)
    }

    fn warnings_naming(caught: &crate::test_scope::OwnLines, marker: &str) -> usize {
        caught.count(marker)
    }

    #[test]
    fn an_undecidable_probe_falls_back_to_the_host_default_and_warns_once() {
        let dir = "/w/undecidable-694-fallback";
        // The probe answer is applied by direct calls, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        let (mut ds, id) = state_with_project(dir, "Top.snxsch");
        ds.projects[0].case_fold = CaseFold::from_probe(!CaseFold::host_default().fold_case);

        let changed = ds.apply_case_probe(id, CaseProbeOutcome::Undecided);
        // A repeated answer for the same project is ignored, warning included.
        let again = ds.apply_case_probe(id, CaseProbeOutcome::Undecided);

        assert!(
            changed,
            "the stand-in fold was replaced by the host default"
        );
        assert!(!again);
        assert_eq!(ds.fold_for_project(id), CaseFold::host_default());
        assert_eq!(
            warnings_naming(&caught, dir),
            1,
            "exactly one warning for the project"
        );
        let message = undecided_message(
            &CaseProbeOutcome::Undecided,
            Path::new(dir),
            CaseFold::host_default(),
        );
        assert!(
            message.find("Could not tell").unwrap() < message.find(dir).unwrap(),
            "reason first, path last: {message}"
        );
    }

    #[test]
    fn a_failed_worker_says_so_instead_of_claiming_it_could_not_tell() {
        let message = undecided_message(
            &CaseProbeOutcome::Failed("task 7 panicked".to_string()),
            Path::new("/w/p"),
            CaseFold::host_default(),
        );

        assert!(
            message.starts_with("Volume check failed (task 7 panicked)"),
            "{message}"
        );
        assert!(!message.contains("Could not tell"), "{message}");
    }

    #[test]
    fn a_failed_stat_names_its_reason_in_the_undecided_warning() {
        let message = undecided_message(
            &CaseProbeOutcome::StatFailed("stat failed: Permission denied".to_string()),
            Path::new("/w/p"),
            CaseFold::host_default(),
        );

        assert!(
            message.contains("stat failed: Permission denied"),
            "{message}"
        );
        assert!(message.find("stat failed").unwrap() < message.find("/w/p").unwrap());
    }

    #[test]
    fn a_decided_probe_is_stored_once_without_a_warning() {
        let dir = "/w/decided-694-no-warning";
        // The probe answer is applied by direct calls, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        let (mut ds, id) = state_with_project(dir, "Top.snxsch");

        ds.apply_case_probe(id, CaseProbeOutcome::Decided(true));
        let second = ds.apply_case_probe(id, CaseProbeOutcome::Decided(false));

        assert!(!second, "the first answer wins");
        assert!(ds.fold_for_project(id).fold_case);
        assert_eq!(warnings_naming(&caught, dir), 0);
    }

    #[test]
    fn a_probe_for_an_unknown_project_is_ignored() {
        let (mut ds, _id) = state_with_project("/w/known-694", "Top.snxsch");
        let before = ds.projects[0].case_fold;

        assert!(!ds.apply_case_probe(ProjectId::test_id(9999), CaseProbeOutcome::Decided(true)));
        assert_eq!(ds.projects[0].case_fold, before);
    }

    #[test]
    fn ownership_follows_the_projects_probed_case_rule() {
        let (mut ds, _id) = state_with_project("/w/own-694", "Top.snxsch");
        let id = ds.projects[0].id;
        let spelled_differently = PathBuf::from("/w/own-694/TOP.snxsch");

        ds.projects[0].case_fold = CaseFold::from_probe(true);
        let insensitive =
            project_owning_sheet(&ds.projects, &HashMap::new(), &spelled_differently).map(|p| p.id);
        ds.projects[0].case_fold = CaseFold::from_probe(false);
        let sensitive =
            project_owning_sheet(&ds.projects, &HashMap::new(), &spelled_differently).map(|p| p.id);

        assert_eq!(
            insensitive,
            Some(id),
            "one file on a case-insensitive volume"
        );
        assert_eq!(sensitive, None, "a different file on a case-sensitive one");
    }

    #[test]
    fn a_direct_listing_beats_a_hierarchical_claim_across_different_folds() {
        // P1 (case-insensitive) lists `a.snxsch`, which references `s.snxsch`.
        // P2 (case-sensitive) lists `s.snxsch` itself. P2 owns it.
        let (mut ds, _p1) = state_with_project("/w/p1-694", "a.snxsch");
        let (other, _p2) = state_with_project("/w/p2-694", "s.snxsch");
        let mut second = other.projects[0].clone();
        second.id = ds.mint_project_id();
        second.case_fold = CaseFold::from_probe(false);
        ds.projects[0].case_fold = CaseFold::from_probe(true);
        ds.projects.push(second);
        let refs = HashMap::from([(
            PathBuf::from("/w/p1-694/a.snxsch"),
            vec!["../p2-694/s.snxsch".to_string()],
        )]);

        let owner = project_owning_sheet(&ds.projects, &refs, Path::new("/w/p2-694/s.snxsch"));

        assert_eq!(
            owner.map(|p| p.dir().to_path_buf()),
            Some(PathBuf::from("/w/p2-694"))
        );
    }

    #[test]
    fn a_folding_map_cannot_attribute_a_different_file_to_a_case_sensitive_project() {
        // P1 folds case; P2 does not. P2's `top` references `Sub.snxsch`, and
        // an unlisted, DIFFERENT `/p2/sub.snxsch` is open: P2 does not own it.
        let (mut ds, _p1) = state_with_project("/w/p1-694b", "a.snxsch");
        let (other, _p2) = state_with_project("/w/p2-694b", "top.snxsch");
        let mut second = other.projects[0].clone();
        second.id = ds.mint_project_id();
        second.case_fold = CaseFold::from_probe(false);
        ds.projects[0].case_fold = CaseFold::from_probe(true);
        ds.projects.push(second);
        let refs = HashMap::from([(
            PathBuf::from("/w/p2-694b/top.snxsch"),
            vec!["Sub.snxsch".to_string()],
        )]);

        let owner = project_owning_sheet(&ds.projects, &refs, Path::new("/w/p2-694b/sub.snxsch"));

        assert!(
            owner.is_none(),
            "{:?}",
            owner.map(|p| p.dir().to_path_buf())
        );

        // User-visible: the focused sheet is loose, not another project's page.
        let loose = PathBuf::from("/w/p2-694b/sub.snxsch");
        let sheet = crate::app::handlers::menu::export::tests::sheet_with_net("R1", "N", &[]);
        crate::app::handlers::menu::export::tests::open_with(&mut ds, &loose, sheet);
        ds.active_path = Some(loose.clone());
        assert_eq!(ds.unowned_engine_paths(), vec![loose]);
        assert!(ds.active_document_project().is_none());
    }
}
