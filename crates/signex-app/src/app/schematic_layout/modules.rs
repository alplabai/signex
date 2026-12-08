//! The Modules panel and the canvas Module menu (#3666, mockup row m234).
//! Every action edits the project's modules through the commands' path
//! (`project_tab::layout`), one step of its General history each. A part
//! belongs to one module: adding it to another moves it, and Messages says
//! from where. Selecting a module selects its parts on the sheet in view.

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::project::{MovedPart, ProjectLayout};
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::state::ModulesMsg;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The parts of `items` on `sheet`, by designator, in the order given, each
/// once: power ports are not parts.
pub(crate) fn designators_of(
    sheet: &signex_types::schematic::SchematicSheet,
    items: &[SelectedItem],
) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for item in items.iter().filter(|i| i.kind == SelectedKind::Symbol) {
        let Some(symbol) = sheet.symbols.iter().find(|s| s.uuid == item.uuid) else {
            continue;
        };
        let reference = symbol.reference.trim();
        if symbol.is_power || reference.is_empty() || parts.iter().any(|p| p == reference) {
            continue;
        }
        parts.push(reference.to_string());
    }
    parts
}

/// The part of `parts` with the most pins on `sheet`, the first of equals:
/// a new module's core.
fn most_pins(sheet: &signex_types::schematic::SchematicSheet, parts: &[String]) -> Option<String> {
    let pins = |part: &String| {
        sheet
            .symbols
            .iter()
            .filter(|s| s.reference.trim() == part)
            .filter_map(|s| sheet.resolve_lib_symbol(s).map(|lib| lib.pins.len()))
            .max()
            .unwrap_or(0)
    };
    let mut best: Option<(&String, usize)> = None;
    for part in parts {
        let count = pins(part);
        if best.is_none_or(|(_, most)| count > most) {
            best = Some((part, count));
        }
    }
    best.map(|(part, _)| part.clone())
}

/// The first "Module N" title no module has.
fn fresh_title(layout: &ProjectLayout, named: impl Fn(usize) -> String) -> String {
    (1..)
        .map(&named)
        .find(|title| layout.modules.iter().all(|m| &m.title != title))
        .unwrap_or_default()
}

impl Signex {
    pub(crate) fn handle_modules_message(&mut self, msg: ModulesMsg) -> Task<Message> {
        // The pointer crossing the panel changes nothing else.
        if let ModulesMsg::PointerMoved(inside) = msg {
            self.ui_state.schematic_layout.modules.pointer_inside = inside;
            return Task::none();
        }
        self.interaction_state.context_menu = None;
        self.interaction_state.context_submenu = None;
        let state = &mut self.ui_state.schematic_layout.modules;
        match msg {
            ModulesMsg::PointerMoved(_) => {}
            ModulesMsg::FindEdited(text) => state.find = text,
            ModulesMsg::ModuleToggled(id) => {
                if !state.expanded.remove(&id) {
                    state.expanded.insert(id);
                }
            }
            ModulesMsg::ModulePicked(id) => {
                state.picked = Some(id.clone());
                self.select_module_members(&id);
            }
            ModulesMsg::MembersSelected(id) => self.select_module_members(&id),
            ModulesMsg::RenameStarted(id) => {
                let title = self.module_title(&id).unwrap_or_default();
                let state = &mut self.ui_state.schematic_layout.modules;
                state.picked = Some(id.clone());
                state.rename = Some((id, title));
            }
            ModulesMsg::RenameEdited(text) => {
                if let Some((_, typed)) = state.rename.as_mut() {
                    *typed = text;
                }
            }
            ModulesMsg::RenameCancelled => state.rename = None,
            ModulesMsg::RenameCommitted => {
                if let Some((id, title)) = state.rename.take() {
                    self.edit_modules_said(|layout| {
                        layout.rename_module(&id, &title)?;
                        Ok((Some(id.clone()), Vec::new()))
                    });
                }
            }
            ModulesMsg::NewFromSelectionRequested => self.new_module_from_selection(),
            ModulesMsg::CoreFromSelectionRequested(id) => {
                let Some(parts) = self.selected_parts_or_say() else {
                    return Task::none();
                };
                let members = self.module_members(&id);
                let Some(core) = parts.into_iter().find(|p| members.contains(p)) else {
                    let line = t!(self.ui_state.i18n, ids::PANELS_MODULES_NO_SELECTED_MEMBER);
                    crate::diagnostics::log_info(line.into_string());
                    return Task::none();
                };
                self.edit_modules_said(|layout| {
                    layout.set_module_core(&id, Some(&core))?;
                    Ok((Some(id.clone()), Vec::new()))
                });
            }
            ModulesMsg::MemberMadeCore { module, part } => {
                self.edit_modules_said(|layout| {
                    layout.set_module_core(&module, Some(&part))?;
                    Ok((Some(module.clone()), Vec::new()))
                });
            }
            ModulesMsg::SelectedAddedTo(id) => {
                if let Some(parts) = self.selected_parts_or_say() {
                    self.edit_modules_said(|layout| {
                        let moved = layout.add_module_members(&id, &parts)?;
                        Ok((Some(id.clone()), moved))
                    });
                }
            }
            ModulesMsg::SelectedRemovedFrom(id) => {
                let Some(parts) = self.selected_parts_or_say() else {
                    return Task::none();
                };
                let members = self.module_members(&id);
                let leaving: Vec<String> =
                    parts.into_iter().filter(|p| members.contains(p)).collect();
                if leaving.is_empty() {
                    let line = t!(self.ui_state.i18n, ids::PANELS_MODULES_NO_SELECTED_MEMBER);
                    crate::diagnostics::log_info(line.into_string());
                    return Task::none();
                }
                self.edit_modules_said(|layout| {
                    layout.remove_module_members(&id, &leaving)?;
                    Ok((Some(id.clone()), Vec::new()))
                });
            }
            ModulesMsg::SelectedRemoved => {
                if let Some(parts) = self.selected_parts_or_say() {
                    self.edit_modules_said(|layout| {
                        let holders: Vec<(String, Vec<String>)> = layout
                            .modules
                            .iter()
                            .map(|m| {
                                let leaving = parts.iter().filter(|p| m.members.contains(*p));
                                (m.id.clone(), leaving.cloned().collect::<Vec<_>>())
                            })
                            .filter(|(_, leaving)| !leaving.is_empty())
                            .collect();
                        for (id, leaving) in holders {
                            layout.remove_module_members(&id, &leaving)?;
                        }
                        Ok((None, Vec::new()))
                    });
                }
            }
            ModulesMsg::DeleteRequested(id) => {
                self.edit_modules_said(|layout| {
                    layout.delete_module(&id)?;
                    Ok((Some(id.clone()), Vec::new()))
                });
                let state = &mut self.ui_state.schematic_layout.modules;
                if state.picked.as_deref() == Some(id.as_str()) {
                    state.picked = None;
                }
            }
        }
        self.refresh_panel_ctx();
        Task::none()
    }

    /// The project of the sheet in view.
    fn modules_project(&self) -> Option<ProjectId> {
        self.document_state.active_document_project().map(|p| p.id)
    }

    fn project_modules(&self) -> ProjectLayout {
        self.modules_project()
            .and_then(|id| self.document_state.project_by_id(id))
            .and_then(|p| p.data.layout.clone())
            .unwrap_or_default()
    }

    fn module_title(&self, id: &str) -> Option<String> {
        self.project_modules().module(id).map(|m| m.title.clone())
    }

    fn module_members(&self, id: &str) -> Vec<String> {
        self.project_modules()
            .module(id)
            .map(|m| m.members.clone())
            .unwrap_or_default()
    }

    /// The parts selected on the sheet in view, by designator.
    pub(crate) fn selected_part_designators(&self) -> Vec<String> {
        let Some(engine) = (self.document_state.active_path.as_ref())
            .and_then(|path| self.document_state.engines.get(path))
        else {
            return Vec::new();
        };
        designators_of(
            engine.document(),
            &self.interaction_state.active_canvas().selected,
        )
    }

    /// The selected parts, or `None` with a line in Messages.
    fn selected_parts_or_say(&self) -> Option<Vec<String>> {
        let parts = self.selected_part_designators();
        if parts.is_empty() {
            let line = t!(self.ui_state.i18n, ids::PANELS_MODULES_NO_SELECTION);
            crate::diagnostics::log_info(line.into_string());
            return None;
        }
        Some(parts)
    }

    /// One module edit of the project in view; a refusal and each part it
    /// moved go to Messages.
    fn edit_modules_said(
        &mut self,
        edit: impl FnOnce(
            &mut ProjectLayout,
        ) -> Result<
            (Option<String>, Vec<MovedPart>),
            signex_types::project::LayoutEditProblem,
        >,
    ) -> Option<String> {
        let Some(project) = self.modules_project() else {
            let line = t!(self.ui_state.i18n, ids::DIALOG_ERC_LAYOUT_NO_PROJECT);
            crate::diagnostics::log_info(line.into_string());
            return None;
        };
        let before = self.project_modules();
        match self.edit_modules_from_ui(project, edit) {
            Ok(done) => {
                let after = self.project_modules();
                let title = |layout: &ProjectLayout, id: &str| {
                    layout
                        .module(id)
                        .map_or_else(|| id.to_string(), |m| m.title.clone())
                };
                let to = done
                    .module
                    .as_deref()
                    .map(|id| title(&after, id))
                    .unwrap_or_default();
                for moved in &done.moved {
                    let line = self.ui_state.i18n.message_plain(
                        ids::PANELS_MODULES_MOVED,
                        &[
                            ("part", moved.part.as_str().into()),
                            ("from", title(&before, &moved.from).into()),
                            ("to", to.as_str().into()),
                        ],
                    );
                    crate::diagnostics::log_info(line);
                }
                done.module
            }
            Err(why) => {
                crate::diagnostics::log_warning(why);
                None
            }
        }
    }

    /// The + button and New Module from Selection: the selected parts, the one
    /// with the most pins as core, a fresh title typed over in place.
    fn new_module_from_selection(&mut self) {
        let Some(parts) = self.selected_parts_or_say() else {
            return;
        };
        let core = (self.document_state.active_path.as_ref())
            .and_then(|path| self.document_state.engines.get(path))
            .and_then(|engine| most_pins(engine.document(), &parts));
        let i18n = self.ui_state.i18n.clone();
        let title = fresh_title(&self.project_modules(), |n| {
            i18n.message_plain(ids::PANELS_MODULES_NEW_TITLE, &[("n", n.into())])
        });
        let made = self.edit_modules_said(|layout| {
            let (id, moved) = layout.create_module(&title, &parts, core.as_deref())?;
            Ok((Some(id), moved))
        });
        if let Some(id) = made {
            let state = &mut self.ui_state.schematic_layout.modules;
            state.picked = Some(id.clone());
            state.expanded.insert(id.clone());
            state.rename = Some((id, title));
        }
    }

    /// Select the parts of module `id` on the sheet in view.
    fn select_module_members(&mut self, id: &str) {
        let members = self.module_members(id);
        let Some(engine) = (self.document_state.active_path.as_ref())
            .and_then(|path| self.document_state.engines.get(path))
        else {
            return;
        };
        let items: Vec<SelectedItem> = engine
            .document()
            .symbols
            .iter()
            .filter(|s| !s.is_power && members.iter().any(|m| m == s.reference.trim()))
            .map(|s| SelectedItem::new(s.uuid, SelectedKind::Symbol))
            .collect();
        self.replace_selection(items);
    }
}
