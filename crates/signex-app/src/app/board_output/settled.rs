//! The board PDF and the assembly drawings a person exports, as work that
//! starts once the board's project is of one state (#4445). When the parts
//! not fitted need closed sheets, those are read first, and the files are
//! written only while the project is still of the state they were read in.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::Translatable;
use signex_output::BoardPrintOptions;

use super::assembly::svg_sides;
use super::marks::{MarksRead, PrintedMarks, marks_unread, printed_marks, read_marks};
use crate::app::command::queries::{ReadHold, SettledWork};
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};
use crate::io_ports::{FolderPick, SavePick};

/// Board Print / PDF's Export PDF, to `path`.
pub(super) struct BoardPdfFile {
    pub(super) board: PathBuf,
    pub(super) options: Box<BoardPrintOptions>,
    pub(super) path: SavePick,
}

/// Export Assembly SVG, into `folder`; `replaced` are the files there the
/// folder answer found.
pub(super) struct AssemblySvgFiles {
    pub(super) board: PathBuf,
    pub(super) options: Box<BoardPrintOptions>,
    pub(super) folder: FolderPick,
    pub(super) replaced: Vec<PathBuf>,
}

impl BoardPdfFile {
    pub(super) fn start_settled(self, app: &mut Signex) -> Task<Message> {
        let read = (app.document_state).whole_read_of(&self.board, ProjectReads::SheetsAndBoards);
        app.start_settled(read, Box::new(self))
    }

    fn land(self: Box<Self>, app: &mut Signex, hold: ReadHold, marks: MarksRead) -> Task<Message> {
        if !hold.holds(&app.document_state) {
            return app.start_again_settled(hold, self);
        }
        match marks {
            Ok(marks) => {
                let drawn = (self.options.as_ref(), &marks);
                app.write_board_pdf(&self.board, drawn, self.path)
            }
            Err(why) => refuse(app, marks_unread(why)),
        }
    }
}

impl SettledWork for BoardPdfFile {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        match printed_marks(app, &self.board, &self.options.marked_sides()) {
            PrintedMarks::Known(marks) => self.land(app, hold, Ok(marks)),
            PrintedMarks::Closed(closed) => {
                read_marks(app, *closed, move |app, marks| self.land(app, hold, marks))
            }
        }
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        refuse(app, why)
    }
}

impl AssemblySvgFiles {
    pub(super) fn start_settled(self, app: &mut Signex) -> Task<Message> {
        let read = (app.document_state).whole_read_of(&self.board, ProjectReads::SheetsAndBoards);
        app.start_settled(read, Box::new(self))
    }

    fn land(self: Box<Self>, app: &mut Signex, hold: ReadHold, marks: MarksRead) -> Task<Message> {
        if !hold.holds(&app.document_state) {
            return app.start_again_settled(hold, self);
        }
        match marks {
            Ok(marks) => {
                let drawn = (self.options.as_ref(), &marks);
                app.write_assembly_svgs(&self.board, drawn, self.folder, &self.replaced)
            }
            Err(why) => refuse(app, marks_unread(why)),
        }
    }
}

impl SettledWork for AssemblySvgFiles {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        match printed_marks(app, &self.board, &svg_sides(&self.options)) {
            PrintedMarks::Known(marks) => self.land(app, hold, Ok(marks)),
            PrintedMarks::Closed(closed) => {
                read_marks(app, *closed, move |app, marks| self.land(app, hold, marks))
            }
        }
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        refuse(app, why)
    }
}

fn refuse(app: &mut Signex, why: Translatable) -> Task<Message> {
    app.refuse_export(why);
    Task::none()
}
