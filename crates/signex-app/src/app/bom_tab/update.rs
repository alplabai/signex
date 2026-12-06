//! Routing a BOM Studio tab's messages. Every one changes the tab's own
//! state; the ones that change what the model reads (variant, build
//! quantity, overage, currency) ask for a new build off the update thread,
//! and the two numbers are kept for the project in `prefs.json` through the
//! ordered prefs write.

use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::msg::{BomStudioMsg, TabEvent};
use super::state::Menu;
use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::state::ProjectId;
use crate::app::{BomPreviewMsg, Message, Signex};

/// The widget id of the filter box, for Ctrl+F.
pub(crate) const FILTER_ID: &str = "bom_studio.filter";

/// `menu` pressed again closes it; another one takes its place.
fn toggled(held: Option<Menu>, menu: Menu) -> Option<Menu> {
    (held != Some(menu)).then_some(menu)
}

impl Signex {
    /// Route one BOM Studio message.
    pub(crate) fn dispatch_bom_studio_message(&mut self, msg: BomStudioMsg) -> Task<Message> {
        match msg {
            BomStudioMsg::Tab { project_id, event } => self.bom_studio_event(project_id, event),
            BomStudioMsg::Refresh(msg) => self.dispatch_bom_refresh(msg),
            BomStudioMsg::Built {
                project_id,
                generation,
                result,
            } => {
                self.bom_studio_built(project_id, generation, *result);
                Task::none()
            }
            BomStudioMsg::OverageKept(result) => {
                if let Err(why) = result {
                    let line =
                        t!(self.ui_state.i18n, ids::BOM_STUDIO_OVERAGE_NOT_KEPT, "why" => why);
                    crate::diagnostics::log_error_line(line.into_string());
                    self.sync_diagnostics_panel_ctx();
                }
                Task::none()
            }
            BomStudioMsg::Export(event) => self.bom_export_event(event),
        }
    }

    fn bom_studio_event(&mut self, id: ProjectId, event: TabEvent) -> Task<Message> {
        let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) else {
            return Task::none();
        };
        // A snapshot is data to read: what would build it again is refused.
        if tab.snapshot.is_some() && super::export::refused_on_snapshot(&event) {
            return Task::none();
        }
        match event {
            TabEvent::VariantMenuToggled => tab.menu = toggled(tab.menu, Menu::Variant),
            TabEvent::VariantPicked(variant) => {
                tab.menu = None;
                if tab.variant == variant {
                    return Task::none();
                }
                tab.variant = variant;
                tab.selected = None;
                return self.request_bom_studio_build(id);
            }
            TabEvent::BuildQtyEdited(text) => return self.bom_studio_boards_edited(id, text),
            TabEvent::OverageEdited(text) => return self.bom_studio_overage_edited(id, text),
            TabEvent::CurrencyMenuToggled => tab.menu = toggled(tab.menu, Menu::Currency),
            TabEvent::CurrencyPicked(code) => {
                tab.menu = None;
                if tab.currency.as_deref() == Some(code.as_str()) {
                    return Task::none();
                }
                tab.currency = Some(code);
                return self.request_bom_studio_build(id);
            }
            TabEvent::FilterEdited(text) => tab.query.text = text,
            TabEvent::FilterPicked(filter) => tab.query.filter = filter,
            TabEvent::FilterCleared => {
                if tab.query.text.is_empty() {
                    tab.query.filter = Default::default();
                } else {
                    tab.query.text.clear();
                }
            }
            TabEvent::FilterFocusRequested => {
                return iced::widget::operation::focus(iced::widget::Id::new(FILTER_ID));
            }
            TabEvent::HeaderPressed(column) => tab.sort_by(column),
            TabEvent::LineSelected(line) => tab.selected = Some(line),
            TabEvent::LineToggled(line) => toggle(&mut tab.expanded, line),
            TabEvent::LineChecked(line) => toggle(&mut tab.checked, line),
            TabEvent::AllChecked => {
                let shown: Vec<String> = tab
                    .visible_lines()
                    .iter()
                    .map(|line| line.id.clone())
                    .collect();
                if shown.iter().all(|id| tab.checked.contains(id)) {
                    tab.checked.clear();
                } else {
                    tab.checked.extend(shown);
                }
            }
            TabEvent::SelectionMoved { down } => tab.move_selection(down),
            TabEvent::SelectionToggled => {
                if let Some(line) = tab.selected_line().map(|line| line.id.clone()) {
                    toggle(&mut tab.expanded, line);
                }
            }
            TabEvent::ColumnsMenuToggled => {
                tab.drag = None;
                tab.menu = toggled(tab.menu, Menu::Columns);
            }
            TabEvent::ColumnToggled(column) => tab.toggle_column(column),
            TabEvent::ColumnsReset => tab.reset_columns(),
            TabEvent::ColumnGripPressed(column) => tab.drag = Some(column),
            TabEvent::ColumnDropped(onto) => {
                if let Some(dragged) = tab.drag.take() {
                    tab.reorder(&dragged, &onto);
                }
            }
            TabEvent::ColumnPresetRequested => return self.save_bom_column_preset(id),
            TabEvent::CrossProbeRequested(line) => return self.bom_studio_cross_probe(id, &line),
            TabEvent::Edit(event) => return self.bom_studio_edit_event(id, event),
            TabEvent::Sourcing(event) => return self.bom_studio_sourcing(id, event),
        }
        Task::none()
    }

    /// The Build qty box was edited: the text is kept as typed, and a whole
    /// number of at least 1 reprices the lines and is kept for the project.
    fn bom_studio_boards_edited(&mut self, id: ProjectId, text: String) -> Task<Message> {
        let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) else {
            return Task::none();
        };
        let boards = text.trim().parse::<u32>().ok().filter(|&n| n >= 1);
        tab.boards_text = text;
        let Some(boards) = boards.filter(|&n| n != tab.boards) else {
            return Task::none();
        };
        tab.boards = boards;
        Task::batch([
            self.keep_bom_studio_boards(id, boards),
            self.request_bom_studio_build(id),
        ])
    }

    /// The Overage box was edited: the text is kept as typed, and a
    /// percentage from 0 to 100 re-needs the lines and is kept for the
    /// project.
    fn bom_studio_overage_edited(&mut self, id: ProjectId, text: String) -> Task<Message> {
        let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) else {
            return Task::none();
        };
        let overage = crate::bom_overage::parse_percent(&text);
        tab.overage_text = text;
        let Some(overage) = overage.filter(|&o| o != tab.overage) else {
            return Task::none();
        };
        tab.overage = overage;
        Task::batch([
            self.keep_bom_studio_overage(id, overage),
            self.request_bom_studio_build(id),
        ])
    }

    /// Keep `boards` for the project in `prefs.json`, off the UI thread, with
    /// the BOM dialog's Boards quantity.
    fn keep_bom_studio_boards(&mut self, id: ProjectId, boards: u32) -> Task<Message> {
        let Some(project) = self
            .document_state
            .project_by_id(id)
            .map(|project| project.path.clone())
        else {
            return Task::none();
        };
        let kept = &mut self.document_view.bom_boards;
        let Some(value) = kept.keep(&project, boards) else {
            return Task::none();
        };
        let sink = Arc::clone(&kept.store);
        crate::io_ports::prefs::keep_merged(
            crate::bom_boards::PREFS_KEY,
            move || sink.write(&value),
            |result| Message::BomPreview(BomPreviewMsg::BoardsKept(result)),
        )
    }

    /// Keep `overage` for the project in `prefs.json`, off the UI thread.
    fn keep_bom_studio_overage(
        &mut self,
        id: ProjectId,
        overage: signex_output::bom::studio::Overage,
    ) -> Task<Message> {
        let Some(project) = self
            .document_state
            .project_by_id(id)
            .map(|project| project.path.clone())
        else {
            return Task::none();
        };
        let kept = &mut self.document_view.bom_overage;
        let Some(value) = kept.keep(&project, overage) else {
            return Task::none();
        };
        let sink = Arc::clone(&kept.store);
        crate::io_ports::prefs::keep_merged(
            crate::bom_overage::PREFS_KEY,
            move || sink.write(&value),
            |result| Message::from(BomStudioMsg::OverageKept(result)),
        )
    }

    /// Cross-probe to schematic: open the sheet of the line's first part and
    /// reveal that part there.
    pub(super) fn bom_studio_cross_probe(&mut self, id: ProjectId, line: &str) -> Task<Message> {
        let Some(place) = self
            .document_view
            .bom_studio_tabs
            .get(&id)
            .and_then(|tab| {
                let built = tab.built.as_ref()?;
                let line = built.model.lines.iter().find(|l| l.id == line)?;
                line.designators
                    .iter()
                    .find_map(|designator| built.places.get(designator))
            })
            .cloned()
        else {
            return Task::none();
        };
        let item = SelectedItem::new(place.symbol, SelectedKind::Symbol);
        self.open_sheet(
            place.path,
            SheetOpen::plain().then(AfterOpen::Reveal { item: Some(item) }),
        )
    }
}

/// `value` in `set` if it is not, out of it if it is.
fn toggle(set: &mut std::collections::BTreeSet<String>, value: String) {
    if !set.remove(&value) {
        set.insert(value);
    }
}
