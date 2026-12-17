//! #3715 review: Enter in a line's Overage box sends the text the box
//! shows, the built line's overage. While a build for a new project overage
//! is still running, that text is not the tab's overage; it must still
//! change nothing.

use signex_output::bom::studio::Overage;

use super::SourcingEvent;
use super::tests::{LINE_1, app_with};
use crate::app::bom_tab::msg::TabEvent;
use crate::app::bom_tab::tests_data::{send, tab};

#[test]
fn enter_on_the_shown_overage_changes_nothing_while_a_build_runs() {
    let (mut app, id) = app_with(&[]);
    let shown = |app: &crate::app::Signex| {
        tab(app, id)
            .model()
            .expect("a model")
            .lines
            .iter()
            .find(|line| line.id == LINE_1)
            .expect("the line")
            .overage
    };
    assert_eq!(shown(&app), Overage::percent(2));
    send(&mut app, id, TabEvent::OverageEdited("5".into()));
    assert!(
        tab(&app, id).build.pending,
        "the new build is still running"
    );
    assert_eq!(shown(&app), Overage::percent(2), "the box still shows 2");
    send(
        &mut app,
        id,
        TabEvent::Sourcing(SourcingEvent::LineOverageEdited {
            line: LINE_1.into(),
            text: "2".into(),
        }),
    );
    assert!(tab(&app, id).line_overage.is_empty(), "no override");
    let data = &app.document_state.projects[0].data;
    assert_eq!(data.bom_line_overage(LINE_1), None);
    assert_eq!(data.bom_overage(), 500);
}
