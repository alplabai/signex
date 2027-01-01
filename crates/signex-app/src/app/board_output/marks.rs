//! Which footprints a printed board, its assembly drawings and the documents
//! of a fabrication set mark not fitted (#3376), each time from the sheets as
//! they are now (#4445). A part on an open sheet is decided from memory, one
//! on a closed sheet from its file, read for this output on a worker. The
//! board view keeps an earlier read; no output uses it. A sheet that cannot be
//! read ends the output, as its parts would else print as fitted.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{I18n, Translatable, ids};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::BoardSide;
use uuid::Uuid;

use super::BoardOutputMsg;
use super::glb::sheets_unread_text;
use crate::app::command::CommandArgs;
use crate::app::command::queries::Writes;
use crate::app::handlers::menu::export::command_file::OwedExport;
use crate::app::runtime::footprint_fit::{BoardFitCapture, board_fit_capture};
use crate::app::{Message, Signex};

/// The footprints marked not fitted, or why the sheets do not say: one
/// sentence.
pub(crate) type MarksRead = Result<HashSet<Uuid>, String>;

/// What a board's marks come from.
pub(crate) enum PrintedMarks {
    /// The open sheets alone.
    Known(HashSet<Uuid>),
    /// Closed sheets too.
    Closed(Box<ClosedMarks>),
}

impl PrintedMarks {
    /// When an export with these marks writes. One that writes in the step it
    /// starts in must not start again once its files are there.
    pub(crate) fn writes(&self) -> Writes {
        match self {
            Self::Known(_) => Writes::AtOnce,
            Self::Closed(_) => Writes::Later,
        }
    }
}

/// A board whose marks need sheets that are not open.
pub(crate) struct ClosedMarks {
    fits: BoardFitCapture,
    /// The stored board: the variant settings name its designators.
    board: PcbBoard,
    i18n: Arc<I18n>,
}

impl ClosedMarks {
    /// Blocking: reads the closed sheets.
    pub(crate) fn read(self) -> MarksRead {
        let not_fitted = self.fits.not_fitted(&self.board);
        not_fitted
            .map(|marks| marks.into_iter().collect())
            .map_err(|why| sheets_unread_text(&self.i18n, &why))
    }
}

/// Both sides of a board, for [`printed_marks`].
pub(crate) const BOTH_SIDES: [BoardSide; 2] = [BoardSide::Top, BoardSide::Bottom];

/// The marks of the open board at `board` for an output that marks the
/// footprints on `sides`: none while "Cross out not-fitted parts" is off or
/// for a board in no project. A closed sheet only another side needs is not
/// read, so the marks of that side may be missing.
pub(crate) fn printed_marks(app: &Signex, board: &Path, sides: &[BoardSide]) -> PrintedMarks {
    let is_marked = app.document_state.settings.cross_out_not_fitted;
    let pcb = app.document_state.pcb_board(board).filter(|_| is_marked);
    let needs_files = pcb.and_then(|pcb| {
        let fits = board_fit_capture(app, board)?;
        (fits.needs_closed_sheets(pcb, sides)).then(|| ClosedMarks {
            fits,
            board: pcb.clone(),
            i18n: app.ui_state.i18n.clone(),
        })
    });
    match needs_files {
        Some(closed) => PrintedMarks::Closed(Box::new(closed)),
        None => PrintedMarks::Known(app.printed_not_fitted(board)),
    }
}

/// When the export `args` asks for, a drawing of `sides`, writes
/// ([`PrintedMarks::writes`]); one whose board is not found writes nothing.
pub(super) fn drawing_writes(app: &Signex, args: &CommandArgs, sides: &[BoardSide]) -> Writes {
    match app.named_output_board(args) {
        Ok(board) => printed_marks(app, &board, sides).writes(),
        Err(_) => Writes::AtOnce,
    }
}

/// What goes on once the marks are read.
type MarksLanded = Box<dyn FnOnce(&mut Signex, MarksRead) -> Task<Message>>;

/// The outputs whose closed sheets are being read, by their number.
#[derive(Default)]
pub struct MarkReads(HashMap<u64, MarksLanded>);

/// Read the sheets of `closed` on a worker, then go on with `landed`. It asks
/// again whether the project is of the state its output started in.
pub(crate) fn read_marks(
    app: &mut Signex,
    closed: ClosedMarks,
    landed: impl FnOnce(&mut Signex, MarksRead) -> Task<Message> + 'static,
) -> Task<Message> {
    let number = app.document_state.next_agent_ticket();
    let reads = &mut app.ui_state.board_output.mark_reads.0;
    reads.insert(number, Box::new(landed));
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || closed.read())
                .await
                .unwrap_or_else(Err)
        },
        move |marks| BoardOutputMsg::MarksRead { number, marks }.into(),
    )
}

pub(super) fn marks_read(app: &mut Signex, number: u64, marks: MarksRead) -> Task<Message> {
    let landed = app.ui_state.board_output.mark_reads.0.remove(&number);
    landed.map_or_else(Task::none, |landed| landed(app, marks))
}

/// Why nothing was drawn when the marks could not be read.
pub(super) fn marks_unread(why: String) -> Translatable {
    Translatable::new(ids::BOARD_MARKS_UNREAD).arg("why", why)
}

/// The marks of the export of a command landed: `owed` with them while it may
/// go on, else what its request comes to instead. The project may have
/// changed and the mode closed while the sheets were read.
pub(super) fn marks_of_owed(
    app: &mut Signex,
    (owed, board): (OwedExport, &Path),
    marks: MarksRead,
) -> Result<(OwedExport, HashSet<Uuid>), Task<Message>> {
    if let Some(goes_on) = app.read_again_if_changed(owed.waiting().ticket) {
        return Err(goes_on);
    }
    if let Some(turned_away) = app.turn_away_owed_change(owed.waiting(), board) {
        return Err(turned_away);
    }
    match marks {
        Ok(marks) => Ok((owed, marks)),
        Err(why) => Err(app.refuse_owed_export(owed, marks_unread(why))),
    }
}
