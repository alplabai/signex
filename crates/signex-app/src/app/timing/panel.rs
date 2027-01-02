//! Properties ▸ Timing Diagram (#3522 W5, mockup #m231): the handlers of
//! its rows. Name, Position, Scale, Rotation and Template each end in one
//! `edit_timing_diagram`, the edit `set_timing_diagram` runs, so a row and
//! a CLI call are one edit and one undo step. The Source field types a
//! draft (`draft.rs`). A row other than Source writes the draft first.
//! What the panel shows is `panels/element_properties/timing.rs`.

use std::path::Path;

use iced::Task;
use iced::widget::text_editor;
use signex_engine::Command;
use signex_types::schematic::{Point, SelectedItem, SelectedKind};
use uuid::Uuid;

use super::bind::TimingLaneMsg;
use crate::app::command::RunShown;
use crate::app::core::schematic::timing_diagrams::{
    TimingEdit, template_named, timing_diagram_in, unknown_template,
};
use crate::app::handlers::dock::row_edit::row_edit_reporting;
use crate::app::sheet_in_view::engine_in_view;
use crate::app::{Message, Signex};
use crate::panels::{TimingField, TimingPanelState, TimingReadOnly, TimingSource};

/// What happened in Properties ▸ Timing Diagram.
#[derive(Debug, Clone)]
pub enum TimingPanelMsg {
    /// An action in the Source field: typing changes the draft.
    SourceActed(text_editor::Action),
    /// Ctrl+Enter or Esc in the Source field: the draft is written.
    SourceCommitted,
    NameTyped(String),
    NameSubmitted,
    /// A keystroke in Position X / Y or Scale: kept until Enter.
    FieldTyped(TimingField, String),
    FieldSubmitted(TimingField),
    /// Quarter turns, 0 to 3.
    RotationPicked(u8),
    TemplateToggled,
    TemplateClosed,
    /// A template of `signex_wavedrom::templates()`, by id: it replaces the
    /// source as one undo step.
    TemplatePicked(&'static str),
    LockedToggled(bool),
    /// Something happened in the Lanes and nets section (W6, `bind.rs`).
    Lane(TimingLaneMsg),
}

impl Signex {
    /// The router of Properties ▸ Timing Diagram.
    pub(crate) fn handle_timing_panel(&mut self, msg: TimingPanelMsg) -> Task<Message> {
        handle_timing_panel(self, msg)
    }

    fn timing_panel_mut(&mut self) -> &mut TimingPanelState {
        timing_panel_mut(self)
    }

    /// Esc closes the open Template ▾ list while Properties shows it, before
    /// Esc reaches the canvas (#3575 item 8).
    pub(crate) fn timing_template_escape(&self) -> Option<Message> {
        timing_template_escape(self)
    }

    /// An action in the Source field; an edit makes it a draft the canvas
    /// draws. A read-only diagram's field takes no edit.
    fn timing_source_acted(&mut self, action: text_editor::Action) {
        timing_source_acted(self, action)
    }

    /// A row other than Source: one edit, its refusal said in Messages.
    fn timing_row_edited(&mut self, id: Uuid, msg: TimingPanelMsg) {
        timing_row_edited(self, id, msg)
    }

    /// The submitted box as an edit; the box keeps text that does not read.
    fn timing_field_edit(&mut self, id: Uuid, field: TimingField) -> Result<TimingEdit, String> {
        timing_field_edit(self, id, field)
    }

    /// State ▸ Locked: the object lock, one undo step.
    fn timing_lock_toggled(&mut self, id: Uuid, locked: bool) {
        timing_lock_toggled(self, id, locked)
    }

    /// The panel state for the next frame, moved out of the context so the
    /// field keeps its cursor and layout. The selected diagram's field is
    /// kept, made, or made again when its stored source changed under a
    /// field that holds no draft; a draft of another diagram is owed.
    pub(crate) fn take_timing_panel_state(&mut self) -> TimingPanelState {
        take_timing_panel_state(self)
    }

    /// The selected field, when it holds no draft, shows the stored source
    /// (after an undo, a template pick, an agent's edit).
    pub(super) fn follow_stored_timing_source(&mut self) {
        follow_stored_timing_source(self)
    }
}

fn handle_timing_panel(app: &mut Signex, msg: TimingPanelMsg) -> Task<Message> {
    let Some((sheet, id)) = app.selected_timing_diagram() else {
        return Task::none();
    };
    match msg {
        TimingPanelMsg::SourceActed(action) => app.timing_source_acted(action),
        TimingPanelMsg::NameTyped(text) => {
            if let Some(source) = app.timing_panel_mut().source.as_mut() {
                source.name = Some(text);
                source.refused = false;
            }
        }
        TimingPanelMsg::SourceCommitted | TimingPanelMsg::NameSubmitted => {
            app.commit_timing_drafts_where(&|path: &Path| path == sheet);
        }
        TimingPanelMsg::FieldTyped(field, text) => {
            app.timing_panel_mut().field = Some((id, field, text));
        }
        TimingPanelMsg::TemplateToggled => {
            let panel = app.timing_panel_mut();
            panel.template_open = !panel.template_open;
        }
        TimingPanelMsg::TemplateClosed => app.timing_panel_mut().template_open = false,
        TimingPanelMsg::Lane(lane) => {
            // A binding is an edit: the Source draft is written first,
            // as for every other row.
            if matches!(
                lane,
                TimingLaneMsg::NetPicked { .. } | TimingLaneMsg::NameKept { .. }
            ) {
                app.commit_timing_drafts_where(&|path: &Path| path == sheet);
            }
            app.timing_lane_msg(lane);
        }
        other => {
            app.commit_timing_drafts_where(&|path: &Path| path == sheet);
            app.timing_row_edited(id, other);
        }
    }
    Task::none()
}

fn timing_panel_mut(app: &mut Signex) -> &mut TimingPanelState {
    &mut app.document_view.panel_ctx.annotation.timing
}

fn timing_template_escape(app: &Signex) -> Option<Message> {
    use crate::panels::{AnnotationPanelMsg, PanelKind, PanelMsg};
    let docs = &app.document_view;
    let timing = &docs.panel_ctx.annotation.timing;
    let shows = timing.template_open
        && timing.read_only.is_none()
        && docs.dock.is_frontmost(PanelKind::Properties)
        && app.selected_timing_diagram().is_some();
    shows.then(|| {
        let closed = AnnotationPanelMsg::Timing(TimingPanelMsg::TemplateClosed);
        Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::Annotation(
            closed,
        )))
    })
}

fn timing_source_acted(app: &mut Signex, action: text_editor::Action) {
    let read_only = app.timing_panel_mut().read_only.is_some();
    let Some(source) = app.timing_panel_mut().source.as_mut() else {
        return;
    };
    if action.is_edit() && read_only {
        return;
    }
    let edits = action.is_edit();
    source.content.perform(action);
    if edits {
        source.typed();
    }
}

fn timing_row_edited(app: &mut Signex, id: Uuid, msg: TimingPanelMsg) {
    let result = match msg {
        TimingPanelMsg::FieldSubmitted(field) => app.timing_field_edit(id, field),
        TimingPanelMsg::RotationPicked(turns) => Ok(TimingEdit {
            rotation: Some(turns % 4),
            ..TimingEdit::default()
        }),
        TimingPanelMsg::TemplatePicked(template) => {
            app.timing_panel_mut().template_open = false;
            template_named(template)
                .map(|t| TimingEdit {
                    source: Some(t.source.to_string()),
                    ..TimingEdit::default()
                })
                .ok_or_else(|| unknown_template(template))
        }
        TimingPanelMsg::LockedToggled(locked) => {
            app.timing_lock_toggled(id, locked);
            return;
        }
        _ => return,
    };
    let outcome = result.and_then(|edit| {
        // The row acts on the sheet of its window.
        let sheet = app.sheet_in_view().ok_or("no schematic is open")?;
        let sheet = sheet.to_path_buf();
        app.edit_timing_diagram(&sheet, id, &edit)
    });
    if let Err(reason) = outcome {
        crate::diagnostics::log_warning(reason);
    }
}

fn timing_field_edit(app: &mut Signex, id: Uuid, field: TimingField) -> Result<TimingEdit, String> {
    let typed = match &app.timing_panel_mut().field {
        Some((d, f, text)) if *d == id && *f == field => text.clone(),
        _ => return Ok(TimingEdit::default()),
    };
    let value = signex_types::numeric::parse_finite_f64(typed.trim())
        .map_err(|_| format!("`{typed}` is not a number"))?;
    app.timing_panel_mut().field = None;
    let engine = engine_in_view(app).ok_or("no schematic is open")?;
    let sheet = engine.document();
    let diagram = timing_diagram_in(sheet, id).ok_or("the diagram is gone")?;
    let at = diagram.position;
    Ok(match field {
        TimingField::X => TimingEdit {
            position: Some(Point::new(value, at.y)),
            ..TimingEdit::default()
        },
        TimingField::Y => TimingEdit {
            position: Some(Point::new(at.x, sheet.page_y(value))),
            ..TimingEdit::default()
        },
        TimingField::Scale => TimingEdit {
            scale_percent: Some(value.round().clamp(0.0, f64::from(u16::MAX)) as u16),
            ..TimingEdit::default()
        },
    })
}

fn timing_lock_toggled(app: &mut Signex, id: Uuid, locked: bool) {
    let command = Command::SetItemLocked {
        item: SelectedItem::new(id, SelectedKind::Drawing),
        locked,
    };
    if let Err(reason) = row_edit_reporting(app, RunShown::COMMAND, vec![command]) {
        crate::diagnostics::log_warning(reason);
    }
}

fn take_timing_panel_state(app: &mut Signex) -> TimingPanelState {
    let mut state = std::mem::take(&mut app.document_view.panel_ctx.annotation.timing);
    let selected = app.selected_timing_diagram();
    if let Some(source) = state
        .source
        .take_if(|s| !selected.as_ref().is_some_and(|(p, id)| s.is_of(p, *id)))
        && source.is_draft()
    {
        state.owed.push(source);
    }
    let Some((sheet, id)) = selected else {
        state.field = None;
        state.template_open = false;
        state.read_only = None;
        return state;
    };
    let engine = app.document_state.engines.get(&sheet);
    let found = engine.and_then(|engine| {
        let mut diagrams = engine.document().timing_diagrams().enumerate();
        diagrams.find(|(_, diagram)| diagram.uuid == id)
    });
    let Some((index, diagram)) = found else {
        return state;
    };
    follow_source(&mut state, &sheet, id, &diagram.source);
    // The name it goes by once its Name box is cleared.
    let head = state.source.as_ref().and_then(|s| s.facts.head.as_deref());
    state.fallback_name = if diagram.name.trim().is_empty() {
        diagram.display_name(index, head)
    } else {
        let unnamed = signex_types::schematic::SchTimingDiagram {
            name: String::new(),
            ..diagram.clone()
        };
        unnamed.display_name(index, head)
    };
    state.read_only = if diagram.locked {
        Some(TimingReadOnly::Locked)
    } else if engine.is_some_and(|e| e.document().is_read_only()) {
        Some(TimingReadOnly::Sheet)
    } else {
        None
    };
    state.field = state.field.filter(|(d, _, _)| *d == id);
    state
}

fn follow_stored_timing_source(app: &mut Signex) {
    let Some((sheet, id)) = app.selected_timing_diagram() else {
        return;
    };
    let engine = app.document_state.engines.get(&sheet);
    let Some(diagram) = engine.and_then(|engine| timing_diagram_in(engine.document(), id)) else {
        return;
    };
    let state = &mut app.document_view.panel_ctx.annotation.timing;
    follow_source(state, &sheet, id, &diagram.source);
}

/// Make `state`'s field the one of `id` on `sheet`: a draft is kept, a
/// field that matches the sheet follows `stored`.
fn follow_source(state: &mut TimingPanelState, sheet: &Path, id: Uuid, stored: &str) {
    match state.source.as_mut() {
        Some(source) if source.is_of(sheet, id) => {
            if !source.edited && source.stored != stored {
                let name = source.name.take();
                *source = TimingSource::new(sheet, id, stored);
                source.name = name;
            }
        }
        _ => state.source = Some(TimingSource::new(sheet, id, stored)),
    }
}
