//! #4039: an extension panel registered with `with_body(PanelBodyMode::Fill)`
//! gets the panel's height, clipped, so it can pin its bottom row; the
//! default stays the host's scroller. `Panels::set` registers the mode and
//! changes nothing but a kind's options.

use iced::widget::{Column, scrollable};
use iced::{Element, Length, Size, Widget as _};

use super::points::{ExtensionPanelKind, PanelBodyMode, Panels, RegisterError};
use super::*;
use crate::app::Signex;
use crate::dock::{
    DockArea, DockMessage, FloatingPanel, KeptPanelKey, PanelPosition, RegionLayout,
};
use crate::panels::PanelKind;
use crate::panels::components_panel::details::symbol_canvas::SheetGrid;

pub(crate) const FILL_KEY: &str = "ext.pinned.chat";
/// The row the body pins to its bottom.
pub(crate) const BOTTOM: &str = "pinned bottom row";
/// The small panel height of the tests.
pub(crate) const SMALL: Size = Size::new(300.0, 240.0);
const TITLE: signex_i18n::MessageId = super::test_extension::LABEL;

fn row<'a>(label: String) -> Element<'a, ExtensionMsg> {
    signex_widgets::text(signex_i18n::UserText::new(label)).boxed()
}

/// Forty rows in its own scroller over a pinned bottom row: taller than a
/// 240 px panel.
struct Pinned;

impl ExtensionView for Pinned {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let rows = Column::with_children((0..40).map(|n| row(format!("row {n}"))));
        let list: Element<'a, ExtensionMsg> = scrollable(rows).height(Length::Fill).boxed();
        Column::new()
            .push(list)
            .push(row(BOTTOM.to_owned()))
            .height(Length::Fill)
            .boxed()
    }
}

/// An extension named `pinned` that adds [`Pinned`], with `Fill` when
/// `fill` holds.
struct PinnedExt {
    fill: bool,
}

impl Extension for PinnedExt {
    fn name(&self) -> &str {
        "pinned"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let added = points
            .panels
            .add(FILL_KEY, TITLE, PanelPosition::Right, Pinned)
            .expect("added");
        if self.fill {
            points
                .panels
                .set(added.with_body(PanelBodyMode::Fill))
                .expect("set");
        }
    }
}

/// The host with the `Fill` panel, and its kind.
pub(crate) fn fill_host() -> (ExtensionHost, ExtensionPanelKind) {
    host(true)
}

fn host(fill: bool) -> (ExtensionHost, ExtensionPanelKind) {
    let host = ExtensionHost::install(vec![Box::new(PinnedExt { fill })]).expect("installs");
    let kind = host.panel(FILL_KEY).expect("the panel");
    (host, kind)
}

pub(crate) fn grid() -> SheetGrid {
    SheetGrid {
        visible: true,
        pitch_mm: 2.54,
        style: crate::render_config::GridStyle::Dots,
    }
}

fn blank_panels() -> Panels {
    struct Blank;
    impl ExtensionView for Blank {
        fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
            iced::widget::Space::new().boxed()
        }
    }
    let mut panels = Panels::for_tests(ExtensionId::new("pinned").expect("valid name"));
    panels
        .add(FILL_KEY, TITLE, PanelPosition::Right, Blank)
        .expect("added");
    panels
}

#[test]
fn the_default_body_stays_scrolled() {
    let (host, kind) = host(false);
    assert_eq!(kind.body(), PanelBodyMode::Scrolled);
    assert_eq!(PanelBodyMode::default(), PanelBodyMode::Scrolled);
    let (app, _boot) = Signex::new();
    let ctx = &app.document_view.panel_ctx;
    let body =
        crate::dock::panel_body(PanelKind::Extension(kind), ctx, &app.library, &host, grid());
    assert!(matches!(body, crate::kit::PanelBody::Scrolled { .. }));
}

#[test]
fn set_after_add_reaches_kinds_and_find() {
    let mut panels = blank_panels();
    let added = panels.find(FILL_KEY).expect("added");
    assert_eq!(panels.set(added.with_body(PanelBodyMode::Fill)), Ok(()));
    let found = panels.find(FILL_KEY).expect("still there");
    assert_eq!(found.body(), PanelBodyMode::Fill);
    assert_eq!(
        panels
            .kinds()
            .map(ExtensionPanelKind::body)
            .collect::<Vec<_>>(),
        [PanelBodyMode::Fill]
    );
    // The body mode is not the panel's identity.
    assert_eq!(found, added);
    let (host, kind) = fill_host();
    assert_eq!(kind.body(), PanelBodyMode::Fill);
    assert_eq!(host.panels(), [kind]);
}

#[test]
fn set_on_an_unknown_key_is_refused_and_changes_nothing() {
    let mut panels = blank_panels();
    // A kind the owner never added: the same key added by another set.
    let mut other = Panels::for_tests(ExtensionId::new("pinned").expect("valid name"));
    struct Blank;
    impl ExtensionView for Blank {
        fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
            iced::widget::Space::new().boxed()
        }
    }
    let unknown = other
        .add("ext.pinned.other", TITLE, PanelPosition::Right, Blank)
        .expect("added there");
    assert_eq!(
        panels.set(unknown.with_body(PanelBodyMode::Fill)),
        Err(RegisterError::NotRegistered("ext.pinned.other".to_owned()))
    );
    assert_eq!(panels.find("ext.pinned.other"), None);
    assert_eq!(
        panels.find(FILL_KEY).map(ExtensionPanelKind::body),
        Some(PanelBodyMode::Scrolled)
    );
    assert!(panels.has_errors(), "recorded, so install refuses");
}

#[test]
fn set_refuses_a_changed_title_or_home() {
    struct Blank;
    impl ExtensionView for Blank {
        fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
            iced::widget::Space::new().boxed()
        }
    }
    let owner = || ExtensionId::new("pinned").expect("valid name");
    let moved = Panels::for_tests(owner())
        .add(FILL_KEY, TITLE, PanelPosition::Left, Blank)
        .expect("added there");
    let renamed = Panels::for_tests(owner())
        .add(
            FILL_KEY,
            // Not `TITLE` (that is `PANELS_KIND_HISTORY`): a changed title.
            signex_i18n::ids::PANELS_KIND_ERC,
            PanelPosition::Right,
            Blank,
        )
        .expect("added there");
    for changed in [moved, renamed] {
        let mut panels = blank_panels();
        assert_eq!(
            panels.set(changed.with_body(PanelBodyMode::Fill)),
            Err(RegisterError::NotRegistered(FILL_KEY.to_owned()))
        );
        let kept = panels.find(FILL_KEY).expect("still there");
        assert_eq!(
            (kept.home(), kept.title(), kept.body()),
            (PanelPosition::Right, TITLE, PanelBodyMode::Scrolled)
        );
    }
}

/// A layout saved while the panel was `Scrolled` names its key only; with
/// the panel registered as `Fill` it restores the same panel at the same
/// place, and a copy of the kind from before the switch finds it.
#[test]
fn a_layout_saved_before_the_switch_to_fill_restores_the_same_panel() {
    let (_, scrolled) = host(false);
    let saved = crate::fonts::region_to_json(&RegionLayout {
        panels: vec![
            PanelKind::Properties,
            PanelKind::Extension(scrolled),
            PanelKind::History,
        ],
        collapsed: false,
        width: None,
        kept: Vec::new(),
    });
    let stored = crate::fonts::region_from_json(&saved);
    assert_eq!(
        stored.kept,
        [KeptPanelKey {
            index: 1,
            key: FILL_KEY.to_owned()
        }]
    );

    let (host, fill) = fill_host();
    let mut dock = DockArea::new();
    for kind in &stored.panels {
        dock.add_panel(PanelPosition::Right, *kind);
    }
    dock.set_kept_panel_keys(PanelPosition::Right, stored.kept);
    dock.adopt_extension_panels(|key| host.panel(key));

    assert_eq!(
        dock.panel_kinds(PanelPosition::Right),
        [
            PanelKind::Properties,
            PanelKind::Extension(fill),
            PanelKind::History
        ]
    );
    let restored = match dock.panel_kinds(PanelPosition::Right)[1] {
        PanelKind::Extension(kind) => kind,
        other => panic!("expected the extension panel, got {other:?}"),
    };
    assert_eq!(restored.body(), PanelBodyMode::Fill);
    assert!(dock.locate(PanelKind::Extension(scrolled)).is_some());
}

/// Where the bottom row of `panel` lands, laid out in a 240 px panel.
fn bottom_row<M>(panel: Element<'_, M>) -> iced::Rectangle {
    let texts = crate::layout_probe::lay_out_texts(panel, SMALL);
    crate::layout_probe::find(&texts, BOTTOM).bounds
}

/// The bottom row of `panel` laid out in a 240 px panel ends inside it.
pub(crate) fn assert_bottom_row_inside<M>(panel: Element<'_, M>, what: &str) {
    let bottom = bottom_row(panel);
    assert!(
        bottom.y >= 0.0 && bottom.y + bottom.height <= SMALL.height + 0.5,
        "{what}: the bottom row left the panel: {bottom:?}"
    );
}

#[test]
fn a_fill_body_docked_keeps_its_bottom_row_inside_a_small_panel() {
    let (host, kind) = fill_host();
    let (app, _boot) = Signex::new();
    let ctx = &app.document_view.panel_ctx;
    let body =
        crate::dock::panel_body(PanelKind::Extension(kind), ctx, &app.library, &host, grid());
    assert!(matches!(body, crate::kit::PanelBody::Own(_)));
    let title = signex_widgets::Label::from(signex_i18n::t!(ctx.i18n, TITLE));
    let panel = crate::kit::panel(&ctx.tokens, crate::kit::Panel::new(title, body));
    assert_bottom_row_inside(panel, "docked");
}

/// A dock with `kind` alone in its right region.
pub(crate) fn dock_with(kind: ExtensionPanelKind) -> DockArea {
    let mut dock = DockArea::new();
    dock.add_panel(PanelPosition::Right, PanelKind::Extension(kind));
    dock
}

/// The right region as the app draws a dock side: tabs, title and body.
pub(crate) fn right_region<'a>(
    dock: &'a DockArea,
    app: &'a Signex,
    host: &'a ExtensionHost,
) -> Element<'a, DockMessage> {
    dock.view_region(
        PanelPosition::Right,
        &app.document_view.panel_ctx,
        &app.library,
        host,
        grid(),
    )
}

#[test]
fn a_fill_body_in_the_dock_region_keeps_its_bottom_row_inside() {
    let (host, kind) = fill_host();
    let (app, _boot) = Signex::new();
    let dock = dock_with(kind);
    assert_bottom_row_inside(right_region(&dock, &app, &host), "in the dock region");
}

/// The floating card, 240 px tall with its title bar.
#[test]
fn a_fill_body_floating_keeps_its_bottom_row_inside_its_card() {
    let (host, kind) = fill_host();
    let (app, _boot) = Signex::new();
    let mut dock = DockArea::new();
    dock.floating.push(FloatingPanel {
        kind: PanelKind::Extension(kind),
        x: 0.0,
        y: 0.0,
        width: SMALL.width,
        height: SMALL.height - crate::kit::metrics::PANEL_TITLE_HEIGHT,
        dragging: false,
    });
    let card = dock
        .view_floating_panel(0, &app.document_view.panel_ctx, &app.library, &host, grid())
        .expect("the floating card");
    assert_bottom_row_inside(card, "floating");
}

/// The control: the same view registered `Scrolled` runs past the 240 px
/// region under the host's scroller, so the probe tells the modes apart.
#[test]
fn a_scrolled_body_in_the_dock_region_scrolls_its_bottom_row_away() {
    let (host, kind) = host(false);
    let (app, _boot) = Signex::new();
    let dock = dock_with(kind);
    let bottom = bottom_row(right_region(&dock, &app, &host));
    assert!(
        bottom.y + bottom.height > SMALL.height + 0.5,
        "the scrolled bottom row stayed inside the panel: {bottom:?}"
    );
}

/// A copy of the kind taken before `set` still draws the registered body.
#[test]
fn a_kind_copy_from_before_set_draws_the_registered_body() {
    let (host, _) = fill_host();
    let (_, scrolled) = self::host(false);
    let (app, _boot) = Signex::new();
    let ctx = &app.document_view.panel_ctx;
    let body = crate::dock::panel_body(
        PanelKind::Extension(scrolled),
        ctx,
        &app.library,
        &host,
        grid(),
    );
    assert!(matches!(body, crate::kit::PanelBody::Own(_)));
}
