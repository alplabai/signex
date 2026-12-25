//! Mockup row 19 looks (#3479): the dashed hint cards, the unsaved dot of a
//! tree row and the Last commit caption, in Graphite Light and Dark.

use super::*;
use crate::layout_probe::{draw_pixels, lay_out_texts};
use crate::styles::tokens::resolve;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::tree_view::TreeView;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// The empty and no-match cards share one dashed `line_strong` edge at card
/// corners; a solid one would have no dash.
#[test]
fn the_hint_cards_have_a_dashed_line_strong_edge() {
    for id in THEMES {
        let t = theme_tokens(id);
        let outline = empty::hint_outline(&t);
        assert_eq!(outline.color, resolve(&t).line_strong, "{id:?}");
        assert_eq!(outline.width, crate::styles::HAIRLINE, "{id:?}");
        assert_eq!(
            outline.radius,
            crate::styles::Radii::GRAPHITE.card,
            "{id:?}"
        );
        assert!(outline.dash.iter().all(|d| *d > 0.0), "{id:?}: not dashed");
    }
}

/// The unsaved dot of a row is the accent at 7 px, as the tab strip's dot.
#[test]
fn the_unsaved_dot_is_a_seven_px_accent_dot() {
    let (w, h) = (200usize, 24usize);
    for id in THEMES {
        let t = theme_tokens(id);
        let roots = [TreeNode::leaf("a.snxsch", TreeIcon::SnxSchematic)
            .with_key("a")
            .with_dirty(true)];
        let tree = TreeView::new(&roots, &t)
            .style(super::super::graphite::tree_style(&t))
            .view();
        let pixels = draw_pixels(tree, iced::Size::new(w as f32, h as f32));
        let accent = crate::styles::ti(t.accent);
        let want = [accent.r, accent.g, accent.b].map(|v| (v * 255.0).round() as u8);
        let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
        for y in 0..h {
            for x in w / 2..w {
                let at = (y * w + x) * 4;
                let hit = (0..3).all(|c| pixels[at + c].abs_diff(want[c]) <= 3);
                if hit {
                    (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
                }
            }
        }
        assert!(x0 != usize::MAX, "{id:?}: no accent dot drawn");
        let (dx, dy) = (x1 - x0 + 1, y1 - y0 + 1);
        assert!(
            (5..=7).contains(&dx) && (5..=7).contains(&dy),
            "{id:?}: {dx}x{dy}"
        );
    }
}

/// A missing file's row as the panel shows it: its plain name and the
/// "missing" pill, on the problem tone.
fn missing_row(name: &str) -> TreeNode {
    TreeNode::leaf(name, TreeIcon::SnxSchematic)
        .with_key(name)
        .with_badge("missing")
        .with_badge_tone(BadgeTone::Err)
}

/// The Projects tree of `roots` as the panel draws it, in tokens `t`.
fn styled_tree<'a>(
    roots: &'a [TreeNode],
    t: &'a signex_types::theme::ThemeTokens,
) -> Element<'static, TreeMsg> {
    TreeView::new(roots, t)
        .text_size(TS.body)
        .style(super::super::graphite::tree_style(t))
        .view()
}

/// Mockup rows 27 and 33 (#3479 T9): in a narrow panel a missing file's
/// long name ends before its "missing" pill, and the pill stays inside the
/// panel, in both themes.
#[test]
fn a_long_missing_name_is_cut_and_its_pill_stays_inside_the_panel() {
    use crate::layout_probe::find;
    let window = iced::Size::new(180.0, 24.0);
    let name = "a-very-long-schematic-file-name.snxsch";
    for id in THEMES {
        let t = theme_tokens(id);
        let roots = [missing_row(name)];
        let texts = lay_out_texts(styled_tree(&roots, &t), window);
        let pill = find(&texts, "missing").bounds;
        let wide = lay_out_texts(styled_tree(&roots, &t), iced::Size::new(800.0, 24.0));
        let whole = find(&wide, "missing").bounds;
        assert!(
            (pill.width - whole.width).abs() < 0.5,
            "{id:?}: the pill is squeezed to {} of {} px",
            pill.width,
            whole.width
        );
        assert!(
            pill.x + pill.width <= window.width,
            "{id:?}: the pill ends at {} in a {} px panel",
            pill.x + pill.width,
            window.width
        );
        let shown = find(&texts, name).bounds;
        assert!(
            shown.x + shown.width <= pill.x,
            "{id:?}: the name {shown:?} runs into the pill {pill:?}"
        );
    }
}

/// Mockup row 27 (#3479 S24, `.missing .nm`): a missing file's name is
/// struck through. One pixel row across the name is ink from end to end,
/// which the gaps between bare glyphs never are.
#[test]
fn a_missing_name_is_struck_through() {
    use crate::layout_probe::find;
    let window = iced::Size::new(240.0, 24.0);
    let name = "gone.snxsch";
    for id in THEMES {
        let t = theme_tokens(id);
        let roots = [missing_row(name)];
        let shown = find(&lay_out_texts(styled_tree(&roots, &t), window), name).bounds;
        let pixels = draw_pixels(styled_tree(&roots, &t), window);
        let w = window.width as usize;
        let at = |x: usize, y: usize| {
            let i = (y * w + x) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        let (x0, x1) = (shown.x.ceil() as usize, (shown.x + shown.width) as usize);
        let (y0, y1) = (shown.y.ceil() as usize, (shown.y + shown.height) as usize);
        let struck = (y0..y1).any(|y| {
            let ground = at(x0.saturating_sub(2), y);
            (x0..x1).all(|x| {
                let p = at(x, y);
                (0..3).any(|c| p[c].abs_diff(ground[c]) > 8)
            })
        });
        assert!(struck, "{id:?}: no line runs through {name:?} at {shown:?}");
    }
}

fn project_info(id: crate::app::ProjectId) -> crate::panels::ProjectPanelInfo {
    crate::panels::ProjectPanelInfo {
        id,
        case_fold: Default::default(),
        name: "proj".to_owned(),
        project_file: None,
        project_file_open: false,
        project_file_dirty: false,
        project_file_active: false,
        project_file_missing: false,
        pcb_file: None,
        pcb_file_open: false,
        pcb_file_dirty: false,
        pcb_file_active: false,
        pcb_file_missing: false,
        has_notebook: false,
        sheets: Vec::new(),
        rooms: Vec::new(),
        libraries: Vec::new(),
        is_active: true,
        is_dirty: false,
        version_control: true,
        block_diagrams: Vec::new(),
    }
}

/// The foot caption reads "Last commit 2 h ago" once the history has loaded
/// for a project with git, and is absent before that.
#[test]
fn the_last_commit_caption_shows_once_the_history_has_loaded() {
    for id in THEMES {
        let (mut app, _boot) = crate::app::Signex::new();
        let mut ctx = app.document_view.panel_ctx.clone();
        ctx.tokens = theme_tokens(id);
        ctx.projects = vec![project_info(app.document_state.mint_project_id())];
        assert!(super::super::graphite::last_commit_line(&ctx).is_none());
        ctx.history.mode = crate::panels::history::HistoryRenderMode::Ready;
        ctx.history.entries = std::sync::Arc::new(vec![signex_widgets::HistoryEntry {
            sha: "a3bbcc6".to_owned(),
            author_name: "A".to_owned(),
            author_email: "a@example.com".to_owned(),
            time: chrono::Utc::now() - chrono::Duration::hours(2),
            subject: "Raise L1".to_owned(),
        }]);
        let line = super::super::graphite::last_commit_line(&ctx).expect("the caption");
        let shown: Vec<String> = lay_out_texts(line, iced::Size::new(240.0, 30.0))
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .collect();
        assert_eq!(shown, ["Last commit", "2 h ago"], "{id:?}");
        ctx.projects[0].version_control = false;
        assert!(super::super::graphite::last_commit_line(&ctx).is_none());
    }
}

/// One project whose schematic `a.snxsch`, under SCHEMATICS, is selected
/// and open, in theme `id`.
fn selected_row_context(id: ThemeId) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(id);
    ctx.project_tree = vec![
        TreeNode::branch(
            "proj",
            TreeIcon::Folder,
            vec![TreeNode::branch(
                SOURCE,
                TreeIcon::Folder,
                vec![
                    TreeNode::leaf("a.snxsch", TreeIcon::SnxSchematic)
                        .with_key("a.snxsch")
                        .with_active(true),
                ],
            )],
        )
        .with_key("proj"),
    ];
    ctx.project_tree_selected = Some(vec![
        "proj".to_owned(),
        SOURCE.to_owned(),
        "a.snxsch".to_owned(),
    ]);
    ctx
}

/// #3844: in the selected (and open) schematic row under SCHEMATICS, the
/// file name and its SCH tag sit centred in the row's highlight, in both
/// themes.
#[test]
fn the_selected_rows_name_and_tag_are_centred_in_it() {
    use crate::layout_probe::{find, frame_around, lay_out_frames};
    let window = iced::Size::new(360.0, 900.0);
    for id in THEMES {
        let ctx = selected_row_context(id);
        let texts = lay_out_texts(view(&ctx), window);
        let frames = lay_out_frames(view(&ctx), window);
        let name = find(&texts, "a.snxsch").bounds;
        let row = frame_around(&frames, name);
        assert!(
            (row.height - super::super::graphite::tree_style(&ctx.tokens).row_height).abs() < 0.5,
            "{id:?}: {row:?} is not the row"
        );
        for (what, b) in [("name", name), ("tag", find(&texts, "SCH").bounds)] {
            let off = b.center_y() - row.center_y();
            assert!(
                off.abs() <= 1.0,
                "{id:?} {what} {off} px off: {b:?} in {row:?}"
            );
        }
    }
}

/// #3844: as the panel draws it, with nothing to scroll, the filter field
/// and the selected row's highlight end as far from the panel's right edge
/// as they start from its left (the active row's edge stays outside the
/// highlight, on the left).
#[test]
fn the_filter_and_the_selected_row_have_equal_side_insets() {
    use crate::layout_probe::{find, frame_around, lay_out_frames, lay_out_inputs};
    let window = iced::Size::new(320.0, 900.0);
    let field_h = crate::styles::ChromeMetrics::DEFAULT.field;
    for id in THEMES {
        let ctx = selected_row_context(id);
        let panel = || crate::panels::view_panel(crate::panels::PanelKind::Projects, &ctx);
        let frames = lay_out_frames(panel(), window);
        let input = lay_out_inputs(panel(), window)
            .into_iter()
            .next()
            .expect("the filter field")
            .bounds;
        // The field's own frame, as tall as a field, not the text input in it.
        let field = frames
            .iter()
            .copied()
            .filter(|f| (f.height - field_h).abs() < 0.5 && f.contains(input.center()))
            .min_by(|a, b| a.width.total_cmp(&b.width))
            .unwrap_or_else(|| panic!("no {field_h} px field around {input:?}"));
        let name = find(&lay_out_texts(panel(), window), "a.snxsch").bounds;
        let row = frame_around(&frames, name);
        for (what, b) in [("filter", field), ("row", row)] {
            let (left, right) = (b.x, window.width - (b.x + b.width));
            assert!(
                (left - right).abs() <= 1.0,
                "{id:?} {what}: left {left} right {right} ({b:?})"
            );
        }
    }
}

/// #3844: a Projects panel too long for its window still keeps the bar's
/// room at the right: no row's highlight runs under the scrollbar.
#[test]
fn an_overflowing_projects_panel_keeps_its_rows_clear_of_the_bar() {
    use crate::kit::metrics::{PANE_SCROLL_ROOM, PANEL_SIDE_INSET};
    use crate::layout_probe::{find, frame_around, lay_out_frames};
    let window = iced::Size::new(320.0, 160.0);
    for id in THEMES {
        let mut ctx = selected_row_context(id);
        let sheets: Vec<TreeNode> = (0..40)
            .map(|i| {
                let name = format!("s{i:02}.snxsch");
                TreeNode::leaf(name.clone(), TreeIcon::SnxSchematic).with_key(name)
            })
            .collect();
        ctx.project_tree[0].children[0].children.extend(sheets);
        let panel = || crate::panels::view_panel(crate::panels::PanelKind::Projects, &ctx);
        let frames = lay_out_frames(panel(), window);
        let name = find(&lay_out_texts(panel(), window), "a.snxsch").bounds;
        let row = frame_around(&frames, name);
        let limit = window.width - PANEL_SIDE_INSET - PANE_SCROLL_ROOM;
        assert!(
            row.x + row.width <= limit + 0.5,
            "{id:?}: the row ends at {}, under the bar (from {limit})",
            row.x + row.width
        );
    }
}

/// #3844: the selected row's name and its SCH tag are drawn centred in the
/// row: their ink is as far from the row's top as from its bottom, within
/// 1 px, in both themes. Neither has a descender.
#[test]
fn the_selected_rows_name_ink_is_centred_in_it() {
    use crate::layout_probe::{find, frame_around, ink_offset, lay_out_frames};
    let window = iced::Size::new(360.0, 300.0);
    for id in THEMES {
        let ctx = selected_row_context(id);
        let texts = lay_out_texts(view(&ctx), window);
        let name = find(&texts, "a.snxsch").bounds;
        let row = frame_around(&lay_out_frames(view(&ctx), window), name);
        let pixels = draw_pixels(view(&ctx), window);
        let w = window.width as usize;
        let span = |b: iced::Rectangle| b.x.ceil() as usize..(b.x + b.width) as usize;
        let off = ink_offset(&pixels, w, row, span(name));
        assert!(off.abs() <= 1.0, "{id:?}: name {off} px off in {row:?}");
        let tag = find(&texts, "SCH").bounds;
        let off = ink_offset(&pixels, w, row, span(tag));
        assert!(off.abs() <= 1.0, "{id:?}: tag {off} px off in {row:?}");
    }
}
