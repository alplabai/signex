//! The BOM dialog's computed-column form and row menu (mockup row 218,
//! #3164): add, edit and remove a computed column, with the expression
//! worked out on the current lines as it is typed. The router of
//! `BomPreviewMsg::ColumnSet`; the Template menu is in `bom_template.rs`.

use iced::Task;
use signex_output::{BomColumn, ComputedColumn};

use crate::app::state::{
    BomPreviewState, ComputedForm, ComputedPreview, name_problem, stored_expression,
};
use crate::app::{BomColumnSetMsg, Message, Signex};

/// The name the form's column is worked out under. Not a name a user can
/// type in one line, so it never takes the cells of a real column.
const PREVIEW_NAME: &str = "\u{1}preview";

impl Signex {
    /// Route one column-set message.
    pub(crate) fn handle_bom_column_set(&mut self, msg: BomColumnSetMsg) -> Task<Message> {
        handle_bom_column_set(self, msg)
    }

    fn computed_form_mut(&mut self) -> Option<&mut ComputedForm> {
        computed_form_mut(self)
    }

    /// Open the form: empty to add, or on the computed column `editing`
    /// names. The field list reads the first line.
    fn open_computed_form(&mut self, editing: Option<String>) {
        open_computed_form(self, editing)
    }

    /// Work the form's expression out on the current lines.
    fn refresh_computed_preview(&mut self) {
        refresh_computed_preview(self)
    }

    /// `typed` worked out on the dialog's lines, with its options: the first
    /// line's cell and every line that fails. Nothing for a blank
    /// expression; only the reason for one that does not parse.
    fn computed_preview_of(&self, preview: &BomPreviewState, typed: &str) -> ComputedPreview {
        computed_preview_of(self, preview, typed)
    }

    /// Add the form's column (ticked, at the end), or put it in the place of
    /// the column it edits; then work the cells out and report the ones that
    /// fail. Nothing happens while the name or the expression is refused.
    fn submit_computed_form(&mut self) {
        submit_computed_form(self)
    }

    /// Remove a computed column from the dialog: from the list, and from the
    /// exported columns when it is ticked.
    fn remove_computed_column(&mut self, name: &str) {
        remove_computed_column(self, name)
    }
}

fn handle_bom_column_set(app: &mut Signex, msg: BomColumnSetMsg) -> Task<Message> {
    match msg {
        BomColumnSetMsg::AddFormOpened => app.open_computed_form(None),
        BomColumnSetMsg::EditFormOpened(name) => app.open_computed_form(Some(name)),
        BomColumnSetMsg::FormNameChanged(name) => {
            if let Some(form) = app.computed_form_mut() {
                form.name = name;
            }
        }
        BomColumnSetMsg::FormExpressionChanged(expression) => {
            if let Some(form) = app.computed_form_mut() {
                form.expression = expression;
            }
            app.refresh_computed_preview();
        }
        BomColumnSetMsg::FieldListToggled => {
            if let Some(form) = app.computed_form_mut() {
                form.fields_open = !form.fields_open;
            }
        }
        BomColumnSetMsg::FieldInserted(field) => {
            if let Some(form) = app.computed_form_mut() {
                form.expression = with_field(&form.expression, &field);
                form.fields_open = false;
            }
            app.refresh_computed_preview();
        }
        BomColumnSetMsg::FormCancelled => {
            if let Some(preview) = app.document_view.bom_preview.as_mut() {
                preview.column_set.form = None;
            }
        }
        BomColumnSetMsg::FormSubmitted => app.submit_computed_form(),
        BomColumnSetMsg::RowMenuToggled(name) => {
            if let Some(preview) = app.document_view.bom_preview.as_mut() {
                let menu = &mut preview.column_set.row_menu;
                *menu = (menu.as_deref() != Some(name.as_str())).then_some(name);
            }
        }
        BomColumnSetMsg::ComputedRemoved(name) => app.remove_computed_column(&name),
        BomColumnSetMsg::TemplateMenuToggled
        | BomColumnSetMsg::TemplateLoadChosen
        | BomColumnSetMsg::TemplateLoadConfirmed
        | BomColumnSetMsg::TemplateRead(_)
        | BomColumnSetMsg::TemplateSaveAsChosen
        | BomColumnSetMsg::TemplateSavePicked { .. }
        | BomColumnSetMsg::TemplateWritten { .. }
        | BomColumnSetMsg::TemplateReset => return app.handle_bom_template(msg),
    }
    Task::none()
}

fn computed_form_mut(app: &mut Signex) -> Option<&mut ComputedForm> {
    app.document_view
        .bom_preview
        .as_mut()?
        .column_set
        .form
        .as_mut()
}

fn open_computed_form(app: &mut Signex, editing: Option<String>) {
    let Some(preview) = app.document_view.bom_preview.as_mut() else {
        return;
    };
    let fields = preview
        .table
        .rows
        .first()
        .map(signex_output::bom::line_fields)
        .unwrap_or_default();
    let edited = editing.as_deref().and_then(|name| {
        preview
            .column_set
            .computed
            .iter()
            .find(|column| column.name() == name)
    });
    let (name, expression) = edited.map_or_else(Default::default, |column| {
        (column.name().to_string(), column.expression().to_string())
    });
    preview.column_set.row_menu = None;
    preview.column_set.form = Some(ComputedForm {
        editing: edited.map(|column| column.name().to_string()),
        name,
        expression,
        fields,
        ..ComputedForm::default()
    });
    app.refresh_computed_preview();
}

fn refresh_computed_preview(app: &mut Signex) {
    let Some(preview) = app.document_view.bom_preview.as_ref() else {
        return;
    };
    let Some(form) = preview.column_set.form.as_ref() else {
        return;
    };
    let worked = app.computed_preview_of(preview, &form.expression);
    if let Some(form) = app.computed_form_mut() {
        form.preview = worked;
    }
}

fn computed_preview_of(app: &Signex, preview: &BomPreviewState, typed: &str) -> ComputedPreview {
    if typed.trim().is_empty() {
        return ComputedPreview::default();
    }
    let column = match ComputedColumn::new(PREVIEW_NAME, stored_expression(typed)) {
        Ok(column) => BomColumn::Computed(column),
        Err(error) => {
            return ComputedPreview {
                refused: Some(error.to_string()),
                ..ComputedPreview::default()
            };
        }
    };
    let mut opts = preview.options.clone();
    opts.columns.push(column.clone());
    let Some((table, _)) = app.rebuild_bom_table(&preview.source, &opts) else {
        return ComputedPreview::default();
    };
    let first = table.rows.first().and_then(|row| {
        let cell = row.computed.get(PREVIEW_NAME)?;
        Some((row.references.clone(), cell.clone()))
    });
    ComputedPreview {
        refused: None,
        first,
        failures: signex_output::bom::computed_issues(&table, &[column]),
    }
}

fn submit_computed_form(app: &mut Signex) {
    let Some(preview) = app.document_view.bom_preview.as_mut() else {
        return;
    };
    let set = &mut preview.column_set;
    let Some(form) = set.form.as_ref() else {
        return;
    };
    if name_problem(set, form).is_some() || form.expression.trim().is_empty() {
        return;
    }
    let Ok(column) = ComputedColumn::new(form.name.trim(), stored_expression(&form.expression))
    else {
        return;
    };
    let edited = form
        .editing
        .as_deref()
        .and_then(|name| set.computed.iter().position(|c| c.name() == name));
    let new = BomColumn::Computed(column.clone());
    match edited {
        Some(at) => {
            let old = BomColumn::Computed(std::mem::replace(&mut set.computed[at], column));
            if let Some(slot) = preview.options.columns.iter().position(|c| *c == old) {
                preview.options.columns[slot] = new;
            }
        }
        None => {
            set.computed.push(column);
            preview.options.columns.push(new);
        }
    }
    set.form = None;
    set.row_menu = None;
    app.rerollup_bom_preview();
    app.report_computed_bom_issues();
}

fn remove_computed_column(app: &mut Signex, name: &str) {
    let Some(preview) = app.document_view.bom_preview.as_mut() else {
        return;
    };
    preview.column_set.computed.retain(|c| c.name() != name);
    preview.column_set.row_menu = None;
    if preview
        .column_set
        .form
        .as_ref()
        .is_some_and(|form| form.editing.as_deref() == Some(name))
    {
        preview.column_set.form = None;
    }
    let slot = preview
        .options
        .columns
        .iter()
        .position(|c| matches!(c, BomColumn::Computed(computed) if computed.name() == name));
    if let Some(slot) = slot {
        remove_column_at(preview, slot);
    }
}

/// Take the exported column at `slot` out; the sort and the widths keyed by
/// index follow the columns after it.
pub(super) fn remove_column_at(preview: &mut BomPreviewState, slot: usize) {
    preview.options.columns.remove(slot);
    preview.sort = match preview.sort {
        Some((idx, _)) if idx == slot => None,
        Some((idx, asc)) if idx > slot => Some((idx - 1, asc)),
        other => other,
    };
    preview.column_widths = preview
        .column_widths
        .drain()
        .filter(|(idx, _)| *idx != slot)
        .map(|(idx, w)| (if idx > slot { idx - 1 } else { idx }, w))
        .collect();
}

/// `expression` with `field` added at its end in braces, a space apart; an
/// empty expression becomes `= {field}` (#3463).
pub(super) fn with_field(expression: &str, field: &str) -> String {
    let typed = expression.trim_end();
    if typed.trim().is_empty() {
        format!("= {{{field}}}")
    } else {
        format!("{typed} {{{field}}}")
    }
}
