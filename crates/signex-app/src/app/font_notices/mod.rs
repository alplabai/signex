//! A missing font across the project (#3401; Caner, 2026-12-02, Q1 and Q6).
//!
//! The notice is one per family in a project and counts the family's texts
//! and sheets on every sheet of it; Replace with another font... rewrites the
//! family on every sheet as one undo step. The project's sheets are read off
//! the UI thread, then `write_sheets_as_group` changes them in one `update`,
//! all or nothing: the lease hook (#3076) is asked for every sheet before
//! any is changed, and a sheet not open is changed in a tabless engine and
//! left unsaved. The notice itself and Show texts are in
//! `handlers/missing_fonts.rs`.

#[cfg(test)]
mod bold_notice_tests;
mod count;
mod replace;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

pub use replace::{FontReplaces, FontSheetsRead};

use crate::app::{Message, ProjectMsg, Signex};
use crate::fonts::document_report::{FontCountRequest, MissingFont};
use crate::fonts::unheld_bold::BoldAsk;

/// What a project's bold scan read (#4435).
#[derive(Debug, Clone, PartialEq)]
pub struct BoldScan {
    /// What the bold texts of the sheets it read ask for.
    pub asks: BTreeSet<BoldAsk>,
    /// Whether every sheet it found was read; one it could not read leaves
    /// the project to be scanned again (#4475 review).
    pub all_read: bool,
}

/// What finished off the UI thread for a missing font.
#[derive(Debug, Clone)]
pub enum MissingFontMsg {
    /// A notice's project was counted: its families' totals, or why the
    /// count could not be made.
    Counted {
        request: FontCountRequest,
        result: Result<Vec<MissingFont>, String>,
    },
    /// What the bold texts of every sheet of the project of `sheet` ask for
    /// was read (#4435), or why it could not be.
    BoldScanned {
        sheet: PathBuf,
        result: Result<BoldScan, String>,
    },
    /// The running Replace's project sheets were read.
    ReplaceRead {
        job: u64,
        result: Result<Arc<FontSheetsRead>, String>,
    },
    /// The closed sheets the running Replace changes were stated again.
    ReplaceDiskChecked {
        job: u64,
        result: Result<Vec<PathBuf>, String>,
    },
}

impl From<MissingFontMsg> for Message {
    fn from(msg: MissingFontMsg) -> Self {
        Self::Project(ProjectMsg::MissingFont(msg))
    }
}

impl Signex {
    pub(crate) fn dispatch_missing_font_message(
        &mut self,
        msg: MissingFontMsg,
    ) -> iced::Task<Message> {
        match msg {
            MissingFontMsg::Counted { request, result } => {
                self.missing_font_counted(&request, result);
                iced::Task::none()
            }
            MissingFontMsg::BoldScanned { sheet, result } => {
                self.bold_scanned(&sheet, result);
                iced::Task::none()
            }
            MissingFontMsg::ReplaceRead { job, result } => self.font_replace_read(job, result),
            MissingFontMsg::ReplaceDiskChecked { job, result } => {
                self.font_replace_disk_checked(job, result);
                iced::Task::none()
            }
        }
    }
}
