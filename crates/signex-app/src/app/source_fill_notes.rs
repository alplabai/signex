//! The note a board gets as it opens or reloads while pours still hold the
//! fill their source file stored (#4540, `Zone::source_fill`): nothing
//! pours them at open, so the person is told how many there are and that
//! Repour replaces that fill.

use signex_types::pcb::PcbBoard;

/// The Messages line for `board` read from `path`; `None` when no pour
/// holds its source file's fill.
pub(crate) fn source_fill_line(path: &std::path::Path, board: &PcbBoard) -> Option<String> {
    let count = board.source_fill_pour_count();
    let pours = match count {
        0 => return None,
        1 => "1 pour holds the fill its source file stored".to_string(),
        n => format!("{n} pours hold the fill their source file stored"),
    };
    Some(format!(
        "{}: {pours}, not poured here; outputs and the design rule check use it as stored \
         until Repour replaces it, or an edit that reaches the pour fills it again",
        path.display()
    ))
}

/// Tell the user, once per open or reload, about [`source_fill_line`],
/// kept whole: the path can carry the advice past a log record's cut.
pub(crate) fn report_source_fills(path: &std::path::Path, board: &PcbBoard) {
    if let Some(line) = source_fill_line(path, board) {
        crate::diagnostics::log_worded_info(line);
    }
}
