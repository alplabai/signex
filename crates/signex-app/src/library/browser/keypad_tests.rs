//! #2182: on a comma layout the keypad's decimal key types `.` in a
//! Library Browser cell holding a number parameter; a text parameter's cell
//! keeps the key's own `,`.

use std::collections::HashMap;
use std::path::Path;

use signex_i18n::I18n;
use signex_library::ParamValue;
use signex_types::theme::{ThemeId, theme_tokens};

use super::columns::{ColumnKind, GridColumn};
use super::grid::{GridCaches, view_grid};
use super::names::PrimitiveNames;
use super::price::PriceView;
use crate::library::dangling::DanglingSweep;
use crate::library::messages::LibraryMessage;
use crate::library::state::LibraryBrowserState;

const KEY: &str = "gain";

/// The text the `gain` cell of a row whose `gain` is `value` (shown as
/// `77`) publishes when it takes the keypad's decimal key on a comma
/// layout, in the editable grid.
fn keypad_decimal_typed(value: ParamValue) -> String {
    let mut row = crate::library::component_preview::test_row();
    row.parameters.insert(KEY.into(), value);
    let path = Path::new("/tmp/keypad.snxlib");
    let columns = vec![GridColumn {
        label: KEY.into(),
        kind: ColumnKind::Parameter(KEY.into()),
        width: 120.0,
    }];
    let browser = LibraryBrowserState::new(path.to_path_buf());
    let (dangling, pricing) = (DanglingSweep::default(), HashMap::new());
    let prices = PriceView::new(&pricing, chrono::Utc::now(), &[]);
    let (tokens, i18n) = (theme_tokens(ThemeId::GraphiteLight), I18n::en_us());
    let rows = [&row];
    let grid = || {
        let caches = GridCaches {
            dangling: &dangling,
            prices: &prices,
            names: PrimitiveNames::none(),
            thumbs: None,
            holders: None,
        };
        view_grid(
            path,
            "components",
            &rows,
            &columns,
            &browser,
            caches,
            &tokens,
            &i18n,
            false,
        )
    };
    let messages =
        crate::keypad_probe::keypad_decimal_in(grid, iced::Size::new(900.0, 400.0), "77");
    crate::keypad_probe::last_typed(messages, |m| match m {
        LibraryMessage::BrowserCellEdit { column, value, .. } if column.ends_with(KEY) => {
            Some(value)
        }
        _ => None,
    })
}

#[test]
fn the_keypad_decimal_key_types_a_point_in_a_number_parameter_cell() {
    let typed = keypad_decimal_typed(ParamValue::Number(77.0));
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}

#[test]
fn a_text_parameter_cell_keeps_the_keypads_comma() {
    let typed = keypad_decimal_typed(ParamValue::Text("77".into()));
    assert!(typed.contains(',') && !typed.contains('.'), "{typed:?}");
}
