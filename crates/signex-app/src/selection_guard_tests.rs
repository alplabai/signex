//! #3245 guard: selection states and count/status chips never paint the
//! copper wash (`accent_soft` / `accent_soft_ink`), and text on a selected
//! fill stays readable.
//!
//! These tests resolve every shared selection and chip style, in every
//! built-in theme under both Selected-option looks. The builders private to
//! their slices are guarded structurally by the `no-copper-wash` ast-grep
//! rule (`ast-grep/rules/no-copper-wash.yml`), which bans reading the copper
//! wash outside the kept uses. Where copper stays, and why:
//! `docs/DECISIONS.md`, 2026-11-28 (#3245).

use iced::{Background, Color, Theme};
use signex_types::theme::{SelectedSegmentLook, ThemeId, ThemeTokens, theme_tokens};
use signex_widgets::compact_group::CompactGroupStyle;
use signex_widgets::constraint_grid::GridStyle;
use signex_widgets::flow_progress::FlowProgressStyle;
use signex_widgets::stat_tiles::StatTileStyle;
use signex_widgets::{button, checkbox, theme_ext};

use crate::styles::selected_look::with_selected_look;
use crate::styles::tokens::{
    MIN_GLYPH_CONTRAST, MIN_TEXT_CONTRAST, ResolvedTokens, composite_over, contrast_ratio, resolve,
    status_on_selected,
};
use crate::styles::{PillTone, pill_colors, ti};

const LOOKS: [SelectedSegmentLook; 2] = [SelectedSegmentLook::Neutral, SelectedSegmentLook::Accent];

/// The least contrast of secondary text (`selected_ink_muted`) on a neutral
/// `selected` fill; on the accent fill it must reach text contrast.
///
/// 3:1, not 4.5:1, because the muted ink is the de-emphasis step: it carries
/// captions, file names, counts and chevrons that qualify the row's main
/// text (which `selected_ink` keeps at 4.5:1), the role `ink3` / `ink4` have
/// on an unselected row. It is the WCAG floor for non-text marks, and the
/// floor `panels::contrast_tests` holds the ERC detail line to on `selected`.
/// Raising it to 4.5 would make the muted ink the full ink and lose the step.
const MIN_MUTED_CONTRAST: f32 = 3.0;

/// Every built-in theme under both looks: its tokens and the iced theme the
/// form controls read, as the app builds them.
fn cases() -> Vec<(ThemeId, SelectedSegmentLook, ThemeTokens, Theme)> {
    let mut out = Vec::new();
    for &id in ThemeId::BUILTINS {
        for look in LOOKS {
            let theme = with_selected_look(crate::app::Signex::id_to_iced_theme(id), look);
            out.push((id, look, look.apply(id, theme_tokens(id)), theme));
        }
    }
    out
}

/// Fails when `colour` is the copper wash or its ink.
fn assert_not_copper(what: &str, colour: Color, r: &ResolvedTokens) {
    assert_ne!(colour, r.accent_soft, "{what} is the copper wash");
    assert_ne!(colour, r.accent_soft_ink, "{what} is the copper wash ink");
}

fn background(style_background: Option<Background>) -> Option<Color> {
    match style_background {
        Some(Background::Color(c)) => Some(c),
        _ => None,
    }
}

#[test]
fn no_selection_or_chip_style_resolves_to_the_copper_wash() {
    for (id, look, t, theme) in cases() {
        let r = resolve(&t);
        let at = |what: &str| format!("{id:?} {look:?}: {what}");
        let mut checked: Vec<(String, Color)> = vec![
            (at("selected"), r.selected),
            (at("selected_ink"), r.selected_ink),
            (at("selected_ink_muted"), r.selected_ink_muted),
            (at("selected_hover"), r.selected_hover),
            (at("chip_neutral"), r.chip_neutral),
            (at("chip_neutral_ink"), r.chip_neutral_ink),
            (at("widgets selected"), theme_ext::selected(&t)),
            (at("widgets selected_ink"), theme_ext::selected_ink(&t)),
            (at("widgets selected_hover"), theme_ext::selected_hover(&t)),
            (at("widgets chip_neutral"), theme_ext::chip_neutral(&t)),
            (
                at("widgets chip_neutral_ink"),
                theme_ext::chip_neutral_ink(&t),
            ),
        ];
        // Segmented controls.
        let seg = r.segmented(12.0);
        checked.push((at("segment fill"), seg.active_fill));
        checked.push((at("segment ink"), seg.active_ink));
        // Every pill tone: count, status and kind pills and tiles.
        for tone in [
            PillTone::Neutral,
            PillTone::Ok,
            PillTone::Warn,
            PillTone::Err,
            PillTone::Info,
        ] {
            let (fill, ink) = pill_colors(&t, tone);
            checked.push((at(&format!("{tone:?} pill")), fill));
            checked.push((at(&format!("{tone:?} pill ink")), ink));
        }
        // Tree and list rows.
        let tree = crate::panels::graphite::tree_style(&t);
        checked.push((at("tree row"), tree.selected_fill));
        checked.push((at("tree row ink"), tree.selected_ink));
        checked.push((
            at("list row"),
            crate::panels::graphite::selected_row_fill(&t),
        ));
        // Widget styles that copy the colour.
        let grid = GridStyle::from_tokens(&t, 12.0);
        checked.push((at("grid selected row/cell"), grid.selected));
        checked.push((at("grid selected ink"), grid.selected_ink));
        let group = CompactGroupStyle::from_tokens(&t, 12.0);
        checked.push((at("compact group row"), group.selected));
        checked.push((at("compact group ink"), group.selected_ink));
        let tiles = StatTileStyle::from_tokens(&t);
        checked.push((at("stat tile on"), tiles.on_fill));
        checked.push((at("stat tile on ink"), tiles.on_ink));
        let flow = FlowProgressStyle::from_tokens(&t, 12.0);
        checked.push((at("running stage"), flow.chip_neutral));
        // A ChipStyle builder.
        let chip = crate::styles::chip_style(&t);
        checked.push((at("filter chip on"), chip.on_fill));
        checked.push((at("filter chip on ink"), chip.on_ink));
        // The form controls, which read the look from the theme.
        let tile = crate::panels::form_look::option_tile(true)(&theme, button::Status::Active);
        checked.extend(background(tile.background).map(|c| (at("option tile"), c)));
        checked.push((at("option tile ink"), tile.text_color));
        let hovered = crate::panels::form_look::ghost_button(&theme, button::Status::Hovered);
        checked.extend(background(hovered.background).map(|c| (at("ghost hover"), c)));
        let mixed = crate::panels::form_look::mixed_checkbox_style(
            &theme,
            checkbox::Status::Active { is_checked: true },
        );
        if let Background::Color(c) = mixed.background {
            checked.push((at("mixed box"), c));
        }
        checked.push((at("mixed box ink"), mixed.icon_color));
        // The shared list-row button (pcb nets, pairs, pours, net classes,
        // polygons, variant pickers).
        let row = crate::styles::hover_row(&t, true)(&theme, button::Status::Active);
        checked.extend(background(row.background).map(|c| (at("hover_row selected"), c)));
        checked.push((at("hover_row selected ink"), row.text_color));
        assert_eq!(
            background(row.background),
            Some(r.selected),
            "{id:?} {look:?}"
        );
        assert_eq!(row.text_color, r.selected_ink, "{id:?} {look:?}");
        assert_ne!(
            background(row.background),
            Some(crate::styles::tokens::selection_tint(&t)),
            "{id:?} {look:?}: the text-selection tint"
        );
        // An edge bar beside the fill: copper under Neutral, the ink under
        // Accent.
        let bar = crate::styles::tokens::mark_on_selected(&t, r.accent_text);
        let want = match look {
            SelectedSegmentLook::Neutral => r.accent_text,
            SelectedSegmentLook::Accent => r.selected_ink,
        };
        assert_eq!(bar, want, "{id:?} {look:?}: edge bar");
        for (what, colour) in &checked {
            assert_not_copper(what, *colour, &r);
        }
        // The form controls take the same `selected` as the panels.
        assert_eq!(
            background(tile.background),
            Some(r.selected),
            "{id:?} {look:?}"
        );
        assert_eq!(
            mixed.background,
            Background::Color(r.selected),
            "{id:?} {look:?}"
        );
    }
}

/// Text on the `selected` fill reads: `selected_ink` at text contrast (4.5)
/// in every theme and under both looks, `selected_ink_muted` at 3:1 on a
/// neutral fill and at 4.5:1 on the accent fill (where it is the ink), and
/// every style that copies the inks takes those two.
#[test]
fn text_on_the_selected_fill_is_readable() {
    for (id, look, t, _) in cases() {
        let r = resolve(&t);
        let what = format!("{id:?} {look:?}");
        let ink = contrast_ratio(r.selected_ink, r.selected);
        assert!(ink >= MIN_TEXT_CONTRAST, "{what}: selected_ink {ink:.2}");
        let muted = contrast_ratio(composite_over(r.selected_ink_muted, r.selected), r.selected);
        // Neutral fills keep a lighter muted ink well above 3:1; on the
        // accent fill the muted ink is the full ink, at text contrast.
        let floor = match look {
            SelectedSegmentLook::Neutral => MIN_MUTED_CONTRAST,
            SelectedSegmentLook::Accent => MIN_TEXT_CONTRAST,
        };
        assert!(muted >= floor, "{what}: selected_ink_muted {muted:.2}");
        if look == SelectedSegmentLook::Accent {
            assert_eq!(r.selected_ink_muted, r.selected_ink, "{what}");
        }
        let grid = GridStyle::from_tokens(&t, 12.0);
        assert_eq!(
            (grid.selected_ink, grid.selected_ink_muted),
            (r.selected_ink, r.selected_ink_muted)
        );
        let on = grid.on_selected();
        assert_eq!(
            (on.ink, on.muted_ink, on.faint_ink),
            (r.selected_ink, r.selected_ink_muted, r.selected_ink_muted)
        );
        let tiles = StatTileStyle::from_tokens(&t);
        assert_eq!(
            (tiles.on_ink, tiles.on_caption),
            (r.selected_ink, r.selected_ink_muted)
        );
        let group = CompactGroupStyle::from_tokens(&t, 12.0);
        assert_eq!(
            (group.selected_ink, group.selected_ink_muted),
            (r.selected_ink, r.selected_ink_muted)
        );
        assert_eq!(
            crate::panels::graphite::selected_row_inks(&t),
            (r.selected_ink, r.selected_ink_muted)
        );
    }
}

/// A status colour on the `selected` fill (a problem sheet, an out-of-band
/// delta, a failed command, an ERC severity letter) reads: the colour it
/// keeps, or the ink it falls back to, reaches 4.5:1 as text and 3:1 as a
/// state glyph. A status colour that already reads is kept.
#[test]
fn a_status_colour_on_the_selected_fill_reads() {
    for (id, look, t, _) in cases() {
        let r = resolve(&t);
        let statuses = [
            ("error", ti(t.error)),
            ("warning", ti(t.warning)),
            ("success", ti(t.success)),
            ("info", r.info),
        ];
        for (name, status) in statuses {
            let what = format!("{id:?} {look:?} {name}");
            for (kind, min) in [("text", MIN_TEXT_CONTRAST), ("glyph", MIN_GLYPH_CONTRAST)] {
                let chosen = status_on_selected(status, &t, min);
                let ratio = contrast_ratio(chosen, r.selected);
                assert!(ratio >= min, "{what} {kind}: {ratio:.2} < {min}");
                if contrast_ratio(status, r.selected) >= min {
                    assert_eq!(chosen, status, "{what} {kind}: a readable status is kept");
                } else {
                    assert_eq!(
                        chosen, r.selected_ink,
                        "{what} {kind}: falls back to the ink"
                    );
                }
            }
        }
        // The compact group's out-of-band delta takes the same rule.
        let group = CompactGroupStyle::from_tokens(&t, 12.0);
        assert_eq!(
            group.selected_err,
            status_on_selected(ti(t.error), &t, MIN_TEXT_CONTRAST),
            "{id:?} {look:?}"
        );
    }
}

/// Mockup T2: a chosen option tile is the selected fill with a neutral
/// `ink4` hairline; the copper accent stays on radio dots, in Graphite
/// Light and Dark.
#[test]
fn a_chosen_option_tile_has_a_neutral_hairline_not_the_accent() {
    use crate::panels::form_look::{FormLook, option_tile};
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let theme = crate::app::Signex::id_to_iced_theme(id);
        let look = FormLook::of(&theme);
        let on = option_tile(true)(&theme, button::Status::Active);
        assert_eq!(on.border.color, look.ink4, "{id:?}");
        assert_ne!(on.border.color, look.accent, "{id:?}");
        assert_eq!(
            on.background,
            Some(Background::Color(look.selected)),
            "{id:?}"
        );
        let off = option_tile(false)(&theme, button::Status::Active);
        assert_eq!(off.border.color, look.line, "{id:?}");
    }
}
