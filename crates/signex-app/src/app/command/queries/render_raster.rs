//! `render_view`'s drawing (#3147): the window's `Scene` replayed as SVG by
//! `signex_renderer::scene_svg` and rasterised by resvg, with the bundled
//! faces as the only fonts, so a render reads the same on every host. See
//! `docs/CLI.md`, "Rendering a view".

use resvg::{tiny_skia, usvg};
use signex_gfx::scene::Scene;
use signex_output::view_raster::ViewRect;
use signex_renderer::scene_svg::{SceneSvgOptions, scene_to_svg};

/// `scene` over `ground`, the world rectangle `shown` filling a `width` x
/// `height` image, as PNG bytes. `shown` is `image_bounds` of the region, so
/// it has the image's aspect and nothing is letterboxed.
pub(super) fn scene_png(
    scene: &Scene,
    shown: ViewRect,
    width: u32,
    height: u32,
    ground: [f32; 4],
) -> Result<Vec<u8>, String> {
    let mut options = SceneSvgOptions::new(ground);
    options.frame_mm = Some([
        shown.min[0] as f32,
        shown.min[1] as f32,
        shown.max[0] as f32,
        shown.max[1] as f32,
    ]);
    // The canvases floor a hairline at one pixel.
    options.min_stroke_mm = (shown.width() / f64::from(width)) as f32;
    let svg = scene_to_svg(scene, &options).ok_or("the scene has no page")?;
    rasterise(&svg, width, height)
}

fn rasterise(svg: &str, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut options = usvg::Options {
        font_family: signex_types::font::BUNDLED_DEFAULT_FAMILY.to_string(),
        ..Default::default()
    };
    let fonts = options.fontdb_mut();
    for face in crate::fonts::bundled::BUNDLED_FONTS {
        fonts.load_font_data(face.to_vec());
    }
    let tree = usvg::Tree::from_str(svg, &options).map_err(|e| format!("reading the SVG: {e}"))?;
    let size = tree.size();
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("the image has no size")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(
            width as f32 / size.width().max(f32::EPSILON),
            height as f32 / size.height().max(f32::EPSILON),
        ),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|e| format!("encoding the PNG: {e}"))
}
