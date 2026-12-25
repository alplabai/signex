//! Graphite Preferences shell (mockup row 143): 52 px header with a "Group / Page"
//! subtitle, the broken-file banner across the full width, a 216 px page
//! list with an accent dot on every page holding unsaved changes, and the
//! footer: Restore defaults, a note, Cancel, Apply and OK. Cancel, Apply and
//! OK are the discard, save and save-and-close actions; on Rule Profiles,
//! whose edits save at once, Cancel reads Close and closes as the X does
//! (mockup row 148). Restore defaults sets the open page's draft to its
//! defaults, on the pages [`PrefNav::restores_defaults`] names (#2627).

use super::file_banner::build_prefs_file_banner;
use super::graphite_fields::{
    extension_nav_matches, group_messages, hardware_acceleration_matches, nav_matches, nav_search,
    page_name,
};
use super::setting_row::{hairline, medium};
use super::{PrefMsg, PrefNav, PrefsView, build_content};
use crate::app::view::dialogs::{PREFERENCES_HEADER_H, graphite_header_closing};
use crate::kit::{inset, note_face, surface};
use crate::styles::{
    self, DialogButtonKind, PillTone, Radii, TextScale, dialog_button, ti, tokens,
};
use iced::widget::{Column, Space, column, container, row, scrollable};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, MessageId, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text, tooltip};

/// Navigation width (216 px at the default size, the mock's `.pnav`).
fn nav_width(scale: TextScale) -> f32 {
    scale.chrome_px(216.0 * 11.0 / 12.0)
}
/// Height of a nav row (28 px at the default size).
fn nav_row_height(scale: TextScale) -> f32 {
    scale.chrome_px(28.0 * 11.0 / 12.0)
}
/// Side of the unsaved-changes dot (6 px at the default size).
fn dirty_dot_side(scale: TextScale) -> f32 {
    scale.chrome_px(6.0 * 11.0 / 12.0)
}
/// Height of the footer's Unsaved changes pill (20 px at the default size).
fn footer_pill_height(scale: TextScale) -> f32 {
    scale.chrome_px(20.0 * 11.0 / 12.0)
}
/// Card size of the in-window dialog.
pub(super) const GRAPHITE_DLG_W: f32 = 980.0;
pub(super) const GRAPHITE_DLG_H: f32 = 680.0;

/// The whole dialog: header (in-window only), banner, nav | content, footer.
pub(super) fn graphite_dialog<'a>(v: PrefsView<'a>, with_header: bool) -> Element<'a, PrefMsg> {
    let t = v.panel_tokens;
    let mut items: Vec<Element<'a, PrefMsg>> = Vec::new();
    let subtitle = t!(
        v.i18n,
        ids::PREFERENCES_SUBTITLE,
        "group" => t!(v.i18n, group_messages(v.nav).0).into_string(),
        "page" => page_name(v.i18n, v.nav, v.extensions).into_string()
    )
    .into_string();
    // The detached window's native bar closes it, so its header has no X.
    items.push(graphite_header_closing(
        t!(v.i18n, ids::DIALOG_TITLE_PREFERENCES).into_string(),
        Some(subtitle),
        None,
        with_header.then_some(PrefMsg::Close),
        PREFERENCES_HEADER_H,
        t,
    ));
    let banner =
        build_prefs_file_banner(v.prefs_load_error, v.prefs_status, v.i18n, t, v.text_scale);
    if let Some(banner) = banner {
        items.push(banner);
    }
    let divider = crate::kit::divider::vertical(t);
    items.push(
        row![graphite_nav(&v), divider, build_content(v)]
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed(),
    );
    items.push(hairline(t));
    items.push(graphite_footer(&v));

    container(Column::with_children(items).boxed())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(styles::modal_card(t))
        .clip(true)
        .boxed()
}

/// The page list: the search field, then each group's heading in capitals
/// and its pages.
fn graphite_nav<'a>(v: &PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (t, i18n, query) = (v.panel_tokens, v.i18n, v.nav_search);
    let (scale, sp) = (v.text_scale, v.text_scale.spacing);
    let mut col = column![].padding(sp.m).width(Length::Fill);
    col = col.push(
        container(nav_search(query, t, i18n))
            .padding(iced::Padding {
                bottom: sp.xs,
                ..iced::Padding::ZERO
            })
            .boxed(),
    );
    let mut last_group = "";
    // The built-in pages, then a page per installed extension that added
    // preferences (#2495), under the Extensions group.
    let extension_pages = v
        .extensions
        .preference_pages()
        .filter(|page| extension_nav_matches(i18n, page.name, query))
        .map(|page| PrefNav::Extension(page.index));
    let gpu_offered = v.schematic_gpu.is_offered();
    let items: Vec<PrefNav> = PrefNav::ALL
        .iter()
        .copied()
        .filter(|&n| {
            nav_matches(i18n, n, query)
                || (gpu_offered && hardware_acceleration_matches(i18n, n, query))
        })
        .chain(extension_pages)
        .collect();
    for item in items {
        let group = item.group();
        if group != last_group {
            last_group = group;
            col = col.push(
                container(
                    text(t!(i18n, group_messages(item).1))
                        .size(scale.type_scale.section)
                        .font(medium())
                        .style(styles::section_label(t)),
                )
                .padding(iced::Padding {
                    top: sp.l,
                    right: sp.m,
                    bottom: sp.s,
                    left: sp.m,
                })
                .boxed(),
            );
        }
        let dirty = v.dirty_pages.contains(&item);
        let name = page_name(i18n, item, v.extensions);
        let row_state = NavRowState {
            active: item == v.nav,
            dirty,
        };
        col = col.push(nav_row(item, name, row_state, t, i18n, scale));
    }
    let bg = ti(t.panel_bg);
    container(
        scrollable(col)
            .width(Length::Fill)
            .style(super::graphite_fields::scroll_style(t))
            .boxed(),
    )
    .width(Length::Fixed(nav_width(scale)))
    .height(Length::Fill)
    .style(surface::fill(Some(bg)))
    .boxed()
}

/// What a nav row shows of its page.
#[derive(Clone, Copy)]
struct NavRowState {
    /// The row's page is open.
    active: bool,
    /// The row's page holds unsaved changes.
    dirty: bool,
}

/// One page row: 28 px at the default size, control radius; the selection
/// fill and weight 500 when open, the hover overlay otherwise; an accent
/// dot at the right when the page holds unsaved changes.
fn nav_row<'a>(
    item: PrefNav,
    name: signex_i18n::Localized,
    state: NavRowState,
    t: &ThemeTokens,
    i18n: &I18n,
    scale: TextScale,
) -> Element<'a, PrefMsg> {
    let NavRowState { active, dirty } = state;
    let sp = scale.spacing;
    // The active page's row is on the `selected` fill and ink (#3245).
    let r = tokens::resolve(t);
    let (selected, hover) = (r.selected, tokens::overlay(t, tokens::Overlay::Hover));
    let ink = if active { r.selected_ink } else { ti(t.text) };
    let font = if active {
        medium()
    } else {
        signex_widgets::ui_font::regular()
    };
    let mut line = row![
        text(name)
            .size(scale.type_scale.label)
            .font(font)
            .color(ink)
            .width(Length::Fill)
    ]
    .spacing(sp.s + sp.xs)
    .align_y(Alignment::Center);
    if dirty {
        line = line.push(dirty_dot(t, i18n, active, scale));
    }
    button(
        container(line)
            .padding(inset::horizontal(sp.m))
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center)
            .width(Length::Fill),
    )
    .padding(iced::Padding::ZERO)
    .width(Length::Fill)
    .height(Length::Fixed(nav_row_height(scale)))
    .on_press(PrefMsg::Nav(item))
    .style(note_face::selectable_row(
        active,
        selected,
        hover,
        ink,
        iced::border::rounded(Radii::GRAPHITE.control),
    ))
    .boxed()
}

/// The 6 px accent dot of a page with unsaved changes, titled "Unsaved
/// changes". A status dot stays copper on the active row, except on the
/// accent fill of the Accent look, where it takes the row's ink (#3245).
fn dirty_dot<'a>(
    t: &ThemeTokens,
    i18n: &I18n,
    on_selected: bool,
    scale: TextScale,
) -> Element<'a, PrefMsg> {
    let sp = scale.spacing;
    let accent = if on_selected {
        tokens::mark_on_selected(t, ti(t.accent))
    } else {
        ti(t.accent)
    };
    let side = dirty_dot_side(scale);
    let dot = container(Space::new())
        .width(Length::Fixed(side))
        .height(Length::Fixed(side))
        .style(surface::rounded_fill(Some(accent), Radii::GRAPHITE.pill));
    tooltip(
        dot,
        container(text(t!(i18n, ids::PREFERENCES_UNSAVED)).size(scale.type_scale.caption))
            .padding([sp.xs, sp.s + sp.xs])
            .style(styles::context_menu(t)),
        tooltip::Position::Bottom,
    )
    .boxed()
}

/// What the footer says left of its buttons, in the mock's order: with
/// nothing unsaved, a keyboard-shortcuts write still running says Saving…
/// (#2969); the Language page says when the language changes; otherwise
/// unsaved changes show the warn pill; otherwise the Appearance page says
/// themes preview live and the Rule Profiles page that its edits save at
/// once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FooterNote {
    KeymapSaving,
    LanguageApplies,
    Unsaved,
    ThemePreviews,
    RuleProfilesSave,
    Nothing,
}

pub(super) fn footer_note(nav: PrefNav, dirty: bool, keymap_saving: bool) -> FooterNote {
    match (nav, dirty) {
        (_, false) if keymap_saving => FooterNote::KeymapSaving,
        (PrefNav::Language, _) => FooterNote::LanguageApplies,
        (_, true) => FooterNote::Unsaved,
        (PrefNav::Appearance, false) => FooterNote::ThemePreviews,
        (PrefNav::RuleProfiles, false) => FooterNote::RuleProfilesSave,
        _ => FooterNote::Nothing,
    }
}

/// The footer's dismiss button, label and message (mockup row 148). Rule
/// Profiles edits are already in their files, so the button is Close and
/// takes the guarded close of the X and Esc: unsaved drafts of another
/// page keep the dialog open. Every draft page offers Cancel, which
/// discards the drafts and closes.
pub(super) fn dismiss_button(nav: PrefNav) -> (MessageId, PrefMsg) {
    match nav {
        // An extension's page shows its values and holds no draft.
        PrefNav::RuleProfiles | PrefNav::Extension(_) => (ids::DIALOG_BUTTON_CLOSE, PrefMsg::Close),
        PrefNav::Appearance
        | PrefNav::Language
        | PrefNav::General
        | PrefNav::Annotation
        | PrefNav::Editing
        | PrefNav::SchematicDisplay
        | PrefNav::PcbDefaults
        | PrefNav::PcbDisplay
        | PrefNav::Keyboard
        | PrefNav::LibraryDistributors
        | PrefNav::ComponentClasses
        | PrefNav::Notebook => (ids::DIALOG_BUTTON_CANCEL, PrefMsg::DiscardAndClose),
    }
}

/// Footer: Restore defaults at the left on the pages that offer it, then
/// the note, Cancel, Apply and OK at the right on the chrome fill. Apply
/// needs unsaved changes; OK saves them and closes, or only closes when
/// there are none.
fn graphite_footer<'a>(v: &PrefsView<'a>) -> Element<'a, PrefMsg> {
    let t = v.panel_tokens;
    let sp = v.text_scale.spacing;
    let note = footer_note_view(v);
    // A pitch label holding refused text stays open: Save refuses it, and
    // the plain Close of a clean dialog would drop it.
    let ok_msg = if v.dirty {
        PrefMsg::SaveAndClose
    } else if v.pages_view.snap_label_refused(v.draft_fast_grids, v.i18n) {
        PrefMsg::Save
    } else {
        PrefMsg::Close
    };
    let chrome = ti(t.toolbar_bg);
    let (dismiss_id, dismiss_msg) = dismiss_button(v.nav);
    // Only the draft changes, so there is no confirmation: Cancel undoes it.
    let restore: Element<'a, PrefMsg> = if v.nav.restores_defaults() {
        dialog_button(
            t!(v.i18n, ids::PREFERENCES_RESTORE_DEFAULTS),
            DialogButtonKind::Secondary,
            Some(PrefMsg::RestoreDefaults(v.nav)),
            t,
        )
    } else {
        Space::new().boxed()
    };
    container(
        row![
            restore,
            Space::new().width(Length::Fill),
            note,
            dialog_button(
                t!(v.i18n, dismiss_id),
                DialogButtonKind::Cancel,
                Some(dismiss_msg),
                t
            ),
            dialog_button(
                t!(v.i18n, ids::DIALOG_BUTTON_APPLY),
                DialogButtonKind::Secondary,
                v.dirty.then_some(PrefMsg::Save),
                t
            ),
            dialog_button(
                t!(v.i18n, ids::DIALOG_BUTTON_OK),
                DialogButtonKind::Primary,
                Some(ok_msg),
                t
            ),
        ]
        .spacing(sp.m)
        .align_y(Alignment::Center),
    )
    .padding([sp.m, sp.l])
    .width(Length::Fill)
    .style(surface::fill(Some(chrome)))
    .boxed()
}

/// The footer's note, as [`footer_note`] picks it, at the dialog's scale.
fn footer_note_view<'a>(v: &PrefsView<'a>) -> Element<'a, PrefMsg> {
    let t = v.panel_tokens;
    let (ts, sp) = (v.text_scale.type_scale, v.text_scale.spacing);
    let ink3 = tokens::resolve(t).ink3;
    let quiet = |id: MessageId| text(t!(v.i18n, id)).size(ts.body).color(ink3).boxed();
    match footer_note(v.nav, v.dirty, v.keymap_saving) {
        FooterNote::KeymapSaving => quiet(ids::PREFERENCES_KEYMAP_SAVING),
        FooterNote::LanguageApplies => quiet(ids::PREFERENCES_LANGUAGE_FOOTER_NOTE),
        FooterNote::Unsaved => {
            container(text(t!(v.i18n, ids::PREFERENCES_UNSAVED)).size(ts.caption))
                .padding(inset::horizontal(sp.m))
                .height(Length::Fixed(footer_pill_height(v.text_scale)))
                .align_y(iced::alignment::Vertical::Center)
                .style(styles::pill(t, PillTone::Warn))
                .boxed()
        }
        FooterNote::ThemePreviews => quiet(ids::PREFERENCES_THEME_PREVIEW_HINT),
        FooterNote::RuleProfilesSave => quiet(ids::PREFERENCES_RULE_PROFILES_FOOTER_NOTE),
        FooterNote::Nothing => Space::new().boxed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mockup rows 143 and 144a: the footer note follows the mock's precedence.
    #[test]
    fn the_footer_note_follows_the_mock() {
        assert_eq!(
            footer_note(PrefNav::Language, true, false),
            FooterNote::LanguageApplies
        );
        assert_eq!(
            footer_note(PrefNav::Language, false, false),
            FooterNote::LanguageApplies
        );
        assert_eq!(
            footer_note(PrefNav::Appearance, true, false),
            FooterNote::Unsaved
        );
        assert_eq!(
            footer_note(PrefNav::Editing, true, false),
            FooterNote::Unsaved
        );
        assert_eq!(
            footer_note(PrefNav::Appearance, false, false),
            FooterNote::ThemePreviews
        );
        assert_eq!(
            footer_note(PrefNav::Annotation, false, false),
            FooterNote::Nothing
        );
    }

    /// #2969: a keyboard-shortcuts write still running says Saving… on any
    /// page while nothing is unsaved; unsaved changes still take the pill.
    #[test]
    fn a_running_keymap_write_says_saving() {
        for &nav in PrefNav::ALL {
            assert_eq!(
                footer_note(nav, false, true),
                FooterNote::KeymapSaving,
                "{nav:?}"
            );
        }
        assert_eq!(
            footer_note(PrefNav::Keyboard, true, true),
            FooterNote::Unsaved
        );
    }

    /// #2627: Restore defaults is offered on every page with a draft except
    /// Keyboard. Rule Profiles, Distributor APIs and extension pages hold no
    /// draft, so they offer none.
    #[test]
    fn restore_defaults_is_offered_on_the_draft_pages_but_keyboard() {
        let without = [
            PrefNav::Keyboard,
            PrefNav::RuleProfiles,
            PrefNav::LibraryDistributors,
            PrefNav::Extension(0),
        ];
        for nav in without {
            assert!(!nav.restores_defaults(), "{nav:?}");
        }
        for &nav in PrefNav::ALL {
            if !without.contains(&nav) {
                assert!(nav.restores_defaults(), "{nav:?}");
            }
        }
    }

    /// Mockup row 148: the page says its edits save at once; unsaved changes
    /// of another page still take the footer.
    #[test]
    fn the_rule_profiles_page_says_it_saves_at_once() {
        assert_eq!(
            footer_note(PrefNav::RuleProfiles, false, false),
            FooterNote::RuleProfilesSave
        );
        assert_eq!(
            footer_note(PrefNav::RuleProfiles, true, false),
            FooterNote::Unsaved
        );
    }

    /// Mockup row 148: Rule Profiles edits save at once, so the footer
    /// offers Close there and Cancel on the draft pages.
    #[test]
    fn the_rule_profiles_footer_says_close_in_place_of_cancel() {
        let en = I18n::en_us();
        let (close, msg) = dismiss_button(PrefNav::RuleProfiles);
        assert_eq!(t!(en, close).into_string(), "Close");
        assert!(matches!(msg, PrefMsg::Close), "{msg:?}");
        for &nav in PrefNav::ALL {
            if nav != PrefNav::RuleProfiles {
                let (cancel, msg) = dismiss_button(nav);
                assert_eq!(cancel, ids::DIALOG_BUTTON_CANCEL, "{nav:?}");
                assert!(matches!(msg, PrefMsg::DiscardAndClose), "{nav:?}");
            }
        }
    }

    /// Mockup row 148: Close on Rule Profiles is the guarded close, so an
    /// unsaved draft of another page keeps the dialog open and is kept.
    #[test]
    fn the_rule_profiles_close_keeps_another_pages_unsaved_draft() {
        use crate::app::{Message, PreferencesMsg, Signex};
        let send = |app: &mut Signex, msg: PrefMsg| {
            let _ = app.update(Message::Preferences(PreferencesMsg::Inner(msg)));
        };
        let (mut app, _boot) = Signex::new();
        let _ = app.update(Message::Preferences(PreferencesMsg::Open));
        let wires = !app.ui_state.move_keeps_wires;
        send(&mut app, PrefMsg::DraftMoveKeepsWires(wires));
        send(&mut app, PrefMsg::Nav(PrefNav::RuleProfiles));
        assert!(app.ui_state.preferences_dirty);

        send(&mut app, dismiss_button(PrefNav::RuleProfiles).1);
        assert!(app.ui_state.preferences_open);
        assert_eq!(app.ui_state.preferences_draft_move_keeps_wires, wires);
        assert!(app.ui_state.preferences_dirty);
    }

    #[test]
    fn the_nav_and_its_rows_match_the_mock() {
        let scale = TextScale::DEFAULT;
        let (nav_w, row_h, dot) = (
            nav_width(scale),
            nav_row_height(scale),
            dirty_dot_side(scale),
        );
        for (got, mock) in [(nav_w, 216.0), (row_h, 28.0), (dot, 6.0)] {
            assert!((got - mock).abs() < 1e-3, "{got} != {mock}");
        }
    }

    /// #4084: the nav's lengths follow the text size.
    #[test]
    fn the_nav_grows_with_the_text_size() {
        let (base, large) = (TextScale::DEFAULT, crate::text_size::scale_for_px(16));
        assert!(nav_width(large) > nav_width(base));
        assert!(nav_row_height(large) > nav_row_height(base));
        assert!(footer_pill_height(large) > footer_pill_height(base));
    }
}
