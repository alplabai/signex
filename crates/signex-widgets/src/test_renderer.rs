//! The headless software renderer for widget tests, with the app's faces
//! (Inter in every weight the widgets use, JetBrains Mono) loaded, so text
//! measures and draws the same on every host.

use iced::Pixels;
use iced::advanced::renderer::{self, Headless as _};

/// Load the app's faces into iced's global font system, and map the generic
/// monospace family to the app's mono face, as the app does at launch: text
/// in a test never falls back to a face of the host. Once per test process.
pub(crate) fn load_app_fonts() {
    static LOADED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    LOADED.get_or_init(|| {
        let mut fonts = iced::advanced::graphics::text::font_system()
            .write()
            .expect("the font system");
        for face in [
            include_bytes!("../../signex-app/assets/fonts/Inter-Regular.ttf").as_slice(),
            include_bytes!("../../signex-app/assets/fonts/Inter-Medium.ttf").as_slice(),
            include_bytes!("../../signex-app/assets/fonts/Inter-SemiBold.ttf").as_slice(),
            include_bytes!("../../signex-app/assets/fonts/Inter-Bold.ttf").as_slice(),
            include_bytes!("../../signex-app/assets/fonts/JetBrainsMono-Regular.ttf").as_slice(),
            include_bytes!("../../signex-app/assets/fonts/JetBrainsMono-Medium.ttf").as_slice(),
        ] {
            fonts.load_font(std::borrow::Cow::Borrowed(face));
        }
        crate::ui_font::map_generic_monospace(fonts.raw().db_mut());
    });
}

/// The software renderer, drawing text at `text_size` px in the UI font.
pub(crate) fn software_renderer(text_size: f32) -> iced::Renderer {
    load_app_fonts();
    iced::futures::executor::block_on(iced::Renderer::new(
        renderer::Settings {
            font: crate::ui_font::regular(),
            text_size: Pixels(text_size),
            ..renderer::Settings::default()
        },
        Some("vello-cpu"),
    ))
    .expect("the software renderer needs no device")
}
