//! Brick shapes and how the theme paints them. A brick id is the skin's
//! (`0m1`, `vvv-3`, `vmv-3-2`); its suffixes pick the data colours.

mod bricks;
mod path;

pub(crate) use path::scale_y;

use crate::svg::{Element, number};
use crate::theme::{Color, Theme};

/// Which data colour a fill takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// The colour of the state before the transition (or the steady one).
    From,
    /// The colour of the state after it.
    To,
}

/// What a piece of a brick draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Line,
    Hatch,
    Dotted,
    /// Hides what lies under a `|` gap.
    Mask,
    ClockArrow,
    Fill(Slot),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Piece {
    pub role: Role,
    pub d: &'static str,
}

/// A brick id split into its shape and its data colour indexes (0 for
/// `2`/`=` … 7 for `9`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BrickRef<'a> {
    base: &'a str,
    from: usize,
    to: usize,
}

fn parse_id(id: &str) -> BrickRef<'_> {
    let mut parts = id.split('-');
    let base = parts.next().unwrap_or(id);
    let colours: Vec<usize> = parts
        .filter_map(|part| part.parse::<usize>().ok())
        .filter(|n| (2..=9).contains(n))
        .map(|n| n - 2)
        .collect();
    BrickRef {
        base,
        from: colours.first().copied().unwrap_or(0),
        to: colours.last().copied().unwrap_or(0),
    }
}

/// A path of a brick, painted for `role`.
fn piece_element(piece: &Piece, brick: BrickRef, theme: &Theme, vscale: f64) -> Element {
    let path = Element::new("path").attr("d", scale_y(piece.d, vscale));
    let stroke = |path: Element, colour: Color, width: f64| {
        path.attr("fill", "none")
            .paint("stroke", colour)
            .num("stroke-width", width * theme.stroke_width)
            .attr("stroke-linecap", "round")
    };
    match piece.role {
        Role::Line => stroke(path, theme.foreground, 1.0),
        Role::Hatch => stroke(path, theme.hatch, 0.5),
        Role::Dotted => stroke(path, theme.foreground, 1.0).attr("stroke-dasharray", "1,3"),
        Role::Mask => path.paint("fill", theme.surface).attr("stroke", "none"),
        Role::ClockArrow => path.paint("fill", theme.clock_arrow).attr("stroke", "none"),
        Role::Fill(slot) => {
            let index = if slot == Slot::From {
                brick.from
            } else {
                brick.to
            };
            let colour = theme
                .data_fills
                .get(index)
                .copied()
                .unwrap_or(theme.surface);
            path.paint("fill", colour).attr("stroke", "none")
        }
    }
}

/// The `<g>` defining brick `id` (empty for an id the skin lacks).
pub(crate) fn brick_def(id: &str, element_id: String, theme: &Theme, vscale: f64) -> Element {
    let brick = parse_id(id);
    let pieces = bricks::shape(brick.base).unwrap_or(&[]);
    Element::new("g").attr("id", element_id).children(
        pieces
            .iter()
            .map(|piece| piece_element(piece, brick, theme, vscale)),
    )
}

/// The skin's half-brick width.
pub(crate) const BRICK_WIDTH: f64 = 20.0;
/// The skin's brick height at vscale 1.
pub(crate) const BRICK_HEIGHT: f64 = 20.0;

/// `translate(x,y)`.
pub(crate) fn translate(x: f64, y: f64) -> String {
    format!("translate({},{})", number(x), number(y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_split_into_shape_and_colours() {
        assert_eq!(
            parse_id("vmv-3-2"),
            BrickRef {
                base: "vmv",
                from: 1,
                to: 0
            }
        );
        assert_eq!(
            parse_id("0mv-9"),
            BrickRef {
                base: "0mv",
                from: 7,
                to: 7
            }
        );
        assert_eq!(parse_id("pclk").base, "pclk");
    }

    #[test]
    fn every_brick_the_wave_tables_make_has_a_shape() {
        let levels = [
            '0', '1', 'x', 'd', 'u', 'z', 'p', 'n', 'P', 'N', 'h', 'l', 'H', 'L',
        ];
        let data = ['=', '2', '3', '9'];
        let all: Vec<char> = levels.iter().chain(data.iter()).copied().collect();
        for &top in &all {
            for &next in &all {
                for id in crate::wave::brick::transition_bricks(top, next) {
                    assert!(
                        bricks::shape(parse_id(&id).base).is_some(),
                        "no shape for {id} ({top}{next})"
                    );
                }
            }
            for id in crate::wave::brick::first_bricks(Some(top)) {
                assert!(
                    bricks::shape(parse_id(&id).base).is_some(),
                    "no shape for {id}"
                );
            }
        }
    }

    #[test]
    fn every_skin_path_can_be_scaled() {
        for id in bricks::ids() {
            for piece in bricks::shape(id).unwrap_or(&[]) {
                assert_eq!(scale_y(piece.d, 1.0), piece.d);
                assert_ne!(scale_y(piece.d, 2.0), piece.d, "{id} did not scale");
            }
        }
    }
}
