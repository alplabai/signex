//! Mockup row 84: the matrix column of the ERC dialog is 400 px wide at the
//! right edge, the full height of the body, with its heading in the column
//! and no frame around it.

use iced::Size;
use signex_types::theme::{ThemeId, theme_tokens};

use crate::app::Signex;
use crate::layout_probe::lay_out_texts;

const WINDOW: Size = Size::new(1000.0, 600.0);

#[test]
fn the_matrix_heading_sits_in_a_400_px_column_at_the_right_edge() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (mut app, _boot) = Signex::new();
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let texts = lay_out_texts(app.view_erc_dialog_body(), WINDOW);
        let heading = texts
            .iter()
            .find(|t| t.text == "PIN CONNECTION MATRIX")
            .unwrap_or_else(|| panic!("no matrix heading: {texts:#?}"))
            .bounds;
        let column_x = WINDOW.width - 400.0;
        assert!(
            heading.x >= column_x && heading.x < column_x + 40.0,
            "{id:?}: the heading starts at {}, the 400 px column at {column_x}",
            heading.x
        );
        // The rule list stays left of the column.
        let rules = texts
            .iter()
            .find(|t| t.text == "SEVERITY PER RULE")
            .unwrap_or_else(|| panic!("no rule heading: {texts:#?}"))
            .bounds;
        assert!(rules.x + rules.width < column_x, "{id:?}");
    }
}
