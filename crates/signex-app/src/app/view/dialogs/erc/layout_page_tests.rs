//! #3666, mockup rows m232 and m233: the ERC dialog's Layout switch shows
//! the Layout page in place of the rule list and the matrix, with its side
//! list, its sections and its own footer, in both Graphite themes.

use iced::Size;
use signex_types::project::NetPolicy;
use signex_types::theme::{ThemeId, theme_tokens};

use crate::app::schematic_layout::fixture_tests::sheet_app;
use crate::app::schematic_layout::{LayoutRulesMsg, LayoutSection};
use crate::app::{ErcMsg, Message, Signex};
use crate::layout_probe::{lay_out_texts, messages_on_click};

const WINDOW: Size = Size::new(1000.0, 700.0);

fn texts(app: &Signex) -> Vec<String> {
    lay_out_texts(app.view_erc_dialog_body(), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn send(app: &mut Signex, msg: LayoutRulesMsg) {
    let _ = app.update(Message::Erc(ErcMsg::Layout(msg)));
}

#[test]
fn the_layout_page_shows_its_sections_and_footer_in_both_themes() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = sheet_app(&dir);
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let rules = texts(&app);
        assert!(rules.iter().any(|t| t == "Layout"), "{id:?}: the switch");
        assert!(rules.iter().any(|t| t == "PIN CONNECTION MATRIX"), "{id:?}");

        send(
            &mut app,
            LayoutRulesMsg::PageOpened {
                section: LayoutSection::NetPolicies,
                focus: None,
            },
        );
        send(
            &mut app,
            LayoutRulesMsg::DefaultPolicyPicked(NetPolicy::Direct),
        );
        let page = texts(&app);
        for shown in [
            "Net drawing policies",
            "Sheet rules",
            "Add net class…",
            "Reset to shipped profile",
            "Apply",
            "Run ERC",
        ] {
            assert!(
                page.iter().any(|t| t == shown),
                "{id:?}: {shown} in {page:?}"
            );
        }
        assert!(!page.iter().any(|t| t == "PIN CONNECTION MATRIX"), "{id:?}");

        let pressed = messages_on_click(app.view_erc_dialog_body(), WINDOW, "Sheet rules");
        assert!(
            pressed.iter().any(|m| matches!(
                m,
                Message::Erc(ErcMsg::Layout(LayoutRulesMsg::SectionPicked(
                    LayoutSection::SheetRules
                )))
            )),
            "{id:?}"
        );
        send(
            &mut app,
            LayoutRulesMsg::SectionPicked(LayoutSection::SheetRules),
        );
        let sheet = texts(&app);
        for shown in ["All other sheets", "Add keepout", "Draw on a sheet"] {
            assert!(
                sheet.iter().any(|t| t == shown),
                "{id:?}: {shown} in {sheet:?}"
            );
        }
    }
}
