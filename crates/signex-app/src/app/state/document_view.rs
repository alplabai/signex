//! The GUI side of the open documents: dock, panels, dialogs, drafts and
//! per-window views. Moved out of `DocumentState`, the proto-core, in ADR-0006
//! slice 4a (#2326).

use std::path::Path;

use crate::app::restore_job::UnreadableRestore;
use crate::dock::DockArea;

use super::{
    BomPreviewState, ErrorNotice, LiveDrawingEdit, NetlistIncompletePrompt, NoticeAction,
    PageSetupMemory, PreviewState, ProjectId, RasterQueue, TabPlacements, navigator_job, net_nav,
    window_hierarchies,
};

pub struct DocumentViewState {
    pub dock: DockArea,
    /// Change detection + debounce for persisting `dock` (#692). The
    /// write itself runs as a `Task`; see `handlers/dock/layout_persist.rs`.
    pub dock_layout_sync: crate::dock::DockLayoutSync,
    /// The Components filter + Library Browser queries and the debounce
    /// that persists them (#859); see `handlers/dock/search_prefs_persist.rs`.
    pub search_prefs: crate::persist::SearchPrefsSync,
    /// Off-thread Navigator hierarchy assembly (#1470).
    pub navigator_job: navigator_job::NavigatorJob,
    /// Hierarchies of the other projects undocked windows show (#2021).
    pub window_hierarchies: window_hierarchies::WindowHierarchies,
    /// Which font families the Messages panel has already said an open
    /// document names but this machine lacks (#510), so each is reported
    /// once per project, or per sheet in no project (#3401).
    pub missing_fonts: crate::fonts::document_report::MissingFontReporter,
    /// Replace with another font... runs waiting for and reading their
    /// project's sheets, one at a time (#3401).
    pub font_replaces: crate::app::FontReplaces,
    /// The Font list's Add installed font... picker, while open (#3401 Q13).
    pub installed_font_picker: Option<crate::app::InstalledFontPicker>,
    /// v0.26-E — process-local clipboard for footprint-editor pad
    /// Cut / Copy / Paste. Survives tab switches so a pad copied from
    /// one footprint can be pasted into another. `None` until the
    /// first Cut / Copy. Replaced wholesale on every copy. Keyed by
    /// no path on purpose — Altium parity is single-slot, last-write-
    /// wins.
    pub pad_clipboard: Option<crate::library::editor::footprint::state::EditorPad>,
    /// Project tab state per loaded project (#1202): selected section and
    /// the General history. Outlives the tab, dropped with the project.
    pub project_tabs: std::collections::HashMap<ProjectId, crate::app::ProjectTabState>,
    /// BOM Studio tab state per project (#2793); dropped with the project.
    pub bom_studio_tabs: std::collections::HashMap<ProjectId, crate::app::bom_tab::BomStudioTab>,
    /// The one store of half-typed title-block and paper-edge text (#2027);
    /// every panel context holds a handle to it.
    pub drafts: crate::panels::PanelDrafts,
    /// The drawing field being typed, if any (#2768).
    pub(crate) live_drawing_edit: Option<LiveDrawingEdit>,
    /// The selection the Line Width box's text was typed under (#2767).
    pub(crate) line_width_draft_selection: Option<uuid::Uuid>,
    pub panel_ctx: crate::panels::PanelContext,
    /// The panel context of each undocked document window, so its dock
    /// panels show and edit that window's sheet (#1966).
    pub window_panel_ctx: std::collections::HashMap<iced::window::Id, crate::panels::PanelContext>,
    /// What each window context was last built from; see `window_ctx_key`.
    pub(crate) window_panel_ctx_keys:
        std::collections::HashMap<iced::window::Id, crate::app::runtime::WindowCtxKey>,
    /// Print-preview overlay state. `Some` while the preview dialog is
    /// open. Doubles as the unified PDF Export modal — `File → Export
    /// PDF` and `File → Print Preview` both populate this field.
    pub preview: Option<PreviewState>,
    /// Page setup (size, orientation, margins, scale) each document last used
    /// in the PDF export modal, restored when it reopens for the same
    /// document. Session-only; never written to disk.
    pub page_setup_memory: PageSetupMemory,
    /// The sheet symbol each child tab was descended through (#1133).
    pub tab_placements: TabPlacements,
    /// Sheet history, net highlight, hover insight and the project net index
    /// they read (#1270, #1271, #1272).
    pub net_nav: net_nav::NetNavState,
    /// Each open sheet's border and the objects outside it (#3845).
    pub(crate) off_sheet: crate::app::off_sheet::OffSheetCues,
    /// Each shown sheet's texts drawn in a stand-in font (#3739).
    pub(crate) stand_in_texts: crate::app::stand_in_texts::StandInTexts,
    /// Generation counter and in-flight job of the preview renderer.
    pub raster_queue: RasterQueue,
    /// The app's one user-visible error card. `Some` while it is shown;
    /// cleared by `OverlayMsg::DismissErrorNotice`.
    ///
    /// Not export-only, despite the heading it used to hardcode: the
    /// project-close path already raised it for "could not save N
    /// file(s)", so a failed close announced itself to the user as
    /// "Export Failed" (#532). The title now travels with the message.
    pub error_notice: Option<ErrorNotice>,
    /// The last History restore refused because its file could not be read,
    /// until the next one starts: asked again over the same bytes, it goes
    /// ahead (#4566).
    pub(crate) unreadable_restore: Option<UnreadableRestore>,
    /// Cards raised through [`Self::raise_or_queue_notice`] while another
    /// was up, shown in turn as each card closes (#3749).
    pub queued_notices: std::collections::VecDeque<ErrorNotice>,
    /// A queued File Changed on Disk card whose turn came: it shows only
    /// once its file was compared again, so its Overwrite never acts on a
    /// refusal that no longer holds (#3749).
    pub(crate) disk_card_recheck: Option<DiskCardRecheck>,
    /// #431 — pending "Export anyway (incomplete)?" prompt. `Some` while the
    /// netlist-incomplete modal is up, waiting on the user's choice. Set by
    /// `handle_export_netlist_finished` when the derived netlist has a hole;
    /// cleared by both prompt actions (Export anyway / Cancel).
    pub netlist_incomplete_prompt: Option<NetlistIncompletePrompt>,
    /// BOM preview state. `Some` while the BOM Export modal is open.
    /// Mirrors the Print Preview pattern: the user adjusts grouping /
    /// include flags / format / variant in the modal and clicks
    /// Export to drive the file picker with the chosen options.
    pub bom_preview: Option<BomPreviewState>,
    /// Right-dock History panel state — current generation counter,
    /// last loaded entries, the path the load was issued for. Driven
    /// by `Message::HistoryLoaded` and re-targeted on tab switch.
    pub history: crate::panels::history::HistoryPanelState,
    /// The History panel state of each undocked document window, swapped in
    /// with its panel context so the window shows and restores its own file
    /// (#2067).
    pub(crate) window_history:
        std::collections::HashMap<iced::window::Id, crate::panels::history::HistoryPanelState>,
    /// The Gerber Viewer tab (mockup rows 193 and 193f): the package shown
    /// and the app-wide recent packages. Its slice owns it.
    pub gerber_viewer: crate::app::gerber_viewer::GerberViewerState,
    /// What each open block diagram's tab shows (mockup rows 171 and 210):
    /// selection, tool, camera, pane, popovers and the Re-sync review, by the
    /// path `DocumentState::block_diagrams` holds the diagram under.
    pub block_diagrams: std::collections::BTreeMap<
        std::path::PathBuf,
        crate::app::block_diagram::BlockDiagramViewState,
    >,
    /// The last block diagram sync check started (#3179): one counter for
    /// every tab, kept when a tab closes, so an overtaken check is told
    /// apart across a close and reopen.
    pub block_diagram_checks: u64,
}

/// A queued File Changed on Disk card taken off the queue, waiting for its
/// file to be compared again (#3749).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DiskCardRecheck {
    /// The card as it was queued, shown as it is when the file cannot be read.
    pub(crate) notice: ErrorNotice,
    /// Whether the read that compares the file has started.
    pub(crate) reading: bool,
}

impl DiskCardRecheck {
    pub(crate) fn path(&self) -> Option<&Path> {
        disk_card_path(&self.notice)
    }
}

/// The file a File Changed on Disk card is about.
fn disk_card_path(notice: &ErrorNotice) -> Option<&Path> {
    match &notice.action {
        Some(NoticeAction::DiskChanged { path, .. }) => Some(path),
        _ => None,
    }
}

impl DocumentViewState {
    /// Show `notice`, or queue it behind the card that is up, so neither
    /// card is lost. A card already up or queued is not queued again, and a
    /// file has one File Changed on Disk card: a newer refusal replaces it.
    /// A card waiting for its re-check holds the place of the card up.
    pub(crate) fn raise_or_queue_notice(&mut self, notice: ErrorNotice) {
        if let Some(path) = disk_card_path(&notice).map(Path::to_path_buf) {
            if self.recheck_is_for(&path) {
                self.disk_card_recheck = None;
            }
            if self.error_notice.as_ref().and_then(disk_card_path) == Some(path.as_path()) {
                self.error_notice = Some(notice);
                return;
            }
            let same_file = |queued: &&mut ErrorNotice| disk_card_path(queued) == Some(&*path);
            if let Some(queued) = self.queued_notices.iter_mut().find(same_file) {
                *queued = notice;
                return;
            }
        }
        let occupied = !self.card_slot_free();
        let known =
            self.error_notice.as_ref() == Some(&notice) || self.queued_notices.contains(&notice);
        if !occupied {
            self.error_notice = Some(notice);
        } else if !known {
            self.queued_notices.push_back(notice);
        }
    }

    /// Close the card that is up; the next queued card takes its place. A
    /// File Changed on Disk card waits for its re-check instead, and while
    /// one does the queue stays where it is.
    pub(crate) fn close_error_notice(&mut self) {
        self.error_notice = None;
        if self.disk_card_recheck.is_none() {
            self.show_next_queued_notice();
        }
    }

    /// The queue's next card goes up, or to its re-check.
    pub(crate) fn show_next_queued_notice(&mut self) {
        let Some(next) = self.queued_notices.pop_front() else {
            return;
        };
        if disk_card_path(&next).is_some() {
            self.disk_card_recheck = Some(DiskCardRecheck {
                notice: next,
                reading: false,
            });
        } else {
            self.error_notice = Some(next);
        }
    }

    /// Drop the File Changed on Disk cards of `path` still queued or
    /// waiting for their re-check: their refusal no longer holds (#3749).
    pub(crate) fn drop_queued_disk_cards(&mut self, path: &Path) {
        self.queued_notices
            .retain(|queued| disk_card_path(queued) != Some(path));
        if self.recheck_is_for(path) {
            self.disk_card_recheck = None;
            if self.error_notice.is_none() {
                self.show_next_queued_notice();
            }
        }
    }

    /// [`Self::drop_queued_disk_cards`], and close the card of `path` when
    /// it is up: a save of the file landed, so nothing is left to choose.
    pub(crate) fn drop_disk_cards(&mut self, path: &Path) {
        self.drop_queued_disk_cards(path);
        if self.error_notice.as_ref().and_then(disk_card_path) == Some(path) {
            self.close_error_notice();
        }
    }

    /// Whether no card is up and none waits for its re-check: a card raised
    /// now would not go ahead of a queued File Changed on Disk card.
    pub(crate) fn card_slot_free(&self) -> bool {
        self.error_notice.is_none() && self.disk_card_recheck.is_none()
    }

    fn recheck_is_for(&self, path: &Path) -> bool {
        (self.disk_card_recheck.as_ref()).is_some_and(|recheck| recheck.path() == Some(path))
    }
}

#[cfg(test)]
impl DocumentViewState {
    /// A queued File Changed on Disk card of `path` taken off the queue,
    /// its re-check read started: the card slot is held with no card up.
    pub(crate) fn hold_slot_for_a_disk_card_recheck(&mut self, path: &Path) {
        let drift = crate::persist::DiskDrift::Changed;
        self.disk_card_recheck = Some(DiskCardRecheck {
            notice: ErrorNotice::disk_changed(path.to_path_buf(), drift),
            reading: true,
        });
    }
}
