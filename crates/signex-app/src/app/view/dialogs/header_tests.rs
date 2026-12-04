//! Layout probe of the Graphite dialog header (mockup `.dh`): 16 px left
//! padding, the close button 8 px from the right edge, and a subtitle that
//! stays on one line without moving the close button.

use super::{DIALOG_HEADER_H, graphite_header};
use crate::layout_probe::{find, lay_out_texts};
use crate::styles::chrome_px;
use iced::{Rectangle, Size};
use signex_types::theme::{ThemeId, theme_tokens};

const WINDOW: Size = Size::new(640.0, 300.0);
const CLOSE: &str = "\u{00D7}";

#[derive(Debug, Clone)]
struct Closed;

/// Bounds of the title and of the close button for `subtitle`.
fn laid_out(id: ThemeId, subtitle: Option<String>) -> (Rectangle, Rectangle) {
    let tokens = theme_tokens(id);
    let header =
        graphite_header::<Closed>("Title", subtitle, None, Closed, DIALOG_HEADER_H, &tokens);
    let texts = lay_out_texts(header, WINDOW);
    (find(&texts, "Title").bounds, find(&texts, CLOSE).bounds)
}

#[test]
fn the_title_starts_16_px_in_and_the_close_sits_8_px_from_the_edge() {
    let left = chrome_px(16.0 * 11.0 / 12.0);
    let right = chrome_px(8.0 * 11.0 / 12.0);
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (title, close) = laid_out(id, Some("a subtitle".into()));
        assert!((title.x - left).abs() < 0.5, "{id:?}: title at {}", title.x);
        let gap = WINDOW.width - (close.x + close.width);
        assert!((gap - right).abs() < 0.5, "{id:?}: close gap {gap}");
    }
}

#[test]
fn a_long_subtitle_stays_on_one_line_and_keeps_the_close_in_its_row() {
    let long = "/very/long/path/to/a/library/directory/".repeat(30);
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let (_, short_close) = laid_out(id, Some("short".into()));
        let (_, long_close) = laid_out(id, Some(long.clone()));
        assert_eq!(long_close.y, short_close.y, "{id:?}: close moved down");
        assert_eq!(long_close.x, short_close.x, "{id:?}: close moved sideways");
        let tokens = theme_tokens(id);
        let header = graphite_header::<Closed>(
            "Title",
            Some(long.clone()),
            None,
            Closed,
            DIALOG_HEADER_H,
            &tokens,
        );
        let texts = lay_out_texts(header, WINDOW);
        let sub = find(&texts, &long).bounds;
        assert!(
            sub.height < DIALOG_HEADER_H,
            "{id:?}: the subtitle wrapped, {sub:?}"
        );
    }
}
