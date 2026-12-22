//! Tree view widget — the project / component browser tree.
//!
//! COSMIC composition pattern: `TreeView` struct with builder methods.
//! Compact spacing (see the layout constants below):
//!   - 12px indent per depth + 4px base left padding
//!   - 2px gap between elements
//!   - 2px vertical row padding, 6px right padding
//!   - 10.5px body font, 9px badge
//!   - text-secondary default → text-primary on selected
//!   - hover bg, selection bg, the caller's empty-folder indicator

use std::sync::OnceLock;

use crate::{button, raw, text};
use iced::widget::{Column, Row, Space, container, mouse_area, scrollable, svg};
use iced::{Background, Border, Color, Element, Length, Theme, Widget};
use signex_i18n::Localized;
use signex_types::theme::ThemeTokens;

use crate::theme_ext;

mod kind_tag;
mod label;
mod marks;
mod pill;
mod style;
pub use style::{BadgeTone, BadgeTones, GroupRows, TreeStyle};

// ─── Data Model ───────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeIcon {
    Folder,
    FolderOpen,
    File,
    Schematic,
    Pcb,
    Library,
    Component,
    Sheet,
    Net,
    Pin,
    // ─── Signex native file formats ─────────────────────────────
    // Each renders as a full-color SVG (see `svg_bytes`). Glyph +
    // colour methods below return sensible fallbacks but the SVG
    // path is what actually paints in the tree.
    /// `.snxprj` — Signex project file.
    SnxProject,
    /// `.snxsch` — Signex schematic.
    SnxSchematic,
    /// `.snxpcb` — Signex PCB.
    SnxPcb,
    /// `.snxfpt` — Signex footprint.
    SnxFootprint,
    /// `.snxsim` — Signex simulation.
    SnxSimulation,
    /// `.snxlib` — Signex library.
    SnxLibrary,
    /// `.snxsym` — Signex symbol.
    SnxSymbol,
    /// `.snxblk` — Signex block diagram (mockup row 171).
    SnxBlockDiagram,
    /// `.snxpkg` — Signex package / distributable bundle.
    Package,
    /// `.snxmat` — Signex PCB material / stackup sidecar.
    Material,
    /// `.snxcfg` — Signex project config.
    Config,
    /// `.snxmod` — Signex encrypted SPICE model (distinct from
    /// `.snxsim`, which is the testbench, not the model).
    Model,
}

// ─── Tree icon assets ─────────────────────────────────────────
//
// Every `TreeIcon` variant renders as a bundled SVG: generic icons from
// `assets/tree-icons/`, the native `.snx***` family from
// `signex-app/assets/icons/files/` (shared with the installer's artwork),
// and the Standard handoff formats with the matching native glyph.

// Per-variant `OnceLock` cache. iced handles are Arc-backed so
// cloning a cached handle into every render frame is near-free.
macro_rules! cached_svg_handle {
    ($bytes:expr) => {{
        static H: OnceLock<svg::Handle> = OnceLock::new();
        H.get_or_init(|| svg::Handle::from_memory($bytes)).clone()
    }};
}

// Generic tree icons (SVG).
const SVG_TREE_FOLDER: &[u8] = include_bytes!("../assets/tree-icons/folder.svg");
const SVG_TREE_FOLDER_OPEN: &[u8] = include_bytes!("../assets/tree-icons/folder_open.svg");
const SVG_TREE_FILE: &[u8] = include_bytes!("../assets/tree-icons/file.svg");
const SVG_TREE_LIBRARY: &[u8] = include_bytes!("../assets/tree-icons/library.svg");
const SVG_TREE_COMPONENT: &[u8] = include_bytes!("../assets/tree-icons/component.svg");
const SVG_TREE_SHEET: &[u8] = include_bytes!("../assets/tree-icons/sheet.svg");
const SVG_TREE_NET: &[u8] = include_bytes!("../assets/tree-icons/net.svg");
const SVG_TREE_PIN: &[u8] = include_bytes!("../assets/tree-icons/pin.svg");
const SVG_TREE_PACKAGE: &[u8] = include_bytes!("../assets/tree-icons/package.svg");
const SVG_TREE_MATERIAL: &[u8] = include_bytes!("../assets/tree-icons/material.svg");
const SVG_TREE_CONFIG: &[u8] = include_bytes!("../assets/tree-icons/config.svg");
const SVG_TREE_MODEL: &[u8] = include_bytes!("../assets/tree-icons/model.svg");

// Signex native `.snx***` file family (SVG). Shared with the
// installer's file-association artwork; update both paths together
// if the asset layout changes.
const SVG_SNX_PROJECT: &[u8] = include_bytes!("../../signex-app/assets/icons/files/snxprj.svg");
const SVG_SNX_SCHEMATIC: &[u8] = include_bytes!("../../signex-app/assets/icons/files/snxsch.svg");
const SVG_SNX_PCB: &[u8] = include_bytes!("../../signex-app/assets/icons/files/snxpcb.svg");
const SVG_SNX_FOOTPRINT: &[u8] = include_bytes!("../../signex-app/assets/icons/files/snxfpt.svg");
const SVG_SNX_SIMULATION: &[u8] = include_bytes!("../../signex-app/assets/icons/files/snxsim.svg");
const SVG_SNX_LIBRARY: &[u8] = include_bytes!("../../signex-app/assets/icons/files/snxlib.svg");
const SVG_SNX_SYMBOL: &[u8] = include_bytes!("../../signex-app/assets/icons/files/snxsym.svg");
const SVG_SNX_BLOCKS: &[u8] = include_bytes!("../../signex-app/assets/icons/files/snxblk.svg");

impl TreeIcon {
    /// Return the cached SVG handle for this icon. Each variant
    /// memoises its handle through a `OnceLock` so bytes are only
    /// wrapped once per process — subsequent calls are a cheap
    /// `Arc::clone`.
    pub fn svg(self) -> svg::Handle {
        match self {
            Self::Folder => cached_svg_handle!(SVG_TREE_FOLDER),
            Self::FolderOpen => cached_svg_handle!(SVG_TREE_FOLDER_OPEN),
            Self::File => cached_svg_handle!(SVG_TREE_FILE),
            Self::Library => cached_svg_handle!(SVG_TREE_LIBRARY),
            Self::Component => cached_svg_handle!(SVG_TREE_COMPONENT),
            Self::Sheet => cached_svg_handle!(SVG_TREE_SHEET),
            Self::Net => cached_svg_handle!(SVG_TREE_NET),
            Self::Pin => cached_svg_handle!(SVG_TREE_PIN),
            // Standard handoff formats — share the Signex-brand glyph
            // for visual consistency in the project tree. The enum
            // variants remain for backward-compat with older call
            // sites that construct `TreeIcon::Schematic/::Pcb`
            // directly.
            Self::Schematic => cached_svg_handle!(SVG_SNX_SCHEMATIC),
            Self::Pcb => cached_svg_handle!(SVG_SNX_PCB),
            // Signex native `.snx***` family.
            Self::SnxProject => cached_svg_handle!(SVG_SNX_PROJECT),
            Self::SnxSchematic => cached_svg_handle!(SVG_SNX_SCHEMATIC),
            Self::SnxPcb => cached_svg_handle!(SVG_SNX_PCB),
            Self::SnxFootprint => cached_svg_handle!(SVG_SNX_FOOTPRINT),
            Self::SnxSimulation => cached_svg_handle!(SVG_SNX_SIMULATION),
            Self::SnxLibrary => cached_svg_handle!(SVG_SNX_LIBRARY),
            Self::SnxSymbol => cached_svg_handle!(SVG_SNX_SYMBOL),
            Self::SnxBlockDiagram => cached_svg_handle!(SVG_SNX_BLOCKS),
            Self::Package => cached_svg_handle!(SVG_TREE_PACKAGE),
            Self::Material => cached_svg_handle!(SVG_TREE_MATERIAL),
            Self::Config => cached_svg_handle!(SVG_TREE_CONFIG),
            Self::Model => cached_svg_handle!(SVG_TREE_MODEL),
        }
    }

    /// Pick a `TreeIcon` for a filename. Both Signex `.snx***` and
    /// Standard `.standard_*` extensions route to the same Signex-brand
    /// glyph family so the project tree reads as one cohesive visual
    /// family regardless of whether the underlying file is native or
    /// Standard. Unknown extensions, and names with none, fall back to `File`.
    pub fn for_path(filename: &str) -> Self {
        // File-extension match, not UI text: ASCII lowercase in every language.
        // ast-grep-ignore: no-case-in-view
        let lower = filename.to_ascii_lowercase();
        if let Some(ext) = std::path::Path::new(&lower)
            .extension()
            .and_then(|ext| ext.to_str())
        {
            match ext {
                // Native Signex files.
                "snxprj" => Self::SnxProject,
                "snxsch" => Self::SnxSchematic,
                "snxpcb" => Self::SnxPcb,
                "snxfpt" => Self::SnxFootprint,
                "snxsim" => Self::SnxSimulation,
                "snxlib" => Self::SnxLibrary,
                "snxsym" => Self::SnxSymbol,
                "snxblk" => Self::SnxBlockDiagram,
                "snxpkg" => Self::Package,
                "snxmat" => Self::Material,
                "snxcfg" => Self::Config,
                "snxmod" => Self::Model,
                // Standard handoff formats — map to the matching Signex
                // glyph. `.standard_sym` is a symbol library (multiple
                // symbols) so it pairs with the library glyph;
                // `.standard_mod` is a single footprint.
                "standard_pro" => Self::SnxProject,
                "standard_sch" => Self::SnxSchematic,
                "standard_pcb" => Self::SnxPcb,
                "standard_sym" => Self::SnxLibrary,
                "standard_mod" => Self::SnxFootprint,
                _ => Self::File,
            }
        } else {
            Self::File
        }
    }
}

#[derive(Debug, Clone)]
pub struct TreeNode {
    /// Identity of this row among its siblings. Unlike the row's position,
    /// it survives inserts, removals and reorders of the list, so a stored
    /// selection or a pending menu action keeps pointing at the same node.
    /// Must be unique among siblings; `leaf`/`branch` default it to the
    /// label, callers whose labels can change or repeat set it with
    /// [`TreeNode::with_key`].
    pub key: String,
    pub label: String,
    pub icon: TreeIcon,
    pub expanded: bool,
    pub children: Vec<TreeNode>,
    pub badge: Option<String>,
    /// Node represents a folder that can hold children (show expand even if empty).
    pub is_folder: bool,
    /// Accent the row when rendering (bold label at depth 0). Callers
    /// set this to mark the active project root in multi-project
    /// workspaces; inner nodes ignore it.
    pub accent: bool,
    /// File represented by this leaf is currently open in a tab.
    /// Drives a small right-side "open" marker.
    pub is_open: bool,
    /// File has unsaved changes. Drives a red dot on the right. Implies
    /// `is_open` (only open files can be dirty), but the renderer doesn't
    /// enforce that.
    pub is_dirty: bool,
    /// Leaf is the currently-active document (the tab the user is
    /// viewing). Renders with a highlighted row background (and the edge
    /// of a style that sets [`TreeStyle::active_edge`]) so the user can
    /// find their place in a multi-sheet project at a glance.
    pub is_active: bool,
    /// Tint of the badge pill (themed rows only); [`BadgeTone::Err`] marks
    /// a problem row on a kind-tag tree.
    pub badge_tone: BadgeTone,
    /// Small monospace note on the right of the row (themed rows only).
    pub meta: Option<String>,
    /// A fill chip drawn in place of the icon: a room's own colour. `None`
    /// keeps the icon.
    pub swatch: Option<Color>,
}

impl TreeNode {
    pub fn leaf(label: impl Into<String>, icon: TreeIcon) -> Self {
        let label = label.into();
        Self {
            key: label.clone(),
            label,
            icon,
            expanded: false,
            children: Vec::new(),
            badge: None,
            is_folder: false,
            accent: false,
            is_open: false,
            is_dirty: false,
            is_active: false,
            badge_tone: BadgeTone::Neutral,
            meta: None,
            swatch: None,
        }
    }

    pub fn branch(label: impl Into<String>, icon: TreeIcon, children: Vec<TreeNode>) -> Self {
        let label = label.into();
        Self {
            key: label.clone(),
            label,
            icon,
            expanded: true,
            children,
            badge: None,
            is_folder: true,
            accent: false,
            is_open: false,
            is_dirty: false,
            is_active: false,
            badge_tone: BadgeTone::Neutral,
            meta: None,
            swatch: None,
        }
    }

    /// Builder: set the stable sibling-unique identity of this row.
    pub fn with_key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }

    pub fn with_badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    /// Builder variant: mark the node as accented (bold at depth 0).
    pub fn with_accent(mut self, accent: bool) -> Self {
        self.accent = accent;
        self
    }

    /// Builder: tint the badge pill.
    pub fn with_badge_tone(mut self, tone: BadgeTone) -> Self {
        self.badge_tone = tone;
        self
    }

    /// Builder: set the monospace note shown on the right of a themed row.
    pub fn with_meta(mut self, meta: impl Into<String>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    /// Builder: draw a chip of `fill` in place of the icon.
    pub fn with_swatch(mut self, fill: Color) -> Self {
        self.swatch = Some(fill);
        self
    }

    /// Builder: mark this leaf as currently open in a tab.
    pub fn with_open(mut self, open: bool) -> Self {
        self.is_open = open;
        self
    }

    /// Builder: mark this leaf as having unsaved changes.
    pub fn with_dirty(mut self, dirty: bool) -> Self {
        self.is_dirty = dirty;
        self
    }

    /// Builder: mark this leaf as the currently-active document.
    pub fn with_active(mut self, active: bool) -> Self {
        self.is_active = active;
        self
    }
}

// ─── Messages ─────────────────────────────────────────────────

/// Stable identity of a row: the [`TreeNode::key`] of every ancestor, root
/// first, ending with the row's own key. Resolve it against the current
/// tree with [`resolve_path`] at the moment it is used.
pub type TreeKey = Vec<String>;

#[derive(Debug, Clone)]
pub enum TreeMsg {
    Toggle(TreeKey),
    Select(TreeKey),
    /// Right-click on a node. Anchor coordinates are resolved by the
    /// parent (from `last_mouse_pos`) since iced 0.14's `mouse_area` does
    /// not forward cursor position with `on_right_press`.
    ContextMenu(TreeKey),
    /// Right-click in the tree area but not on any node — offer generic
    /// tree actions (Expand all / Collapse all / Refresh).
    BackgroundContextMenu,
}

// ─── Layout Constants (compact density) ───────────────────────

const INDENT_PER_DEPTH: f32 = 12.0; // ~12px per depth at compact density
const BASE_PAD_LEFT: f32 = 4.0; // minimal base indent
const ELEM_GAP: f32 = 2.0; // very tight gaps
const ICON_LABEL_GAP: f32 = 4.0; // Tight gap right of the icon
const ICON_SZ: f32 = 12.0; // Chamfered SVG silhouettes at compact density
/// Default row label size; the metrics below are tuned for it and scale
/// with `TreeView::text_size` relative to it.
const FONT_SZ: f32 = 10.5;
const BADGE_SZ: f32 = 9.0; // muted counts — track FONT_SZ down a half-step
const EMPTY_SZ: f32 = 11.0; // the empty-folder row
const PAD_V: u16 = 2; // 16-18px row height — 1-2 px breathing room above + below the icon
/// Foreground for the selected row's label, chevron and open-dot. Kept
/// literal: it must contrast with `tokens.selection` on every theme and
/// no token guarantees that (`tokens.text` is dark on Solarized Light).
const FG_ON_SELECTION: Color = Color::WHITE;
const PAD_R: u16 = 6; // right margin — leaves room for open / dirty indicators
/// Spacer between the label / badge and the right-side indicators.
const RIGHT_INDICATOR_GAP: f32 = 6.0;

/// Row sizes derived from the label size so rows stay proportioned.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Metrics {
    font: f32,
    badge: f32,
    empty: f32,
    indent: f32,
    chevron: f32,
    icon: f32,
    pad_v: f32,
    /// Opt-in themed row look; `None` keeps the compact legacy rows.
    style: Option<TreeStyle>,
}

impl Metrics {
    fn for_text_size(font: f32) -> Self {
        let k = font / FONT_SZ;
        Self {
            font,
            badge: BADGE_SZ * k,
            empty: EMPTY_SZ * k,
            indent: INDENT_PER_DEPTH * k,
            chevron: crate::chevron::side(font),
            icon: ICON_SZ * k,
            pad_v: f32::from(PAD_V) * k,
            style: None,
        }
    }
}

// ─── TreeView (COSMIC composition struct) ─────────────────────

/// Composable tree view widget.
///
/// ```rust,ignore
/// TreeView::new(&roots, &tokens)
///     .selected(&path)
///     .view()
///     .map(PanelMsg::Tree)
/// ```
pub struct TreeView<'a> {
    roots: &'a [TreeNode],
    selected: Option<&'a [String]>,
    tokens: &'a ThemeTokens,
    text_size: f32,
    style: Option<TreeStyle>,
    empty_label: Option<Localized>,
}

impl<'a> TreeView<'a> {
    pub fn new(roots: &'a [TreeNode], tokens: &'a ThemeTokens) -> Self {
        Self {
            roots,
            selected: None,
            tokens,
            text_size: FONT_SZ,
            style: None,
            empty_label: None,
        }
    }

    /// The muted row under an open folder with no children, in the
    /// caller's language. Without it such a folder shows no row.
    pub fn empty_label(mut self, label: Localized) -> Self {
        self.empty_label = Some(label);
        self
    }

    /// Opt in to the themed row look (fixed height, rounded selection, inset).
    pub fn style(mut self, style: TreeStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// Row label size in px; badge, the empty-folder row, indent, icon and padding scale with it.
    pub fn text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }

    pub fn selected(mut self, key: &'a [String]) -> Self {
        self.selected = Some(key);
        self
    }

    /// Build the tree into a scrollable Element.
    pub fn view(self) -> Element<'static, TreeMsg> {
        let metrics = Metrics {
            style: self.style,
            ..Metrics::for_text_size(self.text_size)
        };
        let mut col: Column<Element<'static, TreeMsg>> =
            Column::new().spacing(0.0).width(Length::Fill);
        let draw = Draw {
            selected: self.selected,
            tokens: self.tokens,
            m: metrics,
            empty: self.empty_label.as_ref(),
        };
        // One key buffer for the whole walk: each row pushes its own key
        // before it recurses and pops it after, so no row copies its
        // parent's path.
        let mut key = TreeKey::new();
        for node in self.roots {
            key.push(node.key.clone());
            col = render_node(col, node, 0, &mut key, draw);
            key.pop();
        }
        // Right-click on the scrollable body (below the last row or in any
        // gap between rows that row-level mouse_areas don't cover) triggers
        // the background context menu (Expand all / Collapse all / Refresh).
        // Row right-clicks are captured earlier by per-row mouse_areas and
        // take priority — they never propagate to this outer handler.
        let padding = style::tree_padding(self.style.as_ref());
        let body: Element<'static, TreeMsg> = if padding != iced::Padding::ZERO {
            container(col).padding(padding).width(Length::Fill).boxed()
        } else {
            col.boxed()
        };
        mouse_area(scrollable(body).width(Length::Fill))
            .on_right_press(TreeMsg::BackgroundContextMenu)
            .boxed()
    }
}

// ─── Row Rendering ────────────────────────────────────────────

/// What every row of one view is drawn with.
#[derive(Clone, Copy)]
struct Draw<'a> {
    selected: Option<&'a [String]>,
    tokens: &'a ThemeTokens,
    m: Metrics,
    /// [`TreeView::empty_label`].
    empty: Option<&'a Localized>,
}

fn render_node(
    mut col: Column<Element<'static, TreeMsg>>,
    node: &TreeNode,
    depth: usize,
    key: &mut TreeKey,
    draw: Draw<'_>,
) -> Column<Element<'static, TreeMsg>> {
    let Draw {
        selected,
        tokens,
        m,
        empty,
    } = draw;
    let is_sel = selected.is_some_and(|s| s == key.as_slice());
    let has_kids = !node.children.is_empty();
    let is_expandable = has_kids || node.is_folder;

    // --- Colors ---
    // Labels render in primary text so they read next to the full-colour
    // icons. A group header (styled trees) and a problem row (a kind-tag
    // tree's `BadgeTone::Err` leaf) take their own inks.
    let hov_bg = theme_ext::hover_color(tokens);
    let kind_tags = m.style.is_some_and(|s| s.kind_tags);
    let problem = kind_tags && !is_expandable && node.badge_tone == BadgeTone::Err;
    let group = m
        .style
        .and_then(|s| s.groups)
        .filter(|_| depth == 1 && is_expandable);
    let edge = m.style.and_then(|s| s.active_edge).is_some();
    let (tone_fill, tone_ink) = m
        .style
        .and_then(|s| s.tone_colors(node.badge_tone))
        .unwrap_or((hov_bg, theme_ext::text_secondary(tokens)));
    let sel_ink = m.style.map_or(FG_ON_SELECTION, |s| s.selected_ink);
    // Themed rows sit on a light or dark panel, so unselected chrome uses
    // the secondary text colour instead of the legacy literal white.
    let chrome_c = match (is_sel, m.style) {
        (true, _) => sel_ink,
        (false, Some(_)) => group.map_or(theme_ext::text_secondary(tokens), |g| g.muted),
        (false, None) => FG_ON_SELECTION,
    };
    let txt_c = match (is_sel, group) {
        (true, _) => sel_ink,
        (false, Some(g)) => g.ink,
        (false, None) if problem => tone_ink,
        (false, None) => theme_ext::text_primary(tokens),
    };
    let badge_c = {
        let base = theme_ext::text_secondary(tokens);
        Color::from_rgba(base.r, base.g, base.b, 0.5)
    };
    let sel_bg = m
        .style
        .map_or_else(|| theme_ext::selection_color(tokens), |s| s.selected_fill);

    // --- Assemble row ---
    let pad_left = (depth as f32) * m.indent + BASE_PAD_LEFT;

    let mut r: Row<Element<'static, TreeMsg>> = Row::new()
        .spacing(ELEM_GAP)
        .align_y(iced::Alignment::Center);
    if m.style.is_some() {
        // Fill the fixed-height button so the content centres in it.
        r = r.height(Length::Fill);
    }

    // Left indent
    if pad_left > 0.0 {
        r = r.push(Space::new().width(pad_left).boxed());
    }

    // Chevron — SVG icon (Unicode triangles render as colored emoji on Windows)
    if is_expandable {
        r = r.push(crate::chevron::chevron(node.expanded, m.font, chrome_c).boxed());
    } else {
        r = r.push(Space::new().width(m.chevron).boxed());
    }

    // Icon — full-colour bundled SVG, the active project root's tinted with
    // the accent. Kind tags (a styled tree's option): a leaf's badge leads
    // the row in place of its icon, a problem leaf leads with a warn glyph
    // and trails its badge as a pill, and branches draw no icon.
    // The badge is data (a count, a file kind) or text the caller localized.
    let badge_label = node.badge.as_ref().map(|badge| raw(badge.clone()));
    let leading_tag = (kind_tags && !is_expandable && !problem)
        .then(|| badge_label.clone())
        .flatten();
    if let Some(tag) = leading_tag.clone() {
        r = r.push(kind_tag::kind_tag(tag, m.badge, tone_fill, tone_ink));
        r = r.push(Space::new().width(ICON_LABEL_GAP).boxed());
    } else if problem {
        r = r.push(pill::warn_glyph(m.icon, tone_ink));
        r = r.push(Space::new().width(ICON_LABEL_GAP).boxed());
    } else if let Some(fill) = node.swatch {
        r = r.push(marks::swatch(fill, m.icon * 0.75));
        r = r.push(Space::new().width(ICON_LABEL_GAP).boxed());
    } else if !(kind_tags && is_expandable) {
        let icon_w = svg(node.icon.svg()).width(m.icon).height(m.icon);
        let icon_w = if node.accent && depth == 0 {
            let accent = theme_ext::accent(tokens);
            icon_w.style(move |_: &Theme, _| svg::Style {
                color: Some(accent),
                ..Default::default()
            })
        } else {
            icon_w
        };
        r = r.push(icon_w.boxed());
        // Dedicated icon → label gap. `ELEM_GAP` alone (2 px) leaves the
        // label visually kerned into the icon; a wider spacer just after
        // the icon opens the gap without affecting the chevron→icon
        // alignment that's already tight-on-purpose.
        r = r.push(Space::new().width(ICON_LABEL_GAP).boxed());
    }

    // Label, no wrap: on a styled row it fills the room the trailing marks
    // leave and ends in an ellipsis; a legacy row's is cut by the panel.
    // The accented root (active project) is bold; a group header and, on a
    // tree that marks it, the active row are weight 500.
    let styled = m.style.is_some();
    let mut label = text(raw(node.label.clone()))
        .size(group.map_or(m.font, |_| pill::section(m.font)))
        .color(txt_c)
        .line_height(iced::widget::text::LineHeight::Relative(1.0))
        .wrapping(iced::widget::text::Wrapping::None);
    let weight = if node.accent && depth == 0 {
        Some(iced::font::Weight::Bold)
    } else {
        (group.is_some() || (edge && node.is_active)).then_some(iced::font::Weight::Medium)
    };
    if let Some(weight) = weight {
        label = label.font(iced::Font {
            weight,
            ..crate::ui_font::regular()
        });
    }
    r = r.push(if styled {
        let strike = problem.then(|| label::strike_ink(tone_ink));
        label::cell(label.ellipsis(iced::widget::text::Ellipsis::End), strike)
    } else {
        label.boxed()
    });

    // Themed meta note, right-aligned ahead of the badge.
    let meta = node.meta.as_ref().filter(|_| styled);
    if let Some(meta) = meta {
        r = r.push(label::spacer(styled));
        r = r.push(
            text(raw(meta.clone()))
                .size(m.badge)
                .font(iced::Font::MONOSPACE)
                .color(theme_ext::text_secondary(tokens))
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed(),
        );
        r = r.push(Space::new().width(RIGHT_INDICATOR_GAP).boxed());
    }

    // Badge (right-aligned, very muted, single line); a leading kind tag
    // already shows it.
    if let Some(badge) = badge_label.filter(|_| leading_tag.is_none()) {
        if meta.is_none() {
            r = r.push(label::spacer(styled));
        }
        // Themed rows draw a group's count as a mono note and any other
        // badge as a toned pill; legacy rows as muted text.
        r = r.push(match (group, m.style) {
            (Some(g), _) => pill::count(badge, m.font, g.muted),
            (None, Some(_)) => pill::pill(badge, m.font, tone_fill, tone_ink),
            (None, None) => text(badge)
                .size(m.badge)
                .color(badge_c)
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed(),
        });
    }

    // Right-side dot, after the badge: open, or unsaved (which implies
    // open). The open dot is neutral; the accent marks the active project.
    if node.is_open || node.is_dirty {
        if (node.badge.is_none() || leading_tag.is_some()) && meta.is_none() {
            r = r.push(label::spacer(styled));
        } else {
            r = r.push(Space::new().width(RIGHT_INDICATOR_GAP).boxed());
        }
        r = r.push(marks::state_dot(node.is_dirty, chrome_c, tokens));
    }

    // Click action
    let msg = if is_expandable {
        TreeMsg::Toggle(key.to_vec())
    } else {
        TreeMsg::Select(key.to_vec())
    };

    // Button with hover/selection styling. The active row gets a
    // dimmer-than-selection fill, or the full one on a tree that marks it
    // with an edge.
    let is_active = node.is_active;
    let active_bg = Color {
        a: if edge { sel_bg.a } else { 0.45 },
        ..sel_bg
    };
    let row_radius = m.style.map_or(2.0, |s| s.radius);
    let row_btn = button(r)
        .padding(style::row_padding(
            m.style.as_ref(),
            m.pad_v,
            f32::from(PAD_R),
        ))
        .width(Length::Fill)
        .height(
            m.style
                .map_or(Length::Shrink, |s| Length::Fixed(s.row_height)),
        )
        .on_press(msg)
        .style(move |_theme: &Theme, status: button::Status| {
            let bg = match (is_sel, is_active, status) {
                (true, _, _) => Some(Background::Color(sel_bg)),
                (false, _, button::Status::Hovered | button::Status::Pressed) => {
                    Some(Background::Color(hov_bg))
                }
                (false, true, _) => Some(Background::Color(active_bg)),
                _ => None,
            };
            button::Style {
                background: bg,
                text_color: txt_c,
                border: Border {
                    radius: row_radius.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            }
        });

    // Right-click → tree-scoped context menu. `mouse_area` wraps the
    // button so left-press still reaches the button's `on_press`; only
    // `on_right_press` is intercepted here.
    let row_element = mouse_area(row_btn).on_right_press(TreeMsg::ContextMenu(key.to_vec()));
    col = col.push(marks::with_edge(
        row_element.boxed(),
        is_active,
        m.style.as_ref(),
    ));

    // Expanded children
    if is_expandable && node.expanded {
        if has_kids {
            for child in &node.children {
                key.push(child.key.clone());
                col = render_node(col, child, depth + 1, key, draw);
                key.pop();
            }
        } else if let Some(label) = empty {
            // The empty-folder indicator — matches React's italic muted placeholder
            let empty_pad = ((depth + 1) as f32) * m.indent + BASE_PAD_LEFT + m.chevron + ELEM_GAP;
            let muted = theme_ext::text_secondary(tokens);
            let empty_c = Color::from_rgba(muted.r, muted.g, muted.b, 0.3);
            col = col.push(
                container(
                    text(label.clone())
                        .size(m.empty)
                        .color(empty_c)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .padding(iced::Padding {
                    top: 2.0,
                    right: 0.0,
                    bottom: 2.0,
                    left: empty_pad,
                })
                .boxed(),
            );
        }
    }

    col
}

// ─── State Helpers ────────────────────────────────────────────

/// The current index path of the row `key` names, or `None` when that row
/// no longer exists (it was removed, or an ancestor was).
///
/// Index paths are only valid for the tree they were read from; resolve a
/// stored [`TreeKey`] right before use instead of keeping the path.
pub fn resolve_path(roots: &[TreeNode], key: &[String]) -> Option<Vec<usize>> {
    let mut siblings = roots;
    let mut path = Vec::with_capacity(key.len());
    for wanted in key {
        let index = siblings.iter().position(|n| &n.key == wanted)?;
        path.push(index);
        siblings = &siblings[index].children;
    }
    (!path.is_empty()).then_some(path)
}

/// The [`TreeKey`] of the row at index `path`, or `None` when out of range.
pub fn key_of(roots: &[TreeNode], path: &[usize]) -> Option<TreeKey> {
    let mut siblings = roots;
    let mut key = Vec::with_capacity(path.len());
    for &index in path {
        let node = siblings.get(index)?;
        key.push(node.key.clone());
        siblings = &node.children;
    }
    (!key.is_empty()).then_some(key)
}

/// Get a node by path (immutable).
pub fn get_node<'a>(roots: &'a [TreeNode], path: &[usize]) -> Option<&'a TreeNode> {
    if path.is_empty() {
        return None;
    }
    let mut current = roots.get(path[0])?;
    for &idx in &path[1..] {
        current = current.children.get(idx)?;
    }
    Some(current)
}

/// Toggle expand/collapse at the given path.
pub fn toggle(roots: &mut [TreeNode], path: &[usize]) {
    if let Some(node) = get_node_mut(roots, path) {
        node.expanded = !node.expanded;
    }
}

fn get_node_mut<'a>(roots: &'a mut [TreeNode], path: &[usize]) -> Option<&'a mut TreeNode> {
    if path.is_empty() {
        return None;
    }
    let mut current = roots.get_mut(path[0])?;
    for &idx in &path[1..] {
        current = current.children.get_mut(idx)?;
    }
    Some(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> Vec<TreeNode> {
        vec![TreeNode::branch(
            "proj",
            TreeIcon::Folder,
            vec![TreeNode::branch(
                "Source Documents",
                TreeIcon::Folder,
                vec![
                    TreeNode::leaf("b.snxsch", TreeIcon::SnxSchematic),
                    TreeNode::leaf("c.snxsch", TreeIcon::SnxSchematic),
                ],
            )],
        )]
    }

    #[test]
    fn text_size_defaults_to_the_compact_tree_size_and_is_overridable() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let roots = tree();
        let view = TreeView::new(&roots, &tokens);
        assert_eq!(view.text_size, 10.5);
        assert_eq!(Metrics::for_text_size(view.text_size).font, 10.5);
        let view = view.text_size(12.0);
        let m = Metrics::for_text_size(view.text_size);
        assert_eq!(view.text_size, 12.0);
        assert_eq!(m.font, 12.0);
        assert!(m.badge < m.font && m.icon > ICON_SZ);
        assert_eq!(
            m.chevron,
            crate::chevron::side(m.font),
            "tree rows use the shared chevron box"
        );
    }

    /// The empty-folder row reads the caller's catalog text; the widget
    /// holds no English of its own.
    #[test]
    fn the_empty_folder_label_comes_from_the_caller() {
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let roots = tree();
        assert!(TreeView::new(&roots, &tokens).empty_label.is_none());
        let en = signex_i18n::I18n::en_us();
        let label = signex_i18n::t!(en, signex_i18n::ids::PANELS_TREE_EMPTY);
        let view = TreeView::new(&roots, &tokens).empty_label(label);
        let shown = view.empty_label.map(|label| label.to_string());
        assert_eq!(shown.as_deref(), Some("(empty)"));
    }

    fn key(parts: &[&str]) -> TreeKey {
        parts.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn key_of_lists_every_ancestor_key_root_first() {
        let roots = tree();
        assert_eq!(
            key_of(&roots, &[0, 0, 1]),
            Some(key(&["proj", "Source Documents", "c.snxsch"]))
        );
    }

    #[test]
    fn key_follows_its_row_when_a_sibling_is_inserted_before_it() {
        let mut roots = tree();
        let selected = key(&["proj", "Source Documents", "c.snxsch"]);
        assert_eq!(resolve_path(&roots, &selected), Some(vec![0, 0, 1]));

        roots[0].children[0]
            .children
            .insert(0, TreeNode::leaf("a.snxsch", TreeIcon::SnxSchematic));

        let path = resolve_path(&roots, &selected).expect("row still exists");
        assert_eq!(path, vec![0, 0, 2], "index shifted, identity did not");
        assert_eq!(get_node(&roots, &path).unwrap().label, "c.snxsch");
    }

    #[test]
    fn key_of_a_removed_row_resolves_to_nothing_not_to_a_neighbour() {
        let mut roots = tree();
        let selected = key(&["proj", "Source Documents", "b.snxsch"]);
        roots[0].children[0].children.remove(0);
        assert_eq!(resolve_path(&roots, &selected), None);
    }

    #[test]
    fn explicit_key_survives_a_label_change() {
        let before = TreeNode::leaf("a.snxsch", TreeIcon::File).with_key("/p/a.snxsch");
        let after = TreeNode::leaf("a.snxsch  (missing)", TreeIcon::File).with_key("/p/a.snxsch");
        assert_eq!(before.key, after.key);
        assert_ne!(before.label, after.label);
    }

    #[test]
    fn a_row_has_no_swatch_unless_one_is_set() {
        assert_eq!(TreeNode::leaf("a", TreeIcon::File).swatch, None);
        assert_eq!(
            TreeNode::branch("b", TreeIcon::Folder, Vec::new()).swatch,
            None
        );
        let red = Color::from_rgb8(200, 0, 0);
        assert_eq!(
            TreeNode::leaf("a", TreeIcon::File).with_swatch(red).swatch,
            Some(red)
        );
    }

    #[test]
    fn a_name_without_an_extension_gets_the_plain_file_icon() {
        assert_eq!(TreeIcon::for_path("snxsch"), TreeIcon::File);
        assert_eq!(TreeIcon::for_path("SNXPRJ"), TreeIcon::File);
        assert_eq!(TreeIcon::for_path("dir.snxpcb/notes"), TreeIcon::File);
        assert_eq!(TreeIcon::for_path("a.snxsch"), TreeIcon::SnxSchematic);
        assert_eq!(TreeIcon::for_path("/p/Top.SNXPRJ"), TreeIcon::SnxProject);
    }

    #[test]
    fn empty_key_and_empty_path_resolve_to_nothing() {
        let roots = tree();
        assert_eq!(resolve_path(&roots, &[]), None);
        assert_eq!(key_of(&roots, &[]), None);
        assert_eq!(key_of(&roots, &[3]), None);
    }
}
