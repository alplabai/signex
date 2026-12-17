//! #3945: a test outside the crate draws a whole extension panel page
//! through `ViewContext::for_tests` (under `__internal_tests`), the way an
//! extension's own tests do, and finds what the page shows.
//!
//! Debug builds only: the headless simulator runs there, as the toolbar's
//! does.

#![cfg(debug_assertions)]

use iced::widget::Column;
use iced::{Element, Size, Widget as _};
use iced_test::Simulator;
use signex_app::extension::kit::callout::callout;
use signex_app::extension::styles::DialogIcon;
use signex_app::extension::{ExtensionMsg, ExtensionView, ViewContext};
use signex_i18n::{I18n, UserText, ids, t};
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::text;

const WINDOW: Size = Size::new(480.0, 640.0);
/// What the page says while no project is open.
const NO_PROJECT: &str = "No project is open";

/// A panel page: a heading in the window's language, a note on the active
/// project in the theme's callout, and one line per row.
struct ProjectsPage {
    rows: Vec<UserText>,
}

impl ExtensionView for ProjectsPage {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let note = if cx.context.project.is_some() {
            UserText::new("A project is open")
        } else {
            UserText::new(NO_PROJECT)
        };
        let heading: Element<'a, ExtensionMsg> =
            text(t!(cx.i18n, ids::START_PROJECTS_BODY)).boxed();
        let note: Element<'a, ExtensionMsg> = callout(cx.tokens, DialogIcon::Info, note);
        let rows = self
            .rows
            .iter()
            .map(|row| -> Element<'a, ExtensionMsg> { text(row).boxed() });
        Column::with_children([heading, note].into_iter().chain(rows)).boxed()
    }
}

#[test]
fn a_test_outside_the_crate_draws_a_whole_panel_page() {
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let page = ProjectsPage {
        rows: vec![UserText::new("alpha.snxprj"), UserText::new("beta.snxprj")],
    };
    let heading = i18n.message(ids::START_PROJECTS_BODY, &[]).into_string();

    let cx = ViewContext::for_tests(&tokens, &i18n);
    let mut ui: Simulator<'_, ExtensionMsg> =
        Simulator::with_size(iced::Settings::default(), WINDOW, page.view(cx));

    // The heading is the app's own message in the language handed in.
    assert!(ui.find(heading.as_str()).is_ok(), "the heading {heading:?}");
    // The context is empty: the page says no project is open.
    assert!(ui.find(NO_PROJECT).is_ok(), "the empty-context note");
    for row in ["alpha.snxprj", "beta.snxprj"] {
        assert!(ui.find(row).is_ok(), "the row {row:?}");
    }
    assert!(
        ui.find("not on the page").is_err(),
        "the finder finds only what is drawn"
    );
}
