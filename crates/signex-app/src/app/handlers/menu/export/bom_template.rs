//! The BOM dialog's Template menu (mockup row 218, #3164): Load… reads a
//! BOM template file (`snxbomt/1`, `docs/BOM_COLUMNS.md`) and replaces the
//! column set, after a confirm when it has unsaved changes; Save as… writes
//! the ticked columns, only on that save; Reset goes back to the default
//! columns. The file is read and written off the UI thread.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::ids;
use signex_output::bom::{BomColumn, BomOptions, columns_of_template, template_of_columns};
use signex_types::bom_template::{encode_bom_template, parse_bom_template};

use crate::app::state::{BomPreviewState, TemplateMenu};
use crate::app::{BomColumnSetMsg, BomPreviewMsg, ExportMsg, Message, Signex};

/// The extension of a BOM template file.
pub(crate) const TEMPLATE_EXT: &str = "snxbomt";
/// The largest template file Load… reads; a set of columns is a few
/// hundred bytes.
const MAX_TEMPLATE_BYTES: u64 = 1024 * 1024;

fn column_set(msg: BomColumnSetMsg) -> Message {
    Message::BomPreview(BomPreviewMsg::ColumnSet(msg))
}

impl Signex {
    /// Route one Template-menu message.
    pub(super) fn handle_bom_template(&mut self, msg: BomColumnSetMsg) -> Task<Message> {
        match msg {
            BomColumnSetMsg::TemplateMenuToggled => {
                if let Some(preview) = self.document_view.bom_preview.as_mut() {
                    let menu = &mut preview.column_set.template_menu;
                    *menu = match menu {
                        Some(_) => None,
                        None => Some(TemplateMenu::Actions),
                    };
                }
                Task::none()
            }
            BomColumnSetMsg::TemplateLoadChosen => {
                let Some(preview) = self.document_view.bom_preview.as_mut() else {
                    return Task::none();
                };
                if preview.column_set.is_unsaved(&preview.options.columns) {
                    preview.column_set.template_menu = Some(TemplateMenu::ConfirmLoad);
                    return Task::none();
                }
                self.pick_bom_template()
            }
            BomColumnSetMsg::TemplateLoadConfirmed => self.pick_bom_template(),
            BomColumnSetMsg::TemplateRead(read) => {
                if let Some((path, text)) = read {
                    self.load_bom_template(&path, text);
                }
                Task::none()
            }
            BomColumnSetMsg::TemplateSaveAsChosen => self.save_bom_template_as(),
            BomColumnSetMsg::TemplateSavePicked {
                columns,
                text,
                path,
            } => match path {
                Some(path) => self.write_bom_template(path, columns, text),
                None => Task::none(),
            },
            BomColumnSetMsg::TemplateWritten { columns, outcome } => {
                let written = outcome.result.is_ok().then(|| outcome.path.clone());
                let reported = self.handle_export_written(*outcome);
                if let Some(path) = written
                    && let Some(preview) = self.document_view.bom_preview.as_mut()
                {
                    preview.column_set.template_name = Some(template_name(&path));
                    preview.column_set.template_columns = columns;
                }
                reported
            }
            BomColumnSetMsg::TemplateReset => {
                let columns = BomOptions::default().columns;
                if let Some(preview) = self.document_view.bom_preview.as_mut() {
                    preview.column_set.template_name = None;
                    preview.column_set.template_columns = columns.clone();
                    replace_columns(preview, columns);
                }
                self.rerollup_bom_preview();
                Task::none()
            }
            // The form and row-menu messages, routed in `bom_computed_form.rs`.
            BomColumnSetMsg::AddFormOpened
            | BomColumnSetMsg::EditFormOpened(_)
            | BomColumnSetMsg::FormNameChanged(_)
            | BomColumnSetMsg::FormExpressionChanged(_)
            | BomColumnSetMsg::FieldListToggled
            | BomColumnSetMsg::FieldInserted(_)
            | BomColumnSetMsg::FormCancelled
            | BomColumnSetMsg::FormSubmitted
            | BomColumnSetMsg::RowMenuToggled(_)
            | BomColumnSetMsg::ComputedRemoved(_) => Task::none(),
        }
    }

    /// Close the menu and ask for a template file, read off the UI thread.
    fn pick_bom_template(&mut self) -> Task<Message> {
        let Some(preview) = self.document_view.bom_preview.as_mut() else {
            return Task::none();
        };
        preview.column_set.template_menu = None;
        let source = preview.source.clone();
        let i18n = &self.ui_state.i18n;
        let dialog = self
            .ui_state
            .io
            .picker
            .dialog()
            .title_in(i18n, ids::BOM_TEMPLATE_LOAD_TITLE)
            .filter_in(i18n, ids::BOM_TEMPLATE_FILTER, &[TEMPLATE_EXT]);
        let target = self.save_target(Some(&source));
        Task::perform(
            async move {
                let path = target.dialog(dialog).await.pick_file().await?;
                let read = path.clone();
                let text = crate::app::path_op_jobs::run_blocking(move || read_template(&read))
                    .await
                    .and_then(std::convert::identity);
                Some((path, text))
            },
            |read| column_set(BomColumnSetMsg::TemplateRead(read)),
        )
    }

    /// Replace the column set with the template `text` read from `path`; a
    /// file that cannot be read or is not a template is said in Messages and
    /// changes nothing.
    fn load_bom_template(&mut self, path: &Path, text: Result<String, String>) {
        let columns = text.and_then(|text| {
            let template = parse_bom_template(&text).map_err(|e| e.to_string())?;
            columns_of_template(&template)
        });
        let columns = match columns {
            Ok(columns) => columns,
            Err(why) => {
                // Whole: the reason follows the full path (#3489).
                crate::diagnostics::log_worded_warning(self.ui_state.i18n.message_plain(
                    ids::BOM_TEMPLATE_NOT_LOADED,
                    &[
                        ("file", path.display().to_string().into()),
                        ("why", why.into()),
                    ],
                ));
                return;
            }
        };
        let Some(preview) = self.document_view.bom_preview.as_mut() else {
            return;
        };
        preview.column_set.template_name = Some(template_name(path));
        preview.column_set.template_columns = columns.clone();
        replace_columns(preview, columns);
        self.rerollup_bom_preview();
        self.report_computed_bom_issues();
    }

    /// Close the menu and ask where to save the ticked columns as a
    /// template. The file text is made now, so the file holds the columns
    /// of this moment.
    fn save_bom_template_as(&mut self) -> Task<Message> {
        let Some(preview) = self.document_view.bom_preview.as_mut() else {
            return Task::none();
        };
        preview.column_set.template_menu = None;
        let columns = preview.options.columns.clone();
        let default_name = format!(
            "{}.{TEMPLATE_EXT}",
            preview
                .column_set
                .template_name
                .as_deref()
                .unwrap_or("bom-template")
        );
        let source = preview.source.clone();
        let text = match encode_bom_template(&template_of_columns(&columns)) {
            Ok(text) => text,
            Err(why) => {
                crate::diagnostics::log_warning(self.ui_state.i18n.message_plain(
                    ids::BOM_TEMPLATE_NOT_SAVED,
                    &[("why", why.to_string().into())],
                ));
                return Task::none();
            }
        };
        let i18n = &self.ui_state.i18n;
        let dialog = self
            .ui_state
            .io
            .picker
            .dialog()
            .title_in(i18n, ids::BOM_TEMPLATE_SAVE_TITLE)
            .filter_in(i18n, ids::BOM_TEMPLATE_FILTER, &[TEMPLATE_EXT])
            .set_file_name(default_name);
        let target = self.save_target(Some(&source));
        Task::perform(
            async move { target.dialog(dialog).await.save_file().await },
            move |path| {
                column_set(BomColumnSetMsg::TemplateSavePicked {
                    columns: columns.clone(),
                    text: text.clone(),
                    path,
                })
            },
        )
    }

    /// Write the template file through the export write (atomic, refused
    /// while the project moves) and come back with the columns it holds.
    fn write_bom_template(
        &mut self,
        path: PathBuf,
        columns: Vec<BomColumn>,
        text: String,
    ) -> Task<Message> {
        let success_log = format!("Wrote {}", path.display());
        let write = self.write_export(
            path,
            text.into_bytes(),
            "BOM template",
            success_log,
            None,
            Vec::new(),
        );
        write.map(move |message| match message {
            Message::Export(ExportMsg::FileWritten(outcome)) => {
                column_set(BomColumnSetMsg::TemplateWritten {
                    columns: columns.clone(),
                    outcome,
                })
            }
            other => other,
        })
    }
}

/// Put `columns` in the dialog: the ticked columns and the computed ones it
/// defines. The form and menus close, the sort goes back to Designator and
/// the widths to their defaults.
fn replace_columns(preview: &mut BomPreviewState, columns: Vec<BomColumn>) {
    preview.column_set.computed = signex_output::bom::computed_columns(&columns);
    preview.column_set.form = None;
    preview.column_set.row_menu = None;
    preview.column_set.template_menu = None;
    preview.sort = columns
        .iter()
        .position(|c| matches!(c, BomColumn::Designator))
        .map(|idx| (idx, true));
    preview.column_widths.clear();
    preview.options.columns = columns;
}

/// The name the Template menu gives the template at `path`: its file name
/// without the extension.
fn template_name(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Blocking: the text of the template file at `path`, refused over
/// [`MAX_TEMPLATE_BYTES`].
fn read_template(path: &Path) -> Result<String, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_TEMPLATE_BYTES {
        return Err(format!(
            "the file is larger than {MAX_TEMPLATE_BYTES} bytes"
        ));
    }
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}
