//! The Active Bar on a canvas narrower than its slots (#4183): the slots at
//! its end that do not fit move, in their order, into a menu behind a "more"
//! button at the end of the bar. Slots never change places on the bar, and
//! the bar never narrows below the more button alone. The bar, its menu and
//! the anchors of its dropdowns all split the slots here.

use super::dropdown::{DropdownEntry, DropdownItem};
use super::{ActiveBarButton, ActiveBarIcon, ActiveBarItem, Metrics, offsets_for_widths};

/// How many leading slots of a bar whose slots are `widths` stay on it when
/// it may be at most `max_width` wide under `m`, with room kept for the more
/// button after them; `None` when every slot fits. `is_separator(i)` says
/// slot `i` is a separator: the kept run never ends on one.
pub fn kept_for_widths(
    widths: &[f32],
    is_separator: &dyn Fn(usize) -> bool,
    max_width: f32,
    m: &Metrics,
) -> Option<usize> {
    let (_, total) = offsets_for_widths(widths, m);
    if total <= max_width {
        return None;
    }
    // The padding on both sides and the more button.
    let mut used = 2.0 * m.padding + m.btn;
    let mut kept = 0;
    for (i, width) in widths.iter().enumerate() {
        used += width + m.spacing;
        if used > max_width {
            break;
        }
        kept = i + 1;
    }
    while kept > 0 && is_separator(kept - 1) {
        kept -= 1;
    }
    Some(kept)
}

/// [`kept_for_widths`] for the slots of `items`.
pub fn kept_slots<M: 'static + Clone>(
    items: &[ActiveBarItem<M>],
    max_width: f32,
    m: &Metrics,
) -> Option<usize> {
    let widths: Vec<f32> = items.iter().map(|item| item.width(m)).collect();
    let is_separator = |i: usize| matches!(items[i], ActiveBarItem::Separator);
    kept_for_widths(&widths, &is_separator, max_width, m)
}

/// The hover text of the button among `hidden` that is drawn selected: the
/// armed tool, when it moved into the menu.
pub fn armed_hidden_tool<M: 'static + Clone>(hidden: &[ActiveBarItem<M>]) -> Option<&str> {
    hidden.iter().find_map(|item| match item {
        ActiveBarItem::Button(button) if button.selected => Some(button.tooltip.as_str()),
        _ => None,
    })
}

/// The more button of a bar whose slots `hidden` moved into its menu: drawn
/// selected while the armed tool is among them, its hover text from
/// `tooltip` given that tool's name. A click and a right-click send
/// `on_press` and `on_right_press`.
pub fn more_button<M: 'static + Clone>(
    hidden: &[ActiveBarItem<M>],
    icon: ActiveBarIcon,
    tooltip: impl FnOnce(Option<&str>) -> String,
    on_press: M,
    on_right_press: M,
) -> ActiveBarItem<M> {
    let armed = armed_hidden_tool(hidden);
    ActiveBarItem::Button(ActiveBarButton {
        icon,
        tooltip: tooltip(armed),
        enabled: true,
        selected: armed.is_some(),
        on_press: Some(on_press),
        on_right_press: Some(on_right_press),
        dropdown_indicator: None,
        on_chevron_press: None,
    })
}

/// `items` split at `kept`: the slots before it stay on the bar, the rest
/// move into the menu, in their order.
pub fn split_kept<M: 'static + Clone>(
    mut items: Vec<ActiveBarItem<M>>,
    kept: usize,
) -> (Vec<ActiveBarItem<M>>, Vec<ActiveBarItem<M>>) {
    let hidden = items.split_off(kept.min(items.len()));
    (items, hidden)
}

/// The menu rows of the slots `hidden`, in their order. A button with a
/// dropdown is a submenu row that sends what its right-click sends, so it
/// opens the same dropdown; any other button runs its click, greyed as it
/// is. Each row has its button's icon, hover text and `shortcut`, the key
/// hint of its click. A separator stays between two rows; a custom slot
/// shows as it is.
pub fn hidden_entries<M: 'static + Clone>(
    hidden: Vec<ActiveBarItem<M>>,
    shortcut: &dyn Fn(&M) -> String,
) -> Vec<DropdownEntry<M>> {
    let mut entries: Vec<DropdownEntry<M>> = Vec::new();
    for item in hidden {
        match item {
            ActiveBarItem::Separator => {
                if !entries.is_empty() && !matches!(entries.last(), Some(DropdownEntry::Separator))
                {
                    entries.push(DropdownEntry::Separator);
                }
            }
            ActiveBarItem::Custom { content, .. } => entries.push(DropdownEntry::Custom(content)),
            ActiveBarItem::Button(button) => {
                entries.push(DropdownEntry::Item(hidden_row(button, shortcut)));
            }
        }
    }
    if matches!(entries.last(), Some(DropdownEntry::Separator)) {
        entries.pop();
    }
    entries
}

/// The menu row of one hidden button.
fn hidden_row<M: 'static + Clone>(
    button: ActiveBarButton<M>,
    shortcut: &dyn Fn(&M) -> String,
) -> DropdownItem<M> {
    let hint = button.on_press.as_ref().map(shortcut).unwrap_or_default();
    let (enabled, selected) = (button.enabled, button.selected);
    let opens = if button.dropdown_indicator.is_some() {
        button.on_right_press
    } else {
        None
    };
    let mut row = match (opens, button.on_press) {
        (Some(open), _) => DropdownItem::new(button.tooltip, open).submenu(),
        (None, Some(run)) => DropdownItem::new(button.tooltip, run).disabled(!enabled),
        (None, None) => DropdownItem::passive(button.tooltip).disabled(true),
    };
    row = row.selected(selected);
    if let ActiveBarIcon::Svg(handle) = button.icon {
        row = row.icon(handle);
    }
    if !hint.is_empty() {
        row = row.shortcut(hint);
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: u8 = 1;
    const OPEN: u8 = 2;

    fn tool(name: &str, dropdown: bool) -> ActiveBarItem<u8> {
        ActiveBarItem::Button(ActiveBarButton {
            tooltip: name.into(),
            on_press: Some(RUN),
            on_right_press: dropdown.then_some(OPEN),
            dropdown_indicator: dropdown.then_some(ActiveBarIcon::Glyph("v")),
            ..ActiveBarButton::default()
        })
    }

    /// Two buttons, a separator, then three buttons.
    fn bar() -> Vec<ActiveBarItem<u8>> {
        vec![
            tool("a", true),
            tool("b", true),
            ActiveBarItem::Separator,
            tool("c", false),
            tool("d", true),
            tool("e", false),
        ]
    }

    #[test]
    fn a_bar_that_fits_keeps_every_slot() {
        let (items, m) = (bar(), Metrics::GRAPHITE);
        let (_, total) = super::super::slot_offsets(&items, &m);
        assert_eq!(kept_slots(&items, total, &m), None);
    }

    #[test]
    fn a_narrow_bar_keeps_the_leading_slots_that_fit_with_the_more_button() {
        let (items, m) = (bar(), Metrics::GRAPHITE);
        let (offsets, total) = super::super::slot_offsets(&items, &m);
        // Room for the slots up to "c" and the more button, not for "d".
        let max = offsets[3] + m.btn + m.spacing + m.btn + m.padding;
        assert!(max < total);
        assert_eq!(kept_slots(&items, max, &m), Some(4));
        let mut drawn: Vec<f32> = items[..4].iter().map(|i| i.width(&m)).collect();
        drawn.push(m.btn);
        assert!(offsets_for_widths(&drawn, &m).1 <= max);
        assert_eq!(kept_slots(&items, max - 1.0, &m), Some(2));
    }

    #[test]
    fn the_kept_run_never_ends_on_a_separator() {
        let (items, m) = (bar(), Metrics::GRAPHITE);
        let (offsets, _) = super::super::slot_offsets(&items, &m);
        // Room for "a", "b", the separator and the more button only.
        let max = offsets[2] + m.sep_w + m.spacing + m.btn + m.padding;
        assert_eq!(kept_slots(&items, max, &m), Some(2));
    }

    #[test]
    fn a_tiny_canvas_keeps_the_more_button_alone() {
        let (items, m) = (bar(), Metrics::GRAPHITE);
        assert_eq!(kept_slots(&items, 1.0, &m), Some(0));
    }

    #[test]
    fn the_menu_lists_the_hidden_slots_in_their_order() {
        let (_, hidden) = split_kept(bar(), 1);
        let entries = hidden_entries(hidden, &|_| String::new());
        let rows: Vec<(String, Option<u8>, bool)> = entries
            .iter()
            .filter_map(|entry| match entry {
                DropdownEntry::Item(item) => {
                    Some((item.label.clone(), item.on_press, item.submenu))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("b".to_string(), Some(OPEN), true),
                ("c".to_string(), Some(RUN), false),
                ("d".to_string(), Some(OPEN), true),
                ("e".to_string(), Some(RUN), false),
            ]
        );
        assert!(matches!(entries[1], DropdownEntry::Separator));
    }

    #[test]
    fn a_greyed_button_is_a_greyed_row() {
        let ActiveBarItem::Button(button) = tool("c", false) else {
            unreachable!("tool builds a button");
        };
        let greyed = ActiveBarItem::Button(ActiveBarButton {
            enabled: false,
            ..button
        });
        let entries = hidden_entries(vec![greyed], &|_| "K".to_string());
        let DropdownEntry::Item(row) = &entries[0] else {
            panic!("one row");
        };
        assert!(row.disabled);
        assert_eq!(row.on_press, None);
        assert_eq!(row.shortcut.as_deref(), Some("K"));
    }

    #[test]
    fn the_more_button_is_selected_and_names_an_armed_hidden_tool() {
        let ActiveBarItem::Button(button) = tool("d", true) else {
            unreachable!("tool builds a button");
        };
        let armed = vec![ActiveBarItem::Button(ActiveBarButton {
            selected: true,
            ..button
        })];
        let more = more_button(
            &armed,
            ActiveBarIcon::Glyph("..."),
            |name| format!("more {}", name.unwrap_or("-")),
            RUN,
            OPEN,
        );
        let ActiveBarItem::Button(more) = more else {
            panic!("a button");
        };
        assert!(more.selected);
        assert_eq!(more.tooltip, "more d");
        let idle = more_button(
            &bar(),
            ActiveBarIcon::Glyph("..."),
            |n| format!("{n:?}"),
            1,
            2,
        );
        let ActiveBarItem::Button(idle) = idle else {
            panic!("a button");
        };
        assert!(!idle.selected);
        assert_eq!(idle.tooltip, "None");
    }
}
