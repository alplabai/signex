//! A grid of stat tiles: `columns` to a row, the mockup's 8px gaps, and one
//! height for every tile of a row (the tallest sets it).

use iced::advanced::widget::Id;
use iced::widget::{Column, Row, Space, container};
use iced::{Element, Length, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;

use super::metrics::TILE_GRID_GAP;
use super::stat_tile::stat_tile_sized;
use crate::styles::pixel_snap;

/// One tile of a grid.
pub struct Tile<'a> {
    pub value: Label<'a>,
    pub label: Label<'a>,
}

/// The id of the cell at `row`, `col` of a tile grid: `kit.tile_grid.<row>.<col>`.
pub fn cell_id(row: usize, col: usize) -> String {
    format!("kit.tile_grid.{row}.{col}")
}

/// The tiles, `columns` per row. A short last row is padded with empty cells
/// so its tiles keep the width of the others.
pub fn tile_grid<'a, M: 'a>(
    tokens: &ThemeTokens,
    columns: usize,
    tiles: Vec<Tile<'a>>,
) -> Element<'a, M> {
    let columns = columns.max(1);
    let mut grid = Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .spacing(TILE_GRID_GAP);
    let mut tiles = tiles.into_iter().peekable();
    let mut row_index = 0;
    while tiles.peek().is_some() {
        let mut row = Row::<Element<'a, M>>::new()
            .width(Length::Fill)
            .spacing(TILE_GRID_GAP);
        for col in 0..columns {
            let cell: Element<'a, M> = match tiles.next() {
                Some(tile) => container(stat_tile_sized(
                    tokens,
                    tile.value,
                    tile.label,
                    Length::Fill,
                    Length::Fill,
                ))
                .id(Id::from(cell_id(row_index, col)))
                .width(Length::Fill)
                .height(Length::Fill)
                .boxed(),
                None => Space::new().width(Length::Fill).boxed(),
            };
            row = row.push(cell);
        }
        grid = grid.push(row.boxed());
        row_index += 1;
    }
    grid.boxed()
}

/// Finished `cells`, `columns` to a row with `gap` between them, each on whole
/// pixels (`pixel_snap`) and of equal width; a short last row is filled out
/// with space. For cells that bring their own height and press behaviour,
/// such as a row of [`stat_tile::compact_tile`](super::stat_tile::compact_tile).
pub fn cell_grid<'a, M: 'a>(
    columns: usize,
    gap: f32,
    cells: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let columns = columns.max(1);
    let mut grid = Column::<Element<'a, M>>::new()
        .width(Length::Fill)
        .spacing(gap);
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        let mut line = Row::<Element<'a, M>>::new()
            .width(Length::Fill)
            .height(Length::Shrink)
            .spacing(gap);
        for slot in 0..columns {
            line = match cells.next() {
                Some(cell) => line.push(pixel_snap(
                    container(cell).width(Length::FillPortion(1)).boxed(),
                )),
                None if slot > 0 => line.push(Space::new().width(Length::FillPortion(1)).boxed()),
                None => line,
            };
        }
        grid = grid.push(line.boxed());
    }
    grid.boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::lay_out_containers;
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    fn tile(value: &'static str, label: &'static str) -> Tile<'static> {
        Tile {
            value: UserText::new(value).into(),
            label: UserText::new(label).into(),
        }
    }

    /// Finished compact tiles fall into equal columns, a row is one
    /// `compact_height` and the rows are one `gap` apart.
    #[test]
    fn a_cell_grid_keeps_its_columns_and_the_compact_height() {
        use crate::kit::{Compact, Tone, compact_height, compact_tile};
        use crate::layout_probe::{find, lay_out_texts};
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let cells: Vec<Element<'static, ()>> = ["A", "B", "C", "D"]
                .into_iter()
                .map(|label| {
                    compact_tile(
                        &t,
                        Compact {
                            label: UserText::new(label).into(),
                            value: UserText::new("1").into(),
                            tone: Tone::Plain,
                            hot: false,
                            wraps: false,
                        },
                    )
                })
                .collect();
            let laid = lay_out_texts(cell_grid(3, 4.0, cells), iced::Size::new(300.0, 200.0));
            let at = |label: &str| find(&laid, label).bounds;
            let (a, b, c, d) = (at("A"), at("B"), at("C"), at("D"));
            // Each cell is snapped to a whole pixel, so edges are within one.
            assert!(((b.x - a.x) - (c.x - b.x)).abs() <= 1.0, "{id:?}: columns");
            assert!((d.x - a.x).abs() <= 1.0, "{id:?}: the next row restarts");
            assert!(
                ((d.y - a.y) - (compact_height() + 4.0)).abs() <= 1.0,
                "{id:?}: a row is one compact height and a gap"
            );
        }
    }

    /// The tiles of a row are as tall as its tallest tile (one has a label
    /// that wraps in the narrow cell), and the cells are equally wide.
    #[test]
    fn the_tiles_of_a_row_share_one_height() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let tiles = vec![
                tile("4", "Parts with a long label that wraps in a narrow cell"),
                tile("12", "Nets"),
                tile("3", "Rooms"),
            ];
            let found =
                lay_out_containers(tile_grid::<()>(&t, 3, tiles), iced::Size::new(300.0, 400.0));
            let at = |col| {
                found
                    .iter()
                    .find(|(i, _)| *i == Id::from(cell_id(0, col)))
                    .map(|(_, b)| *b)
                    .expect("cell laid out")
            };
            let (a, b, c) = (at(0), at(1), at(2));
            assert!((a.height - b.height).abs() < 0.5, "{id:?} {a:?} {b:?}");
            assert!((b.height - c.height).abs() < 0.5, "{id:?} {b:?} {c:?}");
            assert!((a.width - b.width).abs() < 0.5, "{id:?}");
            assert!(
                (b.x - (a.x + a.width) - 8.0).abs() < 0.5,
                "{id:?}: the gap is 8px"
            );
        }
    }
}
