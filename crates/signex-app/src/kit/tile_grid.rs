//! A grid of stat tiles: `columns` to a row, the mockup's 8px gaps, and one
//! height for every tile of a row (the tallest sets it).

use iced::advanced::widget::Id;
use iced::widget::{Column, Row, Space, container};
use iced::{Element, Length, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;

use super::metrics::TILE_GRID_GAP;
use super::stat_tile::stat_tile_sized;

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
