//! The application is modal while a branch switch's checkout runs (#3076;
//! Caner, 2026-11-27). From `start_branch_switch` until the job reports back
//! (`finish_branch_switch`, for a landing, a refusal or a failed rollback)
//! one choke point at the top of `Signex::update` sorts every message with
//! [`during_checkout`]: the switch's own result and a window's geometry run;
//! a completion of a task started before the switch, a window event and a
//! close or a quit are held and run once the checkout has reported back;
//! every action that would write or start a writing job is refused, never
//! replayed, with one Messages line per checkout. While it runs, the
//! subscriptions are cut down to window events and the agent listener, and
//! every window shows the busy overlay. The rules are in `docs/DECISIONS.md`
//! ("The app is modal while a branch switch's checkout runs").

use iced::Task;
use signex_i18n::{Translatable, ids, t};

use crate::app::agent::AgentMsg;
use crate::app::project_git::ProjectGitMsg;
use crate::app::{
    BlockDiagramSyncMsg, CompareBoardMsg, FileMsg, Message, PcbMsg, ProjectMsg, Signex, UiMsg,
    WindowMsg,
};
use crate::find_replace::FindReplaceMsg;
use crate::library::LibraryMessage;
use crate::panels::command_log::CommandLogMsg;
use crate::panels::history::HistoryRepoEvent;

#[path = "branch_checkout_edits.rs"]
mod edits;

/// A checkout that is running: the branch it moves to, for the overlay, the
/// messages held until it reports back, and whether a refusal was said.
#[derive(Debug)]
pub(crate) struct Checkout {
    pub(crate) branch: String,
    pub(crate) held: Vec<Message>,
    pub(crate) refusal_said: bool,
}

/// What a message does while a checkout runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DuringCheckout {
    /// It runs now.
    Run,
    /// It is held, in order, and runs once the checkout has reported back:
    /// a completion of a task started before the switch, a window event, a
    /// close or a quit (whose unsaved-changes prompt then runs).
    Hold,
    /// It is dropped and never replayed: an action that would write or start
    /// a writing job. Messages says so once per checkout.
    Refuse,
}

/// Sort `message` while a checkout runs. The root match names every variant,
/// so a new one must be classified. A root kind that only a person's action
/// makes is refused; one that also carries task completions is held, except
/// the write commands the inner matches name.
pub(crate) fn during_checkout(message: &Message) -> DuringCheckout {
    use DuringCheckout::{Hold, Refuse};
    match message {
        Message::Ui(ui) => ui_during_checkout(ui),
        Message::Agent(agent) => agent_during_checkout(agent),
        Message::EnableVersionControl(vcs) => version_control_during_checkout(vcs),
        Message::ParameterManager(manager) => parameter_manager_during_checkout(manager),
        Message::Erc(erc) => erc_during_checkout(erc),
        Message::Window(window) => window_during_checkout(window),
        Message::File(file) => file_during_checkout(file),
        Message::Library(library) => library_during_checkout(library),
        Message::Project(project) => project_during_checkout(project),
        Message::BlockDiagram(diagram) => block_diagram_during_checkout(diagram),
        Message::Export(export) => export_during_checkout(export),
        Message::Preferences(preferences) => preferences_during_checkout(preferences),
        Message::Edit(edit) => edits::edit_during_checkout(edit),
        Message::TextEdit(text) => edits::text_edit_during_checkout(text),
        // The pointer crossing an extension panel's body writes nothing
        // (#4151).
        Message::Dock(
            crate::dock::DockMessage::ExtensionPanelPointerEntered(_)
            | crate::dock::DockMessage::ExtensionPanelPointerLeft(_),
        ) => DuringCheckout::Run,
        // The command log's save dialog answered, or its write finished.
        Message::Dock(crate::dock::DockMessage::Panel(crate::panels::PanelMsg::CommandLog(
            CommandLogMsg::SavePicked { .. } | CommandLogMsg::Saved(_),
        ))) => Hold,
        // A person's actions: tools, menus, the palette, keys, the pointer,
        // drags, renames and removals. Edits and in-place text, which also
        // carry task results, are sorted in `edits`.
        Message::Menu(_)
        | Message::PassiveCalculator(_)
        | Message::Tool(_)
        | Message::Tab { .. }
        | Message::Dock(_)
        | Message::CanvasEvent(_)
        | Message::CanvasEventInWindow { .. }
        | Message::GridProperties(_)
        | Message::SelectionFilter(_)
        | Message::Selection(_)
        | Message::Input(_)
        | Message::Overlay(_)
        | Message::ActiveBar(_)
        | Message::ContextMenu(_)
        | Message::Rename(_)
        | Message::Remove(_)
        | Message::MoveSelection(_)
        | Message::NetColor(_)
        | Message::PcbCanvas(_)
        | Message::CommandPalette(_)
        | Message::PanZoomBench(_) => Refuse,
        #[cfg(feature = "input-bench")]
        Message::InputBench(_) => Refuse,
        // These carry no task result: every message is a person's.
        Message::CrossProbe(_) | Message::BomPreview(_) | Message::DiffPairClasses(_) => Refuse,
        // An extension's payload cannot be told apart from its own task's
        // result (a lease server's answer, say), and dropping that result
        // would leave the lease hook answering from stale state, so it is
        // held, not refused.
        Message::Extension(_) => Hold,
        // The debounced preference writes (outside every repository) and
        // their results: nothing a person does is among them.
        Message::SearchPrefs(_) => Hold,
        // A project search or the read of a Replace came back. Dropped, it
        // would leave Find waiting for it (#4445). The rest is a person's.
        Message::FindReplaceMsg(
            FindReplaceMsg::ProjectScanFinished { .. }
            | FindReplaceMsg::ProjectReplacePrepared { .. },
        ) => Hold,
        Message::FindReplaceMsg(_) => Refuse,
        Message::DockLayout(layout) => dock_layout_during_checkout(layout),
        Message::Autosave(autosave) => autosave_during_checkout(autosave),
        Message::Annotate(annotate) => annotate_during_checkout(annotate),
        Message::Pcb(pcb) => pcb_during_checkout(pcb),
        Message::UpdatePcb(update) => update_pcb_during_checkout(update),
        Message::PrintPreview(preview) => print_preview_during_checkout(preview),
        Message::GerberViewer(viewer) => gerber_viewer_during_checkout(viewer),
    }
}

/// The dock layout's debounced save and its result are held; a workspace
/// action (a layout pick, save or snapshot) is refused. Every variant is
/// named.
fn dock_layout_during_checkout(message: &crate::dock::DockLayoutMsg) -> DuringCheckout {
    use crate::dock::DockLayoutMsg as M;
    match message {
        M::SaveDebounceElapsed(_) | M::Saved(_) | M::SaveFailedLogged => DuringCheckout::Hold,
        M::Workspace(_) => DuringCheckout::Refuse,
    }
}

/// Autosave: its tick, its copies' writes and moves, the recovery check and
/// the startup sweep are held (a recovery copy is not a document); a
/// recovery action (restore a copy into a document, discard one) and a
/// restore's read are refused. Every variant is named.
fn autosave_during_checkout(message: &crate::autosave::AutosaveMsg) -> DuringCheckout {
    use crate::autosave::AutosaveMsg as M;
    match message {
        M::Ticked
        | M::Written(_)
        | M::Discarded(_)
        | M::RecoveryChecked(_)
        | M::StartupSwept(_)
        | M::Moved(_)
        | M::Refiled(_)
        | M::JournalCleared => DuringCheckout::Hold,
        // A restore read that lands now would put the copy into a document
        // the checkout is about to reload.
        M::Recovery(_) | M::RestoreLoaded(_) => DuringCheckout::Refuse,
    }
}

/// Annotate: the preview and the sheet reads of a pass or a re-prefix are
/// held; a run, a reset, a lock and every dialog action are refused. Every
/// variant is named.
fn annotate_during_checkout(message: &crate::app::AnnotateMsg) -> DuringCheckout {
    use crate::app::AnnotateMsg as M;
    match message {
        M::PreviewLoaded { .. }
        | M::ReprefixRowsResolved { .. }
        | M::ReprefixSheetsRead { .. }
        | M::PassSheetsRead { .. } => DuringCheckout::Hold,
        M::Run(_)
        | M::OpenDialog
        | M::CloseDialog
        | M::OrderChanged(_)
        | M::OpenResetConfirm
        | M::CloseResetConfirm
        | M::ToggleLock(_)
        | M::SetAllLocked(_)
        | M::ReprefixPressed
        | M::ReprefixConfirmed
        | M::ReprefixCancelled
        | M::ListViewPicked(_)
        | M::ListFilterEdited(_)
        | M::SheetTickToggled(_)
        | M::AllSheetsTicked(_)
        | M::FixedOptionsToggled
        | M::ResetPressed(_)
        | M::NumberingPicked(_)
        | M::SheetPrefixEdited { .. }
        | M::SheetPrefixSubmitted(_) => DuringCheckout::Refuse,
    }
}

/// The board: a DRC run's result, the part heights read, a computed DRC
/// fix, and the results inside the 3D view, fab outputs, back annotation,
/// board comparison, board outputs, footprint swap, layer sets, DXF import,
/// reuse blocks, room creation and the view save are held; every board
/// edit, tool, route, pour, lock and dialog action is refused, and so is a
/// step of a command's Apply of the comparison, whose caller is told
/// ([`Signex::answer_refused_agent_result`]). The action set is large, so
/// it defaults to refuse; every result is named.
fn pcb_during_checkout(message: &crate::app::PcbMsg) -> DuringCheckout {
    use crate::app::board_reuse::ReuseBlockMsg;
    use crate::app::rooms::CreateRoomsMsg;
    use crate::app::{
        BackAnnotateMsg, Board3dMsg, BoardOutputMsg, DxfImportMsg, FabOutputsMsg, FootprintSwapMsg,
        LayerSetMsg, PcbMsg as M,
    };
    match message {
        // The query that waits for it reads again after the checkout.
        M::CompareBoard(CompareBoardMsg::Job(step)) if !step.is_of_apply() => DuringCheckout::Hold,
        M::DrcFinished { .. }
        | M::BoardWorkDone { .. }
        | M::PartHeightsRead(_)
        | M::DrcFixComputed(_)
        | M::ViewSave(_)
        | M::Board3d(Board3dMsg::ScreenshotSaved { .. } | Board3dMsg::ModelsRead { .. })
        | M::FabOutputs(
            FabOutputsMsg::Written { .. }
            | FabOutputsMsg::Progressed { .. }
            | FabOutputsMsg::CommandWritten { .. }
            | FabOutputsMsg::FolderOpenFailed { .. },
        )
        | M::BackAnnotate(
            BackAnnotateMsg::Read { .. }
            | BackAnnotateMsg::DiskChecked { .. }
            | BackAnnotateMsg::OperandRead(_),
        )
        | M::CompareBoard(
            CompareBoardMsg::Read { .. }
            | CompareBoardMsg::NetsRefreshed { .. }
            | CompareBoardMsg::Exported(_)
            | CompareBoardMsg::DiskChecked { .. },
        )
        | M::Output(
            BoardOutputMsg::StepBuilt { .. }
            | BoardOutputMsg::GlbBuilt { .. }
            | BoardOutputMsg::MarksRead { .. },
        )
        | M::FootprintSwap(FootprintSwapMsg::Resolved { .. })
        | M::LayerSet(LayerSetMsg::Saved { .. })
        | M::DxfImport(DxfImportMsg::Read { .. } | DxfImportMsg::SketchRead { .. })
        | M::ReuseBlock(
            ReuseBlockMsg::Written { .. }
            | ReuseBlockMsg::Replaced { .. }
            | ReuseBlockMsg::Read { .. },
        )
        | M::CreateRooms(
            CreateRoomsMsg::SheetsRead { .. } | CreateRoomsMsg::SheetsReadFor { .. },
        ) => DuringCheckout::Hold,
        _ => DuringCheckout::Refuse,
    }
}

/// Update PCB: its compute, the nets refresh, the report's write and the
/// New PCB path check are held; every action (execute, validate, a row or
/// group toggle, a footprint choice, the report, a new board) is refused.
/// The action set is large, so it defaults to refuse; every result is named.
fn update_pcb_during_checkout(message: &crate::app::UpdatePcbMsg) -> DuringCheckout {
    use crate::app::UpdatePcbMsg as M;
    match message {
        M::Computed { .. }
        | M::NetsRefreshed { .. }
        | M::ReportWritten(_)
        | M::NewPcbPathChecked { .. } => DuringCheckout::Hold,
        _ => DuringCheckout::Refuse,
    }
}

/// Print preview: its rasterised pages and a raster failure are held; every
/// setting, page pick and the export are refused (defaults to refuse).
fn print_preview_during_checkout(message: &crate::app::PrintPreviewMsg) -> DuringCheckout {
    use crate::app::PrintPreviewMsg as M;
    match message {
        M::Rasterized { .. } | M::PagesRasterized { .. } | M::RasterFailed { .. } => {
            DuringCheckout::Hold
        }
        _ => DuringCheckout::Refuse,
    }
}

/// The Gerber viewer: its opened files, the recent-files check, a package
/// read and a drop's settle are held; every pick, toggle and view action is
/// refused (defaults to refuse).
fn gerber_viewer_during_checkout(message: &crate::app::GerberViewerMsg) -> DuringCheckout {
    use crate::app::GerberViewerMsg as M;
    match message {
        M::PathsOpened(_)
        | M::RecentChecked { .. }
        | M::PackageRead { .. }
        | M::DropSettled { .. } => DuringCheckout::Hold,
        _ => DuringCheckout::Refuse,
    }
}

/// A project message: the results of its reads, writes, probes and git
/// jobs are held; a Project tab or dialog edit, a setup or setting change,
/// a sheet add, a Save As and every other action are refused. Every variant
/// is named.
fn project_during_checkout(message: &ProjectMsg) -> DuringCheckout {
    use DuringCheckout::{Hold, Refuse};
    match message {
        ProjectMsg::Git(git) => match git {
            ProjectGitMsg::BranchSwitched { .. } => DuringCheckout::Run,
            ProjectGitMsg::RepoRead { .. }
            | ProjectGitMsg::RepoFolderMissing { .. }
            | ProjectGitMsg::SwitchChecked { .. }
            | ProjectGitMsg::ReopenRefsResolved { .. }
            | ProjectGitMsg::AuthorWritten { .. } => Hold,
            ProjectGitMsg::RepoReadRequested { .. }
            | ProjectGitMsg::SwitcherToggled { .. }
            | ProjectGitMsg::BranchPicked { .. }
            | ProjectGitMsg::SaveAndSwitchPressed
            | ProjectGitMsg::AuthorEdited { .. }
            | ProjectGitMsg::AuthorSubmitted { .. } => Refuse,
        },
        ProjectMsg::SetupProfilesWritten { .. }
        | ProjectMsg::Thumbnail { .. }
        | ProjectMsg::CloseRefsResolved { .. }
        | ProjectMsg::UnreviewedWorkAnswered(_)
        | ProjectMsg::CloseAnywayAnswered(_)
        | ProjectMsg::CaseProbed { .. }
        | ProjectMsg::RootBound { .. }
        | ProjectMsg::RootReleased { .. } | ProjectMsg::LooseFolderBound { .. }
        | ProjectMsg::DocumentHeadersRead { .. }
        | ProjectMsg::FsFactsProbed { .. }
        | ProjectMsg::NavigatorAssembled { .. }
        | ProjectMsg::WindowHierarchyAssembled { .. }
        | ProjectMsg::AddExistingFilesCopied { .. }
        | ProjectMsg::AddNewSchematicWritten { .. }
        | ProjectMsg::CreateChildSheetBrowsed { .. }
        | ProjectMsg::ChildSheetCreated { .. }
        | ProjectMsg::GitCommitDone { .. }
        | ProjectMsg::CommitWait(_)
        | ProjectMsg::ProjectFolderRenamed { .. }
        | ProjectMsg::ProjectFileRenamed { .. }
        | ProjectMsg::SheetFilesListed { .. }
        | ProjectMsg::SheetTemplates { .. } => Hold,
        // A missing font's count, a project's bold scan (#4435), and a
        // running Replace's reads, are held:
        // the Replace holds a running slot that a dropped read would leave
        // taken, and the checkout's reloads make its read stale, so it is
        // read again afterwards and never written from the old read.
        ProjectMsg::MissingFont(font) => match font {
            crate::app::MissingFontMsg::Counted { .. }
            | crate::app::MissingFontMsg::BoldScanned { .. }
            | crate::app::MissingFontMsg::ReplaceRead { .. }
            | crate::app::MissingFontMsg::ReplaceDiskChecked { .. } => Hold,
        },
        // The picker's scan only fills its list: held. A pick copies files
        // into the project and the rest are a person's: refused.
        ProjectMsg::InstalledFontPicker(picker) => match picker {
            crate::app::InstalledFontPickerMsg::Scanned(_) => Hold,
            crate::app::InstalledFontPickerMsg::FilterChanged(_)
            | crate::app::InstalledFontPickerMsg::Picked(_)
            | crate::app::InstalledFontPickerMsg::Cancelled => Refuse,
        },
        ProjectMsg::SheetNumbering(numbering) => sheet_numbering_during_checkout(numbering),
        ProjectMsg::AssignFootprints(assign) => assign_footprints_during_checkout(assign),
        ProjectMsg::Notebook(notebook) => notebook_during_checkout(notebook),
        // A checklist link's held read is followed by its command's answer.
        ProjectMsg::Tab(crate::app::ProjectTabMsg::Checklist {
            msg: crate::app::project_tab::ChecklistMsg::LinkOpenLanded(_),
            ..
        }) => Hold,
        // What a generate or a regenerate read, or the end of its write.
        // Dropped, its caller has no answer, its tab stays at "re-syncing"
        // and its file stays held (#4445).
        ProjectMsg::BlockDiagramSync(
            BlockDiagramSyncMsg::Derived(_) | BlockDiagramSyncMsg::Synced(_),
        ) => Hold,
        // The sheet made for New Schematic from template, whose dialog has
        // closed: numbered again if the switch changed the project (#4445).
        ProjectMsg::DocumentSetup(crate::app::DocumentSetupMsg::TemplateSheetMade { .. }) => Hold,
        ProjectMsg::Setup { .. }
        | ProjectMsg::DocumentSetup { .. }
        | ProjectMsg::SaveAs { .. }
        | ProjectMsg::StartScreen { .. }
        | ProjectMsg::CloseConfirm { .. }
        | ProjectMsg::CompiledDesign { .. }
        | ProjectMsg::BlockDiagramSync { .. }
        | ProjectMsg::VariantPartEdit { .. }
        | ProjectMsg::DescendRequested { .. }
        | ProjectMsg::PrimitiveOpenRequested { .. }
        | ProjectMsg::SheetOpenRequested { .. }
        | ProjectMsg::AppQuitConfirm { .. }
        | ProjectMsg::Tab { .. }
        // The Rules tab's messages are all a person's actions: it edits the
        // rule set in memory and starts no task whose result comes back here.
        | ProjectMsg::Rules { .. }
        | ProjectMsg::AddExistingFilePicked { .. }
        | ProjectMsg::AddNewSchematicPicked { .. }
        | ProjectMsg::CreateChildSheetPathChanged { .. }
        | ProjectMsg::CreateChildSheetBrowse
        | ProjectMsg::CreateChildSheetAnswered { .. }
        | ProjectMsg::CreateChildSheetOpenExisting => Refuse,
    }
}

/// Number Schematic Sheets: its read and disk check are held, so the dialog
/// does not stay reading; every action is refused. Every variant is named.
fn sheet_numbering_during_checkout(message: &crate::app::SheetNumberingMsg) -> DuringCheckout {
    use crate::app::SheetNumberingMsg as M;
    match message {
        M::Read { .. } | M::DiskChecked { .. } => DuringCheckout::Hold,
        M::Requested
        | M::NumberEdited { .. }
        | M::AutoNumberRequested
        | M::ApplyRequested
        | M::CancelRequested => DuringCheckout::Refuse,
    }
}

/// Assign Footprints: its read and preview loads are held, so the dialog
/// does not stay reading; every action is refused. Every variant is named.
fn assign_footprints_during_checkout(message: &crate::app::AssignFootprintsMsg) -> DuringCheckout {
    use crate::app::AssignFootprintsMsg as M;
    match message {
        M::Read { .. } | M::PreviewLoaded { .. } => DuringCheckout::Hold,
        M::Requested
        | M::RequestedFor(_)
        | M::FootprintPicked { .. }
        | M::TickedPicked { .. }
        | M::RowToggled { .. }
        | M::AllToggled { .. }
        | M::SameRowTicked { .. }
        | M::FilterPicked { .. }
        | M::FilterEdited { .. }
        | M::RowHovered { .. }
        | M::RowPreviewed { .. }
        | M::PreviewWidthToggled
        | M::ApplyRequested
        | M::CancelRequested => DuringCheckout::Refuse,
    }
}

/// The notebook tab: the results of its read, compiles, page drawing, save,
/// import read and generate run are held, so nothing stays in flight; every
/// action (edits, Save, Generate, export, import, template, the timeline
/// export) is refused. The action set is large, so it defaults to refuse;
/// every result is named.
fn notebook_during_checkout(message: &crate::app::NotebookMsg) -> DuringCheckout {
    use crate::app::NotebookGenerateMsg as G;
    use crate::app::NotebookMsg as M;
    match message {
        M::Read { .. }
        | M::Compiled { .. }
        | M::OverdueCompileEnded { .. }
        | M::PageDrawn { .. }
        | M::Saved { .. }
        | M::ImportRead { .. }
        | M::CommandCompiled { .. }
        | M::Generate(G::Generated { .. } | G::ReportSaved { .. }) => DuringCheckout::Hold,
        _ => DuringCheckout::Refuse,
    }
}

/// A block diagram's read, save and power-tree results are held; New, a
/// tab edit, Generate, Re-sync and Save are refused. Every variant is named.
fn block_diagram_during_checkout(message: &crate::app::BlockDiagramMsg) -> DuringCheckout {
    use crate::app::BlockDiagramMsg as M;
    match message {
        M::Read { .. } | M::Saved { .. } | M::ReadForCommand { .. } | M::PowerTreeRead(_) => {
            DuringCheckout::Hold
        }
        M::NewRequested | M::Tab { .. } => DuringCheckout::Refuse,
    }
}

/// An export's results are held; starting one is refused. Every variant is
/// named; the block diagram export, whose sub-messages start writes, is
/// refused whole, and of the notebook PDF export only what was read, made or
/// written is held. An Export Job's off-thread results are
/// held: the job file read, the PNG pages written, a started run's steps, a
/// job file read, written or listed for its tab, and the jobs scanned after
/// a save. Starting a run (from a key, the palette or a save's wait), and
/// every edit in the Export Job tab, is refused. A BOM Studio message is
/// sorted by `bom_tab::checkout`.
fn export_during_checkout(message: &crate::app::ExportMsg) -> DuringCheckout {
    use crate::app::ExportMsg as M;
    use crate::app::NotebookPdfMsg as N;
    use crate::app::OutputJobMsg as J;
    use crate::app::output_job::AutoMsg as A;
    match message {
        M::PdfFinished { .. }
        | M::NetlistFinished { .. }
        | M::BomFinished { .. }
        | M::FileWritten { .. }
        | M::CommandWritten(_)
        | M::BomWritten { .. }
        | M::OutputJob(
            J::JobRead(_)
            | J::PngWritten(_)
            | J::Run(_)
            | J::Document(_)
            | J::Auto(A::JobsScanned { .. }),
        )
        | M::NotebookPdf(N::Inspected { .. } | N::Built { .. } | N::Written { .. }) => {
            DuringCheckout::Hold
        }
        M::OutputJob(
            J::RunRequested
            | J::JobPicked(_)
            | J::PngRequested
            | J::PngFolderPicked { .. }
            | J::OpenRequested
            | J::NewRequested
            | J::Tab(_)
            | J::Auto(A::WaitEnded { .. }),
        ) => DuringCheckout::Refuse,
        M::PdfOpenDialog
        | M::BomRequested
        | M::ErcReportPathChosen { .. }
        | M::NetlistExportAnyway
        | M::NetlistCancelIncomplete
        | M::BlockDiagram { .. }
        | M::NotebookPdf(_) => DuringCheckout::Refuse,
        M::BomStudio(studio) => crate::app::bom_tab::bom_studio_during_checkout(studio),
    }
}

/// The write of saved preferences, the file probes' results and a picked
/// shortcut export are held; opening, closing, navigating and every change to the preferences are
/// refused (the change sub-enum is large, so it defaults to refuse).
fn preferences_during_checkout(message: &crate::app::PreferencesMsg) -> DuringCheckout {
    use crate::app::PreferencesMsg as M;
    use crate::preferences::PrefMsg;
    match message {
        M::Inner(
            PrefMsg::SaveWritesFinished
            | PrefMsg::PrefsFileProbed(_)
            | PrefMsg::KeymapBackupProbed(_)
            | PrefMsg::KeymapExportPicked { .. }
            | PrefMsg::KeymapExportFinished(_),
        )
        | M::KeymapWriteNotSavedAtQuit
        | M::KeymapWriteSavedAtQuit
        // An extension's ask (#4039), held like every extension message.
        | M::AgentConnectionsRequested { .. }
        // The confirm's guard timer: it only lets Turn on take a click.
        | M::AgentConnectionsAskGuardEnded { .. } => DuringCheckout::Hold,
        M::Open
        | M::Close
        | M::Nav(_)
        | M::Inner(_)
        | M::AgentConnectionsAnswered(_) => DuringCheckout::Refuse,
    }
}

/// The `Ui` family: the no-op redraw and the switch's own History result
/// run; the results of preference writes, keymap migrations, History reads
/// and jobs, the font scan, the net-class style resolve, a net index build
/// and a window resize are held; every other message (a theme or language change, a key stroke,
/// a grid or zoom pick, a drag, a status-bar action) is a person's and is
/// refused. The action set is large, so it defaults to refuse.
fn ui_during_checkout(message: &UiMsg) -> DuringCheckout {
    match message {
        UiMsg::Noop
        | UiMsg::HistoryRepo {
            event: HistoryRepoEvent::SwitchFinished(_),
            ..
        } => DuringCheckout::Run,
        UiMsg::PrefWriteFinished
        | UiMsg::KeymapModMigrationWritten(_)
        | UiMsg::KeymapModStaleResaved(_)
        | UiMsg::HistoryLoaded { .. }
        | UiMsg::HistoryRepo { .. }
        | UiMsg::InstalledFontsScanned
        | UiMsg::NetClassStylesResolved(_)
        | UiMsg::NetNav(crate::app::NetNavMsg::IndexResolved(_))
        | UiMsg::WindowResized(..) => DuringCheckout::Hold,
        _ => DuringCheckout::Refuse,
    }
}

/// The agent channel: a request runs and is answered with a refusal
/// (`agent_verdict`); the listener's and the journal's own events and the
/// results of queries are held. An edit's reads or a check's run landing is
/// refused: a switch does not start while one is in flight, so one that
/// lands now is stale, and applying it after the checkout would put the old
/// branch's content into a reloaded document. The check a landed edit's
/// answer waits for (#4114) is in flight too, so no checkout starts before
/// it lands; holding it is only a guard, as it changes nothing. Every
/// variant is named.
fn agent_during_checkout(message: &AgentMsg) -> DuringCheckout {
    match message {
        AgentMsg::Request(_) => DuringCheckout::Run,
        AgentMsg::PeerRefused { .. }
        | AgentMsg::ListenerStarted { .. }
        | AgentMsg::ListenerFailed { .. }
        | AgentMsg::ListenerHealthy { .. }
        | AgentMsg::RegistrySynced { .. }
        | AgentMsg::RegistryRetryTick
        | AgentMsg::RestartListener { .. }
        | AgentMsg::AnnotationsListed(_)
        | AgentMsg::NotebookRead(_)
        | AgentMsg::QueryAnswered(_)
        | AgentMsg::ReadingLanded(_)
        | AgentMsg::SaveSettled(_)
        | AgentMsg::CopperChecked(_)
        | AgentMsg::ConnectionOpened { .. }
        | AgentMsg::ConnectionClosed { .. }
        | AgentMsg::ApprovalTimedOut { .. }
        | AgentMsg::AnswerGuardEnded { .. }
        | AgentMsg::JournalDrained { .. }
        | AgentMsg::AdmissionJournalFlushedAtClose { .. } => DuringCheckout::Hold,
        // An approval runs the waiting request; the person answers again
        // once the checkout is done.
        AgentMsg::EditReadsLoaded(_)
        | AgentMsg::CheckFinished(_)
        | AgentMsg::ApprovalAnswered { .. } => DuringCheckout::Refuse,
    }
}

/// Enable Version Control: its scan, its job's result and the author probe
/// are held; every action, Confirm (git init and a commit) included, is
/// refused. Every variant is named.
fn version_control_during_checkout(
    message: &crate::app::EnableVersionControlMsg,
) -> DuringCheckout {
    use crate::app::EnableVersionControlMsg as M;
    match message {
        M::ItemsScanned { .. } | M::Finished { .. } | M::AuthorProbed { .. } => {
            DuringCheckout::Hold
        }
        M::ToggleLfs
        | M::ToggleItem(_)
        | M::Confirm
        | M::Close
        | M::AllTicked
        | M::CommitMessageChanged(_)
        | M::CommitEverySaveToggled
        | M::AuthorNameChanged(_)
        | M::AuthorEmailChanged(_) => DuringCheckout::Refuse,
    }
}

/// The Parameter Manager: the read of the closed sheets, an export's picked
/// file and an import's or an export's result are held; every edit, column add, removal and request
/// is refused (defaults to refuse).
fn parameter_manager_during_checkout(message: &crate::app::ParameterManagerMsg) -> DuringCheckout {
    use crate::app::ParameterManagerMsg as M;
    use crate::app::parameter_io::ParameterIoMsg as Io;
    match message {
        M::ClosedSheetsRead { .. }
        | M::Io(Io::ExportPicked { .. } | Io::Exported { .. } | Io::ImportRead { .. }) => {
            DuringCheckout::Hold
        }
        _ => DuringCheckout::Refuse,
    }
}

/// ERC: the results of a run, a live check, the profile reads, writes,
/// migration and drift check are held; every action (a run, a waive form,
/// a rule change, a profile save) is refused (defaults to refuse).
fn erc_during_checkout(message: &crate::app::ErcMsg) -> DuringCheckout {
    use crate::app::ErcMsg as M;
    use crate::app::handlers::erc::LiveErcMsg;
    match message {
        M::ProfileSaved { .. }
        | M::UserDefaultLoaded(_)
        | M::ProfileWriteFinished(_)
        | M::ProfileWritesFlushed(_)
        | M::ProfileWritesWaitedAtQuit(_)
        | M::ProfileWritesRanAtQuit(_)
        | M::ProfileLoadedForUpdate { .. }
        | M::ProfileDriftChecked { .. }
        | M::DefaultProfileMigrated(_)
        | M::RunFinished { .. }
        | M::Live(LiveErcMsg::Finished { .. }) => DuringCheckout::Hold,
        _ => DuringCheckout::Refuse,
    }
}

/// A window's size, place, scale, focus, opening and text pointer run, so the
/// overlay keeps its window's shape; a close or a quit is held and runs, with
/// its unsaved-changes prompt, once the checkout has reported back; the result
/// of a window or geometry task is held; a person's window action (a
/// detach, an undock, a menu row, a drag) is refused.
fn window_during_checkout(message: &WindowMsg) -> DuringCheckout {
    match message {
        WindowMsg::WindowResizedFor(..)
        | WindowMsg::WindowMoved(_)
        | WindowMsg::WindowScaleChanged(..)
        | WindowMsg::WindowFocused(_)
        | WindowMsg::WindowUnfocused(_)
        | WindowMsg::MainWindowOpened(_)
        | WindowMsg::TextPointer(_) => DuringCheckout::Run,
        WindowMsg::WindowCloseRequested(_)
        | WindowMsg::SecondaryWindowClosed(_)
        | WindowMsg::CloseMainWindow
        | WindowMsg::QuitRequested
        | WindowMsg::WindowGeometrySettled(_)
        | WindowMsg::WindowGeometryRead(_)
        | WindowMsg::WindowGeometrySaved(_)
        | WindowMsg::DetachedModalOpened { .. }
        | WindowMsg::UndockedTabOpened { .. }
        | WindowMsg::DetachedPanelOpened { .. }
        | WindowMsg::NativeMenuFailed(_)
        | WindowMsg::ControlsLayoutDetected(_)
        | WindowMsg::WindowFullscreenChanged(..)
        | WindowMsg::MainWindowMonitorSizeRead(_)
        | WindowMsg::GraphicsReported(_)
        | WindowMsg::PipelinesChecked(_) => DuringCheckout::Hold,
        _ => DuringCheckout::Refuse,
    }
}

/// The results of opens, reads, polls, saves, restores, a new project's
/// write and an import are held; a save, a Save As, an open or a new project
/// a person asks for, and an import, are refused. Every variant is named.
fn file_during_checkout(message: &FileMsg) -> DuringCheckout {
    match message {
        FileMsg::NewProjectWritten { .. }
        | FileMsg::SampleProjectUnpacked(_)
        | FileMsg::AltiumImportFinished(_)
        | FileMsg::SchematicOpenFinished { .. }
        | FileMsg::InstanceNoteReady(_)
        | FileMsg::PcbOpenFinished { .. }
        | FileMsg::DocumentReadFinished { .. }
        | FileMsg::HistoryRestoreFinished { .. }
        | FileMsg::DiskReloadFinished { .. }
        | FileMsg::DocumentDiskPolled(_)
        | FileMsg::PortSave(_)
        | FileMsg::PrimitiveSaved(_)
        | FileMsg::SaveAllProbed(_)
        | FileMsg::DirCaseProbed { .. }
        | FileMsg::SaveAllSettled(_)
        | FileMsg::DocumentSaveWaitFailed(_)
        | FileMsg::SaveAsProjectPatched(_)
        | FileMsg::RecentProjectSpelled { .. } => DuringCheckout::Hold,
        FileMsg::Opened(_)
        | FileMsg::NewProject(_)
        | FileMsg::AltiumImportPicked(_)
        | FileMsg::Save
        | FileMsg::SaveAs { .. }
        | FileMsg::SavePrimitiveAs { .. }
        | FileMsg::DiskConflictSaveAsPicked { .. } => DuringCheckout::Refuse,
    }
}

/// The library: the results of its mounts, reads, writes, refreshes,
/// resolves, scans, polls and loads, and of an import, a picker preview, a
/// copy, a review submission and a datasheet upload, are held; every action a
/// person starts (a table add or rename, a cell edit or commit, a row add or
/// delete, a Component editor action, a stock copy, a commit, a picker, the
/// settings) is refused. The action set is large, so it defaults to refuse;
/// every result is named.
fn library_during_checkout(message: &LibraryMessage) -> DuringCheckout {
    use crate::library::messages::{DatasheetMsg, LibraryImportMsg};
    use crate::library::stock_copy::StockCopyMsg;
    use crate::library::{EditorMsg, PickerMsg, PrimitivePickerMsg};
    use LibraryMessage as L;
    match message {
        L::Import(
            LibraryImportMsg::ProgressReported(_)
            | LibraryImportMsg::Finished(_)
            | LibraryImportMsg::GlobalRecorded { .. },
        )
        | L::Picker(PickerMsg::PreviewLoaded { .. })
        | L::PrimitivePicker(
            PrimitivePickerMsg::LooseListed { .. }
            | PrimitivePickerMsg::PreviewLoaded { .. }
            | PrimitivePickerMsg::CopyFinished { .. },
        )
        | L::EditorEvent {
            msg:
                EditorMsg::SubmitForReviewResult(_)
                | EditorMsg::Datasheet(DatasheetMsg::UploadResult(_)),
            ..
        }
        | L::StockCopy(StockCopyMsg::CopyFinished(_)) => DuringCheckout::Hold,
        L::Noop
        | L::AddLibraryFileWritten { .. }
        | L::BrowserCommitPendingDone { .. }
        | L::LibraryComponentResolved { .. }
        | L::BoardPartResolved { .. }
        | L::DesignatorsScanned { .. }
        | L::SymbolChoiceResolved { .. }
        | L::ComponentPreviewOpened { .. }
        | L::MountFinished { .. }
        | L::WriteFinished(_)
        | L::RefreshFinished { .. }
        | L::PreviewsReread { .. }
        | L::EditorReloaded { .. }
        | L::PreviewTabResolved { .. }
        | L::AlternateSymbolResolved { .. }
        | L::RowSummariesRead { .. }
        | L::GitReinitFinished { .. }
        | L::ComponentsPanelDetailsLoaded { .. }
        | L::PropertiesFootprintCardLoaded { .. }
        | L::ExternalEditsPolled(_)
        | L::DriftChecked(_)
        | L::SymbolDeleteClosedSheetsScanned(_)
        | L::SymbolDeleteClosedSheetsVerified(_)
        | L::LibraryUpdateSymbolsRead(_)
        | L::PricingRefreshFinished { .. }
        | L::ComponentsPanelThumbnailsLoaded(..)
        | L::BrowserPreviewLoaded { .. } => DuringCheckout::Hold,
        _ => DuringCheckout::Refuse,
    }
}

impl Signex {
    /// Why a running checkout refuses `message`; `None` when none runs or it
    /// runs or is held.
    pub(crate) fn checkout_refusal(&self, message: &Message) -> Option<Translatable> {
        self.interaction_state.branch_checkout.as_ref()?;
        (during_checkout(message) == DuringCheckout::Refuse)
            .then(|| Translatable::new(ids::PROJECT_VCS_SWITCHING_REFUSED))
    }

    /// The one choke point (`Signex::update`): `message` back when it runs
    /// now, `None` when a checkout holds or refuses it.
    pub(crate) fn admit_during_checkout(&mut self, message: Message) -> Option<Message> {
        let Some(checkout) = self.interaction_state.branch_checkout.as_mut() else {
            return Some(message);
        };
        match during_checkout(&message) {
            DuringCheckout::Run => Some(message),
            DuringCheckout::Hold => {
                checkout.held.push(message);
                None
            }
            DuringCheckout::Refuse => {
                if !checkout.refusal_said {
                    checkout.refusal_said = true;
                    let line = t!(self.ui_state.i18n, ids::PROJECT_VCS_SWITCHING_REFUSED);
                    crate::diagnostics::log_warning(line.into_string());
                }
                self.answer_refused_agent_result(&message);
                None
            }
        }
    }

    /// A refused edit's reads or check run is no longer in flight, and its
    /// caller is answered with the refusal instead of waiting for ever. So is
    /// the caller of a refused Apply of the comparison (#4445), which was
    /// never counted as in flight.
    fn answer_refused_agent_result(&mut self, message: &Message) {
        let reason = Translatable::new(ids::PROJECT_VCS_SWITCHING_REFUSED);
        let (ticket, id) = match message {
            Message::Pcb(PcbMsg::CompareBoard(CompareBoardMsg::Job(step))) => {
                // Its ids may stand for other values after the switch.
                let reason = Translatable::new(ids::COMMAND_NEEDS_CHOICE_SWITCH_RUNNING)
                    .arg("file", step.board().display().to_string());
                let waiting = step.waiting();
                return self.refuse_waiting(waiting.ticket, waiting.command.as_str(), reason);
            }
            Message::Agent(AgentMsg::EditReadsLoaded(loaded)) => {
                (loaded.ticket, loaded.command.as_str().to_string())
            }
            Message::Agent(AgentMsg::CheckFinished(finished)) => {
                // A refused check keeps no DRC run either (#4093).
                if let Some(generation) = finished.request.drc_run
                    && self.document_state.abandon_pcb_drc(generation)
                {
                    self.refresh_panel_ctx();
                }
                (
                    finished.request.ticket,
                    finished.request.command.as_str().to_string(),
                )
            }
            _ => return,
        };
        self.document_state.agent_edit_landed();
        self.refuse_waiting(ticket, &id, reason);
    }

    /// The checkout to `branch` started: the app is modal from now on.
    pub(crate) fn begin_checkout(&mut self, branch: String) {
        self.interaction_state.branch_checkout = Some(Box::new(Checkout {
            branch,
            held: Vec::new(),
            refusal_said: false,
        }));
        self.forget_closed_lane_nets();
    }

    /// The checkout reported back: the app is no longer modal, and the
    /// messages held meanwhile run, one after another in the order they came.
    pub(crate) fn end_checkout(&mut self) -> Task<Message> {
        let Some(checkout) = self.interaction_state.branch_checkout.take() else {
            return Task::none();
        };
        if checkout.held.is_empty() {
            return Task::none();
        }
        Task::stream(iced::futures::stream::iter(checkout.held))
    }

    /// The branch a running checkout moves to, `None` when none runs.
    pub(crate) fn checkout_branch(&self) -> Option<&str> {
        let checkout = self.interaction_state.branch_checkout.as_deref()?;
        Some(checkout.branch.as_str())
    }
}

#[cfg(test)]
#[path = "branch_checkout_tests.rs"]
mod tests;
