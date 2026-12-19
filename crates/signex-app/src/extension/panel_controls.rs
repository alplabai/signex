//! The controls the host hands a panel that draws its own header
//! (`PanelChrome::OwnHeader`): one element with the buttons of the place the
//! panel is in, and a wrapper that makes the header row the drag handle.
//! They send `ExtensionMsg`s the host answers itself (see `route`), so an
//! extension never sees them.

use std::sync::Mutex;

use iced::widget::{Row, Space, mouse_area};
use iced::{Alignment, Element, Widget as _};
use signex_i18n::{I18n, menu_ids, t};
use signex_types::theme::{ThemeId, ThemeTokens};

use super::{ExtensionId, ExtensionMsg};
use crate::app::{Message, WindowMsg};
use crate::dock::{DockMessage, PanelPosition};
use crate::icons;

/// Where the panel is drawn, which sets its controls and its drag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ControlPlace {
    /// In a dock region at `index` of its tabs: collapse and close.
    Docked {
        position: PanelPosition,
        index: usize,
    },
    /// A floating card: close (dock it back), and drag.
    Floating { index: usize },
    /// A panel window with no OS frame: Dock back, close, and drag.
    Detached { window: iced::window::Id },
}

/// What the host gives a panel view to draw its header with.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeaderControls {
    pub place: ControlPlace,
    pub theme: ThemeId,
}

/// What a control or the drag does, by the place's own data.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    Collapse(PanelPosition),
    Close(PanelPosition, usize),
    DockFloating(usize),
    DockBack(iced::window::Id),
    CloseWindow(iced::window::Id),
    FloatingDragStarted(usize),
    FloatingDragEnded(usize),
    WindowDragStarted(iced::window::Id),
}

/// The payload of a message made here.
#[derive(Debug)]
pub(crate) struct HostControl {
    action: Action,
}

impl HostControl {
    /// The application message the control stands for.
    pub(crate) fn message(&self) -> Message {
        match self.action {
            Action::Collapse(p) => Message::Dock(DockMessage::ToggleCollapse(p)),
            Action::Close(p, i) => Message::Dock(DockMessage::ClosePanel(p, i)),
            Action::DockFloating(i) => Message::Dock(DockMessage::DockFloating(i)),
            Action::DockBack(w) => Message::Window(WindowMsg::DetachedPanelDockBackPressed(w)),
            Action::CloseWindow(w) => Message::Window(WindowMsg::DialogCloseClicked(w)),
            Action::FloatingDragStarted(i) => Message::Dock(DockMessage::StartDragFloating(i)),
            Action::FloatingDragEnded(i) => Message::Dock(DockMessage::FloatingDragEnd(i)),
            Action::WindowDragStarted(w) => Message::Window(WindowMsg::DialogTitleBarPressed(w)),
        }
    }
}

impl ControlPlace {
    /// The press and release that start and end a drag from the header;
    /// `None` where the panel cannot be moved by it (docked).
    fn drag(self) -> Option<(Action, Option<Action>)> {
        match self {
            Self::Docked { .. } => None,
            Self::Floating { index } => Some((
                Action::FloatingDragStarted(index),
                Some(Action::FloatingDragEnded(index)),
            )),
            Self::Detached { window } => Some((Action::WindowDragStarted(window), None)),
        }
    }
}

/// What a panel view drew of what the host handed it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct HeaderUse {
    controls: bool,
    drag: bool,
}

impl HeaderUse {
    /// Whether the view drew everything `place` needs: the controls, and
    /// the drag where the place has one. If not, the host draws its own
    /// slim row.
    pub(crate) fn covers(self, place: ControlPlace) -> bool {
        self.controls && (self.drag || place.drag().is_none())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Piece {
    Controls,
    Drag,
}

/// The messages the host made for one view call, kept to see afterwards
/// which of them the view put in its tree: a message in a widget is a copy,
/// so one still held beyond the host's own was drawn.
#[derive(Default)]
pub(crate) struct HeaderProbe {
    made: Mutex<Vec<(Piece, ExtensionMsg)>>,
}

impl HeaderProbe {
    fn made(&self, piece: Piece, owner: &ExtensionId, action: Action) -> ExtensionMsg {
        let message = ExtensionMsg::new(owner.clone(), HostControl { action });
        if let Ok(mut made) = self.made.lock() {
            made.push((piece, message.clone()));
        }
        message
    }

    /// Forget what earlier views made, before a view is called.
    pub(crate) fn begin(&self) {
        if let Ok(mut made) = self.made.lock() {
            made.clear();
        }
    }

    /// What the view that was just called drew. Call it while its element
    /// is alive.
    pub(crate) fn finish(&self) -> HeaderUse {
        let Ok(mut made) = self.made.lock() else {
            return HeaderUse::default();
        };
        let drawn = |piece| {
            made.iter()
                .any(|(p, message)| *p == piece && message.copies() > 1)
        };
        let used = HeaderUse {
            controls: drawn(Piece::Controls),
            drag: drawn(Piece::Drag),
        };
        made.clear();
        used
    }
}

/// The controls of `spec`'s place as one row of icon buttons.
pub(crate) fn controls<'a>(
    spec: HeaderControls,
    (tokens, i18n): (&ThemeTokens, &I18n),
    owner: &ExtensionId,
    probe: &HeaderProbe,
) -> Element<'a, ExtensionMsg> {
    let tid = spec.theme;
    let button = |glyph, action| {
        let message = probe.made(Piece::Controls, owner, action);
        crate::kit::icon_button(tokens, glyph, Some(message))
    };
    let mut row = Row::<Element<'a, ExtensionMsg>>::new().align_y(Alignment::Center);
    match spec.place {
        ControlPlace::Docked { position, index } => {
            row = row
                .push(button(
                    crate::dock::collapse_icon(position, tid),
                    Action::Collapse(position),
                ))
                .push(button(icons::icon_close(tid), Action::Close(position, index)));
        }
        ControlPlace::Floating { index } => {
            row = row.push(button(icons::icon_close(tid), Action::DockFloating(index)));
        }
        ControlPlace::Detached { window } => {
            let back = button(icons::icon_chrome_dock_back(tid), Action::DockBack(window));
            row = row
                .push(crate::kit::tooltip(
                    back,
                    t!(i18n, menu_ids::CTX_DOCK_BACK),
                    tokens,
                    iced::widget::tooltip::Position::Bottom,
                ))
                .push(button(
                    icons::icon_chrome_window_close(tid),
                    Action::CloseWindow(window),
                ));
        }
    }
    row.boxed()
}

/// `header` as the drag handle of the place: a press on it that no button
/// of its own takes starts the drag. Unchanged where the place has no drag.
pub(crate) fn drag<'a>(
    place: ControlPlace,
    header: Element<'a, ExtensionMsg>,
    owner: &ExtensionId,
    probe: &HeaderProbe,
) -> Element<'a, ExtensionMsg> {
    let Some((press, release)) = place.drag() else {
        return header;
    };
    let mut area = mouse_area(header).on_press(probe.made(Piece::Drag, owner, press));
    if let Some(release) = release {
        area = area.on_release(probe.made(Piece::Drag, owner, release));
    }
    area.boxed()
}

/// What `controls` draws where the host draws the header itself, or the
/// view is not a panel's: nothing.
pub(crate) fn none<'a>() -> Element<'a, ExtensionMsg> {
    Space::new().boxed()
}
