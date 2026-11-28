//! #3245 guard: selection states and count/status chips never paint the
//! copper wash (`accent_soft` / `accent_soft_ink`).
//!
//! Two halves. The first resolves every shared selection and chip style, in
//! every built-in theme under both Selected-option looks, and checks it
//! against the copper pair. The second reads the production source of the
//! chrome crates and pins where the copper wash may still be read, so a
//! chip, row, tab, cell, tree, segment or badge builder that reaches for it
//! again fails here. Where copper stays, and why: `docs/DECISIONS.md`,
//! 2026-11-28 (#3245).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use iced::{Background, Color, Theme};
use signex_types::theme::{SelectedSegmentLook, ThemeId, ThemeTokens, theme_tokens};
use signex_widgets::compact_group::CompactGroupStyle;
use signex_widgets::constraint_grid::GridStyle;
use signex_widgets::flow_progress::FlowProgressStyle;
use signex_widgets::stat_tiles::StatTileStyle;
use signex_widgets::{button, checkbox, theme_ext};

use crate::styles::selected_look::with_selected_look;
use crate::styles::tokens::{ResolvedTokens, resolve};
use crate::styles::{PillTone, pill_colors};

const LOOKS: [SelectedSegmentLook; 2] = [SelectedSegmentLook::Neutral, SelectedSegmentLook::Accent];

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
        // Count and status pills and badges.
        let (fill, ink) = pill_colors(&t, PillTone::Neutral);
        checked.push((at("neutral pill"), fill));
        checked.push((at("neutral pill ink"), ink));
        // Widget styles that copy the colour.
        let grid = GridStyle::from_tokens(&t, 12.0);
        checked.push((at("grid selected row/cell"), grid.selected));
        checked.push((
            at("compact group row"),
            CompactGroupStyle::from_tokens(&t, 12.0).selected,
        ));
        checked.push((at("stat tile on"), StatTileStyle::from_tokens(&t).on_fill));
        let flow = FlowProgressStyle::from_tokens(&t, 12.0);
        checked.push((at("running stage"), flow.chip_neutral));
        // A ChipStyle builder.
        let chip = crate::panels::unions::chip_style(&t);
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

/// Production lines that may read the copper wash, per file, relative to
/// `crates/`. Each count is the number of lines naming `accent_soft`.
const COPPER_READERS: &[(&str, usize, &str)] = &[
    ("signex-widgets/src/theme_ext.rs", 6, "the token helpers"),
    (
        "signex-widgets/src/constraint_grid/style.rs",
        1,
        "inline editor text selection",
    ),
    ("signex-app/src/styles/tokens.rs", 4, "ResolvedTokens"),
    (
        "signex-app/src/styles/graphite.rs",
        1,
        "PillTone::Accent, the dialog icon tiles",
    ),
    ("signex-app/src/styles/mod.rs", 1, "dock drop-zone wash"),
    (
        "signex-app/src/app/view/overlays/dock_zones.rs",
        1,
        "dock target name chip",
    ),
    (
        "signex-app/src/app/view/overlays/text_edit.rs",
        2,
        "text selection, focus ring",
    ),
    (
        "signex-app/src/app/rules_tab/view/grid_toolbar.rs",
        1,
        "search field text selection",
    ),
    (
        "signex-app/src/app/view/dialogs/sheet_sync.rs",
        1,
        "legend of the canvas's renamed ink",
    ),
    (
        "signex-app/src/panels/footprint_editor_properties/pad/header.rs",
        1,
        "text-action hover",
    ),
    (
        "signex-app/src/panels/footprint_editor_properties/body/header.rs",
        1,
        "text-action hover",
    ),
    (
        "signex-app/src/canvas/graphite.rs",
        3,
        "schematic selection halo (out of #3245)",
    ),
    (
        "signex-app/src/schematic_runtime/selection.rs",
        1,
        "schematic selection halo",
    ),
    (
        "chrome-catalog/src/graphite_tokens.rs",
        2,
        "the token listing",
    ),
];

/// The lines of `source` before its inline `#[cfg(test)] mod … {` block.
fn production(source: &str) -> impl Iterator<Item = &str> {
    let lines: Vec<&str> = source.lines().collect();
    let end = lines
        .windows(2)
        .position(|w| {
            w[0].trim() == "#[cfg(test)]" && w[1].starts_with("mod ") && w[1].ends_with('{')
        })
        .unwrap_or(lines.len());
    lines.into_iter().take(end)
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn is_test_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name == "tests.rs" || name.ends_with("_tests.rs")
}

#[test]
fn only_the_kept_copper_uses_read_the_copper_wash() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    for krate in ["signex-app", "signex-widgets", "chrome-catalog"] {
        let mut files = Vec::new();
        rust_files(&crates.join(krate).join("src"), &mut files);
        for path in files.iter().filter(|p| !is_test_file(p)) {
            let source = std::fs::read_to_string(path).expect("a readable source file");
            let count = production(&source)
                .filter(|line| line.contains("accent_soft"))
                .count();
            if count > 0 {
                let rel = path.strip_prefix(&crates).expect("under crates/");
                found.insert(rel.to_string_lossy().replace('\\', "/"), count);
            }
        }
    }
    let allowed: BTreeMap<String, usize> = COPPER_READERS
        .iter()
        .map(|(path, count, _)| ((*path).to_string(), *count))
        .collect();
    assert_eq!(
        found, allowed,
        "a selection, chip or badge style reads the copper wash; selection states take \
         `selected` and count/status chips `chip_neutral` (#3245)"
    );
}
