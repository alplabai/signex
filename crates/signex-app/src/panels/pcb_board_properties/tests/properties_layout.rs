//! Mockup row 93 (LA1 U10): the size row keeps "Edit board shape…" at the
//! right end of the readout's own line at the mockup's 300 px dock, in Light
//! and Dark.

use signex_types::theme::{ThemeId, theme_tokens};

use super::{MOCKUP_DOCK, context, laid_out};

/// S73: the readout and the button share a line; the button hugs the right
/// edge of the panel instead of dropping under the text.
#[test]
fn the_edit_shape_button_sits_at_the_right_of_the_size_line() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut ctx = context(0);
        ctx.tokens = theme_tokens(theme);
        let shown = laid_out(&ctx, MOCKUP_DOCK);
        let size = crate::layout_probe::find(&shown, "Size 50.000 × 40.000 mm").bounds;
        let edit = crate::layout_probe::find(&shown, "Edit board shape…").bounds;
        assert!(
            (edit.center_y() - size.center_y()).abs() < 4.0,
            "{theme:?}: the button is on the readout's line: {size:?} {edit:?}"
        );
        assert!(edit.x > size.x + size.width, "{theme:?}: {size:?} {edit:?}");
        assert!(
            edit.x + edit.width > MOCKUP_DOCK * 0.8,
            "{theme:?}: the button is at the right end: {edit:?}"
        );
        assert!(
            edit.x + edit.width <= MOCKUP_DOCK,
            "{theme:?}: the button is inside the panel: {edit:?}"
        );
    }
}

/// S75: before the first run the Design rules card stacks the title, "Never
/// run" and Run DRC alone (no Show results).
#[test]
fn the_pre_run_design_rules_card_stacks_title_never_run_and_run_drc() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut ctx = context(0);
        ctx.tokens = theme_tokens(theme);
        if let Some(board) = ctx.pcb_board.as_mut() {
            board.view.tab = super::BoardTab::HealthCheck;
        }
        let shown = laid_out(&ctx, MOCKUP_DOCK);
        let title = crate::layout_probe::find(&shown, "Design rules").bounds;
        let never = crate::layout_probe::find(&shown, "Never run").bounds;
        let run = crate::layout_probe::find(&shown, "Run DRC").bounds;
        assert!(never.y > title.y && run.y > never.y, "{theme:?}");
        assert!(!shown.iter().any(|t| t.text == "Show results"), "{theme:?}");
    }
}
