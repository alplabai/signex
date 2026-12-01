//! Graphite looks of the panel contents: the project tree rows, the
//! panel buttons and list rows.

use iced::widget::{column, container, row};
use iced::{Border, Color, Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;
use signex_widgets::tree_view::{BadgeTone, GroupRows, TreeIcon, TreeNode, TreeStyle};

use super::{ErcSeverityLite, PanelContext, PanelMsg};
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, Radii, Spacing, TypeScale, pill_colors, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Corner radius of a Properties field.
pub const PROPERTY_FIELD_RADIUS: f32 = 7.0;

/// Row look of the Projects tree: the `selected` fill and ink, 24 px rows, kind
/// tags ahead of the file names and no folder icons (#2262); uppercase
/// group headers with a plain count, an accent edge on the open document
/// and missing files in the error tone (mockup row 19).
pub fn tree_style(tokens: &ThemeTokens) -> TreeStyle {
    let tone = |t: PillTone| pill_colors(tokens, t);
    let r = resolve(tokens);
    TreeStyle::new(selected_row_fill(tokens), selected_row_inks(tokens).0)
        .kind_tags()
        .badge_tones([
            tone(PillTone::Neutral),
            tone(PillTone::Info),
            tone(PillTone::Ok),
            crate::styles::violet_pair(tokens),
            tone(PillTone::Warn),
        ])
        .err_tone(tone(PillTone::Err))
        .group_rows(GroupRows {
            ink: r.ink3,
            muted: r.ink4,
        })
        .active_edge(ti(tokens.accent))
}

/// Short kind badge of a document row, with its tint: SCH info, PCB ok,
/// LIB violet, BOM warn, OUT and BLK (a block diagram) neutral.
fn kind_badge(node: &TreeNode) -> Option<(&'static str, BadgeTone)> {
    // File-extension match, not UI text: ASCII lowercase in every language.
    // ast-grep-ignore: no-case-in-view
    let label = node.label.to_ascii_lowercase();
    let ext = |e: &str| label.contains(e);
    if ext(".snxbom") {
        return Some(("BOM", BadgeTone::Warn));
    }
    if ext(".snxout") {
        return Some(("OUT", BadgeTone::Neutral));
    }
    let tag = match node.icon {
        TreeIcon::SnxSchematic | TreeIcon::Schematic | TreeIcon::Sheet => "SCH",
        TreeIcon::SnxPcb | TreeIcon::Pcb => "PCB",
        TreeIcon::SnxLibrary | TreeIcon::SnxSymbol | TreeIcon::SnxFootprint => "LIB",
        TreeIcon::SnxBlockDiagram => return Some(("BLK", BadgeTone::Neutral)),
        _ => return None,
    };
    Some((tag, kind_tone(node.icon)?))
}

/// Tag tone of a document kind: schematic info, board ok, library violet.
/// The Add New flyouts tint their glyphs from this too (mockup row 20).
pub(crate) fn kind_tone(icon: TreeIcon) -> Option<BadgeTone> {
    match icon {
        TreeIcon::SnxSchematic | TreeIcon::Schematic | TreeIcon::Sheet => Some(BadgeTone::Info),
        TreeIcon::SnxPcb | TreeIcon::Pcb => Some(BadgeTone::Ok),
        TreeIcon::SnxLibrary | TreeIcon::SnxSymbol | TreeIcon::SnxFootprint => {
            Some(BadgeTone::Violet)
        }
        _ => None,
    }
}

/// Copy of the project tree with Graphite badges: a count on each group
/// header (depth 1), a kind tag on each document row. A row the panel
/// already marked as a problem ([`BadgeTone::Err`], "missing") keeps it.
pub fn decorate_tree(roots: &[TreeNode]) -> Vec<TreeNode> {
    fn walk(node: &TreeNode, depth: usize) -> TreeNode {
        let mut out = node.clone();
        out.children = node.children.iter().map(|c| walk(c, depth + 1)).collect();
        if depth == 1 && node.is_folder {
            out.badge = Some(count_documents(node).to_string());
        } else if node.children.is_empty()
            && !node.is_folder
            && node.badge_tone != BadgeTone::Err
            && let Some((tag, tone)) = kind_badge(node)
        {
            out.badge = Some(tag.to_string());
            out.badge_tone = tone;
        }
        out
    }
    fn count_documents(node: &TreeNode) -> usize {
        node.children
            .iter()
            // A room is not a document (#3305).
            .filter(|c| !super::is_room_row(c))
            .map(|c| {
                if c.children.is_empty() && !c.is_folder {
                    1
                } else {
                    1 + count_documents(c)
                }
            })
            .sum()
    }
    roots.iter().map(|n| walk(n, 0)).collect()
}

/// Fill of the selected row in a tree or list (Projects, SCH Library,
/// Footprint Library, the Library Browser and the panel tables): the
/// `selected` token of the Selected-option look (#3245). Text on it takes
/// [`selected_row_inks`].
pub fn selected_row_fill(tokens: &ThemeTokens) -> Color {
    signex_widgets::theme_ext::selected(tokens)
}

/// `(text, secondary text)` on [`selected_row_fill`].
pub fn selected_row_inks(tokens: &ThemeTokens) -> (Color, Color) {
    (
        signex_widgets::theme_ext::selected_ink(tokens),
        signex_widgets::theme_ext::selected_ink_muted(tokens),
    )
}

/// Translucent state wash at `alpha`: the text colour, so it also works on
/// the light theme.
pub fn wash_fn(tokens: &ThemeTokens) -> impl Fn(f32) -> Color + Copy + 'static {
    let base = ti(tokens.text);
    move |alpha| Color { a: alpha, ..base }
}

/// "2 h ago" style age of a commit.
fn age(i18n: &I18n, time: chrono::DateTime<chrono::Utc>) -> Localized {
    let secs = (chrono::Utc::now() - time).num_seconds().max(0);
    match secs {
        0..=59 => t!(i18n, ids::PANELS_SUMMARY_AGE_NOW),
        60..=3599 => t!(i18n, ids::PANELS_SUMMARY_AGE_MINUTES, "count" => secs / 60),
        3600..=86399 => t!(i18n, ids::PANELS_SUMMARY_AGE_HOURS, "count" => secs / 3600),
        _ => t!(i18n, ids::PANELS_SUMMARY_AGE_DAYS, "count" => secs / 86400),
    }
}

/// One cell of the summary grid: a caption over a value.
fn summary_cell<'a>(
    tokens: &ThemeTokens,
    caption: Localized,
    value: Localized,
    color: Color,
) -> Element<'a, PanelMsg> {
    let r = resolve(tokens);
    column![
        text(caption).size(TS.caption).color(r.ink4).boxed(),
        text(value)
            .size(TS.caption)
            .color(color)
            .font(iced::Font {
                weight: iced::font::Weight::Semibold,
                ..signex_widgets::ui_font::regular()
            })
            .boxed(),
    ]
    .spacing(2)
    .width(Length::FillPortion(1))
    .boxed()
}

/// The DRC cell: the open board's unwaived violations from its last run, or
/// "Not run" when no board in view has a report.
fn drc_value(ctx: &PanelContext) -> (Localized, Color) {
    let i18n = &*ctx.i18n;
    match ctx.pcb_drc.as_ref().filter(|d| d.ran) {
        Some(drc) => {
            let count = drc.rows.iter().filter(|row| row.waiver.is_none()).count();
            let color = if count > 0 {
                ti(ctx.tokens.error)
            } else {
                resolve(&ctx.tokens).ink3
            };
            (
                t!(i18n, ids::PANELS_SUMMARY_DRC_VIOLATIONS, "count" => count),
                color,
            )
        }
        None => (
            t!(i18n, ids::PANELS_SUMMARY_NOT_RUN),
            resolve(&ctx.tokens).ink3,
        ),
    }
}

/// The Projects panel footer card: ERC counts, DRC and "Last commit".
/// ERC and DRC read "Not run" until a check has run (#2262). "Unrouted" is
/// left out: no routing status exists to count.
/// "Last commit" shows only when the active project has git and its history
/// has loaded.
pub(crate) fn summary_card<'a>(ctx: &PanelContext) -> Option<Element<'a, PanelMsg>> {
    let tokens = &ctx.tokens;
    let i18n = &*ctx.i18n;
    let r = resolve(tokens);
    let count = |severity| {
        ctx.erc_diagnostics
            .iter()
            .filter(|d| d.severity == severity)
            .count()
    };
    let (erc, erc_color) = if !ctx.erc_ran && ctx.erc_diagnostics.is_empty() {
        (t!(i18n, ids::PANELS_SUMMARY_NOT_RUN), r.ink3)
    } else {
        let errors = count(ErcSeverityLite::Error);
        let warnings = count(ErcSeverityLite::Warning);
        let color = if errors > 0 {
            ti(tokens.error)
        } else if warnings > 0 {
            ti(tokens.warning)
        } else {
            r.ink3
        };
        (
            t!(
                i18n,
                ids::PANELS_SUMMARY_ERC_COUNTS,
                "errors" => errors,
                "warnings" => warnings
            ),
            color,
        )
    };
    let (drc, drc_color) = drc_value(ctx);
    let mut cells = vec![
        summary_cell(tokens, t!(i18n, ids::PANELS_SUMMARY_ERC), erc, erc_color),
        summary_cell(tokens, t!(i18n, ids::PANELS_SUMMARY_DRC), drc, drc_color),
    ];
    let has_git = ctx
        .projects
        .iter()
        .any(|p| p.is_active && p.version_control);
    if has_git
        && ctx.history.mode == super::history::HistoryRenderMode::Ready
        && let Some(last) = ctx.history.entries.first()
    {
        cells.push(summary_cell(
            tokens,
            t!(i18n, ids::PANELS_SUMMARY_LAST_COMMIT),
            age(i18n, last.time),
            r.ink3,
        ));
    }
    let mut grid: iced::widget::Column<Element<'a, PanelMsg>> =
        iced::widget::Column::new().spacing(8).width(Length::Fill);
    let mut cells = cells.into_iter();
    while let Some(first) = cells.next() {
        let second = cells.next().unwrap_or_else(|| {
            iced::widget::space::horizontal()
                .width(Length::FillPortion(1))
                .boxed()
        });
        let line: iced::widget::Row<Element<'a, PanelMsg>> =
            row![first, second].spacing(10).width(Length::Fill);
        grid = grid.push(line.boxed());
    }
    let (fill, edge) = (ti(tokens.toolbar_bg), ti(tokens.border));
    Some(
        container(grid)
            .padding(10)
            .width(Length::Fill)
            .style(move |_: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(fill)),
                border: Border {
                    width: 1.0,
                    color: edge,
                    radius: Radii::GRAPHITE.card.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
            .boxed(),
    )
}

/// A hint tooltip of a panel control in the shared floating-card look
/// (opaque paper, border and shadow, as the context menu), so the hint
/// stays readable over the rows it floats on.
pub fn hint_tooltip<'a, M: 'a>(
    content: Element<'a, M>,
    hint: Localized,
    tokens: &ThemeTokens,
    position: iced::widget::tooltip::Position,
) -> Element<'a, M> {
    let tip = container(text(hint).size(TS.caption).color(ti(tokens.text)))
        .padding([SP.xs, SP.s])
        .style(crate::styles::context_menu(tokens));
    signex_widgets::tooltip(content, tip, position)
        .gap(SP.xs)
        .boxed()
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};
    use signex_widgets::tree_view::TreeView;

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

    /// #2262, #3245: the Projects tree and the SCH / Footprint Library rows
    /// select with the `selected` fill and ink: a neutral grey under the
    /// Neutral look, the solid accent under Accent, never the copper wash.
    #[test]
    fn tree_and_library_rows_select_with_the_selected_fill() {
        use signex_types::theme::SelectedSegmentLook;
        for id in THEMES {
            let neutral = theme_tokens(id);
            let r = resolve(&neutral);
            assert_eq!(
                selected_row_fill(&neutral),
                r.selected,
                "{id:?} library rows"
            );
            assert_ne!(r.selected, ti(neutral.accent), "{id:?}: Neutral is neutral");
            assert_ne!(r.selected, r.accent_soft, "{id:?}");
            let accent = SelectedSegmentLook::Accent.apply(id, neutral);
            assert_eq!(
                selected_row_fill(&accent),
                ti(accent.accent),
                "{id:?} Accent"
            );
            for t in [neutral, accent] {
                let style = tree_style(&t);
                let r = resolve(&t);
                assert_eq!(style.selected_fill, r.selected, "{id:?} tree row");
                assert_eq!(style.selected_ink, r.selected_ink, "{id:?} tree ink");
                assert_eq!(
                    selected_row_inks(&t),
                    (r.selected_ink, r.selected_ink_muted)
                );
            }
        }
    }

    /// #2262: a document row leads with its kind tag ("SCH") where the old
    /// tree drew a coloured file icon and a right-aligned tag.
    #[test]
    fn a_document_row_leads_with_its_kind_tag() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        let group = TreeNode::branch(
            "Schematics",
            TreeIcon::Folder,
            vec![TreeNode::leaf("power.snxsch", TreeIcon::SnxSchematic).with_key("p")],
        )
        .with_key("Schematics");
        let mut root = TreeNode::branch("demo", TreeIcon::SnxProject, vec![group]).with_key("demo");
        root.expanded = true;
        root.children[0].expanded = true;
        let decorated = decorate_tree(&[root]);
        let tree = TreeView::new(&decorated, &t).style(tree_style(&t)).view();
        let texts = crate::layout_probe::lay_out_texts(tree, iced::Size::new(240.0, 200.0));
        let tag = crate::layout_probe::find(&texts, "SCH").bounds;
        let name = crate::layout_probe::find(&texts, "power.snxsch").bounds;
        assert!(
            tag.x + tag.width <= name.x,
            "tag {tag:?} is not ahead of {name:?}"
        );
    }

    /// Mockup row 19: a missing file's row keeps the problem badge the panel gave it:
    /// no kind tag ahead of the name, the "missing" pill after it.
    #[test]
    fn a_problem_row_trails_its_pill_and_has_no_kind_tag() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        let row = TreeNode::leaf("gone.snxsch", TreeIcon::SnxSchematic)
            .with_key("g")
            .with_badge("missing")
            .with_badge_tone(BadgeTone::Err);
        let decorated = decorate_tree(&[row]);
        assert_eq!(decorated[0].badge.as_deref(), Some("missing"));
        let tree = TreeView::new(&decorated, &t).style(tree_style(&t)).view();
        let texts = crate::layout_probe::lay_out_texts(tree, iced::Size::new(240.0, 40.0));
        assert!(texts.iter().all(|x| x.text != "SCH"), "{texts:#?}");
        let name = crate::layout_probe::find(&texts, "gone.snxsch").bounds;
        let pill = crate::layout_probe::find(&texts, "missing").bounds;
        assert!(
            name.x + name.width <= pill.x,
            "pill {pill:?} is not after {name:?}"
        );
    }

    /// Mockup row 19: the open document's row takes the full selection fill and a 2 px
    /// accent edge left of the fill; another row has no edge.
    #[test]
    fn the_active_row_has_the_accent_edge_and_the_selected_fill() {
        for id in THEMES {
            let t = theme_tokens(id);
            let (w, h) = (200usize, 24usize);
            let draw = |active: bool| {
                let roots = [TreeNode::leaf("a.snxsch", TreeIcon::SnxSchematic)
                    .with_key("a")
                    .with_active(active)];
                let tree = TreeView::new(&roots, &t).style(tree_style(&t)).view();
                crate::layout_probe::draw_pixels(tree, iced::Size::new(w as f32, h as f32))
            };
            let at = |pixels: &[u8], x: usize, y: usize| {
                let i = (y * w + x) * 4;
                [pixels[i], pixels[i + 1], pixels[i + 2]]
            };
            let near = |got: [u8; 3], want: Color| {
                let want = [want.r, want.g, want.b].map(|v| (v * 255.0).round() as u8);
                got.iter().zip(want).all(|(g, e)| g.abs_diff(e) <= 2)
            };
            let active = draw(true);
            // The edge: 2 px wide at the tree's left, clear of its rounded ends.
            assert!(
                near(at(&active, 3, h / 2), ti(t.accent)),
                "{id:?}: edge {:?}",
                at(&active, 3, h / 2)
            );
            assert!(
                near(at(&active, w * 3 / 4, h / 2), selected_row_fill(&t)),
                "{id:?}: fill {:?}",
                at(&active, w * 3 / 4, h / 2)
            );
            let idle = draw(false);
            assert!(
                !near(at(&idle, 3, h / 2), ti(t.accent)),
                "{id:?}: idle edge"
            );
        }
    }

    /// The selected Projects row is drawn in the `selected` fill (#3245).
    #[test]
    fn the_selected_tree_row_is_drawn_in_the_selected_fill() {
        for id in THEMES {
            let t = theme_tokens(id);
            let roots = [TreeNode::leaf("a.snxsch", TreeIcon::SnxSchematic).with_key("a")];
            let key = ["a".to_string()];
            let tree = TreeView::new(&roots, &t)
                .style(tree_style(&t))
                .selected(&key)
                .view();
            let (w, h) = (200usize, 24usize);
            let pixels =
                crate::layout_probe::draw_pixels(tree, iced::Size::new(w as f32, h as f32));
            // Middle of the row, right of the label and clear of the corners.
            let at = (h / 2 * w + w * 3 / 4) * 4;
            let drawn = [pixels[at], pixels[at + 1], pixels[at + 2]];
            let n = selected_row_fill(&t);
            let want = [n.r, n.g, n.b].map(|v| (v * 255.0).round() as u8);
            for (d, e) in drawn.iter().zip(want) {
                assert!(
                    d.abs_diff(e) <= 2,
                    "{id:?}: row {drawn:?}, selection {want:?}"
                );
            }
        }
    }
}

#[cfg(test)]
mod summary_tests {
    use super::*;
    use crate::layout_probe::lay_out_texts;
    use signex_drc::ViolationKind;

    fn context() -> PanelContext {
        let (app, _boot) = crate::app::Signex::new();
        app.document_view.panel_ctx.clone()
    }

    fn texts(ctx: &PanelContext) -> Vec<String> {
        let card = summary_card(ctx).expect("the card builds");
        lay_out_texts(card, iced::Size::new(240.0, 200.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect()
    }

    fn drc_row(index: usize, waiver: Option<&str>) -> super::super::DrcRow {
        super::super::DrcRow {
            index,
            kind: ViolationKind::Clearance,
            a: "GND".into(),
            b: "VCC".into(),
            measured_mm: "0.100".into(),
            required_mm: "0.150".into(),
            over_maximum: false,
            x_mm: "1.000".into(),
            y_mm: "2.000".into(),
            layer: None,
            layers: Vec::new(),
            key: format!("k{index}"),
            rule: "builtin::clearance".into(),
            severity: None,
            objects: 2,
            waiver: waiver.map(str::to_string),
        }
    }

    /// #2262: before any check runs, ERC and DRC read "Not run", not a dash.
    #[test]
    fn checks_that_have_not_run_say_so() {
        let ctx = context();
        let shown = texts(&ctx);
        assert_eq!(
            shown.iter().filter(|t| *t == "Not run").count(),
            2,
            "{shown:#?}"
        );
        assert!(shown.iter().all(|t| t != "—"), "{shown:#?}");
    }

    /// A clean ERC run reads as zero counts, and a DRC report counts its
    /// unwaived violations.
    #[test]
    fn a_clean_erc_run_and_a_drc_report_show_their_counts() {
        let mut ctx = context();
        ctx.erc_ran = true;
        ctx.pcb_drc = Some(super::super::DrcPanel {
            ran: true,
            rows: vec![drc_row(0, None), drc_row(1, Some("accepted"))],
            ..super::super::DrcPanel::default()
        });
        let shown = texts(&ctx);
        assert!(shown.iter().any(|t| t == "0 errors · 0 warn"), "{shown:#?}");
        assert!(shown.iter().any(|t| t == "1 violation"), "{shown:#?}");
        assert!(shown.iter().all(|t| t != "Not run"), "{shown:#?}");
    }
}
