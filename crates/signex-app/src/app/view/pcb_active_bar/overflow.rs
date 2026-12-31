//! The PCB Active Bar fitted to the canvas between the docks (#4183): the
//! buttons at its end that do not fit move, in their order, into the menu
//! behind a "more" button, and a hidden button's dropdown opens under it.

use signex_i18n::I18n;
use signex_types::theme::ThemeId;
use signex_widgets::active_bar::{ActiveBarIcon, ActiveBarItem, Metrics, overflow};
use signex_widgets::active_bar_dropdown::DropdownEntry;

use super::{bar_message, opens};
use crate::app::{Message, PcbBarMenu, PcbBarMsg, PcbMsg, Signex};
use crate::icons as ic;
use crate::menu_bar::MenuMessage;

/// `items` fitted to the canvas `span` covers under `m`: the buttons that
/// fit, then the more button when some do not; and those buttons.
pub(in crate::app::view) fn fit(
    items: Vec<ActiveBarItem<Message>>,
    span: crate::active_bar::BarSpan,
    m: &Metrics,
    tid: ThemeId,
    i18n: &I18n,
) -> (Vec<ActiveBarItem<Message>>, Vec<ActiveBarItem<Message>>) {
    span.fit(items, m, |kept, hidden| {
        let open = bar_message(PcbBarMsg::MenuToggled(PcbBarMenu::More(kept)));
        overflow::more_button(
            hidden,
            ActiveBarIcon::Svg(ic::icon_chrome_more(tid)),
            |armed| crate::active_bar::more_tooltip(i18n, armed),
            open.clone(),
            open,
        )
    })
}

/// The menu whose button `menu`'s dropdown opens under on the bar drawn as
/// `drawn`: the more button when `menu`'s own button is among `hidden`.
pub(super) fn anchor_menu(
    menu: PcbBarMenu,
    drawn: &[ActiveBarItem<Message>],
    hidden: &[ActiveBarItem<Message>],
) -> PcbBarMenu {
    if hidden.iter().any(|item| opens(item, menu)) {
        PcbBarMenu::More(drawn.len().saturating_sub(1))
    } else {
        menu
    }
}

/// The rows of the overflow menu: one per button in `hidden`, in order,
/// each with the key of the command its click runs.
pub(super) fn entries(
    app: &Signex,
    hidden: Vec<ActiveBarItem<Message>>,
) -> Vec<DropdownEntry<Message>> {
    let hidden = hidden.into_iter().map(closing_on_pick).collect();
    let shortcut = |message: &Message| match message {
        Message::Pcb(PcbMsg::Bar(PcbBarMsg::CommandPicked(id))) => {
            app.keymap_shortcut_label(id.as_str())
        }
        _ => String::new(),
    };
    overflow::hidden_entries(hidden, &shortcut)
}

/// `item` with the command its click runs sent as a pick from the open
/// menu, so the menu closes as the command runs.
fn closing_on_pick(mut item: ActiveBarItem<Message>) -> ActiveBarItem<Message> {
    if let ActiveBarItem::Button(button) = &mut item
        && let Some(Message::Menu(MenuMessage::Command(id))) = &button.on_press
    {
        let picked = bar_message(PcbBarMsg::CommandPicked(id.clone()));
        button.on_press = Some(picked);
    }
    item
}
