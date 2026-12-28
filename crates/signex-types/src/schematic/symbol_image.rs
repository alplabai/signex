//! A picture in a library symbol (#4367): a [`SchImage`] whose box is in the
//! symbol's library space (y up), turned and flipped with the placed part.
//! In a symbol, `position` is the box's corner with the smallest x and y and
//! the box spans `width` along +x and `height` along +y, so the picture's top
//! edge is at `position.y + height`. The file is the same `assets/images/`
//! path in the library and in a project the part is placed in. Rules:
//! docs/SCHEMATIC_IMAGES.md, "Images in library symbols".

use super::{
    Graphic, LibSymbol, Point, SchImage, SchematicSheet, Symbol, SymbolTransform, item_shown,
};

/// Where a placed part draws one of its pictures, in world (y-down) mm: the
/// top-left, top-right and bottom-left corners of the picture as drawn. When
/// the part's transform mirrors, the picture is drawn flipped left to right
/// (`mirrored`) and the corners are those of the flipped picture, so the
/// three corners are always a turn and a scale of the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedSymbolImage<'a> {
    pub image: &'a SchImage,
    pub top_left: Point,
    pub top_right: Point,
    pub bottom_left: Point,
    pub mirrored: bool,
}

impl PlacedSymbolImage<'_> {
    /// The corner opposite `top_left`.
    #[must_use]
    pub fn bottom_right(&self) -> Point {
        Point::new(
            self.top_right.x + self.bottom_left.x - self.top_left.x,
            self.top_right.y + self.bottom_left.y - self.top_left.y,
        )
    }

    /// The angle of the picture's top edge from +x, in radians, measured in
    /// the y-down world frame (a positive angle turns clockwise on screen).
    #[must_use]
    pub fn rotation_rad(&self) -> f64 {
        (self.top_right.y - self.top_left.y).atan2(self.top_right.x - self.top_left.x)
    }

    /// The four corners, clockwise on screen from the top-left.
    #[must_use]
    pub fn corners(&self) -> [Point; 4] {
        [
            self.top_left,
            self.top_right,
            self.bottom_right(),
            self.bottom_left,
        ]
    }
}

/// The world frame of `image` in a part placed with `t`.
#[must_use]
pub fn picture_frame<'a>(image: &'a SchImage, t: &SymbolTransform) -> PlacedSymbolImage<'a> {
    let (lo, hi) = image.bounds();
    // Library space is y up: the picture's top edge is at the larger y.
    let top_left = t.apply(Point::new(lo.x, hi.y));
    let top_right = t.apply(Point::new(hi.x, hi.y));
    let bottom_left = t.apply(Point::new(lo.x, lo.y));
    let across = (top_right.x - top_left.x, top_right.y - top_left.y);
    let down = (bottom_left.x - top_left.x, bottom_left.y - top_left.y);
    // In the y-down frame an unmirrored picture's left edge runs clockwise
    // from its top edge, so the cross product is positive.
    let mirrored = across.0 * down.1 - across.1 * down.0 < 0.0;
    if !mirrored {
        return PlacedSymbolImage {
            image,
            top_left,
            top_right,
            bottom_left,
            mirrored,
        };
    }
    // Flip the picture left to right: its top-left lands where the
    // unflipped top-right was, and its left edge runs down from there.
    PlacedSymbolImage {
        image,
        top_left: top_right,
        top_right: top_left,
        bottom_left: Point::new(top_right.x + down.0, top_right.y + down.1),
        mirrored,
    }
}

/// The pictures `sym` draws from `lib`: those of its unit and body style, in
/// drawing order.
#[must_use]
pub fn symbol_images<'a>(lib: &'a LibSymbol, sym: &Symbol) -> Vec<PlacedSymbolImage<'a>> {
    let t = SymbolTransform::from_symbol(sym);
    let body = lib.effective_body(sym.unit, sym.body_style);
    lib.graphics
        .iter()
        .filter(|lg| item_shown(lg.unit, lg.body_style, sym.unit, body))
        .filter_map(|lg| match &lg.graphic {
            Graphic::Image(image) => Some(picture_frame(image, &t)),
            _ => None,
        })
        .collect()
}

impl LibSymbol {
    /// The pictures of the body, every unit and body style.
    pub fn images(&self) -> impl Iterator<Item = &SchImage> {
        self.graphics.iter().filter_map(|lg| match &lg.graphic {
            Graphic::Image(image) => Some(image),
            _ => None,
        })
    }

    /// Whether the body holds a picture: the content that needs
    /// `snxsch/1.16` embedded and `snxprj/1.9` in a project table.
    #[must_use]
    pub fn has_images(&self) -> bool {
        self.images().next().is_some()
    }
}

impl SchematicSheet {
    /// The pictures of every library body the sheet holds.
    pub fn body_images(&self) -> impl Iterator<Item = &SchImage> {
        self.lib_symbols.values().flat_map(LibSymbol::images)
    }

    /// The pictures the placed parts draw, part by part in drawing order. A
    /// part whose body the sheet does not hold draws none.
    #[must_use]
    pub fn placed_symbol_images(&self) -> Vec<PlacedSymbolImage<'_>> {
        // The canvas asks every frame: a sheet whose bodies hold no picture
        // answers without looking at its parts.
        if !self.lib_symbols.values().any(LibSymbol::has_images) {
            return Vec::new();
        }
        self.symbols
            .iter()
            .flat_map(|sym| self.part_images(sym))
            .collect()
    }

    /// The pictures `sym` draws, in drawing order. A part whose body the
    /// sheet does not hold draws none.
    #[must_use]
    pub fn part_images(&self, sym: &Symbol) -> Vec<PlacedSymbolImage<'_>> {
        self.body_of(sym)
            .filter(|lib| lib.has_images())
            .map(|lib| symbol_images(lib, sym))
            .unwrap_or_default()
    }
}
