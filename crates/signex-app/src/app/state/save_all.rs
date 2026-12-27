//! What a Save All decides (#859), as core operations of [`DocumentState`]:
//! which files it writes, each file once whatever its spelling, what is not
//! decided yet, what stayed unsaved and why, and whether the close, quit or
//! branch switch behind it may go on. The app side, which runs the writes and
//! what follows, is `handlers/dock/project_navigation/save_all.rs`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;

use super::DocumentState;
use super::document_kinds::document_kinds;
use super::project_case::{CaseProbeOutcome, undecided_identity_fold, undecided_message};
use super::scope::{CaseFold, path_key_with};
use super::sheet_refs::{SheetRefs, file_label};
use crate::app::core::editor_address::EditorAddress;
use crate::app::handlers::document_files::FoldAnswer;
use crate::app::state::ProjectId;

/// The reason Save All records for a spelling it kept unsaved.
const CASE_RULE_UNKNOWN_REASON: &str = "folder case rule unknown, save it separately";

/// The reason Save All gives for a write that stopped without a result.
pub(crate) const WRITE_STOPPED_REASON: &str = "its save stopped unexpectedly; save it again";

/// The reason for a file still unsaved that recorded none.
const CHANGED_MEANWHILE_REASON: &str =
    "it changed while it was being saved, or a save of it is still running";

/// What a Save All does once every write it started has completed.
#[derive(Debug, Clone)]
pub enum SaveAllNext {
    /// Close the project; the tail of `ProjectCloseChoice::SaveAll`.
    CloseProject {
        project_id: ProjectId,
        sheet_refs: Box<SheetRefs>,
        kept_paths: Vec<PathBuf>,
    },
    /// Close the main window; the tail of the app-quit Save All.
    Quit,
    /// Close a library; the tail of the close-library Save All.
    CloseLibrary { library_path: PathBuf },
    /// File ▸ Save All: report the outcome and do nothing else.
    Nothing,
    /// Run the branch switch Save and switch asked for: the GUI holds the
    /// request under this ticket (`ProjectGitState::take_saving`).
    SwitchBranch(u64),
    /// Exclude a document from its project: the tail of the Exclude prompt's
    /// Save: the GUI holds the prompt as it stood when Save was chosen under
    /// this ticket (`ExcludeSaves::take`).
    ExcludeFromProject(u64),
}

/// A Save All whose loose documents' volumes have been probed off-thread;
/// it is started, with `probes`, when this message arrives (#1216).
#[derive(Debug, Clone)]
pub struct SaveAllPlan {
    pub context: String,
    /// Who asked: every save of the pass carries it, also after the probe.
    pub asked_by: Subject,
    pub paths: Vec<PathBuf>,
    pub rows: Vec<EditorAddress>,
    pub next: SaveAllNext,
    /// Directory -> whether its volume ignores case, for every directory
    /// the probe could decide. An undecided one is absent.
    pub probes: HashMap<PathBuf, bool>,
    /// The directories the probe could not decide, with its answer; the
    /// Save All reports each from `update` and falls back to the host rule.
    pub undecided: Vec<(PathBuf, CaseProbeOutcome)>,
}

/// The tail of a Save All, sent when its writes have completed.
#[derive(Debug, Clone)]
pub struct SaveAllSettle {
    pub next: SaveAllNext,
    /// Files and rows the Save All started, a file held under several
    /// spellings counted once.
    pub items: usize,
    /// The dirty files the Save All wrote; any still dirty did not save.
    pub paths: Vec<PathBuf>,
    /// `(label, reason)` of what already failed before a write started
    /// (Component Preview rows).
    pub failed: Vec<(String, String)>,
    /// The Component Preview rows the Save All started: those whose write
    /// ran off-thread report a failure into `LibraryState::batch_row_failures`.
    pub rows: Vec<EditorAddress>,
    /// This Save All's id, the key of its rows' entries in
    /// `LibraryState::batch_row_failures`.
    pub batch: u64,
    /// Files held under several case-variant spellings: the spelling that
    /// was written, and the others it stands for. The others' dirty markers
    /// go once the written one is clean.
    pub case_variants: Vec<CaseVariants>,
    /// The writes whose task panicked instead of reporting (#2269). Their
    /// completions never arrive, so the settle fails each one itself.
    pub stopped: Vec<SaveAllWrite>,
}

/// What one Save All write saves, so a write that stops without a result
/// can be failed the way its own completion would fail it.
#[derive(Debug, Clone, PartialEq)]
pub enum SaveAllWrite {
    /// A document file. `generation` is the save stamp of the symbol or
    /// footprint editor the write snapshotted; `None` for other documents.
    File {
        path: PathBuf,
        generation: Option<u64>,
    },
    /// A Component Preview row.
    Row(EditorAddress),
}

/// A file held under several case-variant spellings: the one written and
/// the others it stands for, each pinned as it was when the write began.
#[derive(Debug, Clone)]
pub struct CaseVariants {
    pub written: PathBuf,
    pub others: Vec<PinnedSpelling>,
}

/// A spelling's state when a write began. One edited since (its engine
/// revision moved) is not on disk, so its dirty marker stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedSpelling {
    pub path: PathBuf,
    pub revision: u64,
}

/// What a running Save All pass began so far.
#[derive(Debug, Default)]
pub(crate) struct SaveAllPass {
    /// The files reached, by the key all spellings of one file share.
    pub(crate) files: HashSet<String>,
    pub(crate) case_variants: Vec<CaseVariants>,
}

/// One file of a Save All.
#[derive(Debug)]
pub(crate) struct SaveAllFile {
    /// Every spelling it is held under.
    held: Vec<PathBuf>,
    /// The spelling to write.
    pub(crate) target: PathBuf,
    /// Whether a probe decided that the spellings are one file.
    is_decided: bool,
}

/// How a Save All ended.
#[derive(Debug)]
pub(crate) enum SaveAllEnd {
    /// Everything it was asked to write is written: what follows may go on.
    Saved {
        next: SaveAllNext,
        items: usize,
        rows: Vec<EditorAddress>,
    },
    /// `(name, reason)` of each file and row still unsaved: what follows
    /// does not go on.
    Kept {
        next: SaveAllNext,
        failed: Vec<(String, String)>,
    },
}

impl DocumentState {
    /// The distinct parent directories of the paths no open project owns.
    pub(crate) fn loose_parent_dirs(&self, paths: &[PathBuf]) -> Vec<PathBuf> {
        let mut dirs: Vec<_> = paths
            .iter()
            .filter(|path| self.project_owning(path).is_none())
            .filter_map(|path| path.parent())
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .collect();
        dirs.sort();
        dirs.dedup();
        dirs
    }

    /// Store the directory probes a Save All just ran, so its writes decide
    /// identity through [`Self::identity_decision`] like open and Ctrl+S.
    /// The Messages lines of the undecided ones not reported before.
    pub(crate) fn record_save_all_probes(
        &mut self,
        decided: &HashMap<PathBuf, bool>,
        undecided: &[(PathBuf, CaseProbeOutcome)],
    ) -> Vec<String> {
        for (dir, ignores_case) in decided {
            let answer = CaseProbeOutcome::Decided(*ignores_case);
            self.dir_case.record(dir, answer);
        }
        let mut lines = Vec::new();
        for (dir, outcome) in undecided {
            if self.dir_case.record(dir, outcome.clone()) {
                let fold = undecided_identity_fold();
                lines.push(undecided_message(outcome, dir, fold));
            }
        }
        lines
    }

    /// A Save All of `paths` starts: the case-spelling reason an earlier pass
    /// left must not outlive it, this pass records its own. Any other reason
    /// (say, a Ctrl+S that failed) is not Save All's to clear.
    pub(crate) fn begin_save_all_pass(&mut self, paths: &[PathBuf]) -> SaveAllPass {
        for path in paths {
            if self.document_saves.failure(path) == Some(CASE_RULE_UNKNOWN_REASON) {
                self.document_saves.clear_failure(path);
            }
        }
        SaveAllPass::default()
    }

    /// The file `path` names, unless `pass` reached it under another
    /// spelling already.
    pub(crate) fn save_all_file(&self, pass: &mut SaveAllPass, path: &Path) -> Option<SaveAllFile> {
        let FoldAnswer { fold, decided } = self.identity_decision(path);
        if !pass.files.insert(path_key_with(path, fold)) {
            return None;
        }
        let held = self.held_spellings(path, fold);
        Some(SaveAllFile {
            target: self.write_target(&held).clone(),
            held,
            is_decided: decided,
        })
    }

    /// Refuse the write of `file` while it is held under spellings that
    /// differ.
    ///
    /// The document maps are keyed by the exact spelling a document was
    /// opened under, while the requested path may match a held spelling only
    /// under the volume rule. On a folding host `Lib.snxsch` and `lib.snxsch`
    /// are ONE file, so two documents held under both spellings cannot both
    /// be written: the second write would silently replace the first's edits
    /// (#1077). The write is refused unless every variant is an engine
    /// encoding to identical bytes, and then the first dirty spelling is
    /// written once. The other spellings' dirty markers are cleared when the
    /// Save All settles ([`Self::clear_saved_case_variants`]).
    pub(crate) fn check_save_all_file(&self, file: &SaveAllFile) -> anyhow::Result<()> {
        if file.held.len() > 1 {
            self.ensure_variants_agree(&file.held)?;
        }
        Ok(())
    }

    /// The write of `file` began. Only that can make its other spellings
    /// clean; a refused write leaves every marker (#1423). Each other is
    /// pinned now: one edited while the write runs is not on disk and stays
    /// dirty. When the spellings may be two files, only one of them is
    /// written: the others stay dirty with their reason, and the Messages
    /// line that says so is returned.
    pub(crate) fn save_all_file_begun(
        &mut self,
        pass: &mut SaveAllPass,
        file: SaveAllFile,
    ) -> Option<String> {
        let SaveAllFile {
            held,
            target,
            is_decided,
        } = file;
        if held.len() < 2 {
            return None;
        }
        if !is_decided {
            let (kept, message) = self.unsaved_spellings(&held, &target)?;
            for path in kept {
                self.document_saves
                    .record_failure(path, CASE_RULE_UNKNOWN_REASON.into());
            }
            return Some(message);
        }
        let others = (held.iter())
            .filter(|path| **path != target)
            .map(|path| self.pin_spelling(path))
            .collect();
        pass.case_variants.push(CaseVariants {
            written: target,
            others,
        });
        None
    }

    /// Whether a file of `settle` has a save that waits, or that its store
    /// has not answered: it is not decided yet.
    pub(crate) fn save_all_waits(&self, settle: &SaveAllSettle) -> bool {
        (settle.paths.iter()).any(|path| self.document_saves.is_store_save_pending(path))
    }

    /// The parked Save Alls that wait for nothing any more; `has_rows` says
    /// whether rows of a batch are still being written.
    pub(crate) fn save_alls_to_resume(&self, has_rows: impl Fn(u64) -> bool) -> Vec<u64> {
        (self.parked_save_all_settles.iter())
            .filter(|(batch, settle)| !has_rows(**batch) && !self.save_all_waits(settle))
            .map(|(batch, _)| *batch)
            .collect()
    }

    /// How the Save All `settle` ended, once none of its writes is owed.
    /// `row_failures` are its rows whose write failed; `own_error` is the
    /// save error a document keeps itself.
    pub(crate) fn end_save_all(
        &self,
        settle: SaveAllSettle,
        row_failures: Vec<(String, String)>,
        own_error: impl Fn(&Path) -> Option<String>,
    ) -> SaveAllEnd {
        let SaveAllSettle {
            next,
            items,
            paths,
            failed: rows_refused,
            rows,
            ..
        } = settle;
        let unsaved = (paths.iter()).filter(|path| self.is_document_dirty(path));
        let mut failed: Vec<(String, String)> = unsaved
            .map(|path| {
                let reason = (self.document_saves.failure(path))
                    .map(str::to_string)
                    .or_else(|| own_error(path))
                    .unwrap_or_else(|| CHANGED_MEANWHILE_REASON.to_string());
                (file_label(path), reason)
            })
            .collect();
        failed.extend(rows_refused);
        failed.extend(row_failures);
        if failed.is_empty() {
            return SaveAllEnd::Saved { next, items, rows };
        }
        SaveAllEnd::Kept { next, failed }
    }

    /// The write of `path` stopped without a result (#2269): it is no longer
    /// marked saving, so a later save writes it, and it stays unsaved with
    /// the reason. True when a save queued behind it did not run either.
    pub(crate) fn save_all_write_stopped(&mut self, path: &Path) -> bool {
        self.document_saves.finish(path);
        let queued = self.document_saves.store_write_stopped(path);
        (self.document_saves).record_failure(path.to_path_buf(), WRITE_STOPPED_REASON.to_string());
        // The file is unchanged, so an Undo back to the save point that the
        // write was holding dirty may now read clean.
        self.sync_history_dirty(path);
        queued.is_some()
    }

    /// A file held under several case-variant spellings was written once,
    /// under `written`. When that write left it clean, each other
    /// spelling's marker goes too, provided it was not edited since the
    /// write began (still equal to its pin): it names the same bytes on
    /// disk. A write that failed clears nothing. Taken from `variants` as
    /// they were when the write began, because a saved document nothing
    /// holds open is released as soon as it is clean; `undocked` are the
    /// documents a window of their own holds open.
    pub(crate) fn clear_saved_case_variants(
        &mut self,
        variants: &[CaseVariants],
        undocked: &HashSet<PathBuf>,
    ) {
        for CaseVariants { written, others } in variants {
            if self.is_document_dirty(written) {
                continue;
            }
            let unchanged: Vec<_> = others
                .iter()
                .filter(|pinned| self.pin_spelling(&pinned.path) == **pinned)
                .collect();
            for pinned in unchanged {
                self.mark_document_clean(&pinned.path);
                self.release_saved_sheet(&pinned.path, undocked);
            }
        }
    }

    /// `path` as it is now: the pair `sheet_save_landed` guards for the
    /// written one.
    fn pin_spelling(&self, path: &Path) -> PinnedSpelling {
        PinnedSpelling {
            path: path.to_path_buf(),
            revision: (self.engines.get(path)).map_or(0, |engine| engine.revision()),
        }
    }

    /// The spelling to write among the `held` ones of a file: the first
    /// dirty one, else the first. Writing a clean spelling would leave the
    /// edited one's work unsaved (#1423).
    pub(crate) fn write_target<'a>(&self, held: &'a [PathBuf]) -> &'a PathBuf {
        held.iter()
            .find(|path| self.is_document_dirty(path))
            .unwrap_or(&held[0])
    }

    /// Every spelling an engine / editor / project is held under that matches
    /// `path` under `fold` (sorted, so the save order is deterministic), or
    /// `path` itself when nothing is held for it.
    pub(crate) fn held_spellings(&self, path: &Path, fold: CaseFold) -> Vec<PathBuf> {
        let key = path_key_with(path, fold);
        let mut held: Vec<PathBuf> = document_kinds()
            .into_iter()
            .flat_map(|kind| kind.case_variant_paths(self))
            .filter(|held| path_key_with(held, fold) == key)
            .collect();
        held.sort();
        held.dedup();
        if held.is_empty() {
            held.push(path.to_path_buf());
        }
        held
    }

    /// Ok only when every spelling is a schematic engine and all of them
    /// encode to the same bytes (so one write loses nothing). Otherwise errs
    /// with the advice first and the paths last, because Messages clips an
    /// entry; the caller logs it, so a refusal is one line.
    pub(crate) fn ensure_variants_agree(&self, held: &[PathBuf]) -> anyhow::Result<()> {
        let encode = |path: &PathBuf| -> Option<String> {
            let engine = self.engines.get(path)?;
            signex_types::format::SnxSchematic::new(engine.document().clone())
                .write_string()
                .ok()
        };
        let first = encode(&held[0]);
        if first.is_some() && held[1..].iter().all(|path| encode(path) == first) {
            return Ok(());
        }
        anyhow::bail!(
            "Nothing was saved, no edits overwritten: one file is open under different \
             spellings with different contents, close one and retry: {}",
            joined_names(held)
        )
    }

    /// The other spellings of a file still dirty after only `target` was
    /// written under an ASSUMED fold, with the Messages line that says so
    /// (advice first, paths last). `None` when none of them is dirty.
    pub(crate) fn unsaved_spellings(
        &self,
        held: &[PathBuf],
        target: &Path,
    ) -> Option<(Vec<PathBuf>, String)> {
        let kept: Vec<_> = held
            .iter()
            .filter(|path| path.as_path() != target && self.is_document_dirty(path))
            .cloned()
            .collect();
        if kept.is_empty() {
            return None;
        }
        let count = kept.len();
        let noun = if count == 1 { "spelling" } else { "spellings" };
        let message = format!(
            "Save each spelling separately, folder case rule unknown, {count} {noun} kept unsaved: {}",
            joined_names(&kept)
        );
        Some((kept, message))
    }
}

fn joined_names(paths: &[PathBuf]) -> String {
    let names: Vec<_> = paths.iter().map(|p| p.display().to_string()).collect();
    names.join(" and ")
}
