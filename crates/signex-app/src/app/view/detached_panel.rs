//! A dock panel in its own OS window (mockup row 8), drawn by the same
//! `kit::panel` as the docked and the floating panel. The window is
//! borderless where the dialog windows are: the panel's title bar (name, the
//! main window's active document, the panel's own actions, Dock back and the
//! close) moves it, and its edges resize it. The body is the panel itself,
//! following the main window's active document. Dock back and the close both
//! close the window, which re-docks the panel in its home region
//! (`WindowMsg::SecondaryWindowClosed`).

use super::overlay_id::OverlayId;
use super::*;
use crate::app::dispatch::detached_panel_menu::detached_panel_menu_message;
use crate::extension::panel_controls::{ControlPlace, HeaderControls, HeaderUse};
use crate::kit::{Panel, PanelBody};
use crate::panels::PanelKind;
use iced::widget::stack;
use signex_types::theme::{ThemeId, ThemeTokens};

/// What the title bar shows and sends.
pub(super) struct StripFacts {
    pub(super) window: iced::window::Id,
    pub(super) panel_name: signex_i18n::Localized,
    pub(super) document: Option<String>,
    /// The panel's title-bar actions (Refresh, Create Union, Recompile, ...).
    pub(super) actions: Vec<Element<'static, Message>>,
    pub(super) dock_back_tip: signex_i18n::Localized,
    pub(super) theme: ThemeId,
    /// The panel draws its own header (an extension panel registered with
    /// `PanelChrome::OwnHeader`): no name and no document in the bar.
    pub(super) own_header: bool,
    /// Its view drew the controls and the drag handle the host handed it,
    /// so the host draws no bar at all; if not, a slim row stands in.
    pub(super) header_in_body: bool,
}

/// The window's content as one `kit::panel`. Borderless, it has the title bar
/// with the controls; in a window the OS decorates there is no title bar to
/// hold the actions, so they get a slim right-aligned row over the body.
pub(super) fn window_panel<'a>(
    facts: StripFacts,
    borderless: bool,
    body: PanelBody<'a, Message>,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    if !borderless {
        return crate::kit::panel(tokens, Panel::untitled(facts.actions, body));
    }
    let window = facts.window;
    let dock_back = crate::kit::tooltip(
        crate::kit::icon_button(
            tokens,
            crate::icons::icon_chrome_dock_back(facts.theme),
            Some(Message::Window(WindowMsg::DetachedPanelDockBackPressed(
                window,
            ))),
        ),
        facts.dock_back_tip,
        tokens,
        iced::widget::tooltip::Position::Bottom,
    );
    let close = crate::kit::window_close(
        tokens,
        crate::icons::icon_chrome_window_close(facts.theme),
        Message::Window(WindowMsg::DialogCloseClicked(window)),
    );
    let drag = Message::Window(WindowMsg::DialogTitleBarPressed(window));
    if facts.own_header && facts.header_in_body {
        return crate::kit::panel(tokens, Panel::untitled(Vec::new(), body));
    }
    if facts.own_header {
        // The panel left its controls out: the host keeps one slim row,
        // which moves the window and holds Dock back and the close.
        let close = crate::kit::icon_button(
            tokens,
            crate::icons::icon_chrome_window_close(facts.theme),
            Some(Message::Window(WindowMsg::DialogCloseClicked(window))),
        );
        let mut actions = facts.actions;
        actions.extend([dock_back, close]);
        let panel = Panel::untitled(actions, body).on_title_drag(drag, None);
        return crate::kit::panel(tokens, panel);
    }
    let document = facts.document.unwrap_or_default();
    // The buttons take their own presses; the rest of the bar moves the
    // window.
    let panel = Panel::new(facts.panel_name.into(), body)
        .subtitle(signex_i18n::UserText::new(document).into())
        .actions(facts.actions)
        .end_controls(vec![dock_back, close])
        .on_title_drag(drag, None);
    crate::kit::panel(tokens, panel)
}

impl Signex {
    /// The document a detached panel's strip names: the undocked `owner` it
    /// follows, else main's active tab.
    fn detached_strip_document(&self, owner: Option<iced::window::Id>) -> Option<String> {
        detached_strip_document(self, owner)
    }

    /// The whole detached panel window `window` showing `kind`: the panel's
    /// title bar over its body, inside the resize edges.
    pub(super) fn view_detached_panel_window(
        &self,
        window: iced::window::Id,
        kind: PanelKind,
    ) -> Element<'_, Message> {
        view_detached_panel_window(self, window, kind)
    }

    /// `body` with the menus opened in the detached panel window `window`
    /// over it: the Projects menu, the Components row menu, the layout row
    /// menu and the placed part's ⋯ menu. Each builder paints only in the
    /// window that opened it.
    pub(super) fn with_detached_panel_menus<'a>(
        &'a self,
        window: iced::window::Id,
        body: Element<'a, Message>,
    ) -> Element<'a, Message> {
        with_detached_panel_menus(self, window, body)
    }
}

fn detached_strip_document(app: &Signex, owner: Option<iced::window::Id>) -> Option<String> {
    use crate::app::state::WindowKind;
    let owner_title = owner.and_then(|w| match app.ui_state.windows.get(&w) {
        Some(WindowKind::UndockedTab { title, .. }) => Some(title.clone()),
        _ => None,
    });
    let document = &app.document_state;
    owner_title.or_else(|| {
        let tab = document.tabs.get(document.active_tab);
        tab.map(|tab| tab.title.clone())
    })
}

fn view_detached_panel_window(
    app: &Signex,
    window: iced::window::Id,
    kind: PanelKind,
) -> Element<'_, Message> {
    // Properties follows the undocked sheet that owns a paused tool.
    let owner = app.detached_properties_owner(kind);
    let ctx = owner.map_or(&app.document_view.panel_ctx, |w| app.panel_ctx_for(w));
    let i18n = &app.ui_state.i18n;
    let borderless = app.dialog_window_is_borderless(window);
    // A panel that draws its own header is handed the controls of a window
    // with no OS frame; in a decorated window the OS has them.
    let own_header = crate::dock::has_own_header(&app.extensions, kind);
    let place = ControlPlace::Detached { window };
    let header = (own_header && borderless).then_some(HeaderControls {
        place,
        theme: app.ui_state.effective_theme_id(),
    });
    let (body, used) = match kind {
        // The window is narrow: the Nets mode is the compact list.
        PanelKind::PcbNets => (
            crate::panels::pcb_nets::compact_body(ctx).map(crate::dock::DockMessage::Panel),
            HeaderUse::default(),
        ),
        // The same surfaces as the docked and floating panel.
        other => crate::dock::panel_body_with(
            other,
            ctx,
            &app.library,
            &app.extensions,
            app.sheet_grid(),
            header,
        ),
    };
    let body = body.map(move |msg| {
        // A menu opened here belongs to this window (#3693).
        if let Some(opens_menu) = detached_panel_menu_message(window, &msg) {
            return opens_menu;
        }
        match owner {
            Some(owner) => app.scope_dock_message(owner, Message::Dock(msg)),
            None => Message::Dock(msg),
        }
    });
    // Sent like the body's messages: a detached panel acts on the main
    // window's document. It paints its row menus, but no ⋯ menu.
    let actions: Vec<Element<'static, Message>> = crate::dock::title_actions(kind, ctx, false)
        .into_iter()
        .map(|action| {
            action
                .map(move |msg| {
                    detached_panel_menu_message(window, &msg).unwrap_or_else(|| Message::Dock(msg))
                })
                .boxed()
        })
        .collect();
    let facts = StripFacts {
        window,
        panel_name: signex_i18n::t!(i18n, kind.message()),
        document: app.detached_strip_document(owner),
        actions,
        dock_back_tip: signex_i18n::t!(i18n, signex_i18n::menu_ids::CTX_DOCK_BACK),
        theme: app.ui_state.effective_theme_id(),
        own_header,
        header_in_body: used.covers(place),
    };
    let panel = window_panel(facts, borderless, body, &ctx.tokens);
    // A window the OS decorates (native macOS controls) keeps its own
    // title bar, as the dialog windows do.
    if !borderless {
        return panel;
    }
    stack![
        panel,
        Signex::resize_edges_overlay_with(move |direction| {
            Message::Window(WindowMsg::DialogEdgePressed(window, direction))
        }),
    ]
    .boxed()
}

fn with_detached_panel_menus<'a>(
    app: &'a Signex,
    window: iced::window::Id,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    const MENUS: [OverlayId; 4] = [
        OverlayId::ProjectTreeContextMenu,
        OverlayId::ComponentsRowContextMenu,
        OverlayId::LayoutRowMenu,
        OverlayId::PartMenu,
    ];
    let mut layers = Vec::new();
    for id in MENUS {
        app.extend_overlay(&mut layers, id, window);
    }
    if layers.is_empty() {
        return body;
    }
    let mut stack = iced::widget::Stack::new()
        .width(iced::Length::Fill)
        .height(iced::Length::Fill)
        .push(body);
    for layer in layers {
        stack = stack.push(layer);
    }
    stack.boxed()
}

#[cfg(test)]
#[path = "detached_panel_menu_tests.rs"]
mod menu_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extension::panel_controls::{ControlPlace, HeaderControls};
    use crate::kit::metrics::{PANEL_CLOSE_WIDTH, PANEL_TITLE_HEIGHT};

    fn facts(document: Option<&str>) -> StripFacts {
        let en = signex_i18n::I18n::en_us();
        StripFacts {
            window: iced::window::Id::unique(),
            panel_name: signex_i18n::t!(en, PanelKind::Projects.message()),
            document: document.map(str::to_owned),
            actions: Vec::new(),
            dock_back_tip: signex_i18n::t!(en, signex_i18n::menu_ids::CTX_DOCK_BACK),
            theme: ThemeId::GraphiteLight,
            own_header: false,
            header_in_body: false,
        }
    }

    fn body() -> PanelBody<'static, Message> {
        PanelBody::Scrolled {
            content: signex_widgets::text(signex_i18n::UserText::new("body")).boxed(),
            scroll_id: None,
        }
    }

    /// #2764: a detached panel keeps its header actions, in the borderless
    /// title bar and in a window the OS decorates, and a click reaches the
    /// panel.
    #[test]
    fn a_detached_panel_window_keeps_its_header_actions() {
        use crate::app::state::WindowKind;
        use crate::dock::DockMessage;
        use crate::panels::{MessagesPanelMsg, PanelMsg};
        const WINDOW: iced::Size = iced::Size::new(600.0, 400.0);
        let (mut app, _boot) = Signex::new();
        let id = iced::window::Id::unique();
        app.ui_state
            .windows
            .insert(id, WindowKind::DetachedPanel(PanelKind::Messages));
        let clears = |messages: Vec<Message>| {
            messages.iter().any(|m| {
                matches!(
                    m,
                    Message::Dock(DockMessage::Panel(PanelMsg::MessagesView(
                        MessagesPanelMsg::Cleared
                    )))
                )
            })
        };

        // Clear is the last action, just inside the row's right edge.
        let native = iced::Point::new(WINDOW.width - SP.xs - 4.0, SP.xs + 4.0);
        let sent = crate::layout_probe::messages_on_click_at(app.view(id), WINDOW, None, native);
        assert!(clears(sent), "no Clear in the OS-decorated window");

        // #3480 kit migration: the title bar is the kit panel's, so Clear
        // ends at the Dock back button and the close, with no gap between.
        app.ui_state.borderless_dialog_windows.insert(id);
        let right = WINDOW.width - PANEL_CLOSE_WIDTH - crate::kit::metrics::ICON_BUTTON_SIZE;
        let strip = iced::Point::new(right - 4.0, PANEL_TITLE_HEIGHT / 2.0);
        let sent = crate::layout_probe::messages_on_click_at(app.view(id), WINDOW, None, strip);
        assert!(clears(sent), "no Clear in the title bar");
    }

    /// The title bar names the panel and the active document, in Graphite
    /// Light and Dark, and sits in the kit panel's title height.
    #[test]
    fn the_strip_names_the_panel_and_the_document() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = signex_types::theme::theme_tokens(id);
            let texts = crate::layout_probe::lay_out_texts(
                window_panel(facts(Some("e1m-carrier.snxpcb")), true, body(), &t),
                iced::Size::new(300.0, 200.0),
            );
            for want in ["Projects", "e1m-carrier.snxpcb"] {
                let found = texts.iter().find(|x| x.text == want);
                let found = found.unwrap_or_else(|| panic!("{want} missing: {texts:#?}"));
                assert!(
                    found.bounds.y + found.bounds.height <= PANEL_TITLE_HEIGHT,
                    "{want}"
                );
                // The strip is exactly the kit title bar's height: the name
                // is centred in it, so its centre is half of it.
                assert!(
                    (found.bounds.center_y() - PANEL_TITLE_HEIGHT / 2.0).abs() < 0.5,
                    "{want}: centred in the {PANEL_TITLE_HEIGHT} px strip"
                );
            }
            let body_text = crate::layout_probe::find(&texts, "body");
            assert!(body_text.bounds.y >= PANEL_TITLE_HEIGHT, "{id:?}");
        }
        let _ = window_panel(
            facts(None),
            true,
            body(),
            &signex_types::theme::theme_tokens(ThemeId::GraphiteDark),
        );
    }

    /// The window with `draws`' panel (an extension panel that draws its
    /// own header and does what `draws` says with the controls it is handed)
    /// and what a click at `at` sends.
    fn own_header_click(
        draws: crate::extension::panel_chrome_tests::Draws,
        at: iced::Point,
    ) -> (iced::window::Id, Vec<Message>) {
        use crate::extension::panel_chrome_tests::{REGION, own};
        let (app, _boot) = Signex::new();
        let ctx = &app.document_view.panel_ctx;
        let (host, kind) = own(draws);
        let window = iced::window::Id::unique();
        let place = ControlPlace::Detached { window };
        let spec = HeaderControls {
            place,
            theme: ctx.theme_id,
        };
        let (body, used) = crate::dock::panel_body_with(
            PanelKind::Extension(kind),
            ctx,
            &app.library,
            &host,
            app.sheet_grid(),
            Some(spec),
        );
        let mut strip = facts(None);
        strip.window = window;
        strip.own_header = true;
        strip.header_in_body = used.covers(place);
        let panel = window_panel(strip, true, body.map(Message::Dock), &ctx.tokens);
        (
            window,
            crate::layout_probe::messages_on_click_at(panel, REGION, None, at),
        )
    }

    /// What the host answers to the controls among `sent`.
    fn answers(sent: &[Message]) -> Vec<Message> {
        sent.iter()
            .filter_map(|m| match m {
                Message::Dock(crate::dock::DockMessage::Extension(message)) => message
                    .payload::<crate::extension::panel_controls::HostControl>()
                    .map(crate::extension::panel_controls::HostControl::message),
                _ => None,
            })
            .collect()
    }

    /// In a window with no OS frame the panel's own header has Dock back
    /// and the close at its end, and moves the window from its empty area.
    #[test]
    fn a_detached_own_header_has_dock_back_and_close_and_drags_from_its_empty_area() {
        use crate::extension::panel_chrome_tests::{
            Draws, empty_header, last_button, second_last_button,
        };
        let (window, sent) = own_header_click(Draws::Everything, last_button());
        assert!(
            matches!(
                answers(&sent).as_slice(),
                [Message::Window(WindowMsg::DialogCloseClicked(w))] if *w == window
            ),
            "{sent:?}"
        );
        let (window, sent) = own_header_click(Draws::Everything, second_last_button());
        assert!(
            matches!(
                answers(&sent).as_slice(),
                [Message::Window(WindowMsg::DetachedPanelDockBackPressed(w))] if *w == window
            ),
            "{sent:?}"
        );
        let (window, sent) = own_header_click(Draws::Everything, empty_header());
        assert!(
            answers(&sent).iter().any(|m| matches!(
                m,
                Message::Window(WindowMsg::DialogTitleBarPressed(w)) if *w == window
            )),
            "{sent:?}"
        );
        // The host draws no row of its own over a header with everything.
        assert!(!sent.iter().any(|m| matches!(m, Message::Window(_))));
    }

    /// A panel window whose panel leaves the wiring out gets the slim row,
    /// which holds the close and moves the window.
    #[test]
    fn a_detached_panel_that_leaves_the_header_wiring_out_gets_the_slim_row() {
        use crate::extension::panel_chrome_tests::{Draws, slim_last_button, slim_row};
        for draws in [Draws::Nothing, Draws::ControlsOnly, Draws::DroppedControls] {
            let (window, sent) = own_header_click(draws, slim_row());
            assert!(
                sent.iter().any(|m| matches!(
                    m,
                    Message::Window(WindowMsg::DialogTitleBarPressed(w)) if *w == window
                )),
                "{draws:?}: no drag from the slim row"
            );
            let (window, sent) = own_header_click(draws, slim_last_button());
            assert!(
                sent.iter().any(|m| matches!(
                    m,
                    Message::Window(WindowMsg::DialogCloseClicked(w)) if *w == window
                )),
                "{draws:?}: no close in the slim row"
            );
        }
    }

    /// The window the app draws has no title bar for a panel with its own
    /// header, so the panel's name is not in it; the title bar of a Host
    /// panel names it.
    #[test]
    fn the_detached_window_names_a_host_header_panel_only() {
        use crate::extension::panel_chrome_tests::{Draws, count, host_with, name};
        let names = |chrome| {
            let (host, kind) = host_with(chrome, Draws::Everything);
            let mut app = Signex::new().0.with_extensions(host);
            app.ui_state.first_run_tour_open = false;
            let id = iced::window::Id::unique();
            app.ui_state.windows.insert(
                id,
                crate::app::state::WindowKind::DetachedPanel(PanelKind::Extension(kind)),
            );
            app.ui_state.borderless_dialog_windows.insert(id);
            let title = name(&app);
            let texts =
                crate::layout_probe::lay_out_texts(app.view(id), iced::Size::new(600.0, 400.0));
            count(&texts, &title)
        };
        assert_eq!(names(None), 1);
        assert_eq!(
            names(Some(crate::extension::points::PanelChrome::OwnHeader)),
            0
        );
    }

    /// With no controls drawn by the panel, the host's slim row keeps the
    /// panel name and the document out of the bar and moves the window.
    #[test]
    fn an_own_header_panel_window_without_its_controls_has_no_name_but_drags_and_closes() {
        const WINDOW: iced::Size = iced::Size::new(300.0, 200.0);
        let t = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let window = iced::window::Id::unique();
        let built = |own_header: bool| {
            let mut strip = facts(Some("e1m-carrier.snxpcb"));
            strip.window = window;
            strip.own_header = own_header;
            window_panel(strip, true, body(), &t)
        };
        let host_texts = crate::layout_probe::lay_out_texts(built(false), WINDOW);
        for want in ["Projects", "e1m-carrier.snxpcb", "body"] {
            crate::layout_probe::find(&host_texts, want);
        }
        let own_texts = crate::layout_probe::lay_out_texts(built(true), WINDOW);
        assert!(own_texts.iter().all(|x| x.text != "Projects"));
        assert!(own_texts.iter().all(|x| x.text != "e1m-carrier.snxpcb"));
        crate::layout_probe::find(&own_texts, "body");

        let click = |at: iced::Point| {
            crate::layout_probe::messages_on_click_at(built(true), WINDOW, None, at)
        };
        let drag = click(iced::Point::new(8.0, 8.0));
        assert!(drag.iter().any(|m| matches!(
            m,
            Message::Window(WindowMsg::DialogTitleBarPressed(w)) if *w == window
        )));
        let close = click(iced::Point::new(WINDOW.width - SP.xs - 4.0, SP.xs + 4.0));
        assert!(close.iter().any(|m| matches!(
            m,
            Message::Window(WindowMsg::DialogCloseClicked(w)) if *w == window
        )));
    }

    /// Dock back closes the panel's window; once the OS reports it gone the
    /// panel is docked again, in its home region, as after the close.
    #[test]
    fn dock_back_closes_the_window_and_the_panel_docks_again() {
        use crate::app::state::WindowKind;
        let (mut app, _boot) = Signex::new();
        let kind = PanelKind::Projects;
        app.document_view.dock.close_panel(kind);
        assert!(app.document_view.dock.locate(kind).is_none());
        let id = iced::window::Id::unique();
        app.ui_state
            .windows
            .insert(id, WindowKind::DetachedPanel(kind));

        let close = app.update(Message::Window(WindowMsg::DetachedPanelDockBackPressed(id)));
        assert_ne!(close.units(), 0, "Dock back closes the window");
        let _ = app.update(Message::Window(WindowMsg::SecondaryWindowClosed(id)));
        assert!(!app.ui_state.windows.contains_key(&id));
        assert!(app.document_view.dock.locate(kind).is_some(), "re-docked");

        // Dock back for a window that is not a detached panel does nothing.
        let other = iced::window::Id::unique();
        let none = app.update(Message::Window(WindowMsg::DetachedPanelDockBackPressed(
            other,
        )));
        assert_eq!(none.units(), 0);
    }

    #[test]
    fn the_dock_back_tooltip_is_from_the_catalog() {
        let en = signex_i18n::I18n::en_us();
        assert_eq!(
            signex_i18n::t!(en, signex_i18n::menu_ids::CTX_DOCK_BACK).into_string(),
            "Dock back"
        );
    }

    /// #4039: an extension panel registered as `Fill`, in a window of its
    /// own 240 px tall, keeps the body's bottom row inside the window.
    #[test]
    fn a_fill_body_detached_keeps_its_bottom_row_inside_a_small_window() {
        use crate::app::state::WindowKind;
        use crate::extension::panel_body_tests::{assert_bottom_row_inside, fill_host};
        let (host, kind) = fill_host();
        let (app, _boot) = Signex::new();
        let mut app = app.with_extensions(host);
        let id = iced::window::Id::unique();
        let kind = PanelKind::Extension(kind);
        app.ui_state
            .windows
            .insert(id, WindowKind::DetachedPanel(kind));
        app.ui_state.borderless_dialog_windows.insert(id);
        assert_bottom_row_inside(app.view_detached_panel_window(id, kind), "detached");
    }
}
