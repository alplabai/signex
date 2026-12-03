//! Document tab bar — tabs for open schematic sheets and PCB.

use iced::widget::scrollable::{Direction, RelativeOffset};
use iced::widget::{Row, container, mouse_area, scrollable};
use iced::{Element, Length, Widget};
use signex_types::theme::ThemeTokens;
use signex_widgets::tab_pill::TabPill;
use signex_widgets::{Label, text, tooltip};

use crate::app::{Document, DocumentKey, LoadedProject, TabInfo};
use crate::styles::{self, TypeScale};

pub mod find;
mod graphite;
pub(crate) mod overflow;
/// Default type / spacing scales; equal to the old literals at the default size.
const TS: TypeScale = TypeScale::DEFAULT;

#[derive(Debug, Clone)]
pub enum TabMessage {
    Select(usize),
    /// User pressed the mouse on this tab. Arms the tab for
    /// drag-to-undock — if the cursor later leaves the main window, the
    /// tab auto-detaches.
    ///
    /// Carries no press position: `mouse_area::on_press` hands back a
    /// fixed message with no cursor in it, so the handler reads the live
    /// position from `interaction_state.last_mouse_pos` instead.
    StartDrag(usize),
    /// Right-click on this tab — the app opens the per-tab context
    /// menu (`tab_menu_entries`).
    ContextMenu(usize),
    /// The × on this tab was clicked: close it through the same path as
    /// the context menu's "Close \[filename\]".
    CloseClicked(usize),
    /// The "+N" overflow button was pressed: its menu opens, or closes when
    /// it is open.
    OverflowMenuToggled,
    /// A row of the overflow menu was picked: the tab at this index
    /// becomes active (and so shows in the strip).
    OverflowTabPicked(usize),
    /// The overflow menu was dismissed (click outside, Esc).
    OverflowMenuDismissed,
    /// The text of the Find a tab field changed: the strip shows the tabs
    /// that match it.
    FindQueryChanged(String),
    /// Enter was pressed in the Find a tab field: the first match becomes
    /// active and the field empties.
    FindSubmitted,
    /// The cross in the Find a tab field was pressed: the field empties.
    FindCleared,
}

/// The file a tab stands for, or `None` for a tab that names no file (a
/// Component Preview row).
pub(crate) fn tab_file_path(tab: &TabInfo) -> Option<&std::path::Path> {
    let path = tab.path.as_path();
    let names_file = !tab.kind.is_component_editor()
        && !path.as_os_str().is_empty()
        && !crate::library::state::EditorAddress::is_synthetic_tab_path(path);
    names_file.then_some(path)
}

/// Stable id of the tab strip's scrollable, so the active tab can be
/// scrolled into view from `update`.
const TAB_STRIP_ID: &str = "document-tab-strip";

/// Relative scroll offset that brings tab `active` of `count` into view.
/// Tab widths vary with their titles, so this is the index's proportional
/// position along the strip: exact at both ends (newly appended tab =
/// end), close enough in between for a tab to land on screen.
fn reveal_offset(active: usize, count: usize) -> RelativeOffset {
    let x = if count < 2 {
        0.0
    } else {
        active.min(count - 1) as f32 / (count - 1) as f32
    };
    RelativeOffset { x, y: 0.0 }
}

/// Task scrolling the tab strip so tab `active` (of `count`) is visible.
pub fn reveal_active_tab<M: Send + 'static>(active: usize, count: usize) -> iced::Task<M> {
    iced::widget::operation::scrollable::snap_to(
        TAB_STRIP_ID,
        reveal_offset(active, count),
        iced::widget::operation::Animation::Instant,
    )
}

/// The hover text of a tab: the file's path and, on a read-only sheet, the
/// note under it.
struct TabTip {
    path: String,
    note: Option<Label<'static>>,
}

/// The hover text of a tab, or `None` when tooltips are off. They are off
/// while the tab's context menu is open, since the tooltip hangs below the
/// tab and would cover the menu's first row (#1770).
fn tab_tooltip(
    path: &std::path::Path,
    read_only: bool,
    enabled: bool,
    i18n: &signex_i18n::I18n,
) -> Option<TabTip> {
    enabled.then(|| TabTip {
        path: path.display().to_string(),
        note: read_only
            .then(|| signex_i18n::t!(i18n, signex_i18n::ids::CHROME_TAB_READ_ONLY_TOOLTIP).into()),
    })
}

/// The tip as a popover card (the kit tooltip's look): the path in mono
/// caption, then the note, inside 300 px when there is one.
fn tab_tip_view(tip: TabTip, tokens: &ThemeTokens) -> Element<'static, TabMessage> {
    let ink = styles::ti(tokens.text);
    let has_note = tip.note.is_some();
    let mut lines = iced::widget::Column::new().push(
        text(signex_i18n::UserText::new(tip.path))
            .size(TS.caption)
            .font(graphite::mono())
            .color(ink),
    );
    if let Some(note) = tip.note {
        lines = lines.push(text(note).size(TS.caption).color(ink));
    }
    container(lines)
        .padding(crate::kit::tooltip::padding())
        .width(if has_note {
            Length::Fixed(TAB_TIP_READ_ONLY_W)
        } else {
            Length::Shrink
        })
        .style(crate::kit::tooltip::style(tokens))
        .boxed()
}

/// Per-tab state the strip marks: unsaved edits, a read-only sheet, and
/// whether hovering shows the path tooltip.
pub struct TabMarks<'p> {
    pub dirty_paths: &'p std::collections::HashSet<std::path::PathBuf>,
    pub read_only_paths: &'p std::collections::HashSet<std::path::PathBuf>,
    pub tooltips_enabled: bool,
    /// Name of the active document's project, shown at the right end of a
    /// Graphite strip.
    pub project_name: Option<&'p str>,
    /// The language the tab marks read in.
    pub i18n: &'p signex_i18n::I18n,
    /// The open projects, which title the page tabs.
    pub projects: &'p [LoadedProject],
    /// The UI font the tab titles are measured in.
    pub ui_font: iced::Font,
    /// The theme, for the overflow button's glyph.
    pub theme_id: signex_types::theme::ThemeId,
    /// Width of the strip (the window's width): the tabs past it hide
    /// behind the "+N" button.
    pub strip_width: f32,
    /// The "+N" menu is open.
    pub overflow_open: bool,
    /// The Find a tab text, `Some` while a filter is on (the main window's
    /// strip, typed in the "+N" menu); the strip shows only the tabs that
    /// match it.
    pub find_query: Option<&'p str>,
    /// Indices of the pinned Project tabs: each shows a pin, not a close
    /// button.
    pub pinned_tabs: Vec<usize>,
}

/// The tabs `tabs` shows in a window whose `visible_paths` they are in, in
/// strip order. A document page tab (Layer Stack, Polygon Manager, Pin
/// table) shares its owner's path but lives on the main strip only,
/// wherever its owner is.
pub(crate) fn visible_tab_indices(
    tabs: &[TabInfo],
    visible_paths: &std::collections::HashSet<std::path::PathBuf>,
    is_main: bool,
) -> Vec<usize> {
    tabs.iter()
        .enumerate()
        .filter_map(|(i, tab)| {
            let shown = if tab.kind.is_document_page() {
                is_main
            } else {
                visible_paths.contains(&tab.path)
            };
            shown.then_some(i)
        })
        .collect()
}

pub fn view<'a>(
    tabs: &[TabInfo],
    active: usize,
    dragging: Option<usize>,
    visible_paths: &std::collections::HashSet<std::path::PathBuf>,
    is_main: bool,
    marks: &TabMarks<'_>,
    tokens: &ThemeTokens,
) -> Element<'a, TabMessage> {
    let TabMarks {
        dirty_paths,
        read_only_paths,
        tooltips_enabled,
        project_name,
        i18n,
        projects,
        ..
    } = *marks;
    // Tabs sit flush against each other. The active pill's accent line
    // distinguishes it from neighbours; no gap or vertical divider needed.
    let mut bar = Row::new().spacing(0.0);

    // The tabs that render in this window, and of those the ones that fit
    // the strip; the rest go behind the "+N" button (mockup row 5). The last shown
    // tab draws the right edge; the others share their L/R divider as a
    // single 1 px line.
    let visible_indices = visible_tab_indices(tabs, visible_paths, is_main);
    let visible_indices = match marks.find_query {
        Some(query) => find::filter_tabs(tabs, &visible_indices, query, projects, i18n),
        None => visible_indices,
    };
    let fit = overflow::strip_split(tabs, &visible_indices, active, marks);
    let last_idx = fit.shown.last().copied();

    for &i in &fit.shown {
        let tab = &tabs[i];
        // Tab title. A document with unsaved changes also gets a dot
        // (the Projects tree row keeps its own), before the title; the
        // close × sits after it.
        let label = overflow::tab_label(tab, projects, i18n);

        let is_active = i == active;
        let is_dragging = dragging == Some(i);
        let is_last = Some(i) == last_idx;

        // Close × after the title; undock lives in the right-click menu.
        // The button captures its own press, so the surrounding
        // `mouse_area` neither starts a drag nor selects the tab.
        //
        // The pill itself is a custom widget (`signex_widgets::TabPill`)
        // that paints its own bg + 3-sided border (top + L/R only) +
        // 2 px accent strip below. Iced's stock Border can't do "top
        // and sides only", and a stacked-bg fake leaked accent through
        // the rounded corners (visible on dark themes).
        let is_read_only = read_only_paths.contains(&tab.path);
        let pill_style = graphite::pill_style(tokens, is_active, is_dragging, is_last);
        let inner: Element<'_, TabMessage> = graphite::tab_inner(
            graphite::TabFace {
                index: i,
                kind: &tab.kind,
                title: label,
                is_active,
                is_dragging,
                is_dirty: tab_is_dirty(tab, dirty_paths),
                read_only: is_read_only,
                pinned: marks.pinned_tabs.contains(&i),
                theme: marks.theme_id,
            },
            tokens,
            i18n,
        );
        // Cursor: default Pointer on hover so the bar reads as
        // "clickable tabs", switching to Grabbing only while a tab
        // is in flight so the drag-to-reorder / drag-to-undock
        // gesture stays advertised. Always-on Grab on hover read
        // as the move cursor and felt heavy.
        let cursor = if dragging.is_some() {
            iced::mouse::Interaction::Grabbing
        } else {
            iced::mouse::Interaction::Pointer
        };
        let tab_el: Element<'_, TabMessage> =
            mouse_area(TabPill::new(inner, pill_style).square(true))
                .on_press(TabMessage::StartDrag(i))
                .on_release(TabMessage::Select(i))
                .on_right_press(TabMessage::ContextMenu(i))
                .interaction(cursor)
                .boxed();
        // The pill shows an ellipsized title; hovering names the full path.
        let tab_el: Element<'_, TabMessage> =
            match tab_tooltip(&tab.path, is_read_only, tooltips_enabled, i18n) {
                Some(tip) => {
                    tooltip(tab_el, tab_tip_view(tip, tokens), tooltip::Position::Bottom).boxed()
                }
                None => tab_el,
            };
        bar = bar.push(tab_el);
    }

    let tabs = scrollable(bar)
        .id(TAB_STRIP_ID)
        .direction(Direction::Horizontal(styles::thin_scrollbar()))
        .style(styles::scrollbar_style(tokens))
        .width(Length::Fill);
    let more = (!fit.hidden.is_empty()).then(|| {
        overflow::overflow_button(
            fit.hidden.len(),
            marks.overflow_open,
            marks.theme_id,
            tokens,
            i18n,
        )
    });
    graphite::strip(tabs.boxed(), more, project_name, tokens)
}

/// Height of the document tab strip: the 34 px band from
/// [`styles::ChromeMetrics`]. The strip and the empty-window placeholder
/// take their height from here, so they cannot diverge and the chrome does
/// not jump when the first tab opens.
pub fn tab_strip_height(_tokens: &ThemeTokens) -> f32 {
    graphite::strip_height()
}

/// The strip drawn with no document open: same height and background as the
/// tab strip, nothing in it.
pub fn placeholder<'a, M: 'a>(tokens: &ThemeTokens) -> Element<'a, M> {
    let bg = styles::ti(tokens.bg);
    container(iced::widget::Space::new())
        .width(Length::Fill)
        .height(tab_strip_height(tokens))
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(bg)),
            ..iced::widget::container::Style::default()
        })
        .boxed()
}

/// Width of the read-only tab's tooltip.
const TAB_TIP_READ_ONLY_W: f32 = 300.0;

/// Whether `tab` has unsaved changes: the file it saves into is in `dirty`,
/// the set from [`dirty_tab_paths`] (Component Preview tabs have a
/// synthetic path). A page tab follows its owner file (#661).
pub(crate) fn tab_is_dirty(
    tab: &TabInfo,
    dirty: &std::collections::HashSet<std::path::PathBuf>,
) -> bool {
    dirty.contains(&tab.path)
}

/// The owner paths of `tabs` whose document has unsaved work, asked of each
/// document through [`Document`]. A tab with no document owner (a Library
/// Browser, a project tab whose project closed) falls back to the dirty
/// path set.
pub(crate) fn dirty_tab_paths(
    app: &crate::app::Signex,
    tabs: &[TabInfo],
) -> std::collections::HashSet<std::path::PathBuf> {
    tabs.iter()
        .filter(|tab| {
            DocumentKey::of(tab)
                .and_then(|key| app.document(&key).map(|doc| doc.has_unsaved_input()))
                .unwrap_or_else(|| app.document_state.is_document_dirty(&tab.path))
        })
        .map(|tab| tab.path.clone())
        .collect()
}

/// Paths of the schematic tabs whose engine holds a read-only sheet, one
/// written by a newer Signex (#1402). Derived from the engines on every
/// view, so it can never disagree with what the gateway refuses.
pub(crate) fn read_only_tab_paths(
    tabs: &[TabInfo],
    engines: &std::collections::HashMap<std::path::PathBuf, signex_engine::Engine>,
) -> std::collections::HashSet<std::path::PathBuf> {
    tabs.iter()
        .filter(|tab| {
            engines
                .get(&tab.path)
                .is_some_and(|engine| engine.document().is_read_only())
        })
        .map(|tab| tab.path.clone())
        .collect()
}

/// Longest tab title drawn in full; longer ones are cut and end in `…`.
const MAX_TAB_TITLE_CHARS: usize = 28;

/// `title` cut to at most `max` characters, ending in `…` when cut.
fn ellipsize_title(title: &str, max: usize) -> String {
    if title.chars().count() <= max {
        return title.to_owned();
    }
    let kept: String = title.chars().take(max.saturating_sub(1)).collect();
    format!("{kept}…")
}

#[cfg(test)]
mod tests {
    use super::{
        TAB_TIP_READ_ONLY_W, TS, ellipsize_title, read_only_tab_paths, reveal_active_tab,
        reveal_offset, tab_is_dirty, tab_tip_view, tab_tooltip,
    };
    use crate::app::{TabInfo, TabKind};
    use std::collections::HashSet;
    use std::path::PathBuf;

    /// The theme draws the 34 px strip, in the strip and in the placeholder
    /// alike.
    #[test]
    fn graphite_strip_and_placeholder_are_the_graphite_height() {
        use iced::Length;
        use iced::advanced::Widget as _;
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        assert_eq!(super::tab_strip_height(&tokens), 34.0);
        let fixed = Length::Fixed(34.0);
        assert_eq!(super::placeholder::<()>(&tokens).size().height, fixed);
        let none = HashSet::new();
        let marks = super::TabMarks {
            dirty_paths: &none,
            read_only_paths: &none,
            tooltips_enabled: true,
            project_name: Some("Sensor node rev B"),
            i18n: &signex_i18n::I18n::en_us(),
            projects: &[],
            ui_font: iced::Font::DEFAULT,
            theme_id: signex_types::theme::ThemeId::GraphiteLight,
            strip_width: 1200.0,
            overflow_open: false,
            find_query: None,
            pinned_tabs: Vec::new(),
        };
        let strip = super::view(&[], 0, None, &none, true, &marks, &tokens);
        assert_eq!(strip.size().height, fixed);
    }

    /// Copy Path has a file to copy for a sheet, and none for a Component
    /// Preview tab, whose path is synthetic.
    #[test]
    fn a_component_preview_tab_names_no_file() {
        assert_eq!(
            super::tab_file_path(&tab("/p/power.snxsch")),
            Some(std::path::Path::new("/p/power.snxsch"))
        );
        let preview = TabInfo {
            path: PathBuf::from("/lib/tables/resistors.tsv#3"),
            ..tab("x")
        };
        assert_eq!(super::tab_file_path(&preview), None);
        assert_eq!(super::tab_file_path(&tab("")), None);
    }

    fn tab(path: &str) -> TabInfo {
        TabInfo {
            title: path.to_owned(),
            path: PathBuf::from(path),
            project_id: None,
            kind: TabKind::Schematic,
        }
    }

    #[test]
    fn read_only_tab_paths_lists_only_newer_minor_sheets() {
        let mut newer = signex_types::schematic::SchematicSheet::default();
        newer.unknown.newer_minor_source = Some("snxsch/1.10".into());
        let engines = std::collections::HashMap::from([
            (
                PathBuf::from("new.snxsch"),
                signex_engine::Engine::new(newer).unwrap(),
            ),
            (
                PathBuf::from("cur.snxsch"),
                signex_engine::Engine::new(Default::default()).unwrap(),
            ),
        ]);
        // `none.snxsch` has no engine (a library editor tab, say).
        let tabs = [tab("new.snxsch"), tab("cur.snxsch"), tab("none.snxsch")];
        let got = read_only_tab_paths(&tabs, &engines);
        assert_eq!(got, HashSet::from([PathBuf::from("new.snxsch")]));
    }

    #[test]
    fn a_tab_is_dirty_when_its_path_is_in_the_dirty_set() {
        let dirty: HashSet<PathBuf> = [PathBuf::from("a.snxsch")].into();
        assert!(tab_is_dirty(&tab("a.snxsch"), &dirty));
        assert!(!tab_is_dirty(&tab("b.snxsch"), &dirty));
    }
    #[test]
    fn reveal_offset_is_exact_at_both_ends_and_proportional_between() {
        assert_eq!(reveal_offset(0, 1).x, 0.0);
        assert_eq!(reveal_offset(0, 5).x, 0.0);
        assert_eq!(reveal_offset(4, 5).x, 1.0);
        assert_eq!(reveal_offset(2, 5).x, 0.5);
        assert_eq!(reveal_offset(9, 5).x, 1.0);
    }

    #[test]
    fn revealing_a_tab_emits_a_scroll_task() {
        assert_eq!(reveal_active_tab::<()>(1, 3).units(), 1);
    }

    #[test]
    fn a_tab_has_no_tooltip_while_its_context_menu_is_open() {
        let path = std::path::Path::new("a/b.snxsch");
        let i18n = signex_i18n::I18n::en_us();
        assert!(tab_tooltip(path, false, false, &i18n).is_none());
        assert!(tab_tooltip(path, true, false, &i18n).is_none());
    }

    #[test]
    fn a_tab_tooltip_names_the_path_and_the_read_only_reason() {
        let path = std::path::Path::new("a/b.snxsch");
        let i18n = signex_i18n::I18n::en_us();
        let tip = |read_only| tab_tooltip(path, read_only, true, &i18n).expect("a tooltip");
        let plain = tip(false);
        assert_eq!(plain.path, "a/b.snxsch");
        assert!(plain.note.is_none());
        let note = tip(true)
            .note
            .expect("a read-only note")
            .as_str()
            .replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(
            note,
            "Read-only: written by a newer Signex. Edit it in that version."
        );
    }

    /// The tooltip is a card: the path in mono caption, then the note
    /// (read-only only), in Graphite Light and Dark.
    #[test]
    fn the_tooltip_draws_the_path_in_mono_then_the_note() {
        use crate::layout_probe::lay_out_texts;
        use signex_types::theme::{ThemeId, theme_tokens};
        let path = std::path::Path::new("/work/illumination.snxsch");
        let i18n = signex_i18n::I18n::en_us();
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            let tip = tab_tooltip(path, true, true, &i18n).expect("a tooltip");
            let laid = lay_out_texts(tab_tip_view(tip, &tokens), iced::Size::new(600.0, 200.0));
            let at = |needle: &str| {
                laid.iter()
                    .find(|t| t.text.contains(needle))
                    .unwrap_or_else(|| panic!("{id:?}: no {needle:?} in {laid:?}"))
            };
            let shown = at("illumination");
            let mono_w = crate::dock::measure::text_width_in(
                &shown.text,
                TS.caption,
                super::graphite::mono(),
            );
            assert!(
                (shown.bounds.width - mono_w).abs() < 1.5,
                "{id:?}: not mono"
            );
            let note = at("Read-only");
            assert!(
                note.bounds.y > shown.bounds.y,
                "{id:?}: note under the path"
            );
            assert!(note.bounds.width <= TAB_TIP_READ_ONLY_W, "{id:?}");
        }
    }

    #[test]
    fn short_titles_are_untouched_and_long_ones_end_in_an_ellipsis() {
        assert_eq!(ellipsize_title("power.snxsch", 28), "power.snxsch");
        let cut = ellipsize_title("a_very_long_sheet_name_that_overflows.snxsch", 10);
        assert_eq!(cut.chars().count(), 10);
        assert!(cut.ends_with('…'));
    }
}
