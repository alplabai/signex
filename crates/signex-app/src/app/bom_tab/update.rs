//! Routing a BOM Studio tab's messages. Every one changes the tab's own
//! state; the ones that change what the model reads (variant, build
//! quantity, overage, currency) ask for a new build off the update thread.
//! The Build quantity and the overages are the project's (`settings`).

use iced::Task;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::msg::{BomStudioMsg, TabEvent};
use super::state::Menu;
use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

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
            BomStudioMsg::PrefsForgotten {
                project_id,
                key,
                result,
            } => {
                self.bom_prefs_forgotten(project_id, key, result);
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
