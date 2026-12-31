//! #4183: the schematic bar fitted to its canvas. The slot table's split
//! ([`Fit`]) agrees with the split of the drawn items, keeps the leading
//! slots that fit, and puts the more button after them.

use signex_types::theme::ThemeId;
use signex_widgets::active_bar::Metrics;

use super::*;
use crate::app::Tool;

/// A canvas `width` wide, 100 px from the left edge of a 1400 px window.
fn canvas(width: f32) -> BarSpan {
    BarSpan {
        x: 100.0,
        width,
        window_width: 1400.0,
    }
}

#[test]
fn a_canvas_wide_enough_keeps_every_slot_and_no_more_button() {
    let m = Metrics::GRAPHITE;
    for tool in [Tool::Select, Tool::Wire] {
        let whole = bar_width_for(tool, &m);
        for width in [whole, 1000.0] {
            let fit = Fit::of(tool, canvas(width), &m);
            assert_eq!(fit.kept(), None, "{tool:?} at {width}");
            assert_eq!(fit.more_menu(), None);
            assert_eq!(fit.width(&m), whole);
        }
    }
}

#[test]
fn a_narrow_canvas_holds_the_fitted_bar() {
    let m = Metrics::GRAPHITE;
    for tool in [Tool::Select, Tool::Wire] {
        let whole = bar_width_for(tool, &m);
        for width in [whole - 1.0, 300.0, 200.0, 100.0] {
            let span = canvas(width);
            let fit = Fit::of(tool, span, &m);
            assert!(fit.kept().is_some(), "{tool:?} at {width}");
            assert!(fit.width(&m) <= width, "{tool:?} at {width}");
            let left = bar_left_in(tool, span, &m);
            assert!(left >= span.x, "{tool:?} at {width}: {left}");
            assert!(left + fit.width(&m) <= span.x + span.width);
        }
    }
}

#[test]
fn the_bar_never_narrows_below_the_more_button_alone() {
    let m = Metrics::GRAPHITE;
    let fit = Fit::of(Tool::Select, canvas(10.0), &m);
    assert_eq!(fit.kept(), Some(0));
    assert_eq!(fit.width(&m), m.btn + 2.0 * m.padding);
    assert_eq!(fit.menu_at(m.padding + m.btn / 2.0, &m), fit.more_menu());
    assert!(fit.hides(ActiveBarMenu::Filter));
}

/// The slot table and the drawn items split the bar at the same slot: each
/// drawn button, the more button too, is where the anchor and the hit-test
/// say it is, and a hidden tool's dropdown hangs from the more button.
#[test]
fn the_slot_table_and_the_drawn_items_fit_the_bar_alike() {
    let m = Metrics::GRAPHITE;
    let tid = ThemeId::GraphiteLight;
    for tool in [Tool::Select, Tool::Wire] {
        for width in [1000.0, 300.0, 120.0, 10.0] {
            let span = canvas(width);
            let fit = Fit::of(tool, span, &m);
            let drawn = drawn_trigger_centres_in(tool, span, tid);
            let bar_left = bar_left_in(tool, span, &m);
            for (menu, centre) in &drawn {
                let left = trigger_x_in(*menu, tool, span, &m);
                assert_eq!(left + m.btn / 2.0, *centre, "{tool:?} {menu:?} at {width}");
                assert_eq!(
                    menu_at_in(tool, span, centre - bar_left, &m),
                    Some(*menu),
                    "{tool:?} {menu:?} at {width}"
                );
            }
            let Some(more) = fit.more_menu() else {
                assert_eq!(drawn.len(), 13, "{tool:?} at {width}");
                continue;
            };
            assert_eq!(drawn.last().map(|(menu, _)| *menu), Some(more));
            let more_left = trigger_x_in(more, tool, span, &m);
            assert_eq!(
                trigger_x_in(ActiveBarMenu::NetColor, tool, span, &m),
                more_left,
                "the hidden Net Color dropdown hangs from the more button"
            );
        }
    }
}

/// The slots hidden at a width are hidden at every narrower width too, so
/// tools only ever leave the bar from its end.
#[test]
fn tools_leave_the_bar_from_its_end() {
    let m = Metrics::GRAPHITE;
    let mut last_kept = usize::MAX;
    for width in (40..520).rev().step_by(7) {
        let kept = Fit::of(Tool::Wire, canvas(width as f32), &m)
            .kept()
            .unwrap_or(usize::MAX);
        assert!(kept <= last_kept, "{width}: {kept} after {last_kept}");
        last_kept = kept;
    }
}
