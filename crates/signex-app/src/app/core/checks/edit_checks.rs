//! The last checks an edit's answer ran (#4139): the boards they checked and
//! their complete reports. An edit that moves copper needs the report of the
//! board before it, which is usually the board the edit before it left.
//!
//! A report is found by what it was made from, the board and the compiled
//! rules, compared whole. A changed board or rule is another input, so a
//! report never answers for a board it was not made from.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_drc::{DrcRules, Earlier};
use signex_drc_dsl::hermetic::CheckedReport;
use signex_types::check::CheckReport;
use signex_types::pcb::PcbBoard;

/// The board before the last edit and the one after it: the first serves an
/// edit made again after an undo, the second the next edit.
const KEPT: usize = 2;

/// A board, the rules it was checked with and the complete report.
pub(crate) struct CheckedBoard {
    path: PathBuf,
    rules: DrcRules,
    board: PcbBoard,
    checked: CheckedReport,
    /// Whether it took the fills and ratsnest the board's view made.
    #[cfg(test)]
    pub(crate) from_view: bool,
}

/// The path only: a board and its report are too long for a log line.
impl std::fmt::Debug for CheckedBoard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckedBoard")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl CheckedBoard {
    pub(crate) fn new(
        path: &Path,
        rules: &DrcRules,
        board: PcbBoard,
        checked: CheckedReport,
    ) -> Self {
        Self {
            path: path.to_path_buf(),
            rules: rules.clone(),
            board,
            checked,
            #[cfg(test)]
            from_view: false,
        }
    }

    /// This check as the start of the next one; `None` for a partial one.
    pub(crate) fn as_earlier(&self) -> Option<Earlier<'_>> {
        self.is_reusable().then_some(Earlier {
            board: &self.board,
            rules: &self.rules,
            parts: &self.checked.parts,
        })
    }

    /// Whether this is the check of `board` at `path` with `rules`, its
    /// strings drawn with the same glyphs (#4383).
    pub(crate) fn is_of(&self, path: &Path, rules: &DrcRules, board: &PcbBoard) -> bool {
        self.path == path
            && self.rules == *rules
            && self.board == *board
            && self.board.has_same_drawn_glyphs(board)
    }

    pub(crate) fn report(&self) -> &CheckReport {
        &self.checked.report
    }

    #[cfg(test)]
    pub(crate) fn made_from_view(self, from_view: bool) -> Self {
        Self { from_view, ..self }
    }

    /// How much of it ran.
    #[cfg(test)]
    pub(crate) fn scope(&self) -> signex_drc::CheckScope {
        self.checked.scope
    }

    /// Whether the check covered the whole board: a partial report is no
    /// baseline (#4141, #4158).
    fn is_reusable(&self) -> bool {
        self.report().kept_baseline().is_reuse_eligible()
    }
}

/// The newest [`KEPT`] checks, newest first.
#[derive(Debug, Default)]
pub struct EditChecks {
    kept: VecDeque<Arc<CheckedBoard>>,
}

impl EditChecks {
    /// The kept checks of the board at `path`, for a worker to look in.
    pub(crate) fn of(&self, path: &Path) -> Vec<Arc<CheckedBoard>> {
        (self.kept.iter())
            .filter(|kept| kept.path == path)
            .cloned()
            .collect()
    }

    /// Keep the complete ones of `checks`, newest first, over the older.
    pub(crate) fn keep(&mut self, checks: &[Arc<CheckedBoard>]) {
        for check in checks.iter().rev().filter(|check| check.is_reusable()) {
            self.kept.retain(|kept| !Arc::ptr_eq(kept, check));
            self.kept.push_front(Arc::clone(check));
        }
        self.kept.truncate(KEPT);
    }

    /// The board at `path` closed or moved: its checks go.
    pub(crate) fn forget(&mut self, path: &Path) {
        self.kept.retain(|kept| kept.path != path);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use signex_drc::BodyModels;

    use super::*;

    fn board(clearance: f64) -> PcbBoard {
        serde_json::from_value(json!({
            "uuid": uuid::Uuid::from_u128(1),
            "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": clearance}
        }))
        .expect("a board")
    }

    fn rules(board: &PcbBoard) -> DrcRules {
        DrcRules::for_board(board, &[]).expect("rules")
    }

    fn check(path: &str, clearance: f64, warnings: Vec<String>) -> Arc<CheckedBoard> {
        check_of(path, board(clearance), warnings)
    }

    fn check_of(path: &str, board: PcbBoard, warnings: Vec<String>) -> Arc<CheckedBoard> {
        let rules = rules(&board);
        let one = &signex_drc::OneWorker;
        let ran =
            signex_drc::run_after(None, &board, &rules, &BodyModels::new(), one).expect("a check");
        let checked = CheckedReport {
            report: CheckReport::new("drc", vec![], vec![], vec![], warnings),
            parts: ran.parts,
            scope: ran.scope,
        };
        Arc::new(CheckedBoard::new(Path::new(path), &rules, board, checked))
    }

    #[test]
    fn a_check_is_of_its_own_board_rules_and_path_only() {
        let kept = check("a", 0.2, vec![]);
        let (same, other) = (board(0.2), board(0.3));
        assert!(kept.is_of(Path::new("a"), &rules(&same), &same));
        assert!(!kept.is_of(Path::new("a"), &rules(&same), &other));
        assert!(!kept.is_of(Path::new("a"), &rules(&other), &same));
        assert!(!kept.is_of(Path::new("b"), &rules(&same), &same));
    }

    /// #4383: glyphs are not part of a board's `==`, but they are copper the
    /// check was made of.
    #[test]
    fn a_change_of_glyphs_alone_is_another_board_to_check() {
        use signex_types::pcb_text_face::{DrawnGlyphs, GlyphMiss, GlyphSource};

        let mut bare = board(0.2);
        let text = serde_json::from_value(json!({
            "uuid": uuid::Uuid::from_u128(2), "text": "AB", "font": "GlyphTestSans",
            "position": {"x": 0.0, "y": 0.0}
        }));
        bare.texts.push(text.expect("a string"));
        let mut drawn = bare.clone();
        let source = GlyphSource::of(&drawn.texts[0]).expect("a TrueType string");
        let glyphs = DrawnGlyphs::missed(source, GlyphMiss::NotInProject);
        drawn.texts[0].drawn_glyphs = Some(Arc::new(glyphs));
        assert!(bare == drawn, "control: equal without the glyphs");

        let kept = check_of("a", bare.clone(), vec![]);
        assert!(kept.is_of(Path::new("a"), &rules(&bare), &bare));
        assert!(!kept.is_of(Path::new("a"), &rules(&drawn), &drawn));
    }

    #[test]
    fn an_incomplete_check_is_not_kept() {
        let mut checks = EditChecks::default();
        let incomplete = check("a", 0.2, vec!["a pour was not filled".into()]);
        checks.keep(&[Arc::clone(&incomplete)]);
        assert!(incomplete.as_earlier().is_none(), "nor started from");
        assert!(checks.of(Path::new("a")).is_empty());
    }

    #[test]
    fn the_two_newest_checks_are_kept_until_their_board_is_forgotten() {
        let (one, two, three) = (
            check("a", 0.1, vec![]),
            check("a", 0.2, vec![]),
            check("b", 0.3, vec![]),
        );
        let mut checks = EditChecks::default();
        checks.keep(&[Arc::clone(&two), Arc::clone(&one)]);
        checks.keep(&[Arc::clone(&three), Arc::clone(&two)]);
        let kept = checks.of(Path::new("a"));
        assert_eq!(kept.len(), 1, "the oldest is gone");
        assert!(Arc::ptr_eq(&kept[0], &two));

        checks.forget(Path::new("a"));
        assert!(checks.of(Path::new("a")).is_empty());
        assert_eq!(checks.of(Path::new("b")).len(), 1);
    }
}
