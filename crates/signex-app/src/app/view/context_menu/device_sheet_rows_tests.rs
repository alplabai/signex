//! #3511, mockup row 230 state 3: a device sheet symbol's Sheet Actions.
//! Update from Library is live only with something to apply and says why
//! when greyed; Open Device Sheet opens the library sheet; the child sheet
//! rows, Synchronize Sheet Entries and Ports among them, are greyed with
//! the reason.

use super::*;

use super::super::items::command_text;
use super::super::menus::CanvasSelection;

const SYMBOL: uuid::Uuid = uuid::Uuid::from_u128(0x3511);

/// The Sheet Actions flyout with a device sheet symbol selected.
fn rows(update_blocked: Option<MessageId>) -> Vec<DropdownEntry<Message>> {
    let hint = |_: &str| String::new();
    let selection = CanvasSelection {
        has_selection: true,
        child_sheet_selected: true,
        commands: crate::app::command::CommandContext {
            has_schematic: true,
            has_selection: true,
            ..Default::default()
        },
        device_sheet: Some(DeviceSheetRows {
            symbol: SYMBOL,
            update_blocked,
        }),
        ..Default::default()
    };
    super::super::submenu::sheet_actions_entries(
        I18n::en_us_ref(),
        ThemeId::GraphiteDark,
        selection,
        crate::command::catalog::built_in_rows(),
        &hint,
    )
}

/// `(disabled, tooltip, on_press)` of the row labelled `label`.
fn row(rows: &[DropdownEntry<Message>], label: &str) -> (bool, Option<String>, Option<Message>) {
    rows.iter()
        .find_map(|entry| match entry {
            DropdownEntry::Item(item) if item.label == label => {
                Some((item.disabled, item.tooltip.clone(), item.on_press.clone()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no row {label:?}"))
}

fn has_row(rows: &[DropdownEntry<Message>], label: &str) -> bool {
    (rows.iter()).any(|entry| matches!(entry, DropdownEntry::Item(item) if item.label == label))
}

#[test]
fn a_device_sheet_symbol_offers_update_and_open_and_greys_the_sync() {
    let i18n = I18n::en_us_ref();
    let rows = rows(None);
    let (disabled, _, press) = row(&rows, "Update from Library");
    assert!(!disabled);
    assert!(matches!(
        press,
        Some(Message::ContextMenu(ContextMenuMsg::Action(ContextAction::DeviceSheet(
            DeviceSheetMsg::UpdateFromLibraryRequested(id)
        )))) if id == SYMBOL
    ));
    let (disabled, _, press) = row(&rows, "Open Device Sheet");
    assert!(!disabled);
    assert!(matches!(
        press,
        Some(Message::ContextMenu(ContextMenuMsg::Action(
            ContextAction::OpenChildSheet
        )))
    ));
    assert!(
        !has_row(&rows, &command_text(i18n, "open_child_sheet")),
        "Open Device Sheet stands in for Open Child Sheet"
    );
    for id in GREYED {
        let (disabled, tooltip, press) = row(&rows, &command_text(i18n, id));
        assert!(disabled && press.is_none(), "{id} is greyed");
        assert_eq!(
            tooltip.as_deref(),
            Some("A device sheet's ports come from its library sheet"),
            "{id} says why"
        );
    }
    assert!(has_row(
        &rows,
        &command_text(i18n, "number_schematic_sheets")
    ));
}

#[test]
fn update_from_library_is_greyed_with_the_reason() {
    for (why, said) in [
        (
            ids::SHEET_SYNC_DEVICE_WHY_CLOSED,
            "Its library is not open.",
        ),
        (
            ids::SHEET_SYNC_DEVICE_WHY_CURRENT,
            "Nothing differs from the library sheet.",
        ),
    ] {
        let rows = rows(Some(why));
        let (disabled, tooltip, press) = row(&rows, "Update from Library");
        assert!(disabled && press.is_none());
        assert_eq!(tooltip.as_deref(), Some(said));
    }
}
