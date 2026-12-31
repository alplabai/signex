//! Assembly drawings as SVG files (#2486): Board Print / PDF's Export
//! Assembly SVG and `export_assembly_svg` write the top and bottom drawings
//! of `signex_output::assembly_drawing` into a folder, and
//! `board_assembly_drawing` answers one as SVG text. The PDF pages are the
//! print path's (`AssemblyTop` / `AssemblyBottom` sets).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::ids;
use signex_output::{
    AssemblySvgOptions, BoardLayerSet, BoardPrintOptions, assembly_drawing_marked, assembly_svg,
};
use signex_types::pcb_layer::BoardSide;
use uuid::Uuid;

use super::marks::{
    MarksRead, PrintedMarks, drawing_writes, marks_of_owed, marks_unread, printed_marks, read_marks,
};
use super::operands::{Ran, file, flag, refused, text};
use super::{BoardOutputDialog, BoardOutputMsg};
use crate::app::command::queries::{answer_settled, export_settled};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::folder_export::FolderFile;
use crate::app::handlers::menu::export::command_file::OwedExport;
use crate::app::handlers::menu::export::folder_files::ExportedFile;
use crate::app::notebook_project::because;
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};
use crate::io_ports::FolderPick;
use crate::keymap::AppCommandId;

/// One drawing made for a file: its side, where it goes and the SVG.
pub(super) struct AssemblySvgFile {
    pub side: BoardSide,
    pub name: String,
    pub path: PathBuf,
    pub mirrored: bool,
    pub svg: String,
}

fn side_id(side: BoardSide) -> &'static str {
    match side {
        BoardSide::Top => "top",
        BoardSide::Bottom => "bottom",
    }
}

fn side_from_id(id: &str) -> Option<BoardSide> {
    match id.trim() {
        "top" => Some(BoardSide::Top),
        "bottom" => Some(BoardSide::Bottom),
        _ => None,
    }
}

/// The `side` operand of `board_assembly_drawing`; `None` when it is
/// missing or not `top` / `bottom`.
pub(crate) fn side_operand(args: &CommandArgs) -> Option<BoardSide> {
    text(args, "side").and_then(side_from_id)
}

/// The sides an export writes: the assembly sets chosen to print, else
/// both, top first.
pub(super) fn svg_sides(options: &BoardPrintOptions) -> Vec<BoardSide> {
    let chosen: Vec<BoardSide> = BoardLayerSet::ALL
        .into_iter()
        .filter(|set| options.sets.contains(set))
        .filter_map(BoardLayerSet::assembly_side)
        .collect();
    if chosen.is_empty() {
        vec![BoardSide::Top, BoardSide::Bottom]
    } else {
        chosen
    }
}

/// `<board>-assembly-top.svg` and `<board>-assembly-bottom.svg`.
pub(super) fn svg_file_name(stem: &str, side: BoardSide) -> String {
    let stem = if stem.trim().is_empty() {
        "board"
    } else {
        stem
    };
    format!("{stem}-assembly-{}.svg", side_id(side))
}

/// The files named `names` that are already in `folder`. Runs in the
/// folder dialog's task, off the UI thread.
pub(super) fn existing_files(folder: &Path, names: &[String]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| folder.join(name))
        .filter(|path| path.is_file())
        .collect()
}

/// The Messages line of a written drawing.
fn svg_written_log(file: &AssemblySvgFile, replaced: bool) -> String {
    let verb = if replaced { "Replaced" } else { "Wrote" };
    format!("{verb} {} ({} bytes)", file.path.display(), file.svg.len())
}

impl Signex {
    /// The drawings of the open board at `board` for `sides`, `not_fitted`
    /// marked, each named for its file in `folder`; `None` when the board is
    /// not open.
    pub(super) fn assembly_svgs_of(
        &self,
        board: &Path,
        sides: &[BoardSide],
        (options, not_fitted): (AssemblySvgOptions, &HashSet<Uuid>),
        folder: &Path,
    ) -> Option<Vec<AssemblySvgFile>> {
        let pcb = self.document_state.pcb_board_shown(board)?;
        let stem = super::file_title(board);
        let files = sides
            .iter()
            .map(|&side| {
                let mirrored = options.mirrored && side == BoardSide::Bottom;
                let drawing = assembly_drawing_marked(&pcb, side, not_fitted);
                let look = AssemblySvgOptions {
                    mirrored,
                    ..options
                };
                let name = svg_file_name(&stem, side);
                AssemblySvgFile {
                    side,
                    path: folder.join(&name),
                    name,
                    mirrored,
                    svg: assembly_svg(&drawing, &look),
                }
            })
            .collect();
        Some(files)
    }

    /// What an Assembly SVG export writes: Board Print's board and options;
    /// with Board Reports open, its board with the options last used; else
    /// the board in view with them.
    pub(crate) fn assembly_svg_source(&self) -> Option<(PathBuf, BoardPrintOptions)> {
        let last_used = || self.ui_state.board_output.print_options.clone();
        match self.ui_state.board_output.dialog.as_deref() {
            Some(BoardOutputDialog::Print(state)) => {
                Some((state.board.clone(), state.options.clone()))
            }
            Some(BoardOutputDialog::Reports(state)) => Some((state.board.clone(), last_used())),
            None => self.board_in_view().map(|(board, _)| (board, last_used())),
        }
    }

    /// Export Assembly SVG: the folder dialog for
    /// [`Self::assembly_svg_source`].
    pub(super) fn request_assembly_svg(&mut self) -> Task<Message> {
        let Some((board, options)) = self.assembly_svg_source() else {
            self.explain_no_board();
            return Task::none();
        };
        let target = self.save_target(Some(&board));
        let picker = self.ui_state.io.picker.clone();
        let i18n = self.ui_state.i18n.clone();
        let stem = super::file_title(&board);
        let names: Vec<String> = svg_sides(&options)
            .into_iter()
            .map(|side| svg_file_name(&stem, side))
            .collect();
        let options = Box::new(options);
        Task::perform(
            async move {
                let folder = target
                    .dialog(picker.dialog().title_in(&i18n, ids::BOARD_PRINT_SVG_FOLDER))
                    .await
                    .pick_folder()
                    .await?;
                let replaced = existing_files(&folder, &names);
                Some((folder, replaced))
            },
            move |chosen| match chosen {
                Some((folder, replaced)) => Message::from(BoardOutputMsg::SvgFolderChosen {
                    board,
                    options,
                    folder,
                    replaced,
                }),
                None => Message::noop(),
            },
        )
    }

    /// Draw the assembly drawings of `board`, as it is now, with the
    /// footprints to mark not fitted, into `folder`; `replaced` are the files
    /// there the folder answer found.
    pub(super) fn write_assembly_svgs(
        &mut self,
        board: &Path,
        (options, not_fitted): (&BoardPrintOptions, &HashSet<Uuid>),
        folder: FolderPick,
        replaced: &[PathBuf],
    ) -> Task<Message> {
        let look = AssemblySvgOptions {
            mirrored: options.mirror_bottom,
            monochrome: options.monochrome,
        };
        let drawn = (look, not_fitted);
        let Some(files) = self.assembly_svgs_of(board, &svg_sides(options), drawn, &folder) else {
            self.refuse_board_gone(board);
            return Task::none();
        };
        let target = self.admit_picked_folder(folder);
        self.write_folder_files(target, "SVG", exported(files, replaced))
    }
}

/// Made drawings as the files of one export; the Messages line of a file in
/// `replaced` says it was replaced.
fn exported(files: Vec<AssemblySvgFile>, replaced: &[PathBuf]) -> Vec<ExportedFile> {
    files
        .into_iter()
        .map(|made| ExportedFile {
            success_log: svg_written_log(&made, replaced.contains(&made.path)),
            file: FolderFile {
                name: made.name,
                bytes: made.svg.into_bytes(),
            },
        })
        .collect()
}

/// The SVG look the operands ask for: the bottom mirrored unless
/// `mirror_bottom=false`, colour unless `monochrome`.
fn look(args: &CommandArgs) -> AssemblySvgOptions {
    AssemblySvgOptions {
        mirrored: flag(args, "mirror_bottom").unwrap_or(true),
        monochrome: flag(args, "monochrome").unwrap_or(false),
    }
}

/// `export_assembly_svg document=<board> path=<folder> [sides] [...]`: the
/// drawings written off the UI thread; answered with the files once they are
/// written, or refused with why they were not. A folder no export writes
/// into ([`Signex::refuse_command_export_folder`]) is refused before
/// anything is made. While the project changes under a branch switch it waits
/// first (#4445).
pub(crate) fn export_assembly_svg(app: &mut Signex, args: &CommandArgs) -> Ran {
    // Sides that cannot be read refuse the export, so nothing is written.
    let sides = named_sides(args).unwrap_or_default();
    let writes = drawing_writes(app, args, &sides);
    let reads = (ProjectReads::SheetsAndBoards, writes);
    export_settled(app, "export_assembly_svg", args, reads, drawings_of)
}

fn drawings_of(app: &mut Signex, args: &CommandArgs) -> Ran {
    let board = match app.named_output_board(args) {
        Ok(board) => board,
        Err(reason) => return refused(reason),
    };
    let Some(folder) = file(args) else {
        return refused("needs the operand `path`");
    };
    if let Err(reason) = app.refuse_command_export_folder(&folder) {
        return (CommandOutcome::Disabled { reason }, Task::none());
    }
    let sides = match named_sides(args) {
        Ok(sides) => sides,
        Err(reason) => return refused(reason),
    };
    let answer = json!({ "document": board.display().to_string() });
    let look = look(args);
    let drawings = CommandDrawings {
        board,
        folder,
        sides,
        look,
    };
    match printed_marks(app, &drawings.board, &drawings.sides) {
        PrintedMarks::Known(marks) => {
            let files = match drawings.made(app, &marks) {
                Ok(files) => files,
                Err(reason) => return refused(reason),
            };
            let (owed, outcome) =
                app.owe_export("export_assembly_svg", args, &drawings.board, answer);
            (outcome, drawings.write(app, owed, files))
        }
        PrintedMarks::Closed(closed) => {
            let (owed, outcome) =
                app.owe_export("export_assembly_svg", args, &drawings.board, answer);
            let landed = move |app: &mut Signex, marks| drawings.land(app, owed, marks);
            (outcome, read_marks(app, *closed, landed))
        }
    }
}

/// The `sides` operand of `export_assembly_svg`: both without it.
fn named_sides(args: &CommandArgs) -> Result<Vec<BoardSide>, String> {
    let Some(list) = text(args, "sides") else {
        return Ok(vec![BoardSide::Top, BoardSide::Bottom]);
    };
    let mut sides = Vec::new();
    for id in list.split(',').filter(|id| !id.trim().is_empty()) {
        let side = side_from_id(id)
            .ok_or_else(|| format!("`{}` is not a side (top or bottom)", id.trim()))?;
        if !sides.contains(&side) {
            sides.push(side);
        }
    }
    if sides.is_empty() {
        return Err("`sides` names no side".to_string());
    }
    Ok(sides)
}

/// The drawings `export_assembly_svg` was asked for.
struct CommandDrawings {
    board: PathBuf,
    folder: PathBuf,
    sides: Vec<BoardSide>,
    look: AssemblySvgOptions,
}

impl CommandDrawings {
    fn made(&self, app: &Signex, marks: &HashSet<Uuid>) -> Result<Vec<AssemblySvgFile>, String> {
        let drawn = (self.look, marks);
        let files = app
            .assembly_svgs_of(&self.board, &self.sides, drawn, &self.folder)
            .ok_or("the board is not open")?;
        app.refuse_while_project_moves(&self.folder, "export to")
            .map_err(|why| why.to_string())?;
        Ok(files)
    }

    fn write(
        self,
        app: &mut Signex,
        owed: OwedExport,
        files: Vec<AssemblySvgFile>,
    ) -> Task<Message> {
        let listed: Vec<Value> = files
            .iter()
            .map(|f| {
                json!({
                    "side": side_id(f.side),
                    "path": f.path.display().to_string(),
                    "mirrored": f.mirrored,
                })
            })
            .collect();
        let owed = owed.answering("files", Value::Array(listed));
        let target = app.admit_command_folder(owed.waiting(), self.folder, None);
        app.write_owed_folder(owed, target, "SVG", exported(files, &[]))
    }

    fn land(self, app: &mut Signex, owed: OwedExport, marks: MarksRead) -> Task<Message> {
        let (owed, marks) = match marks_of_owed(app, (owed, self.board.as_path()), marks) {
            Ok(landed) => landed,
            Err(goes_on) => return goes_on,
        };
        match self.made(app, &marks) {
            Ok(files) => self.write(app, owed, files),
            Err(why) => app.refuse_owed_export(owed, because(why)),
        }
    }
}

/// `board_assembly_drawing document=<board> side=<top|bottom>`: the drawing
/// as SVG text, of one state of the project (#4445). Nothing is written.
pub(crate) fn board_assembly_drawing(app: &mut Signex, args: &CommandArgs) -> Ran {
    let reads = ProjectReads::SheetsAndBoards;
    answer_settled(app, "board_assembly_drawing", args, reads, drawing_of)
}

fn drawing_of(app: &mut Signex, args: &CommandArgs) -> Ran {
    let board = match app.named_output_board(args) {
        Ok(board) => board,
        Err(reason) => return refused(reason),
    };
    let Some(side) = side_operand(args) else {
        return refused("`side` is top or bottom");
    };
    let mut look = look(args);
    look.mirrored &= side == BoardSide::Bottom;
    let drawing = AnsweredDrawing { board, side, look };
    let closed = match printed_marks(app, &drawing.board, &[side]) {
        PrintedMarks::Known(marks) => return (drawing.outcome(app, Ok(marks)), Task::none()),
        PrintedMarks::Closed(closed) => closed,
    };
    let command = match AppCommandId::new("board_assembly_drawing") {
        Ok(command) => command,
        Err(reason) => return refused(reason),
    };
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    let read = read_marks(app, *closed, move |app, marks| {
        let board = drawing.board.clone();
        app.finish_completed_command(waiting, &board, move |app| drawing.outcome(app, marks))
    });
    (CommandOutcome::Deferred { ticket }, read)
}

/// The drawing `board_assembly_drawing` was asked for.
struct AnsweredDrawing {
    board: PathBuf,
    side: BoardSide,
    look: AssemblySvgOptions,
}

impl AnsweredDrawing {
    fn outcome(&self, app: &Signex, marks: MarksRead) -> CommandOutcome {
        let marks = match marks {
            Ok(marks) => marks,
            Err(why) => {
                let reason = marks_unread(why);
                return CommandOutcome::Disabled { reason };
            }
        };
        let Some(pcb) = app.document_state.pcb_board_shown(&self.board) else {
            return refused("the board is not open").0;
        };
        let drawing = assembly_drawing_marked(&pcb, self.side, &marks);
        CommandOutcome::Answered(json!({
            "document": self.board.display().to_string(),
            "side": side_id(self.side),
            "mirrored": self.look.mirrored,
            "extent_mm": {
                "min": [drawing.min.x, drawing.min.y],
                "max": [drawing.max.x, drawing.max.y],
            },
            "svg": assembly_svg(&drawing, &self.look),
        }))
    }
}
