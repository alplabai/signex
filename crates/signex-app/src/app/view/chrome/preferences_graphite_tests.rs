//! The Preferences window header (mockup row 143): the title with its
//! "Group / Page" subtitle, in the detached window as in the dialog.

use crate::app::{Message, PreferencesMsg, Signex};
use crate::layout_probe::{LaidOutText, lay_out_texts};
use crate::preferences::{PrefMsg, PrefNav};

const WINDOW: iced::Size = iced::Size::new(900.0, 620.0);

fn texts_on(nav: PrefNav) -> Vec<LaidOutText> {
    let (mut app, _task) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(PrefMsg::Nav(
        nav,
    ))));
    lay_out_texts(app.view_preferences_body(), WINDOW)
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

/// The detached window's body opens with the title and the subtitle naming
/// the group and the open page, above the nav and the page.
#[test]
fn the_detached_window_shows_the_group_and_page_subtitle() {
    for (nav, subtitle) in [
        (PrefNav::Annotation, "Schematic / Annotation"),
        (PrefNav::PcbDisplay, "PCB / Display"),
    ] {
        let texts = texts_on(nav);
        let title = crate::layout_probe::find(&texts, "Preferences").bounds;
        let sub = crate::layout_probe::find(&texts, subtitle).bounds;
        assert!(sub.x > title.x, "{sub:?} is not after {title:?}");
        assert!(
            (sub.center_y() - title.center_y()).abs() < title.height,
            "{sub:?} is not on the title's line {title:?}"
        );
        // The header is the first thing in the body: above the first nav row.
        let first_nav = crate::layout_probe::find(&texts, "Appearance").bounds;
        assert!(title.y < first_nav.y, "{title:?} {first_nav:?}");
    }
}
