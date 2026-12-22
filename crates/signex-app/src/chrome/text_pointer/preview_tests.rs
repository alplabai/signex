//! PNG previews of the text pointer for a maintainer's eye (#4194). Run with
//! `TEXT_POINTER_PREVIEW_DIR=<dir> cargo test -p signex-app --lib
//! chrome::text_pointer::preview_tests -- --ignored`.

use super::image::{self, PointerImage};
use super::pixel_size;
use super::source::DEFAULT_BASE_PX;

/// How many screen pixels each pointer pixel takes in a preview.
const ENLARGE: u32 = 4;

/// The grounds a preview is drawn on: a white field and a dark one.
const GROUNDS: [(&str, [u8; 3]); 2] = [("light", [255, 255, 255]), ("dark", [30, 30, 30])];

/// `pointer` over `ground`, each pixel drawn `ENLARGE` times wider and taller.
fn preview(pointer: &PointerImage, ground: [u8; 3]) -> ::image::RgbaImage {
    let side = u32::from(pointer.size) * ENLARGE;
    ::image::RgbaImage::from_fn(side, side, |x, y| {
        let (px, py) = (x / ENLARGE, y / ENLARGE);
        let at = ((py * u32::from(pointer.size) + px) * 4) as usize;
        let alpha = u32::from(pointer.rgba[at + 3]);
        let over = |c: usize| {
            let (top, under) = (u32::from(pointer.rgba[at + c]), u32::from(ground[c]));
            ((top * alpha + under * (255 - alpha)) / 255) as u8
        };
        ::image::Rgba([over(0), over(1), over(2), 255])
    })
}

#[test]
#[ignore = "writes PNG previews into TEXT_POINTER_PREVIEW_DIR"]
fn write_previews() {
    let Some(dir) = std::env::var_os("TEXT_POINTER_PREVIEW_DIR") else {
        eprintln!("TEXT_POINTER_PREVIEW_DIR is not set; nothing written");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).expect("create the preview folder");
    for (percent, scale) in [(100, 1.0), (150, 1.5), (200, 2.0)] {
        let pointer = image::draw(pixel_size(DEFAULT_BASE_PX, scale));
        for (name, ground) in GROUNDS {
            let path = dir.join(format!("text_pointer_{percent}_{name}.png"));
            preview(&pointer, ground)
                .save(&path)
                .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
        }
    }
}
