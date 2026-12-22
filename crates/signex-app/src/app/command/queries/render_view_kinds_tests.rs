//! #3147: `render_view` draws what the window draws beyond line art, in
//! Light and Dark: text, net labels, junction dots and copper pours. Each
//! kind sits alone on a sheet or board at a known place, the render frames
//! it by `region`, and the ink must be where the document puts it.
//!
//! These are position and colour checks on the answer's PNG, not a pixel
//! comparison with the window: iced's glyph atlas and resvg rasterise text
//! with different hinting and anti-aliasing, and no tolerance both tight
//! enough to mean something and loose enough for any adapter was settled
//! without running the headless harness (`canvas/gpu_mount_tests.rs`). What
//! is checked is therefore the scene both would draw: the same builders, so
//! the same geometry and colours, drawn where the document says.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::format::SnxSchematic;
use signex_types::pcb::Zone;
use signex_types::schematic::{Junction, Label, LabelType, Point, SchematicSheet, TextNote};
use signex_types::theme::{Color, ThemeId, canvas_colors};
use uuid::Uuid;

use super::render_view_tests::{answer, document, image_of};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;

/// Side of the rendered image, px.
const SIDE: u32 = 300;
/// Half the side of the framed square, mm: 25 px per mm.
const HALF_MM: f64 = 6.0;
const PX_PER_MM: f64 = SIDE as f64 / (2.0 * HALF_MM);
const THEMES: [(&str, ThemeId); 2] = [
    ("light", ThemeId::GraphiteLight),
    ("dark", ThemeId::GraphiteDark),
];

/// An app with `sheet` open as `one.snxsch`.
fn sheet_app(dir: &tempfile::TempDir, sheet: SchematicSheet) -> (Signex, PathBuf) {
    let _ = crate::diagnostics::init_logging();
    let path = dir.path().join("one.snxsch");
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(&path, text).expect("write sheet");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["one.snxsch"]);
    app.open_or_focus_sheet_path(path.clone());
    app.refresh_panel_ctx();
    (app, path)
}

/// The image of the square of side `2 * HALF_MM` round `at`.
fn render_round(app: &mut Signex, path: &Path, at: (f64, f64), theme: &str) -> image::RgbaImage {
    let region = format!(
        "region={},{},{},{}",
        at.0 - HALF_MM,
        at.1 - HALF_MM,
        at.0 + HALF_MM,
        at.1 + HALF_MM
    );
    let size = SIDE.to_string();
    let rendered = answer(
        app,
        &[
            &document(path),
            &region,
            &format!("width={size}"),
            &format!("height={size}"),
            &format!("theme={theme}"),
        ],
    );
    assert_eq!(rendered["theme"], theme, "{rendered}");
    image_of(&rendered)
}

/// What differs from the ground (the corner pixel): the box it spans, px.
struct Ink {
    min: (u32, u32),
    max: (u32, u32),
    count: usize,
}

impl Ink {
    fn of(image: &image::RgbaImage) -> Option<Self> {
        let ground = *image.get_pixel(0, 0);
        let mut ink: Option<Ink> = None;
        for (x, y, pixel) in image.enumerate_pixels() {
            if *pixel == ground {
                continue;
            }
            let found = ink.get_or_insert(Ink {
                min: (x, y),
                max: (x, y),
                count: 0,
            });
            found.min = (found.min.0.min(x), found.min.1.min(y));
            found.max = (found.max.0.max(x), found.max.1.max(y));
            found.count += 1;
        }
        ink
    }

    /// The centre of the box, mm from the image centre.
    fn centre_mm(&self) -> (f64, f64) {
        let mid = |lo: u32, hi: u32| (f64::from(lo + hi) / 2.0 - f64::from(SIDE) / 2.0) / PX_PER_MM;
        (mid(self.min.0, self.max.0), mid(self.min.1, self.max.1))
    }

    fn width_mm(&self) -> f64 {
        f64::from(self.max.0 - self.min.0 + 1) / PX_PER_MM
    }
}

/// How many pixels are `colour`, give or take anti-aliasing.
fn pixels_of(image: &image::RgbaImage, colour: Color) -> usize {
    let near = |a: u8, b: u8| a.abs_diff(b) <= 6;
    image
        .pixels()
        .filter(|p| near(p[0], colour.r) && near(p[1], colour.g) && near(p[2], colour.b))
        .count()
}

#[test]
fn a_junction_dot_is_drawn_in_its_colour_where_it_sits() {
    for (name, id) in THEMES {
        let dir = tempfile::tempdir().unwrap();
        let mut sheet = SchematicSheet::default();
        sheet.junctions.push(Junction {
            uuid: Uuid::now_v7(),
            position: Point::new(30.0, 20.0),
            diameter: 1.0,
            ..Junction::default()
        });
        let (mut app, path) = sheet_app(&dir, sheet);
        let image = render_round(&mut app, &path, (30.0, 20.0), name);
        let ink = Ink::of(&image).unwrap_or_else(|| panic!("{name}: nothing drawn"));
        let (dx, dy) = ink.centre_mm();
        assert!(dx.abs() < 0.2 && dy.abs() < 0.2, "{name}: dot at {dx},{dy}");
        assert!(
            (0.7..1.4).contains(&ink.width_mm()),
            "{name}: {} mm wide",
            ink.width_mm()
        );
        assert!(
            pixels_of(&image, canvas_colors(id).junction) > 200,
            "{name}: the dot is not in the theme's junction colour"
        );
    }
}

#[test]
fn a_net_label_is_drawn_in_its_colour_at_its_anchor() {
    for (name, id) in THEMES {
        let dir = tempfile::tempdir().unwrap();
        let mut sheet = SchematicSheet::default();
        sheet.labels.push(Label::new(
            "SDA_BUS",
            Point::new(30.0, 20.0),
            LabelType::Net,
        ));
        let (mut app, path) = sheet_app(&dir, sheet);
        let image = render_round(&mut app, &path, (30.0, 20.0), name);
        let ink = Ink::of(&image).unwrap_or_else(|| panic!("{name}: nothing drawn"));
        let (dx, dy) = ink.centre_mm();
        // Left-aligned from the anchor: the text runs to the right of it.
        assert!(dx > 0.0 && dx < 5.0, "{name}: label centre {dx} mm right");
        assert!(dy.abs() < 2.0, "{name}: label centre {dy} mm down");
        assert!(ink.width_mm() > 3.0, "{name}: {} mm wide", ink.width_mm());
        assert!(
            pixels_of(&image, canvas_colors(id).net_label) > 20,
            "{name}: the label is not in the theme's net-label colour"
        );
    }
}

#[test]
fn text_is_drawn_where_the_note_sits_and_follows_the_theme() {
    let mut images = Vec::new();
    for (name, id) in THEMES {
        let dir = tempfile::tempdir().unwrap();
        let mut sheet = SchematicSheet::default();
        let note: TextNote = serde_json::from_value(json!({
            "uuid": Uuid::now_v7(),
            "text": "NOTE TEXT",
            "position": { "x": 30.0, "y": 20.0 },
            "font_size": 2.0,
        }))
        .expect("a text note");
        sheet.text_notes.push(note);
        let (mut app, path) = sheet_app(&dir, sheet);
        let image = render_round(&mut app, &path, (30.0, 20.0), name);
        let ink = Ink::of(&image).unwrap_or_else(|| panic!("{name}: nothing drawn"));
        let (dx, dy) = ink.centre_mm();
        assert!(dx > -1.0 && dx < 5.0 && dy.abs() < 2.0, "{name}: {dx},{dy}");
        assert!(ink.width_mm() > 4.0, "{name}: {} mm wide", ink.width_mm());
        assert!(ink.count > 100, "{name}: {} ink pixels", ink.count);
        // A note with no colour of its own draws in the theme's text colour.
        assert!(
            pixels_of(&image, canvas_colors(id).value) > 20,
            "{name}: the note is not in the theme's text colour"
        );
        images.push(image);
    }
    assert_ne!(images[0].get_pixel(0, 0), images[1].get_pixel(0, 0));
    assert_ne!(images[0], images[1], "the two themes draw differently");
}

#[test]
fn a_pour_is_drawn_as_copper_from_its_edge() {
    for (name, _) in THEMES {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
        app.ui_state.first_run_tour_open = false;
        let path = dir.path().join("board.snxpcb");
        let mut board = signex_types::project::SetupProfile::Standard
            .pcb(2)
            .new_board();
        // A net-1 pour over x >= 5 mm, nothing to the left of it.
        let pour: Zone = serde_json::from_value(json!({
            "uuid": Uuid::now_v7(),
            "net": 1,
            "layer": "TopCopper",
            "fill_type": "pour",
            "clearance": 0.3,
            "outline": [
                { "x": 5.0, "y": -10.0 }, { "x": 20.0, "y": -10.0 },
                { "x": 20.0, "y": 20.0 }, { "x": 5.0, "y": 20.0 },
            ],
        }))
        .expect("a pour");
        board.zones.push(pour);
        app.open_pcb_tab(path.clone(), "board.snxpcb".into(), board);
        // Frame x from -1 to 11 mm: the pour's edge is at the middle. A
        // board's region is in its edit frame (#4103), so the centre is too.
        let origin = (app.document_state.pcb_board(&path))
            .expect("the board is open")
            .options
            .origin;
        let at = origin.to_user(Point::new(5.0, 5.0));
        let image = render_round(&mut app, &path, (at.x, at.y), name);
        let ground = *image.get_pixel(0, 0);
        let row = SIDE / 2;
        let first_copper = (0..SIDE)
            .find(|&x| *image.get_pixel(x, row) != ground)
            .unwrap_or_else(|| panic!("{name}: no copper drawn"));
        let at_mm = f64::from(first_copper) / PX_PER_MM - HALF_MM;
        assert!(
            at_mm.abs() < 0.3,
            "{name}: copper starts {at_mm} mm from the edge"
        );
        assert_ne!(
            *image.get_pixel(SIDE - 10, row),
            ground,
            "{name}: the pour's body is copper"
        );
    }
}
