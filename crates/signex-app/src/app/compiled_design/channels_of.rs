//! Which channels a sheet has, the channel tabs, opening a compiled row and
//! the read-only gate of a channel tab. A sheet's channels come from the
//! repeated sheet symbols that place it: no compile is needed for them.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_types::schematic::{ChannelOccurrence, ChannelRepeat, SelectedItem};

use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::{Message, Signex};

impl Signex {
    /// The last compile of the active project, if it was compiled.
    pub(crate) fn compiled_design(&self) -> Option<&signex_net::CompiledDesign> {
        let project = self.compile_target()?;
        let result = self.document_state.compiled_design.results.get(&project)?;
        Some(result.design.as_ref())
    }

    /// The channels of every repeated placement of the sheet file `sheet`
    /// found on the project's open sheets (and in the last compile of the
    /// active project), in placement then channel order; empty when the
    /// sheet is not repeated.
    pub(crate) fn sheet_channels(&self, sheet: &Path) -> Vec<ChannelOccurrence> {
        let mut channels: Vec<ChannelOccurrence> = Vec::new();
        for (parent, engine) in &self.document_state.engines {
            let dir = parent.parent().unwrap_or_else(|| Path::new(""));
            for cs in &engine.document().child_sheets {
                if !self.same_sheet(&dir.join(&cs.filename), sheet) {
                    continue;
                }
                if let Some(repeat) = ChannelRepeat::parse(&cs.name) {
                    push_new(&mut channels, repeat.occurrences());
                }
            }
        }
        if channels.is_empty()
            && let Some(project) = self.compile_target()
            && let Some(result) = self.document_state.compiled_design.results.get(&project)
        {
            for row in &result.design.sheets {
                let is_this = result.path_of(&row.key).is_some_and(|p| p == sheet);
                if let (true, Some(repeat)) = (is_this, &row.repeat) {
                    push_new(&mut channels, repeat.occurrences());
                }
            }
        }
        channels
    }

    /// The designator `base` takes in `channel`, through the active
    /// project's channel naming (the default naming outside a project).
    pub(crate) fn channel_designator(&self, base: &str, channel: &ChannelOccurrence) -> String {
        self.channel_naming().designator(base, channel)
    }

    /// Two spellings of one sheet file, under the project's key rules.
    fn same_sheet(&self, a: &Path, b: &Path) -> bool {
        let fold =
            crate::app::state::project_case::fold_of(self.document_state.active_document_project());
        crate::app::project_sheets::sheet_key_with(a, None, fold)
            == crate::app::project_sheets::sheet_key_with(b, None, fold)
            && a.parent().map(normal) == b.parent().map(normal)
    }

    /// The channel (1-based index) the sheet at `path` shows, `None` for
    /// Editor. A view counts only while the sheet still has that channel:
    /// once its parent is closed or its Repeat is gone the strip hides,
    /// and a view left behind would lock the sheet against edits with no
    /// tab to switch back with (#2737).
    pub(crate) fn shown_channel(&self, path: &Path) -> Option<u32> {
        let index = self.document_state.compiled_design.shown_channel(path)?;
        let channels = self.sheet_channels(path);
        channels.iter().any(|c| c.index == index).then_some(index)
    }

    /// Show the sheet at `sheet` on channel `channel`, or on Editor for
    /// `None`: the document-side list every edit gate reads (#2737),
    /// written by the core (`DocumentState::show_channel`).
    pub(crate) fn set_shown_channel(&mut self, sheet: PathBuf, channel: Option<u32>) {
        self.document_state.show_channel(sheet, channel);
    }

    /// A tab of the channel strip was picked.
    pub(super) fn pick_channel(&mut self, sheet: PathBuf, channel: Option<u32>) {
        self.ui_state.compiled_design.refusal_noted = None;
        self.set_shown_channel(sheet, channel);
    }

    /// A tree row was clicked: select it and open its sheet; a channel row
    /// opens the sheet on that channel's tab, unless `on_editor` (a
    /// Ctrl+click, #2658) asks for the source sheet itself, on Editor.
    pub(super) fn open_compiled_row(&mut self, row: usize, on_editor: bool) -> Task<Message> {
        let Some(project) = self.compile_target() else {
            return Task::none();
        };
        let Some(result) = self.document_state.compiled_design.results.get(&project) else {
            return Task::none();
        };
        let Some(sheet) = result.design.sheets.get(row) else {
            return Task::none();
        };
        let Some(path) = result.path_of(&sheet.key).cloned() else {
            return Task::none();
        };
        let channel = sheet
            .channel
            .as_ref()
            .map(|c| c.index)
            .filter(|_| !on_editor);
        let placement = (sheet.channel.is_none()).then(|| sheet.path.clone());
        self.ui_state.compiled_design.selected = Some(row);
        self.set_shown_channel(path.clone(), channel);
        let open = match placement {
            Some(placement) => SheetOpen::at(Some(placement)),
            None => SheetOpen::plain(),
        };
        self.open_sheet(path, open)
    }

    /// A part or net row was clicked: open the sheet instance it is on (a
    /// channel on its tab), select the element and centre on it.
    pub(super) fn open_compiled_target(
        &mut self,
        target: &signex_net::CompiledTarget,
    ) -> Task<Message> {
        let Some(project) = self.compile_target() else {
            return Task::none();
        };
        let Some(result) = self.document_state.compiled_design.results.get(&project) else {
            return Task::none();
        };
        let Some(path) = result.path_of(&target.sheet).cloned() else {
            return Task::none();
        };
        let row = result.design.sheets.iter().position(|s| {
            s.repeat.is_none() && s.key == target.sheet && s.path == target.occurrence
        });
        let channel = row
            .and_then(|r| result.design.sheets[r].channel.as_ref())
            .map(|c| c.index);
        self.ui_state.compiled_design.selected = row;
        self.set_shown_channel(path.clone(), channel);
        let item = Some(SelectedItem::new(target.id, target.kind));
        let then = match target.at {
            Some(at) => AfterOpen::FocusAt {
                x: at.x,
                y: at.y,
                item,
            },
            None => AfterOpen::Reveal { item },
        };
        let open = match channel {
            Some(_) => SheetOpen::plain(),
            None => SheetOpen::at(Some(target.occurrence.clone())),
        };
        self.open_sheet(path, open.then(then))
    }

    /// `Some(reason)` when the sheet an edit acts on shows a channel tab:
    /// a compiled view is read-only. Said in Messages once per channel.
    ///
    /// Whether to refuse is decided from document state alone
    /// (`CompiledDesigns::channel_views`, #2737); only the wording and the
    /// once-per-channel note are the GUI's.
    pub(crate) fn refuse_if_channel_view(&mut self) -> Option<String> {
        let path = self.document_state.edit_path()?.to_path_buf();
        self.refuse_if_channel_view_at(&path)
    }

    /// [`Self::refuse_if_channel_view`] for the sheet at `path`, active or
    /// not (the Parameter Manager's other listed sheets).
    pub(crate) fn refuse_if_channel_view_at(&mut self, path: &Path) -> Option<String> {
        let path = path.to_path_buf();
        let listed = self.document_state.compiled_design.shown_channel(&path)?;
        let Some(channel) = self
            .sheet_channels(&path)
            .into_iter()
            .find(|c| c.index == listed)
        else {
            // The sheet no longer has that channel: the view is gone, and
            // the edit goes ahead.
            self.document_state.show_channel(path, None);
            return None;
        };
        let (index, name) = (channel.index, channel.name);
        let i18n: &signex_i18n::I18n = &self.ui_state.i18n;
        let line = signex_i18n::t!(
            i18n,
            signex_i18n::ids::PANELS_CHANNEL_READ_ONLY,
            "channel" => name.as_str()
        )
        .into_string();
        let noted = &mut self.ui_state.compiled_design.refusal_noted;
        if noted.as_ref() != Some(&(path.clone(), index)) {
            *noted = Some((path, index));
            crate::diagnostics::log_warning(&line);
        }
        Some(line)
    }
}

/// The channel tab (1-based index) among a sheet's `channels` that shows a
/// copy in the channel named `channel` (the innermost name of a channel
/// inside another, `A1/CH2`): its own, else the sheet's first; `None` when
/// the sheet shows no channels. Compare variants and the Variants panel
/// open a channel's copy here (#3136, #3153).
pub(crate) fn channel_tab_of(channels: &[ChannelOccurrence], channel: &str) -> Option<u32> {
    let innermost = channel.rsplit('/').next().unwrap_or(channel);
    channels
        .iter()
        .find(|occurrence| occurrence.name == innermost)
        .or_else(|| channels.first())
        .map(|occurrence| occurrence.index)
}

/// Add the channels not listed yet, keeping the order.
fn push_new(into: &mut Vec<ChannelOccurrence>, channels: Vec<ChannelOccurrence>) {
    for channel in channels {
        if !into.contains(&channel) {
            into.push(channel);
        }
    }
}

/// A folder path without `.` steps, for comparing two spellings.
fn normal(dir: &Path) -> PathBuf {
    dir.components()
        .filter(|c| !matches!(c, std::path::Component::CurDir))
        .collect()
}
