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

/// #3844: in the selected (and open) schematic row under SCHEMATICS, the
/// file name and its SCH tag sit centred in the row's highlight, in both
/// themes.
#[test]
fn the_selected_rows_name_and_tag_are_centred_in_it() {
    use crate::layout_probe::{find, frame_around, lay_out_frames};
    let window = iced::Size::new(360.0, 900.0);
    for id in THEMES {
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
            assert!(off.abs() <= 1.0, "{id:?} {what} {off} px off: {b:?} in {row:?}");
        }
    }
}
