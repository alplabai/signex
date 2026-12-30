//! The block diagram messages: reads and writes landing, File ▸ New, and
//! what happens on a diagram's tab. An edit from the toolbar, the canvas or
//! Properties builds the same [`DiagramEdit`] its `block_*` command does
//! and runs it through [`Signex::edit_block_diagram`]; a refusal is named
//! in Messages.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Arg, MessageId, ids};
use signex_types::block_diagram::{BlockFields, BlockPatch, Interface, PortDirection, PortSide};
use uuid::Uuid;

use super::edit::DiagramEdit;
use super::refusal::Refusal;
use super::state::{Camera, DiagramItem, PropertyField};
use super::{BlockDiagramMsg, TabEvent};
use crate::app::core::block_diagram_fields::{parse_mm, parse_rails, parse_specs};
use crate::app::state::commands::block_diagram::next_port_offset;
use crate::app::{Message, Signex};

impl Signex {
    /// Route one block diagram message.
    pub(crate) fn dispatch_block_diagram_message(&mut self, msg: BlockDiagramMsg) -> Task<Message> {
        dispatch_block_diagram_message(self, msg)
    }

    /// File ▸ New ▸ Block Diagram and the Projects tree's Add New ▸ Block
    /// Diagram (mockup row 171): a new diagram in `project`, unsaved, filled
    /// from the sheet hierarchy at once by its tab's own Re-sync (one undo
    /// step, nothing written). The `new_block_diagram` command run with
    /// operands keeps making an empty one.
    pub(crate) fn new_filled_block_diagram(
        &mut self,
        project: crate::app::ProjectId,
    ) -> Task<Message> {
        new_filled_block_diagram(self, project)
    }

    fn block_diagram_event(&mut self, path: PathBuf, event: TabEvent) -> Task<Message> {
        block_diagram_event(self, path, event)
    }

    /// A click on a pending connection's amber mark (#3227): the banner
    /// opens its list, marks the line of `change` and scrolls to it. View
    /// state only; the diagram and its file are not touched.
    fn focus_sync_change(&mut self, path: &Path, change: usize) -> Task<Message> {
        focus_sync_change(self, path, change)
    }

    /// The events that change only the tab's own state: no undo step, no
    /// dirty mark.
    fn session_event(&mut self, path: &Path, event: TabEvent) {
        session_event(self, path, event)
    }

    pub(super) fn diagram_editor(&self, path: &Path) -> Option<&super::BlockDiagramEditor> {
        diagram_editor(self, path)
    }

    /// Run a tab edit; the answer is for commands, the tab reads the diagram.
    fn gui_edit(&mut self, path: &Path, edit: DiagramEdit) -> Result<(), Refusal> {
        gui_edit(self, path, edit)
    }

    /// A default name, "Block 3", in the person's language.
    fn numbered_name(&self, id: MessageId, number: usize) -> String {
        numbered_name(self, id, number)
    }

    fn add_block_from_toolbar(&mut self, path: &Path) -> Result<(), Refusal> {
        add_block_from_toolbar(self, path)
    }

    fn add_port_from_toolbar(&mut self, path: &Path) -> Result<(), Refusal> {
        add_port_from_toolbar(self, path)
    }

    fn group_from_toolbar(&mut self, path: &Path) -> Result<(), Refusal> {
        group_from_toolbar(self, path)
    }

    /// Select what an edit made, by the `id` its answer names.
    fn select_answered(
        &mut self,
        path: &Path,
        answer: &serde_json::Value,
        item: fn(Uuid) -> DiagramItem,
    ) {
        select_answered(self, path, answer, item)
    }

    /// The Connect tool: the first pick is held, the second connects.
    fn pick_connection_end(
        &mut self,
        path: &Path,
        end: signex_types::block_diagram::Endpoint,
    ) -> Result<(), Refusal> {
        pick_connection_end(self, path, end)
    }

    fn patch_selected_block(
        &mut self,
        path: &Path,
        fill: impl FnOnce(&mut BlockPatch),
    ) -> Result<(), Refusal> {
        patch_selected_block(self, path, fill)
    }

    fn set_selected_connection(
        &mut self,
        path: &Path,
        interface: Option<Interface>,
        label: Option<String>,
    ) -> Result<(), Refusal> {
        set_selected_connection(self, path, interface, label)
    }

    fn color_selection(
        &mut self,
        path: &Path,
        color: Option<signex_types::theme::Color>,
    ) -> Result<(), Refusal> {
        color_selection(self, path, color)
    }

    /// Commit the text typed in `field` to the selected object; a refusal is
    /// named in Messages. The draft goes, except when a lease hook holds the
    /// diagram (#3174): the typed text stays, as a held project file's does.
    fn commit_field(&mut self, path: &Path, field: PropertyField) -> Result<(), Refusal> {
        commit_field(self, path, field)
    }

    /// [`Self::commit_field`] without dropping the draft.
    fn commit_draft(&mut self, path: &Path, field: PropertyField) -> Result<(), Refusal> {
        commit_draft(self, path, field)
    }

    /// Double-click on a block: open the sheet it is linked to, by its path
    /// in the project folder.
    fn open_block_sheet(&mut self, path: &Path, block: Uuid) -> Task<Message> {
        open_block_sheet(self, path, block)
    }
}

fn dispatch_block_diagram_message(app: &mut Signex, msg: BlockDiagramMsg) -> Task<Message> {
    match msg {
        BlockDiagramMsg::NewRequested => match app.document_state.active_project {
            Some(project) => app.new_filled_block_diagram(project),
            None => {
                log_refusal(&Refusal::NoProject);
                Task::none()
            }
        },
        BlockDiagramMsg::Read { path, result } => app.block_diagram_read(path, result),
        BlockDiagramMsg::Saved {
            path,
            written,
            hash,
            result,
        } => app.block_diagram_saved(path, *written, hash, result),
        BlockDiagramMsg::ReadForCommand {
            path,
            result,
            rerun,
        } => app.block_diagram_read_for_command(path, result, *rerun),
        BlockDiagramMsg::PowerTreeRead(landed) => app.power_tree_landed(*landed),
        BlockDiagramMsg::Tab { path, event } => app.block_diagram_event(path, event),
    }
}

fn new_filled_block_diagram(app: &mut Signex, project: crate::app::ProjectId) -> Task<Message> {
    match app.new_block_diagram_in(project, None) {
        Ok(path) => Task::done(Message::BlockDiagram(BlockDiagramMsg::Tab {
            path,
            event: TabEvent::ResyncPressed,
        })),
        Err(refusal) => {
            log_refusal(&refusal);
            Task::none()
        }
    }
}

fn block_diagram_event(app: &mut Signex, path: PathBuf, event: TabEvent) -> Task<Message> {
    if !app
        .document_state
        .block_diagrams
        .editors
        .contains_key(&path)
    {
        return Task::none();
    }
    let result = match event {
        TabEvent::UndoPressed => {
            app.step_block_diagram(&path, true);
            Ok(())
        }
        TabEvent::RedoPressed => {
            app.step_block_diagram(&path, false);
            Ok(())
        }
        TabEvent::SavePressed => match app.begin_block_diagram_save(&path) {
            Ok(task) => return task,
            // Said in a card, with the way out when the folder is unbound.
            Err(refusal @ (Refusal::Unbound(_) | Refusal::NotSaved { .. })) => {
                app.report_save_failure("Save failed", &refusal.into_save_error());
                Ok(())
            }
            Err(refusal) => Err(refusal),
        },
        TabEvent::BlockOpened(block) => return app.open_block_sheet(&path, block),
        TabEvent::ViewPicked(view) => return app.pick_diagram_view(&path, view),
        TabEvent::RailPicked(rail) => {
            app.pick_power_rail(&path, rail);
            Ok(())
        }
        TabEvent::PartOpened(part) => return app.open_power_part(&path, part),
        TabEvent::VariantPicked(variant) => return app.pick_power_variant(&path, variant),
        TabEvent::Review(event) => return app.block_diagram_review_event(&path, event),
        TabEvent::ShowGroundToggled(on) => {
            app.diagram_view_mut(&path).show_ground = on;
            Ok(())
        }
        TabEvent::ResyncPressed => return app.resync_block_diagram(&path),
        TabEvent::ShowChangesToggled(on) => {
            app.diagram_view_mut(&path).sync.expanded = on;
            Ok(())
        }
        TabEvent::ChangeClicked(change) => return app.focus_sync_change(&path, change),
        TabEvent::Export(event) => return app.block_diagram_export_event(&path, event),
        TabEvent::EndPicked(end) => app.pick_connection_end(&path, end),
        TabEvent::BlockMoved { block, to } => {
            let patch = BlockPatch {
                position: Some(to),
                ..BlockPatch::default()
            };
            app.gui_edit(&path, DiagramEdit::SetBlock(block, patch))
        }
        TabEvent::AddBlockPressed => app.add_block_from_toolbar(&path),
        TabEvent::AddPortPressed => app.add_port_from_toolbar(&path),
        TabEvent::GroupPressed => app.group_from_toolbar(&path),
        TabEvent::DeletePressed => {
            let items = (app.open_diagram_view(&path))
                .map(|tab| tab.selection.clone())
                .unwrap_or_default();
            if items.is_empty() {
                Ok(())
            } else {
                app.gui_edit(&path, DiagramEdit::RemoveItems(items))
            }
        }
        TabEvent::FieldCommitted(field) => app.commit_field(&path, field),
        TabEvent::ShapePicked(shape) => app.patch_selected_block(&path, |patch| {
            patch.shape = Some(shape);
        }),
        TabEvent::GroupPicked(group) => app.patch_selected_block(&path, |patch| {
            patch.group = Some(group);
        }),
        TabEvent::InterfacePicked(token) => {
            app.set_selected_connection(&path, Some(Interface::from_token(token)), None)
        }
        TabEvent::ColorPicked(color) => app.color_selection(&path, color),
        session @ (TabEvent::ToolPicked(_)
        | TabEvent::ItemPicked { .. }
        | TabEvent::ViewChanged(_)
        | TabEvent::FitPressed
        | TabEvent::FieldEdited(..)) => {
            app.session_event(&path, session);
            Ok(())
        }
    };
    if let Err(refusal) = result {
        log_refusal(&refusal);
    }
    Task::none()
}

fn focus_sync_change(app: &mut Signex, path: &Path, change: usize) -> Task<Message> {
    let sync = &mut app.diagram_view_mut(path).sync;
    let count = sync.changes.len();
    if change >= count {
        return Task::none();
    }
    sync.expanded = true;
    sync.focused = Some(change);
    iced::widget::operation::scrollable::snap_to(
        super::CHANGES_LIST_ID,
        iced::widget::scrollable::RelativeOffset {
            x: 0.0,
            y: super::list_offset(change, count),
        },
        iced::widget::operation::Animation::Instant,
    )
}

fn session_event(app: &mut Signex, path: &Path, event: TabEvent) {
    let view = app.diagram_view_mut(path);
    match event {
        TabEvent::ToolPicked(tool) => {
            view.tool = tool;
            view.connect_from = None;
        }
        TabEvent::ItemPicked { item, add } => view.pick(item, add),
        TabEvent::ViewChanged(camera) => view.camera = camera,
        TabEvent::FitPressed => view.camera = Camera::default(),
        TabEvent::FieldEdited(field, text) => {
            view.drafts.insert(field, text);
        }
        _ => {}
    }
}

fn diagram_editor<'app>(app: &'app Signex, path: &Path) -> Option<&'app super::BlockDiagramEditor> {
    app.document_state.block_diagrams.editors.get(path)
}

fn gui_edit(app: &mut Signex, path: &Path, edit: DiagramEdit) -> Result<(), Refusal> {
    app.edit_block_diagram(path, edit).map(|_| ())
}

fn numbered_name(app: &Signex, id: MessageId, number: usize) -> String {
    app.ui_state
        .i18n
        .message_plain(id, &[("number", Arg::from(number))])
}

fn add_block_from_toolbar(app: &mut Signex, path: &Path) -> Result<(), Refusal> {
    let Some(diagram) = app.diagram_editor(path).map(|e| &e.diagram) else {
        return Ok(());
    };
    let name = app.numbered_name(ids::BLOCK_DIAGRAM_NEW_BLOCK, diagram.blocks.len() + 1);
    let fields = BlockFields::named(&name, diagram.next_free_position());
    let answer = app.edit_block_diagram(path, DiagramEdit::AddBlock(fields))?;
    app.select_answered(path, &answer, DiagramItem::Block);
    Ok(())
}

fn add_port_from_toolbar(app: &mut Signex, path: &Path) -> Result<(), Refusal> {
    let Some(editor) = app.diagram_editor(path) else {
        return Ok(());
    };
    let Some(DiagramItem::Block(block)) = app
        .open_diagram_view(path)
        .and_then(|tab| tab.single_selection())
    else {
        return Ok(());
    };
    let Some(owner) = editor.diagram.block(block) else {
        return Ok(());
    };
    let name = app.numbered_name(ids::BLOCK_DIAGRAM_NEW_PORT, owner.ports.len() + 1);
    let edit = DiagramEdit::AddPort {
        block,
        name,
        side: PortSide::Left,
        offset_mm: next_port_offset(owner, PortSide::Left),
        direction: PortDirection::Bidirectional,
    };
    app.gui_edit(path, edit)
}

fn group_from_toolbar(app: &mut Signex, path: &Path) -> Result<(), Refusal> {
    let Some(editor) = app.diagram_editor(path) else {
        return Ok(());
    };
    let blocks = (app.open_diagram_view(path))
        .map(|tab| tab.selected_blocks())
        .unwrap_or_default();
    if blocks.is_empty() {
        return Ok(());
    }
    let name = app.numbered_name(
        ids::BLOCK_DIAGRAM_NEW_GROUP,
        editor.diagram.groups.len() + 1,
    );
    let edit = DiagramEdit::AddGroup {
        name,
        color: None,
        blocks,
    };
    let answer = app.edit_block_diagram(path, edit)?;
    app.select_answered(path, &answer, DiagramItem::Group);
    Ok(())
}

fn select_answered(
    app: &mut Signex,
    path: &Path,
    answer: &serde_json::Value,
    item: fn(Uuid) -> DiagramItem,
) {
    let id = answer
        .get("id")
        .and_then(|id| id.as_str())
        .and_then(|id| Uuid::parse_str(id).ok());
    let open = app.diagram_editor(path).is_some();
    if let (Some(id), true) = (id, open) {
        app.diagram_view_mut(path).pick(Some(item(id)), false);
    }
}

fn pick_connection_end(
    app: &mut Signex,
    path: &Path,
    end: signex_types::block_diagram::Endpoint,
) -> Result<(), Refusal> {
    if app.diagram_editor(path).is_none() {
        return Ok(());
    }
    let view = app.diagram_view_mut(path);
    let Some(from) = view.connect_from.take() else {
        view.connect_from = Some(end);
        return Ok(());
    };
    if from == end {
        return Ok(());
    }
    let edit = DiagramEdit::Connect {
        from,
        to: end,
        interface: Interface::Signal,
        label: String::new(),
    };
    let answer = app.edit_block_diagram(path, edit)?;
    app.select_answered(path, &answer, DiagramItem::Connection);
    Ok(())
}

fn patch_selected_block(
    app: &mut Signex,
    path: &Path,
    fill: impl FnOnce(&mut BlockPatch),
) -> Result<(), Refusal> {
    let Some(DiagramItem::Block(block)) = app
        .open_diagram_view(path)
        .and_then(|tab| tab.single_selection())
    else {
        return Ok(());
    };
    let mut patch = BlockPatch::default();
    fill(&mut patch);
    app.gui_edit(path, DiagramEdit::SetBlock(block, patch))
}

fn set_selected_connection(
    app: &mut Signex,
    path: &Path,
    interface: Option<Interface>,
    label: Option<String>,
) -> Result<(), Refusal> {
    let Some(DiagramItem::Connection(id)) = app
        .open_diagram_view(path)
        .and_then(|tab| tab.single_selection())
    else {
        return Ok(());
    };
    let edit = DiagramEdit::SetConnection {
        id,
        interface,
        label,
    };
    app.gui_edit(path, edit)
}

fn color_selection(
    app: &mut Signex,
    path: &Path,
    color: Option<signex_types::theme::Color>,
) -> Result<(), Refusal> {
    match app
        .open_diagram_view(path)
        .and_then(|tab| tab.single_selection())
    {
        Some(DiagramItem::Block(block)) => {
            let patch = BlockPatch {
                color: Some(color),
                ..BlockPatch::default()
            };
            app.gui_edit(path, DiagramEdit::SetBlock(block, patch))
        }
        Some(DiagramItem::Group(id)) => {
            let edit = DiagramEdit::SetGroup {
                id,
                name: None,
                color: Some(color),
            };
            app.gui_edit(path, edit)
        }
        _ => Ok(()),
    }
}

fn commit_field(app: &mut Signex, path: &Path, field: PropertyField) -> Result<(), Refusal> {
    let committed = app.commit_draft(path, field);
    if !matches!(committed, Err(Refusal::Leased { .. }))
        && let Some(view) = app.open_diagram_view_mut(path)
    {
        view.drafts.remove(&field);
    }
    committed
}

fn commit_draft(app: &mut Signex, path: &Path, field: PropertyField) -> Result<(), Refusal> {
    let Some(editor) = app.document_state.block_diagrams.editors.get(path) else {
        return Ok(());
    };
    let view = super::view_of(&mut app.document_view.block_diagrams, path);
    let Some(text) = view.drafts.get(&field).cloned() else {
        return Ok(());
    };
    let selected = view.single_selection();
    let block = editor
        .diagram
        .block(match selected {
            Some(DiagramItem::Block(id)) => id,
            _ => Uuid::nil(),
        })
        .cloned();
    match (field, selected) {
        (PropertyField::ConnectionLabel, Some(DiagramItem::Connection(_))) => {
            app.set_selected_connection(path, None, Some(text))
        }
        (PropertyField::ConnectionInterface, Some(DiagramItem::Connection(_))) => {
            app.set_selected_connection(path, Some(Interface::from_token(&text)), None)
        }
        (PropertyField::GroupName, Some(DiagramItem::Group(id))) => {
            let edit = DiagramEdit::SetGroup {
                id,
                name: Some(text),
                color: None,
            };
            app.gui_edit(path, edit)
        }
        (_, Some(DiagramItem::Block(id))) => {
            let Some(block) = block else {
                return Ok(());
            };
            let patch = block_field_patch(field, &text, block.position)?;
            app.gui_edit(path, DiagramEdit::SetBlock(id, patch))
        }
        _ => Ok(()),
    }
}

fn open_block_sheet(app: &mut Signex, path: &Path, block: Uuid) -> Task<Message> {
    let link = app
        .diagram_editor(path)
        .and_then(|e| e.diagram.block(block))
        .and_then(|b| b.sheet.clone());
    let (Some(link), Some(dir)) = (link, path.parent()) else {
        return Task::none();
    };
    let sheet = dir.join(&link.path);
    app.open_path_reported(sheet)
        .unwrap_or_else(|_| Task::none())
}

/// The patch one block field's text makes.
fn block_field_patch(
    field: PropertyField,
    text: &str,
    position: signex_types::schematic::Point,
) -> Result<BlockPatch, Refusal> {
    let mut patch = BlockPatch::default();
    match field {
        PropertyField::BlockName => patch.name = Some(text.to_string()),
        PropertyField::BlockFunction => patch.function = Some(text.to_string()),
        PropertyField::BlockNote => patch.note = Some(text.to_string()),
        PropertyField::BlockRails => patch.rails = Some(parse_rails(text)),
        PropertyField::BlockSpecs => patch.specs = Some(parse_specs(text)?),
        PropertyField::BlockX => {
            patch.position = Some(signex_types::schematic::Point::new(
                parse_mm(text)?,
                position.y,
            ));
        }
        PropertyField::BlockY => {
            patch.position = Some(signex_types::schematic::Point::new(
                position.x,
                parse_mm(text)?,
            ));
        }
        PropertyField::BlockWidth => patch.width_mm = Some(parse_mm(text)?),
        PropertyField::BlockHeight => patch.height_mm = Some(parse_mm(text)?),
        PropertyField::ConnectionLabel
        | PropertyField::ConnectionInterface
        | PropertyField::GroupName => {}
    }
    Ok(patch)
}

/// Name a refused tab edit in Messages. A lease hook's refusal is there
/// already, once per document (`Signex::refuse_if_leased`).
fn log_refusal(refusal: &Refusal) {
    if matches!(refusal, Refusal::Leased { .. }) {
        return;
    }
    crate::diagnostics::log_warning(format!("Block diagram: {}", refusal.english()));
}
