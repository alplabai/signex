//! The board output commands from their operands (#2404, #2402, #2488): an
//! agent or the CLI names the board (`document`) and the CSV, PDF or STEP
//! model is written to `path`. The same builders and export write path as the
//! dialogs. The CSV and the PDF are answered once written (#2470), so an
//! agent on the socket may run them. The tables as JSON are the core's
//! (`state/queries/board_reports.rs`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::{RenderTranslatable as _, Translatable};
use signex_output::{
    BoardLayerSet, BoardPdfOutput, BoardPrintOptions, BoardPrintPages, BoardPrintScale,
    BoardReportKind,
};
use signex_renderer::board3d::StepSchema;
use uuid::Uuid;

use super::glb::GlbRun;
use super::marks::{
    MarksRead, PrintedMarks, drawing_writes, marks_of_owed, printed_marks, read_marks,
};
use super::step::StepTarget;
use crate::app::command::queries::{Writes, export_settled};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::handlers::menu::export::command_file::{CommandFile, OwedExport};
use crate::app::handlers::menu::export::write::{CommandTarget, WriteRule};
use crate::app::notebook_project::{
    because, export_target, overwrite, protected_target, target_extension,
};
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};

pub(super) type Ran = (CommandOutcome, Task<Message>);

pub(super) fn refused(reason: impl Into<String>) -> Ran {
    (CommandOutcome::disabled(reason), Task::none())
}

pub(super) fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

pub(super) fn flag(args: &CommandArgs, name: &str) -> Option<bool> {
    match args.operand(name) {
        Some(OperandValue::Bool(value)) => Some(*value),
        _ => None,
    }
}

pub(super) fn file(args: &CommandArgs) -> Option<PathBuf> {
    match args.operand("path") {
        Some(OperandValue::Path(path)) => Some(PathBuf::from(path)),
        _ => None,
    }
}

impl Signex {
    /// The open board `document` names. Refused with the reason when it
    /// names none, names another kind, or the board is not open. Length
    /// tuning (#2389) reads its board the same way.
    pub(crate) fn named_output_board(&self, args: &CommandArgs) -> Result<PathBuf, String> {
        named_output_board(self, args)
    }
}

fn named_output_board(app: &Signex, args: &CommandArgs) -> Result<PathBuf, String> {
    app.document_state
        .named_output_board(&app.call_context(()), args.operand("document"))
}

/// [`Signex::named_output_board`], refused with the same reasons as every
/// board output command: `fabrication_outputs` (#2470) reads its board so.
pub(crate) fn output_board(app: &Signex, args: &CommandArgs) -> Result<PathBuf, CommandOutcome> {
    app.named_output_board(args)
        .map_err(|reason| refused(reason).0)
}

/// `export_board_report document=<board> kind=<kind> path=<file>
/// [overwrite=true]`: the CSV, written off the UI thread; the command is
/// answered once it is written, with what is written where.
pub(crate) fn export_board_report(app: &mut Signex, args: &CommandArgs) -> Ran {
    let board = match app.named_output_board(args) {
        Ok(board) => board,
        Err(reason) => return refused(reason),
    };
    let Some(kind) = text(args, "kind").and_then(BoardReportKind::from_id) else {
        let ids: Vec<&str> = BoardReportKind::ALL.iter().map(|k| k.id()).collect();
        return refused(format!("`kind` is one of {}", ids.join(", ")));
    };
    let Some(path) = file(args) else {
        return refused("needs the operand `path`");
    };
    let (path, rule) = match command_target(app, &board, &path, "csv", args) {
        Ok(found) => found,
        Err(ran) => return ran,
    };
    let Some(report) = app.document_state.board_report_of(&board, kind) else {
        return refused("the board is not open");
    };
    let answer = json!({
        "document": board.display().to_string(),
        "kind": kind.id(),
        "path": path.display().to_string(),
        "rows": report.rows.len(),
    });
    let file = CommandFile {
        what: "CSV",
        success_log: super::reports::report_written_log(&report, &path),
        bytes: report.to_csv(),
        warnings: Vec::new(),
        path,
        rule,
    };
    let (owed, outcome) = app.owe_export("export_board_report", args, &board, answer);
    (outcome, app.write_owed_export(owed, file))
}

/// The file a board export command writes (#2470): `path` checked by the
/// one export rule (`notebook_project::export_target`: the `extension`, no
/// Signex document, no `.git` folder, no file replaced without
/// `overwrite=true`) and refused while its project folder is being renamed;
/// with it, how the write lands (`WriteRule`: an agent's confinement, and
/// whether a file already there may be replaced).
fn command_target(
    app: &Signex,
    board: &Path,
    path: &Path,
    extension: &str,
    args: &CommandArgs,
) -> Result<(PathBuf, WriteRule), Ran> {
    let disabled = |reason| (CommandOutcome::Disabled { reason }, Task::none());
    let folder = board.parent().unwrap_or(Path::new(""));
    // Whether a file is already there is decided by the write, which claims
    // the name (`write_new`): no disk read here, and no file that appears
    // meanwhile is replaced.
    let target = export_target(folder, path, extension, true).map_err(disabled)?;
    if let Err(why) = app.refuse_while_project_moves(&target, "export to") {
        return Err(disabled(because(why.to_string())));
    }
    let rule = WriteRule {
        confine: app.agent_write_root(board),
        replace: overwrite(args),
    };
    Ok((target, rule))
}

/// The print options the operands ask for, from the defaults the dialog
/// first opens with. Refused when a value is not one the option takes.
pub(super) fn print_options(args: &CommandArgs) -> Result<BoardPrintOptions, String> {
    let mut options = BoardPrintOptions::default();
    if let Some(layers) = text(args, "layers") {
        let mut sets = Vec::new();
        for id in layers.split(',').filter(|id| !id.trim().is_empty()) {
            let set = BoardLayerSet::from_id(id).ok_or_else(|| {
                let ids: Vec<&str> = BoardLayerSet::ALL.iter().map(|s| s.id()).collect();
                format!(
                    "`{}` is not a layer set (one of {})",
                    id.trim(),
                    ids.join(", ")
                )
            })?;
            if !sets.contains(&set) {
                sets.push(set);
            }
        }
        options.sets = sets;
    }
    if let Some(pages) = text(args, "pages") {
        options.pages = match pages.trim() {
            "per_set" => BoardPrintPages::PerSet,
            "composite" => BoardPrintPages::Composite,
            other => return Err(format!("`pages` is per_set or composite, not `{other}`")),
        };
    }
    if let Some(scale) = text(args, "scale") {
        options.scale = match scale.trim() {
            "fit" => BoardPrintScale::Fit,
            "one_to_one" | "1:1" => BoardPrintScale::OneToOne,
            other => return Err(format!("`scale` is fit or one_to_one, not `{other}`")),
        };
    }
    let flags: [(&str, &mut bool); 5] = [
        ("monochrome", &mut options.monochrome),
        ("mirror_bottom", &mut options.mirror_bottom),
        ("outline", &mut options.outline),
        ("drill_marks", &mut options.drill_marks),
        ("title_block", &mut options.title_block),
    ];
    for (name, slot) in flags {
        if let Some(on) = flag(args, name) {
            *slot = on;
        }
    }
    if options.page_plan().is_empty() {
        return Err("`layers` names no layer set to print".to_string());
    }
    Ok(options)
}

/// `export_board_pdf document=<board> path=<file> [options]`: the PDF,
/// written off the UI thread; the answer lists the pages. While the project
/// changes under a branch switch it waits first (#4445).
pub(crate) fn export_board_pdf(app: &mut Signex, args: &CommandArgs) -> Ran {
    // Options that cannot be read refuse the export, so nothing is written.
    let sides = print_options(args).map(|options| options.marked_sides());
    let writes = drawing_writes(app, args, &sides.unwrap_or_default());
    let reads = (ProjectReads::SheetsAndBoards, writes);
    export_settled(app, "export_board_pdf", args, reads, pdf_of)
}

fn pdf_of(app: &mut Signex, args: &CommandArgs) -> Ran {
    let board = match app.named_output_board(args) {
        Ok(board) => board,
        Err(reason) => return refused(reason),
    };
    let Some(path) = file(args) else {
        return refused("needs the operand `path`");
    };
    let (path, rule) = match command_target(app, &board, &path, "pdf", args) {
        Ok(found) => found,
        Err(ran) => return ran,
    };
    let options = match print_options(args) {
        Ok(options) => options,
        Err(reason) => return refused(reason),
    };
    let answer = json!({
        "document": board.display().to_string(),
        "path": path.display().to_string(),
    });
    let pdf = CommandPdf {
        board,
        options,
        path,
        rule,
    };
    match printed_marks(app, &pdf.board, &pdf.options.marked_sides()) {
        PrintedMarks::Known(marks) => {
            let output = match pdf.made(app, &marks) {
                Ok(output) => output,
                Err(reason) => return refused(reason.render_en_us()),
            };
            let (owed, outcome) = app.owe_export("export_board_pdf", args, &pdf.board, answer);
            (outcome, pdf.write(app, owed, output))
        }
        PrintedMarks::Closed(closed) => {
            let (owed, outcome) = app.owe_export("export_board_pdf", args, &pdf.board, answer);
            let landed = move |app: &mut Signex, marks| pdf.land(app, owed, marks);
            (outcome, read_marks(app, *closed, landed))
        }
    }
}

/// The PDF `export_board_pdf` was asked for.
struct CommandPdf {
    board: PathBuf,
    options: BoardPrintOptions,
    path: PathBuf,
    rule: WriteRule,
}

impl CommandPdf {
    fn made(&self, app: &Signex, marks: &HashSet<Uuid>) -> Result<BoardPdfOutput, Translatable> {
        app.board_pdf_of(&self.board, &self.options, marks)
            .map_err(|why| why.unwrap_or_else(|| because("the board is not open")))
    }

    fn write(self, app: &mut Signex, owed: OwedExport, output: BoardPdfOutput) -> Task<Message> {
        let pages = serde_json::to_value(&output.pages).unwrap_or(Value::Null);
        let warnings = super::print::pdf_warnings(&output);
        let owed = owed
            .answering("pages", pages)
            .answering("warnings", json!(warnings));
        let file = CommandFile {
            what: "PDF",
            success_log: super::print::pdf_written_log(&output, &self.path),
            bytes: output.bytes,
            warnings,
            path: self.path,
            rule: self.rule,
        };
        app.write_owed_export(owed, file)
    }

    fn land(self, app: &mut Signex, owed: OwedExport, marks: MarksRead) -> Task<Message> {
        let (owed, marks) = match marks_of_owed(app, (owed, self.board.as_path()), marks) {
            Ok(landed) => landed,
            Err(goes_on) => return goes_on,
        };
        // The rename may have started while the sheets were read.
        if let Err(why) = app.refuse_while_project_moves(&self.path, "export to") {
            return app.refuse_owed_export(owed, because(why.to_string()));
        }
        match self.made(app, &marks) {
            Ok(output) => self.write(app, owed, output),
            Err(reason) => app.refuse_owed_export(owed, reason),
        }
    }
}

/// `export_board_step document=<board> path=<file.step> [schema=ap214|ap242]
/// [vias=true|false]`: the board and its parts as a STEP model, made and
/// written off the UI thread, the via drills cut only with `vias=true`
/// (#2498; `vias=false`, the default, leaves them out); answered once the
/// file is written, with what is written where. Refused when no export
/// writes `path` ([`protected_target`]) or it is not a `.step` or `.stp`
/// file, while another STEP export runs, and when the export is cancelled
/// or fails.
pub(crate) fn export_board_step(app: &mut Signex, args: &CommandArgs) -> Ran {
    let board = match app.named_output_board(args) {
        Ok(board) => board,
        Err(reason) => return refused(reason),
    };
    let Some(path) = file(args) else {
        return refused("needs the operand `path`");
    };
    let checked = protected_target(&path).and_then(|()| target_extension(&path, &["step", "stp"]));
    if let Err(reason) = checked {
        return refused(reason.render_en_us());
    }
    let schema = match text(args, "schema") {
        None => StepSchema::default(),
        Some(id) => match StepSchema::from_id(id) {
            Some(schema) => schema,
            None => {
                let ids: Vec<&str> = StepSchema::ALL.iter().map(|s| s.id()).collect();
                return refused(format!("`schema` is one of {}", ids.join(", ")));
            }
        },
    };
    if app.ui_state.board_output.step_export.is_some() {
        return refused(
            signex_i18n::Translatable::new(signex_i18n::ids::BOARD_STEP_RUNNING).render_en_us(),
        );
    }
    let include_vias = flag(args, "vias").unwrap_or(false);
    let answer = json!({
        "document": board.display().to_string(),
        "path": path.display().to_string(),
        "schema": schema.id(),
        "vias": include_vias,
    });
    if let Err(why) = app.refuse_while_project_moves(&path, "export to") {
        return refused(why.to_string());
    }
    let Some(job) = app.board_step_job(&board, &path, schema, include_vias) else {
        return refused("the board is not open");
    };
    let rule = WriteRule {
        confine: app.agent_write_root(&board),
        replace: true,
    };
    let (owed, outcome) = app.owe_export("export_board_step", args, &board, answer);
    let target = CommandTarget::of(app, owed.waiting(), path.clone(), rule).kept_while_made();
    let target = StepTarget::Command {
        target: Box::new(target),
        owed: Box::new(owed),
    };
    (outcome, app.start_board_step(board, path, job, target))
}

/// `export_board_glb document=<board> path=<file> [vias=true|false]
/// [overwrite=true]`: the board and its parts as binary glTF, made and
/// written off the UI thread, the via drills cut only with `vias=true`
/// (`vias=false`, the default, leaves them out). `path` is checked
/// by the one export rule ([`command_target`]). The command is answered
/// once the file is written, with what is written where and its warnings;
/// refused while another glTF export runs, or when a sheet of the project
/// could not be taken, since which parts are fitted is then unknown. While
/// the project changes under a branch switch it waits first (#4445).
pub(crate) fn export_board_glb(app: &mut Signex, args: &CommandArgs) -> Ran {
    let reads = (ProjectReads::SheetsAndBoards, Writes::Later);
    export_settled(app, "export_board_glb", args, reads, board_glb_of)
}

fn board_glb_of(app: &mut Signex, args: &CommandArgs) -> Ran {
    let board = match app.named_output_board(args) {
        Ok(board) => board,
        Err(reason) => return refused(reason),
    };
    let Some(path) = file(args) else {
        return refused("needs the operand `path`");
    };
    let (path, rule) = match command_target(app, &board, &path, "glb", args) {
        Ok(found) => found,
        Err(ran) => return ran,
    };
    if app.ui_state.board_output.glb_export.is_some() {
        let reason = signex_i18n::Translatable::new(signex_i18n::ids::BOARD_GLB_RUNNING);
        return (CommandOutcome::Disabled { reason }, Task::none());
    }
    let include_vias = flag(args, "vias").unwrap_or(false);
    let answer = json!({
        "document": board.display().to_string(),
        "path": path.display().to_string(),
        "vias": include_vias,
    });
    let (owed, outcome) = app.owe_export("export_board_glb", args, &board, answer);
    let target = CommandTarget::of(app, owed.waiting(), path.clone(), rule).kept_while_made();
    let run = GlbRun { path, target, owed };
    (outcome, app.build_board_glb(&board, run, include_vias))
}
