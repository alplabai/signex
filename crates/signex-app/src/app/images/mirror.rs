//! The mirror image of a picture, for a library symbol placed mirrored
//! (#4367). The canvas turns a picture but cannot flip it, so the picture of
//! a mirrored part is flipped left to right here, off the UI thread: a raster
//! is decoded, flipped and kept as PNG; an SVG is written back with its
//! content in a mirroring group. See docs/SCHEMATIC_IMAGES.md, "Images in
//! library symbols".

use std::fmt::Display;
use std::io::Cursor;
use std::sync::Arc;

use signex_types::image_asset::{ImageFormat, ImageReadError};

/// The picture of `bytes`, of `format`, flipped left to right, with the
/// format the flipped bytes have.
pub(crate) fn mirrored(
    format: ImageFormat,
    bytes: &[u8],
) -> Result<(ImageFormat, Arc<[u8]>), ImageReadError> {
    if format.is_vector() {
        mirrored_svg(bytes).map(|svg| (ImageFormat::Svg, svg))
    } else {
        mirrored_raster(bytes).map(|png| (ImageFormat::Png, png))
    }
}

fn unreadable(error: impl Display) -> ImageReadError {
    ImageReadError::Unreadable(error.to_string())
}

/// A GIF keeps its first frame, as the canvas draws it.
fn mirrored_raster(bytes: &[u8]) -> Result<Arc<[u8]>, ImageReadError> {
    let picture = image::load_from_memory(bytes).map_err(unreadable)?;
    let mut png = Vec::new();
    picture
        .fliph()
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(unreadable)?;
    Ok(png.into())
}

/// The SVG written back by usvg, which bakes its view box into the content
/// and writes a root of only its size, with that content mirrored about its
/// middle.
fn mirrored_svg(bytes: &[u8]) -> Result<Arc<[u8]>, ImageReadError> {
    use resvg::usvg;
    let tree =
        usvg::Tree::from_data(bytes, &crate::fonts::bundled::svg_options()).map_err(unreadable)?;
    let width = tree.size().width();
    let svg = tree.to_string(&usvg::WriteOptions::default());
    let Some((root, rest)) = svg.split_once('>') else {
        return Err(unreadable("the SVG has no root element"));
    };
    if root.ends_with('/') {
        // An empty picture is its own mirror image.
        return Ok(svg.into_bytes().into());
    }
    let Some(content) = rest.trim_end().strip_suffix("</svg>") else {
        return Err(unreadable("the SVG root is not closed"));
    };
    Ok(
        format!("{root}><g transform=\"matrix(-1 0 0 1 {width} 0)\">{content}</g></svg>")
            .into_bytes()
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 x 1 PNG: a red pixel left of a blue one.
    fn red_blue_png() -> Vec<u8> {
        let mut picture = image::RgbaImage::new(2, 1);
        picture.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        picture.put_pixel(1, 0, image::Rgba([0, 0, 255, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(picture)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("encode");
        png
    }

    #[test]
    fn a_raster_picture_is_flipped_left_to_right() {
        let (format, bytes) = mirrored(ImageFormat::Png, &red_blue_png()).expect("mirrored");
        assert_eq!(format, ImageFormat::Png);
        let flipped = image::load_from_memory(&bytes).expect("decode").to_rgba8();
        assert_eq!(flipped.get_pixel(0, 0), &image::Rgba([0, 0, 255, 255]));
        assert_eq!(flipped.get_pixel(1, 0), &image::Rgba([255, 0, 0, 255]));
    }

    /// #4367 review: a JPEG decodes too (the `image` crate's `jpeg`
    /// feature), so a mirrored part's JPEG picture is drawn, not missing.
    #[test]
    fn a_jpeg_picture_is_flipped_left_to_right() {
        // 16 x 8, red on the left half and blue on the right: wide blocks,
        // so the lossy encode keeps each half's colour.
        let picture = image::RgbImage::from_fn(16, 8, |x, _| {
            if x < 8 {
                image::Rgb([255, 0, 0])
            } else {
                image::Rgb([0, 0, 255])
            }
        });
        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgb8(picture)
            .write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .expect("encode");

        let (format, bytes) = mirrored(ImageFormat::Jpeg, &jpeg).expect("mirrored");

        assert_eq!(format, ImageFormat::Png, "kept as PNG");
        let flipped = image::load_from_memory(&bytes).expect("decode").to_rgb8();
        assert_eq!(flipped.dimensions(), (16, 8));
        let (left, right) = (flipped.get_pixel(2, 4), flipped.get_pixel(13, 4));
        assert!(left[2] > 200 && left[0] < 60, "blue on the left: {left:?}");
        assert!(
            right[0] > 200 && right[2] < 60,
            "red on the right: {right:?}"
        );
    }

    #[test]
    fn an_svg_picture_keeps_its_size_and_mirrors_its_content() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="4"><rect x="1" y="1" width="2" height="2" fill="red"/></svg>"#;
        let (format, bytes) = mirrored(ImageFormat::Svg, svg).expect("mirrored");
        assert_eq!(format, ImageFormat::Svg);
        let text = std::str::from_utf8(&bytes).expect("utf-8");
        assert!(
            text.contains(r#"<g transform="matrix(-1 0 0 1 10 0)">"#),
            "{text}"
        );
        let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default())
            .expect("the mirrored SVG reads back");
        assert_eq!((tree.size().width(), tree.size().height()), (10.0, 4.0));
        // The red square sat 1 to 3 from the left; mirrored it sits 7 to 9.
        let b = tree.root().abs_bounding_box();
        assert!(
            (b.left() - 7.0).abs() < 1e-3 && (b.right() - 9.0).abs() < 1e-3,
            "{b:?}"
        );
    }

    #[test]
    fn a_picture_that_is_not_one_is_unreadable() {
        assert!(matches!(
            mirrored(ImageFormat::Png, b"not a picture"),
            Err(ImageReadError::Unreadable(_))
        ));
    }
}
