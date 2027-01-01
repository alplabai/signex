//! Board Print / PDF: open with the options last used, change them, write
//! the PDF.

use std::collections::HashSet;
use std::path::Path;

use iced::Task;
use signex_i18n::{I18n, MessageId, Translatable, ids, t};
use signex_output::{
    BoardLayerSet, BoardPdfOutput, BoardPrintOptions, BoardPrintText, board_pdf_marked,
};
use signex_types::pcb_layer::BoardSide;
use uuid::Uuid;

use super::{BoardOutputDialog, BoardOutputMsg, BoardPrintState};
use crate::app::{Message, Signex};

/// The catalog name of a layer set.
pub(crate) fn set_label(set: BoardLayerSet) -> MessageId {
    match set {
        BoardLayerSet::Top => ids::BOARD_PRINT_SET_TOP,
        BoardLayerSet::Bottom => ids::BOARD_PRINT_SET_BOTTOM,
        BoardLayerSet::Inner => ids::BOARD_PRINT_SET_INNER,
        BoardLayerSet::Mechanical => ids::BOARD_PRINT_SET_MECHANICAL,
        BoardLayerSet::AssemblyTop => ids::BOARD_PRINT_SET_ASSEMBLY_TOP,
        BoardLayerSet::AssemblyBottom => ids::BOARD_PRINT_SET_ASSEMBLY_BOTTOM,
    }
}

/// The words a printed title block carries, in `i18n`'s language.
pub(crate) fn print_text(i18n: &I18n, title: &str) -> BoardPrintText {
    BoardPrintText {
        title: title.to_string(),
        sets: BoardLayerSet::ALL
            .into_iter()
            .map(|set| (set, t!(i18n, set_label(set)).into_string()))
            .collect(),
        mirrored: t!(i18n, ids::BOARD_PRINT_MIRRORED).into_string(),
    }
}

impl Signex {
    /// Open Board Print / PDF for the board in view.
    pub(super) fn open_board_print(&mut self) {
        let Some((board, board_name)) = self.board_in_view() else {
            self.explain_no_board();
            return;
        };
        let options = self.ui_state.board_output.print_options.clone();
        self.ui_state.board_output.dialog =
            Some(Box::new(BoardOutputDialog::Print(BoardPrintState {
                board,
                board_name,
                options,
            })));
    }

    /// Open Board Print / PDF with only the assembly set of `side` chosen,
    /// both assembly sets when `side` is `None`. The other options are the
    /// ones last used; the choice is remembered once the dialog is edited.
    pub(super) fn open_assembly_print(&mut self, side: Option<BoardSide>) {
        if self.board_in_view().is_none() {
            // Says why; an earlier dialog is left as it was.
            self.open_board_print();
            return;
        }
        self.open_board_print();
        let sets = match side {
            Some(BoardSide::Top) => vec![BoardLayerSet::AssemblyTop],
            Some(BoardSide::Bottom) => vec![BoardLayerSet::AssemblyBottom],
            None => vec![BoardLayerSet::AssemblyTop, BoardLayerSet::AssemblyBottom],
        };
        if let Some(BoardOutputDialog::Print(state)) =
            self.ui_state.board_output.dialog.as_deref_mut()
        {
            state.options.sets = sets;
        }
    }

    /// Change the open dialog's options; the next opening starts from them.
    pub(super) fn edit_board_print(&mut self, change: impl FnOnce(&mut BoardPrintOptions)) {
        let output = &mut self.ui_state.board_output;
        if let Some(BoardOutputDialog::Print(state)) = output.dialog.as_deref_mut() {
            change(&mut state.options);
            output.print_options = state.options.clone();
        }
    }

    /// The save dialog for the PDF, with the options as they are now.
    pub(super) fn request_board_pdf(&mut self) -> Task<Message> {
        let Some(BoardOutputDialog::Print(state)) = self.ui_state.board_output.dialog.as_deref()
        else {
            return Task::none();
        };
        if state.options.page_plan().is_empty() {
            self.refuse_export(ids::BOARD_PRINT_NO_SETS);
            return Task::none();
        }
        let board = state.board.clone();
        let options = Box::new(state.options.clone());
        let target = self.save_target(Some(&board));
        let picker = self.ui_state.io.picker.clone();
        let i18n = self.ui_state.i18n.clone();
        let file_name = target.file_name("board", "", "pdf");
        Task::perform(
            async move {
                target
                    .dialog(picker.dialog().title_in(&i18n, ids::FILE_DIALOG_EXPORT_PDF))
                    .await
                    .filter_in(&i18n, ids::FILE_FILTER_PDF, &["pdf"])
                    .set_file_name(file_name)
                    .save_file()
                    .await
            },
            move |path| match path {
                Some(path) => Message::from(BoardOutputMsg::PdfPathChosen {
                    board,
                    options,
                    path,
                }),
                None => Message::noop(),
            },
        )
    }

    /// Draw `board`, as it is now, with its options and the footprints to
    /// mark not fitted, and write it to `path`.
    pub(super) fn write_board_pdf(
        &mut self,
        board: &Path,
        (options, not_fitted): (&BoardPrintOptions, &HashSet<Uuid>),
        path: crate::io_ports::SavePick,
    ) -> Task<Message> {
        match self.board_pdf_of(board, options, not_fitted) {
            Ok(output) => self.write_pdf_file(output, path),
            Err(Some(why)) => {
                self.report_export_failure(why);
                Task::none()
            }
            Err(None) => {
                self.refuse_board_gone(board);
                Task::none()
            }
        }
    }

    /// The PDF of the open board at `board`, `not_fitted` marked; `Err(None)`
    /// when it is not open, `Err(Some(reason))` when it cannot be drawn.
    pub(super) fn board_pdf_of(
        &self,
        board: &Path,
        options: &BoardPrintOptions,
        not_fitted: &HashSet<Uuid>,
    ) -> Result<BoardPdfOutput, Option<Translatable>> {
        let pcb = self.document_state.pcb_board_shown(board).ok_or(None)?;
        let title = self
            .document_state
            .tabs
            .iter()
            .find(|tab| tab.path.as_path() == board)
            .map_or_else(|| super::file_title(board), |tab| tab.title.clone());
        let text = print_text(&self.ui_state.i18n, &title);
        // The copper the fabrication files hold (#4299).
        let gaps = self.output_pour_edge_gaps(board, &pcb);
        board_pdf_marked(&pcb, options, &text, not_fitted, &gaps)
            .map_err(|e| Some(Translatable::new(ids::BOARD_PRINT_FAILED).arg("why", e.to_string())))
    }

    /// The footprints of the open board at `board` that a print or an
    /// assembly drawing marks not fitted (#3376): the ones the board view
    /// crosses out, for the project's active variant while "Cross out
    /// not-fitted parts" is on. Decided on the stored board, whose
    /// designators the variant settings name. An output takes them from
    /// [`super::marks::printed_marks`], which reads closed sheets anew.
    pub(in crate::app) fn printed_not_fitted(&self, board: &Path) -> HashSet<Uuid> {
        match self.document_state.pcb_board(board) {
            Some(pcb) => self.board_not_fitted(board, pcb),
            None => HashSet::new(),
        }
    }

    /// Write a made PDF to `path` off the UI thread.
    pub(super) fn write_pdf_file(
        &mut self,
        output: BoardPdfOutput,
        path: crate::io_ports::SavePick,
    ) -> Task<Message> {
        let log = pdf_written_log(&output, &path);
        let warnings = pdf_warnings(&output);
        self.write_export(path, output.bytes, "PDF", log, None, warnings)
    }
}

/// The Messages line of a board PDF written to `path`.
pub(super) fn pdf_written_log(output: &BoardPdfOutput, path: &std::path::Path) -> String {
    format!(
        "Wrote {} ({} page(s), {} bytes)",
        path.display(),
        output.pages.len(),
        output.bytes.len()
    )
}

/// What a made PDF warns of: characters no font covers, and pages the
/// board runs off at 1:1.
pub(super) fn pdf_warnings(output: &BoardPdfOutput) -> Vec<String> {
    let uncovered =
        crate::app::handlers::menu::export::uncovered_chars_warning(&output.uncovered_chars);
    let off_page: Vec<String> = output
        .pages
        .iter()
        .enumerate()
        .filter(|(_, page)| page.overflows)
        .map(|(index, _)| (index + 1).to_string())
        .collect();
    let overflow = (!off_page.is_empty()).then(|| {
        format!(
            "PDF export: at 1:1 the board is larger than the printable area and runs off page(s) {}; choose Fit to Page or a larger page",
            off_page.join(", ")
        )
    });
    uncovered.into_iter().chain(overflow).collect()
}
