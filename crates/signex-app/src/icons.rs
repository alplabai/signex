//! Central icon registry with runtime theme-aware tinting.
//!
//! Design
//! ------
//! There is **one canonical SVG tree** at `assets/icons/…`. Every accent
//! path in those SVGs uses the Signex brand amber `#f59e0b` as a
//! sentinel colour. At fetch time the sentinel is string-replaced with
//! the current theme's accent hex and the resulting bytes are handed to
//! `iced::widget::svg::Handle::from_memory`, which de-duplicates by
//! content hash — so repeat renders of the same (icon, theme) pair reuse
//! the GPU texture cache and the replace cost is paid once.
//!
//! For themes that only change the **accent colour**, no icon copy is
//! needed: the `canonical_icon!` macro expands to a tint-only lookup.
//!
//! For a theme that needs a genuinely **different shape** for a specific
//! icon (logo-style, brand-dependent glyph, …), hand-write the function
//! with an explicit match arm that pulls from a per-theme override
//! directory. Example:
//!
//! ```ignore
//! pub fn icon_logo(theme: ThemeId) -> svg::Handle {
//!     match theme {
//!         ThemeId::GraphiteDark => {
//!             // Shape override — a pre-tinted SVG with different strokes.
//!             svg::Handle::from_memory(
//!                 include_bytes!("../assets/icons/alplab/logo.svg").as_slice(),
//!             )
//!         }
//!         _ => canonical("logo.svg", theme),
//!     }
//! }
//! ```
//!
//! The reserved `assets/icons/alplab/` tree exists as a pre-tinted
//! starting point for authoring such overrides.

use iced::widget::svg;
use signex_types::theme::{ThemeId, theme_tokens};

/// The Signex brand amber. Any accent path in a canonical SVG that is
/// coloured with this literal hex gets replaced at load time by the
/// active theme's accent. Keeping the sentinel equal to the default
/// theme's accent means the canonical tree also reads correctly in
/// design tools like Figma with no runtime processing.
const ACCENT_SENTINEL: &str = "#f59e0b";

/// Build the theme accent as a lowercase `#rrggbb` literal so the
/// bytewise string replace lines up with the sentinel.
fn accent_hex(theme: ThemeId) -> String {
    let c = theme_tokens(theme).accent;
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// Swap the sentinel hex for the theme accent and hand the bytes to
/// iced. When the theme accent already equals the sentinel (Signex
/// default) the canonical bytes go straight through — no allocation.
fn tinted_handle(path: &'static str, canonical: &'static [u8], theme: ThemeId) -> svg::Handle {
    // Memoised per (icon, theme): the icon constructors run every frame
    // from the active bar, dropdowns, dock and chrome, and the rebuild
    // below allocates and hashes the bytes. The key is the address of
    // the asset's `$path` literal (exact: one entry per declared icon),
    // not the bytes' address, which the compiler may merge for identical
    // files.
    let key = (path, theme);
    if let Some(handle) = HANDLE_CACHE.with(|cache| cache.borrow().get(&key).cloned()) {
        return handle;
    }
    let handle = build_tinted_handle(canonical, theme);
    HANDLE_CACHE.with(|cache| cache.borrow_mut().insert(key, handle.clone()));
    handle
}

thread_local! {
    /// Built handles keyed by (asset path, theme).
    /// Bounded by icon count × theme count, so it never needs eviction.
    /// Correct only while a theme's accent is fixed at runtime; if icons
    /// are ever tinted from a user-editable custom theme, key on the
    /// accent instead of the `ThemeId`.
    static HANDLE_CACHE: std::cell::RefCell<
        std::collections::HashMap<(&'static str, ThemeId), svg::Handle>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
}

fn build_tinted_handle(canonical: &'static [u8], theme: ThemeId) -> svg::Handle {
    let accent = accent_hex(theme);
    if accent == ACCENT_SENTINEL {
        return svg::Handle::from_memory(canonical);
    }
    // SVGs are tiny (100–400 bytes each) and always valid UTF-8; the
    // result is cached by `tinted_handle`, so this runs once per
    // (icon, theme) pair.
    let tinted = std::str::from_utf8(canonical)
        .unwrap_or("")
        .replace(ACCENT_SENTINEL, &accent);
    svg::Handle::from_memory(tinted.into_bytes())
}

thread_local! {
    /// Handles of untinted glyph assets, keyed by the address and length of
    /// their `'static` bytes. Bounded by the number of glyph assets.
    static GLYPH_CACHE: std::cell::RefCell<
        std::collections::HashMap<(usize, usize), svg::Handle>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// The handle of a monochrome glyph asset that its caller tints with an
/// ink (`svg::Style::color`), built once. `Handle::from_memory` hashes the
/// bytes on every call, which a view would otherwise pay on every frame.
pub fn static_glyph(bytes: &'static [u8]) -> svg::Handle {
    let key = (bytes.as_ptr() as usize, bytes.len());
    if let Some(handle) = GLYPH_CACHE.with(|cache| cache.borrow().get(&key).cloned()) {
        return handle;
    }
    let handle = svg::Handle::from_memory(bytes);
    GLYPH_CACHE.with(|cache| cache.borrow_mut().insert(key, handle.clone()));
    handle
}

#[cfg(test)]
fn handle_cache_len() -> usize {
    HANDLE_CACHE.with(|cache| cache.borrow().len())
}

/// Emit a `pub fn <name>(ThemeId) -> svg::Handle` that resolves to the
/// canonical SVG at the given asset-relative path, tinted to the
/// theme's accent.
macro_rules! canonical_icon {
    ($name:ident, $path:literal) => {
        pub fn $name(theme: ThemeId) -> svg::Handle {
            static BYTES: &[u8] = include_bytes!(concat!("../assets/icons/", $path));
            tinted_handle($path, BYTES, theme)
        }
    };
}

/// Like [`canonical_icon`], but Graphite themes get the monochrome stroke
/// glyph from `assets/icons/active_bar/graphite/`; the Active Bar widget
/// tints it with the ink token.
macro_rules! bar_icon {
    ($name:ident, $path:literal, $graphite:literal) => {
        pub fn $name(theme: ThemeId) -> svg::Handle {
            if matches!(theme, ThemeId::GraphiteLight | ThemeId::GraphiteDark) {
                static GRAPHITE: &[u8] = include_bytes!(concat!("../assets/icons/", $graphite));
                return tinted_handle($graphite, GRAPHITE, theme);
            }
            static BYTES: &[u8] = include_bytes!(concat!("../assets/icons/", $path));
            tinted_handle($path, BYTES, theme)
        }
    };
}

// ─── Flat top-level (active-bar, dock, and shape_* shapes) ─────────

bar_icon!(icon_align, "align.svg", "active_bar/graphite/align.svg");
bar_icon!(
    icon_board_sketch,
    "dropdown/rect.svg",
    "active_bar/graphite/board_sketch.svg"
);
bar_icon!(
    icon_chevron_45,
    "chevron_45.svg",
    "active_bar/graphite/chevron.svg"
);
canonical_icon!(icon_close, "close.svg");
canonical_icon!(icon_plus, "chrome/plus.svg");
canonical_icon!(icon_undo, "chrome/undo.svg");
canonical_icon!(icon_redo, "chrome/redo.svg");
canonical_icon!(icon_collapse_down, "collapse_down.svg");
canonical_icon!(icon_collapse_left, "collapse_left.svg");
canonical_icon!(icon_collapse_right, "collapse_right.svg");
canonical_icon!(icon_component, "component.svg");
bar_icon!(
    icon_directives,
    "directives.svg",
    "active_bar/graphite/directives.svg"
);
canonical_icon!(icon_expand_left, "expand_left.svg");
canonical_icon!(icon_expand_right, "expand_right.svg");
bar_icon!(icon_filter, "filter.svg", "active_bar/graphite/filter.svg");
bar_icon!(
    icon_harness,
    "harness.svg",
    "active_bar/graphite/harness.svg"
);
bar_icon!(icon_move, "move.svg", "active_bar/graphite/move.svg");
bar_icon!(
    icon_netcolor,
    "netcolor.svg",
    "active_bar/graphite/netcolor.svg"
);
bar_icon!(icon_port, "port.svg", "active_bar/graphite/port.svg");
bar_icon!(icon_power, "power.svg", "active_bar/graphite/power.svg");
bar_icon!(
    icon_power_rail,
    "dropdown/vcc.svg",
    "active_bar/graphite/power_rail.svg"
);
bar_icon!(icon_select, "select.svg", "active_bar/graphite/select.svg");
canonical_icon!(icon_shape_arc, "shape_arc.svg");
canonical_icon!(icon_shape_circle, "shape_circle.svg");
canonical_icon!(icon_shape_line, "shape_line.svg");
canonical_icon!(icon_shape_polygon, "shape_polygon.svg");
canonical_icon!(icon_shape_rect, "shape_rect.svg");
bar_icon!(icon_shapes, "shapes.svg", "active_bar/graphite/shapes.svg");
bar_icon!(
    icon_sheetsym,
    "sheetsym.svg",
    "active_bar/graphite/sheetsym.svg"
);
bar_icon!(icon_text, "text.svg", "active_bar/graphite/text.svg");
bar_icon!(icon_wire, "wire.svg", "active_bar/graphite/wire.svg");

// ─── Chrome (window controls, search, the Help cards) ──────────────

canonical_icon!(icon_chrome_arrow_up, "chrome/arrow_up.svg");
canonical_icon!(icon_chrome_arrow_down, "chrome/arrow_down.svg");
canonical_icon!(icon_chrome_trash, "chrome/trash.svg");
canonical_icon!(icon_chrome_sliders, "chrome/sliders.svg");
canonical_icon!(icon_chrome_info, "chrome/info.svg");
canonical_icon!(icon_chrome_lock, "chrome/lock.svg");
canonical_icon!(icon_chrome_lock_mixed, "chrome/lock_mixed.svg");
canonical_icon!(icon_chrome_more, "chrome/more.svg");
canonical_icon!(icon_chrome_copy, "chrome/copy.svg");
canonical_icon!(icon_chrome_external_link, "chrome/external_link.svg");
canonical_icon!(icon_chrome_hand, "chrome/hand.svg");
canonical_icon!(icon_chrome_keyboard, "chrome/keyboard.svg");
canonical_icon!(icon_chrome_mouse, "chrome/mouse.svg");
canonical_icon!(icon_chrome_search, "chrome/search.svg");
canonical_icon!(icon_chrome_window_close, "chrome/window_close.svg");
canonical_icon!(icon_chrome_window_max, "chrome/window_max.svg");
canonical_icon!(icon_chrome_window_min, "chrome/window_min.svg");
// The status bar's Panels button and the open mark in its panel list.
canonical_icon!(icon_chrome_check, "chrome/check.svg");
canonical_icon!(icon_chrome_panels, "chrome/panels.svg");
// The net colour chooser's Custom… button (mockup row 71).
canonical_icon!(icon_chrome_palette, "chrome/palette.svg");
// Library Browser header, uncommitted banner, ⋯ menu (`icon_chrome_more`,
// above); component editor footer (mockup rows 118 and 128). Monochrome; the
// view tints them with an ink token.
canonical_icon!(icon_chrome_git, "chrome/git.svg");
canonical_icon!(icon_chrome_library, "chrome/library.svg");
canonical_icon!(icon_chrome_refresh, "chrome/refresh.svg");
// The Snippets panel's Collapse all (mockup row 212).
canonical_icon!(icon_chrome_collapse, "chrome/collapse.svg");
// The canvas Home View button (mockup row 194); tinted with an ink token.
canonical_icon!(icon_chrome_home, "chrome/home.svg");
// The Components tools' Filter and Columns buttons (mockup row 52 `.tbtn`).
canonical_icon!(icon_chrome_filter, "chrome/filter.svg");
canonical_icon!(icon_chrome_columns, "chrome/columns.svg");
// The Gerber Viewer's Measure button (mockup row 193c); tinted with an ink token.
canonical_icon!(icon_chrome_ruler, "chrome/ruler.svg");

// ─── Dropdown (active-bar group menus) ─────────────────────────────

canonical_icon!(icon_dd_align_bottom, "dropdown/align_bottom.svg");
canonical_icon!(icon_dd_align_grid, "dropdown/align_grid.svg");
canonical_icon!(icon_dd_align_hcenter, "dropdown/align_hcenter.svg");
canonical_icon!(icon_dd_align_left, "dropdown/align_left.svg");
canonical_icon!(icon_dd_align_right, "dropdown/align_right.svg");
canonical_icon!(icon_dd_align_top, "dropdown/align_top.svg");
canonical_icon!(icon_dd_align_menu, "dropdown/align_menu.svg");
canonical_icon!(icon_dd_align_vcenter, "dropdown/align_vcenter.svg");
canonical_icon!(icon_dd_arc, "dropdown/arc.svg");
canonical_icon!(icon_dd_elliptical_arc, "dropdown/elliptical_arc.svg");
canonical_icon!(icon_dd_bezier, "dropdown/bezier.svg");
canonical_icon!(icon_dd_table, "dropdown/table.svg");
canonical_icon!(icon_dd_blanket, "dropdown/blanket.svg");
canonical_icon!(icon_dd_bring_front, "dropdown/bring_front.svg");
canonical_icon!(icon_dd_bring_front_of, "dropdown/bring_front_of.svg");
// The Wiring rows draw the mockup's Active Bar glyphs on Graphite (#3474).
bar_icon!(
    icon_dd_bus,
    "dropdown/bus.svg",
    "active_bar/graphite/bus.svg"
);
bar_icon!(
    icon_dd_bus_entry,
    "dropdown/bus_entry.svg",
    "active_bar/graphite/bus_entry.svg"
);
canonical_icon!(icon_dd_circle, "dropdown/circle.svg");
canonical_icon!(icon_dd_clear_filter, "dropdown/clear_filter.svg");
canonical_icon!(icon_dd_comment, "dropdown/comment.svg");
canonical_icon!(icon_dd_copy, "dropdown/copy.svg");
canonical_icon!(icon_dd_cross_probe, "dropdown/cross_probe.svg");
canonical_icon!(icon_dd_cut, "dropdown/cut.svg");
canonical_icon!(icon_dd_delete, "dropdown/delete.svg");
canonical_icon!(icon_dd_device_sheet, "dropdown/device_sheet.svg");
canonical_icon!(icon_dd_diff_pair, "dropdown/diff_pair.svg");
canonical_icon!(icon_dd_dist_horiz, "dropdown/dist_horiz.svg");
canonical_icon!(icon_dd_dist_vert, "dropdown/dist_vert.svg");
canonical_icon!(icon_dd_drag, "dropdown/drag.svg");
canonical_icon!(icon_dd_drag_sel, "dropdown/drag_sel.svg");
canonical_icon!(icon_dd_ellipse, "dropdown/ellipse.svg");
canonical_icon!(icon_dd_find_similar, "dropdown/find_similar.svg");
canonical_icon!(icon_dd_flip_x, "dropdown/flip_x.svg");
canonical_icon!(icon_dd_flip_y, "dropdown/flip_y.svg");
canonical_icon!(icon_dd_gnd, "dropdown/gnd.svg");
canonical_icon!(icon_dd_graphic, "dropdown/graphic.svg");
canonical_icon!(icon_dd_harness, "dropdown/harness.svg");
canonical_icon!(icon_dd_harness_conn, "dropdown/harness_conn.svg");
canonical_icon!(icon_dd_harness_entry, "dropdown/harness_entry.svg");
canonical_icon!(icon_dd_line, "dropdown/line.svg");
canonical_icon!(icon_dd_move, "dropdown/move.svg");
canonical_icon!(icon_dd_move_sel, "dropdown/move_sel.svg");
canonical_icon!(icon_dd_move_to_front, "dropdown/move_to_front.svg");
canonical_icon!(icon_dd_move_xy, "dropdown/move_xy.svg");
canonical_icon!(icon_dd_net_color_clear, "dropdown/net_color_clear.svg");
canonical_icon!(
    icon_dd_net_color_clear_all,
    "dropdown/net_color_clear_all.svg"
);
canonical_icon!(icon_dd_net_color_custom, "dropdown/net_color_custom.svg");
bar_icon!(
    icon_dd_junction,
    "dropdown/junction.svg",
    "active_bar/graphite/junction.svg"
);
bar_icon!(
    icon_dd_net_label,
    "dropdown/net_label.svg",
    "active_bar/graphite/net_label.svg"
);
canonical_icon!(icon_dd_no_erc, "dropdown/no_erc.svg");
canonical_icon!(icon_dd_note, "dropdown/note.svg");
canonical_icon!(icon_dd_off_sheet, "dropdown/off_sheet.svg");
canonical_icon!(icon_dd_open_child_sheet, "dropdown/open_child_sheet.svg");
canonical_icon!(icon_dd_param_set, "dropdown/param_set.svg");
canonical_icon!(icon_dd_part_actions, "dropdown/part_actions.svg");
canonical_icon!(icon_dd_paste, "dropdown/paste.svg");
canonical_icon!(icon_dd_pie, "dropdown/pie.svg");
canonical_icon!(icon_dd_pin_mapping, "dropdown/pin_mapping.svg");
canonical_icon!(icon_dd_place_menu, "dropdown/place.svg");
canonical_icon!(icon_dd_polygon, "dropdown/polygon.svg");
canonical_icon!(icon_dd_port, "dropdown/port.svg");
canonical_icon!(icon_dd_preferences, "dropdown/preferences.svg");
canonical_icon!(icon_dd_properties, "dropdown/properties.svg");
canonical_icon!(icon_dd_pwr_arrow, "dropdown/pwr_arrow.svg");
canonical_icon!(icon_dd_pwr_bar, "dropdown/pwr_bar.svg");
canonical_icon!(icon_dd_pwr_chassis, "dropdown/pwr_chassis.svg");
canonical_icon!(icon_dd_pwr_circle, "dropdown/pwr_circle.svg");
canonical_icon!(icon_dd_pwr_earth, "dropdown/pwr_earth.svg");
canonical_icon!(icon_dd_pwr_minus5, "dropdown/pwr_minus5.svg");
canonical_icon!(icon_dd_pwr_plus12, "dropdown/pwr_plus12.svg");
canonical_icon!(icon_dd_pwr_plus5, "dropdown/pwr_plus5.svg");
canonical_icon!(icon_dd_pwr_signal_gnd, "dropdown/pwr_signal_gnd.svg");
canonical_icon!(icon_dd_pwr_wave, "dropdown/pwr_wave.svg");
canonical_icon!(icon_dd_rect, "dropdown/rect.svg");
canonical_icon!(icon_dd_references, "dropdown/references.svg");
canonical_icon!(icon_dd_reuse_block, "dropdown/reuse_block.svg");
canonical_icon!(icon_dd_rotate, "dropdown/rotate.svg");
canonical_icon!(icon_dd_rotate_cw, "dropdown/rotate_cw.svg");
canonical_icon!(icon_dd_round_rect, "dropdown/round_rect.svg");
canonical_icon!(icon_dd_select_all, "dropdown/select_all.svg");
canonical_icon!(icon_dd_select_connection, "dropdown/select_connection.svg");
canonical_icon!(icon_dd_select_inside, "dropdown/select_inside.svg");
canonical_icon!(icon_dd_select_lasso, "dropdown/select_lasso.svg");
canonical_icon!(icon_dd_select_outside, "dropdown/select_outside.svg");
canonical_icon!(icon_dd_select_toggle, "dropdown/select_toggle.svg");
canonical_icon!(
    icon_dd_select_touching_line,
    "dropdown/select_touching_line.svg"
);
canonical_icon!(
    icon_dd_select_touching_rect,
    "dropdown/select_touching_rect.svg"
);
canonical_icon!(icon_dd_send_back, "dropdown/send_back.svg");
canonical_icon!(icon_dd_send_back_of, "dropdown/send_back_of.svg");
canonical_icon!(icon_dd_sheet_actions, "dropdown/sheet_actions.svg");
canonical_icon!(icon_dd_sheet_entry, "dropdown/sheet_entry.svg");
canonical_icon!(icon_dd_sheet_symbol, "dropdown/sheet_symbol.svg");
canonical_icon!(icon_dd_smart_paste, "dropdown/smart_paste.svg");
canonical_icon!(icon_dd_snippets, "dropdown/snippets.svg");
canonical_icon!(icon_dd_supplier_links, "dropdown/supplier_links.svg");
canonical_icon!(icon_dd_text_frame, "dropdown/text_frame.svg");
canonical_icon!(icon_dd_text_string, "dropdown/text_string.svg");
canonical_icon!(icon_dd_timing_diagram, "dropdown/timing_diagram.svg");
canonical_icon!(icon_dd_unions, "dropdown/unions.svg");
canonical_icon!(icon_dd_vcc, "dropdown/vcc.svg");
// The Wire row and the Wiring button share one glyph (#3474).
bar_icon!(
    icon_dd_wire,
    "dropdown/wire.svg",
    "active_bar/graphite/wire.svg"
);
// The layer tab menu under the board canvas (mockup row 104).
canonical_icon!(icon_dd_draw_order, "dropdown/draw_order.svg");
canonical_icon!(icon_dd_drill, "dropdown/drill.svg");
canonical_icon!(icon_dd_eye, "dropdown/eye.svg");
canonical_icon!(icon_dd_eye_off, "dropdown/eye_off.svg");
canonical_icon!(icon_dd_highlight, "dropdown/highlight.svg");
canonical_icon!(icon_dd_layers, "dropdown/layers.svg");
// Document and dock tab menus (mockup row 5): Close, the bulk closes,
// Undock / Float, Reveal in Projects.
canonical_icon!(icon_dd_close, "dropdown/close.svg");
canonical_icon!(icon_dd_close_others, "dropdown/close_others.svg");
canonical_icon!(icon_dd_close_right, "dropdown/close_right.svg");
canonical_icon!(icon_dd_close_all, "dropdown/close_all.svg");
canonical_icon!(icon_dd_undock, "undock.svg");
canonical_icon!(icon_dd_folder, "dropdown/folder.svg");
// Tab strip overflow button and the detached panel window's Dock back
// (mockup rows 5 and 8).
canonical_icon!(icon_chrome_chevron_down, "chrome/chevron_down.svg");
// Manage Layouts and Save Layout (mockup row 166): currentColor strokes, tinted per use.
canonical_icon!(icon_layouts_lock, "layouts/lock.svg");
canonical_icon!(icon_layouts_grip, "layouts/grip.svg");
canonical_icon!(icon_layouts_edit, "layouts/edit.svg");
canonical_icon!(icon_layouts_trash, "layouts/trash.svg");
canonical_icon!(icon_layouts_info, "layouts/info.svg");
canonical_icon!(icon_chrome_dock_back, "chrome/dock_back.svg");
// Convert to reference on a Properties conflict row (mockup row 187).
canonical_icon!(icon_dd_reference, "dropdown/reference.svg");

// ─── Board tools (PCB Active Bar dropdown rows, #2392) ─────────────
//
// Same drawing rules as the dropdown set: 24×24, 2.5 stroke, the accent
// sentinel on the copper and the neutral grey on drill holes and guides.

canonical_icon!(icon_pcb_dimension, "pcb/dimension.svg");
canonical_icon!(icon_pcb_keepout, "pcb/keepout.svg");
canonical_icon!(icon_pcb_pad, "pcb/pad.svg");
canonical_icon!(icon_pcb_via, "pcb/via.svg");
// #2389: the routing and tuning rows of the PCB Active Bar.
canonical_icon!(icon_pcb_diff_pair_route, "pcb/diff_pair_route.svg");
canonical_icon!(icon_pcb_quick_route, "pcb/quick_route.svg");
canonical_icon!(icon_pcb_multi_route, "pcb/multi_route.svg");
canonical_icon!(icon_pcb_diff_pair_tune, "pcb/diff_pair_tune.svg");
// #3264: the mockup's interactive-route and length-tune glyphs, 16 px
// strokes in `currentColor` that the bar tints with its ink. Only the
// Graphite themes exist, so the Graphite glyph is the canonical one too.
bar_icon!(
    icon_pcb_route,
    "active_bar/graphite/route.svg",
    "active_bar/graphite/route.svg"
);
bar_icon!(
    icon_pcb_length_tune,
    "active_bar/graphite/length_tune.svg",
    "active_bar/graphite/length_tune.svg"
);
// Mockup row 108: the hatched area the copper-area tool rows share.
canonical_icon!(icon_pcb_copper_area, "pcb/copper_area.svg");

// ─── Sketch mode (footprint editor sketch active bar) ──────────────
//
// Fusion 360-style icon set: the geometry draws in the neutral
// `#6b7280` stroke, and the part of the glyph that carries the
// *meaning* — the constraint marker, the seed instance of a pattern,
// the mirror axis — draws in the `#f59e0b` accent sentinel so it
// tints to the active theme. Constraint icons use `stroke-width 2`
// (vs 2.5 for the tools) because they carry more elements in the
// same 24×24 box.

canonical_icon!(icon_sk_circular_pattern, "sketch/circular_pattern.svg");
canonical_icon!(icon_sk_create, "sketch/create.svg");
canonical_icon!(icon_sk_fillet, "sketch/fillet.svg");
canonical_icon!(icon_sk_make_pad, "sketch/make_pad.svg");
canonical_icon!(icon_sk_mirror, "sketch/mirror.svg");
canonical_icon!(icon_sk_modify, "sketch/modify.svg");
canonical_icon!(icon_sk_offset, "sketch/offset.svg");
canonical_icon!(icon_sk_rect_pattern, "sketch/rect_pattern.svg");
canonical_icon!(icon_sk_rounded_rect, "sketch/rounded_rect.svg");
canonical_icon!(icon_sk_trim, "sketch/trim.svg");
canonical_icon!(icon_sk_chamfer, "sketch/chamfer.svg");
canonical_icon!(icon_sk_extend, "sketch/extend.svg");
canonical_icon!(icon_sk_linear_pattern, "sketch/linear_pattern.svg");
canonical_icon!(icon_sk_slot, "sketch/slot.svg");
canonical_icon!(icon_sk_polygon, "sketch/polygon.svg");

canonical_icon!(icon_sk_c_angle, "sketch/c_angle.svg");
canonical_icon!(icon_sk_c_coincident, "sketch/c_coincident.svg");
canonical_icon!(
    icon_sk_c_distance_pt_circle,
    "sketch/c_distance_pt_circle.svg"
);
canonical_icon!(icon_sk_c_distance_pt_line, "sketch/c_distance_pt_line.svg");
canonical_icon!(icon_sk_c_distance_pt_pt, "sketch/c_distance_pt_pt.svg");
canonical_icon!(icon_sk_c_equal_length, "sketch/c_equal_length.svg");
canonical_icon!(icon_sk_c_equal_radius, "sketch/c_equal_radius.svg");
canonical_icon!(icon_sk_c_fixed, "sketch/c_fixed.svg");
canonical_icon!(icon_sk_c_horizontal, "sketch/c_horizontal.svg");
canonical_icon!(icon_sk_c_midpoint, "sketch/c_midpoint.svg");
canonical_icon!(icon_sk_c_parallel, "sketch/c_parallel.svg");
canonical_icon!(icon_sk_c_perpendicular, "sketch/c_perpendicular.svg");
canonical_icon!(icon_sk_c_point_on_arc, "sketch/c_point_on_arc.svg");
canonical_icon!(icon_sk_c_point_on_line, "sketch/c_point_on_line.svg");
canonical_icon!(icon_sk_c_symmetric_line, "sketch/c_symmetric_line.svg");
canonical_icon!(icon_sk_c_symmetric_point, "sketch/c_symmetric_point.svg");
canonical_icon!(icon_sk_c_tangent_arc_arc, "sketch/c_tangent_arc_arc.svg");
canonical_icon!(icon_sk_c_tangent_line_arc, "sketch/c_tangent_line_arc.svg");
canonical_icon!(icon_sk_c_vertical, "sketch/c_vertical.svg");

// ─── Justify picker (9-cell property panel) ────────────────────────

canonical_icon!(icon_justify_b, "justify/b.svg");
canonical_icon!(icon_justify_bl, "justify/bl.svg");
canonical_icon!(icon_justify_br, "justify/br.svg");
canonical_icon!(icon_justify_c, "justify/c.svg");
canonical_icon!(icon_justify_l, "justify/l.svg");
canonical_icon!(icon_justify_r, "justify/r.svg");
canonical_icon!(icon_justify_t, "justify/t.svg");
canonical_icon!(icon_justify_tl, "justify/tl.svg");
canonical_icon!(icon_justify_tr, "justify/tr.svg");

// ─── Menu glyphs (project tree menu, mockup row 20) ──────────────────────────
//
// 24×24 single-ink strokes (2 px, round caps); the menu card tints them, so
// they carry no accent sentinel.

canonical_icon!(icon_menu_board, "menu/board.svg");
canonical_icon!(icon_menu_close, "menu/close.svg");
canonical_icon!(icon_menu_cloud, "menu/cloud.svg");
canonical_icon!(icon_menu_diff, "menu/diff.svg");
canonical_icon!(icon_menu_export, "menu/export.svg");
canonical_icon!(icon_menu_file, "menu/file.svg");
canonical_icon!(icon_menu_folder, "menu/folder.svg");
canonical_icon!(icon_menu_git, "menu/git.svg");
canonical_icon!(icon_menu_history, "menu/history.svg");
canonical_icon!(icon_menu_layers, "menu/layers.svg");
canonical_icon!(icon_menu_library, "menu/library.svg");
canonical_icon!(icon_menu_more, "menu/more.svg");
canonical_icon!(icon_menu_notebook, "menu/notebook.svg");
canonical_icon!(icon_menu_open, "menu/open.svg");
canonical_icon!(icon_menu_package, "menu/package.svg");
canonical_icon!(icon_menu_pen, "menu/pen.svg");
canonical_icon!(icon_menu_plus, "menu/plus.svg");
canonical_icon!(icon_menu_printer, "menu/printer.svg");
canonical_icon!(icon_menu_refresh, "menu/refresh.svg");
canonical_icon!(icon_menu_save, "menu/save.svg");
canonical_icon!(icon_menu_share, "menu/share.svg");
canonical_icon!(icon_menu_sheet, "menu/sheet.svg");
canonical_icon!(icon_menu_shield, "menu/shield.svg");
canonical_icon!(icon_menu_sliders, "menu/sliders.svg");
canonical_icon!(icon_menu_sync, "menu/sync.svg");
canonical_icon!(icon_menu_trash, "menu/trash.svg");

// ─── Start screen (navigation rows, project rows and their menu) ───

canonical_icon!(icon_start_book, "start/book.svg");
canonical_icon!(icon_start_folder, "start/folder.svg");
canonical_icon!(icon_start_home, "start/home.svg");
canonical_icon!(icon_start_key, "start/key.svg");
canonical_icon!(icon_start_pin, "start/pin.svg");
canonical_icon!(icon_start_remove, "start/remove.svg");

// ─── Command Log (actions, sources, results; #2458) ────────────────

canonical_icon!(icon_log_check, "command_log/check.svg");
canonical_icon!(icon_log_copy, "command_log/copy.svg");
canonical_icon!(icon_log_error, "command_log/error.svg");
canonical_icon!(icon_log_extension, "command_log/extension.svg");
canonical_icon!(icon_log_jump, "command_log/jump.svg");
canonical_icon!(icon_log_more, "command_log/more.svg");
canonical_icon!(icon_log_mouse, "command_log/mouse.svg");
canonical_icon!(icon_log_ok, "command_log/ok.svg");
canonical_icon!(icon_log_pause, "command_log/pause.svg");
canonical_icon!(icon_log_play, "command_log/play.svg");
canonical_icon!(icon_log_plug, "command_log/plug.svg");
canonical_icon!(icon_log_save, "command_log/save.svg");
canonical_icon!(icon_log_terminal, "command_log/terminal.svg");
canonical_icon!(icon_log_trash, "command_log/trash.svg");
canonical_icon!(icon_log_warn, "command_log/warn.svg");

#[cfg(test)]
mod tests {
    use super::*;

    /// Repeated calls for the same (icon, theme) reuse one cache entry and
    /// return an identical handle; a different theme adds at most one more.
    #[test]
    fn tinted_handles_are_memoised_per_icon_and_theme() {
        let before = handle_cache_len();
        let first = icon_justify_tl(ThemeId::GraphiteDark);
        let after_first = handle_cache_len();
        assert!(after_first <= before + 1);
        for _ in 0..5 {
            assert_eq!(icon_justify_tl(ThemeId::GraphiteDark), first);
        }
        assert_eq!(handle_cache_len(), after_first);
        let other = icon_justify_tl(ThemeId::GraphiteLight);
        assert!(handle_cache_len() <= after_first + 1);
        assert_eq!(icon_justify_tl(ThemeId::GraphiteLight), other);
    }

    /// The memoised handle equals a freshly built one (behaviour unchanged).
    #[test]
    fn memoised_handle_matches_fresh_build() {
        static BYTES: &[u8] = include_bytes!("../assets/icons/justify/tr.svg");
        let theme = ThemeId::GraphiteDark;
        assert_eq!(
            tinted_handle("justify/tr.svg", BYTES, theme),
            build_tinted_handle(BYTES, theme)
        );
    }

    /// #2392: the board tool glyphs follow the dropdown set's rules (24×24,
    /// 2.5 stroke, copper in the accent sentinel, so they tint per theme)
    /// and are distinct drawings; #2389's routing and tuning glyphs too (but
    /// length tuning, which takes the mockup's bar glyph since #3264).
    #[test]
    fn board_tool_glyphs_follow_the_dropdown_rules() {
        let glyphs: [&str; 9] = [
            include_str!("../assets/icons/pcb/copper_area.svg"),
            include_str!("../assets/icons/pcb/dimension.svg"),
            include_str!("../assets/icons/pcb/keepout.svg"),
            include_str!("../assets/icons/pcb/pad.svg"),
            include_str!("../assets/icons/pcb/via.svg"),
            include_str!("../assets/icons/pcb/diff_pair_route.svg"),
            include_str!("../assets/icons/pcb/quick_route.svg"),
            include_str!("../assets/icons/pcb/multi_route.svg"),
            include_str!("../assets/icons/pcb/diff_pair_tune.svg"),
        ];
        for svg in glyphs {
            assert!(svg.starts_with("<svg "), "{svg}");
            assert!(svg.contains(r#"viewBox="0 0 24 24""#), "{svg}");
            assert!(svg.contains(r#"stroke-width="2.5""#), "{svg}");
            assert!(svg.contains(ACCENT_SENTINEL), "{svg}");
            assert!(svg.trim_end().ends_with("</svg>"), "{svg}");
        }
        let distinct: std::collections::HashSet<_> = glyphs.iter().collect();
        assert_eq!(distinct.len(), glyphs.len());
        let theme = ThemeId::GraphiteDark;
        assert_ne!(icon_pcb_via(theme), icon_pcb_pad(theme));
    }

    /// #3264: the PCB bar's interactive-route and length-tune icons name the
    /// mockup's glyph files, which take the theme ink through `currentColor`
    /// and hold no colour of their own.
    #[test]
    fn the_route_and_length_tune_icons_are_the_mockup_glyphs() {
        static ROUTE: &[u8] = include_bytes!("../assets/icons/active_bar/graphite/route.svg");
        static TUNE: &[u8] = include_bytes!("../assets/icons/active_bar/graphite/length_tune.svg");
        for &theme in ThemeId::BUILTINS {
            assert_eq!(icon_pcb_route(theme), build_tinted_handle(ROUTE, theme));
            assert_eq!(
                icon_pcb_length_tune(theme),
                build_tinted_handle(TUNE, theme)
            );
            assert_ne!(icon_pcb_route(theme), icon_wire(theme), "not the wire step");
        }
        for bytes in [ROUTE, TUNE] {
            let svg = std::str::from_utf8(bytes).expect("utf-8");
            assert!(svg.starts_with("<svg "), "{svg}");
            assert!(svg.trim_end().ends_with("</svg>"), "{svg}");
            assert_eq!(svg.matches('<').count(), svg.matches('>').count(), "{svg}");
            assert!(svg.contains(r#"viewBox="0 0 16 16""#), "{svg}");
            assert!(svg.contains(r#"stroke="currentColor""#), "{svg}");
            assert!(svg.contains(r#"fill="none""#), "{svg}");
            assert!(!svg.contains('#'), "a hard-coded colour: {svg}");
            assert!(!svg.contains("rgb"), "a hard-coded colour: {svg}");
        }
    }

    /// #3474: on Graphite the Wiring dropdown's rows draw the mockup's
    /// one-colour glyphs, and the Wire row is the Wiring button's glyph.
    #[test]
    fn the_wiring_rows_are_the_mockup_glyphs() {
        static WIRE: &[u8] = include_bytes!("../assets/icons/active_bar/graphite/wire.svg");
        static BUS: &[u8] = include_bytes!("../assets/icons/active_bar/graphite/bus.svg");
        static BUS_ENTRY: &[u8] =
            include_bytes!("../assets/icons/active_bar/graphite/bus_entry.svg");
        static NET_LABEL: &[u8] =
            include_bytes!("../assets/icons/active_bar/graphite/net_label.svg");
        static JUNCTION: &[u8] = include_bytes!("../assets/icons/active_bar/graphite/junction.svg");
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            assert_eq!(icon_dd_wire(theme), icon_wire(theme), "{theme:?}");
            let rows = [
                (icon_dd_wire(theme), WIRE),
                (icon_dd_bus(theme), BUS),
                (icon_dd_bus_entry(theme), BUS_ENTRY),
                (icon_dd_net_label(theme), NET_LABEL),
                (icon_dd_junction(theme), JUNCTION),
            ];
            for (handle, bytes) in rows {
                assert_eq!(handle, build_tinted_handle(bytes, theme), "{theme:?}");
            }
        }
        let glyphs = [WIRE, BUS, BUS_ENTRY, NET_LABEL, JUNCTION];
        for bytes in glyphs {
            let svg = std::str::from_utf8(bytes).expect("utf-8");
            assert!(svg.contains(r#"viewBox="0 0 16 16""#), "{svg}");
            assert!(svg.contains(r#"stroke="currentColor""#), "{svg}");
            assert!(!svg.contains('#'), "a hard-coded colour: {svg}");
            assert!(svg.trim_end().ends_with("</svg>"), "{svg}");
        }
        let distinct: std::collections::HashSet<_> = glyphs.iter().collect();
        assert_eq!(distinct.len(), glyphs.len());
    }

    /// #2262: the Help cards' glyphs are 16 px monochrome strokes (no fill,
    /// no accent sentinel: the card tints them with an ink token), each a
    /// distinct drawing.
    #[test]
    fn help_card_glyphs_are_distinct_monochrome_strokes() {
        let glyphs: [&str; 5] = [
            include_str!("../assets/icons/chrome/copy.svg"),
            include_str!("../assets/icons/chrome/external_link.svg"),
            include_str!("../assets/icons/chrome/hand.svg"),
            include_str!("../assets/icons/chrome/keyboard.svg"),
            include_str!("../assets/icons/chrome/mouse.svg"),
        ];
        for svg in glyphs {
            assert!(svg.starts_with("<svg "), "{svg}");
            assert!(svg.contains(r#"viewBox="0 0 16 16""#), "{svg}");
            assert!(svg.contains(r#"fill="none""#), "{svg}");
            assert!(svg.contains(r#"stroke="currentColor""#), "{svg}");
            assert!(!svg.contains(ACCENT_SENTINEL), "{svg}");
            assert!(svg.trim_end().ends_with("</svg>"), "{svg}");
        }
        let distinct: std::collections::HashSet<_> = glyphs.iter().collect();
        assert_eq!(distinct.len(), glyphs.len());
        let theme = ThemeId::GraphiteLight;
        assert_ne!(icon_chrome_hand(theme), icon_chrome_mouse(theme));
        assert_ne!(icon_chrome_keyboard(theme), icon_chrome_copy(theme));
        assert_ne!(icon_chrome_external_link(theme), icon_chrome_search(theme));
    }

    /// Project Options shows one glyph, a sliders mark, wherever it appears:
    /// a 16 px monochrome stroke in the chrome, its 24 px twin in the menus.
    #[test]
    fn project_options_is_a_sliders_glyph_in_chrome_and_menus() {
        let chrome = include_str!("../assets/icons/chrome/sliders.svg");
        assert!(chrome.contains(r#"viewBox="0 0 16 16""#), "{chrome}");
        assert!(chrome.contains(r#"stroke="currentColor""#), "{chrome}");
        assert!(chrome.contains(r#"fill="none""#), "{chrome}");
        let menu = include_str!("../assets/icons/menu/sliders.svg");
        for svg in [chrome, menu] {
            assert!(!svg.contains(ACCENT_SENTINEL), "{svg}");
            assert_eq!(svg.matches("<circle").count(), 3, "three knobs: {svg}");
        }
        let theme = ThemeId::GraphiteLight;
        assert_ne!(icon_chrome_sliders(theme), icon_menu_sliders(theme));
    }

    /// Two paths with identical bytes (merged by the compiler) still get
    /// separate, correct entries because the key is the path.
    #[test]
    fn identical_bytes_under_distinct_paths_do_not_collide() {
        static BYTES: &[u8] = include_bytes!("../assets/icons/justify/tr.svg");
        let theme = ThemeId::GraphiteDark;
        let before = handle_cache_len();
        let a = tinted_handle("test/identical_a.svg", BYTES, theme);
        let b = tinted_handle("test/identical_b.svg", BYTES, theme);
        assert_eq!(handle_cache_len(), before + 2);
        assert_eq!(a, b);
    }

    /// Mockup row 20: the menu glyphs are 24×24 single-ink strokes, each its own
    /// drawing.
    #[test]
    fn menu_glyphs_are_distinct_24px_strokes() {
        let glyphs: [&str; 26] = [
            include_str!("../assets/icons/menu/board.svg"),
            include_str!("../assets/icons/menu/close.svg"),
            include_str!("../assets/icons/menu/cloud.svg"),
            include_str!("../assets/icons/menu/diff.svg"),
            include_str!("../assets/icons/menu/export.svg"),
            include_str!("../assets/icons/menu/file.svg"),
            include_str!("../assets/icons/menu/folder.svg"),
            include_str!("../assets/icons/menu/git.svg"),
            include_str!("../assets/icons/menu/history.svg"),
            include_str!("../assets/icons/menu/layers.svg"),
            include_str!("../assets/icons/menu/library.svg"),
            include_str!("../assets/icons/menu/more.svg"),
            include_str!("../assets/icons/menu/notebook.svg"),
            include_str!("../assets/icons/menu/open.svg"),
            include_str!("../assets/icons/menu/package.svg"),
            include_str!("../assets/icons/menu/pen.svg"),
            include_str!("../assets/icons/menu/plus.svg"),
            include_str!("../assets/icons/menu/printer.svg"),
            include_str!("../assets/icons/menu/refresh.svg"),
            include_str!("../assets/icons/menu/save.svg"),
            include_str!("../assets/icons/menu/share.svg"),
            include_str!("../assets/icons/menu/sheet.svg"),
            include_str!("../assets/icons/menu/shield.svg"),
            include_str!("../assets/icons/menu/sliders.svg"),
            include_str!("../assets/icons/menu/sync.svg"),
            include_str!("../assets/icons/menu/trash.svg"),
        ];
        for svg in glyphs {
            assert!(svg.starts_with("<svg "), "{svg}");
            assert!(svg.contains(r#"viewBox="0 0 24 24""#), "{svg}");
            assert!(svg.contains(r#"stroke-width="2""#), "{svg}");
            assert!(!svg.contains(ACCENT_SENTINEL), "{svg}");
            assert!(svg.trim_end().ends_with("</svg>"), "{svg}");
        }
        let distinct: std::collections::HashSet<_> = glyphs.iter().collect();
        assert_eq!(distinct.len(), glyphs.len());
    }
}
