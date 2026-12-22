//! #4151: a panel registered `PanelTabStrip::HiddenWhenAlone` hides its
//! dock region's tab strip while it is the region's only panel, and the
//! strip is back as soon as a second panel joins. The default keeps it.

use iced::widget::Space;
use iced::{Element, Widget as _};

use super::panel_body_tests::{dock_with, right_region};
use super::panel_chrome_tests::{REGION, count};
use super::points::{ExtensionPanelKind, PanelTabStrip};
use super::*;
use crate::app::Signex;
use crate::dock::PanelPosition;
use crate::layout_probe::lay_out_texts;
use crate::panels::PanelKind;

const LONE: &str = "ext.lone.notes";
const OTHER: &str = "ext.lone.other";
const LONE_TITLE: MessageId = signex_i18n::ids::PANELS_KIND_HISTORY;
const OTHER_TITLE: MessageId = signex_i18n::ids::PANELS_KIND_TODO;

struct Blank;

impl ExtensionView for Blank {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }
}

/// Two right-hand panels; the first registered with `tab_strip` when set.
struct Lone {
    tab_strip: Option<PanelTabStrip>,
}

impl Extension for Lone {
    fn name(&self) -> &str {
        "lone"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let lone = points
            .panels
            .add(LONE, LONE_TITLE, PanelPosition::Right, Blank)
            .expect("the lone panel");
        if let Some(tab_strip) = self.tab_strip {
            points
                .panels
                .set(lone.with_tab_strip(tab_strip))
                .expect("set");
        }
        points
            .panels
            .add(OTHER, OTHER_TITLE, PanelPosition::Right, Blank)
            .expect("the second panel");
    }
}

/// The host, the lone panel and the second one.
fn host(
    tab_strip: Option<PanelTabStrip>,
) -> (ExtensionHost, ExtensionPanelKind, ExtensionPanelKind) {
    let host = ExtensionHost::install(vec![Box::new(Lone { tab_strip })]).expect("installs");
    let lone = host.panel(LONE).expect("the lone panel");
    let other = host.panel(OTHER).expect("the second panel");
    (host, lone, other)
}

fn name(app: &Signex, id: MessageId) -> String {
    signex_i18n::t!(app.document_view.panel_ctx.i18n, id).to_string()
}

#[test]
fn the_default_keeps_the_strip_under_a_lone_panel() {
    let (app, _boot) = Signex::new();
    let (host, lone, _) = host(None);
    assert_eq!(lone.tab_strip(), PanelTabStrip::Always);
    assert_eq!(PanelTabStrip::default(), PanelTabStrip::Always);
    let texts = lay_out_texts(right_region(&dock_with(lone), &app, &host), REGION);
    let lone_name = name(&app, LONE_TITLE);
    assert_eq!(
        count(&texts, &lone_name),
        2,
        "title bar and tab: {texts:#?}"
    );
}

#[test]
fn a_lone_opted_in_panel_hides_the_strip_until_a_second_panel_joins() {
    let (app, _boot) = Signex::new();
    let (lone_name, other_name) = (name(&app, LONE_TITLE), name(&app, OTHER_TITLE));
    let (host, lone, other) = host(Some(PanelTabStrip::HiddenWhenAlone));
    assert_eq!(lone.tab_strip(), PanelTabStrip::HiddenWhenAlone);
    let mut dock = dock_with(lone);
    let texts = lay_out_texts(right_region(&dock, &app, &host), REGION);
    assert_eq!(
        count(&texts, &lone_name),
        1,
        "the title bar only: {texts:#?}"
    );

    dock.add_panel(PanelPosition::Right, PanelKind::Extension(other));
    let texts = lay_out_texts(right_region(&dock, &app, &host), REGION);
    let (lone_drawn, other_drawn) = (count(&texts, &lone_name), count(&texts, &other_name));
    assert!(lone_drawn >= 1 && other_drawn >= 1, "both tabs: {texts:#?}");
    assert_eq!(
        lone_drawn + other_drawn,
        3,
        "two tabs and the front panel's title bar: {texts:#?}"
    );

    // Alone again: the strip goes again.
    assert!(
        dock.close_panel(PanelKind::Extension(other)),
        "fixture: closed"
    );
    let texts = lay_out_texts(right_region(&dock, &app, &host), REGION);
    assert_eq!(count(&texts, &other_name), 0, "{texts:#?}");
    assert_eq!(
        count(&texts, &lone_name),
        1,
        "the title bar only, again: {texts:#?}"
    );
}

/// The dock reads the option from the registered kind, so a copy taken
/// before `set` hides the strip too.
#[test]
fn a_kind_copy_from_before_set_reads_the_registered_option() {
    let (app, _boot) = Signex::new();
    let (_, plain, _) = host(None);
    let (opted, _, _) = host(Some(PanelTabStrip::HiddenWhenAlone));
    let texts = lay_out_texts(right_region(&dock_with(plain), &app, &opted), REGION);
    assert_eq!(count(&texts, &name(&app, LONE_TITLE)), 1, "{texts:#?}");
}
