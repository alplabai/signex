//! `image_file_missing` (#1116, mockup row 204): an image on the sheet names
//! a file that is gone, refused or holds other content than the image
//! placed. The rule reads no disk: the project run checks the files off the
//! UI thread and names the missing ones in [`crate::ErcConfig`], by file and
//! content hash, for the sheet being checked (#3249). One finding per image,
//! at its centre.

use std::collections::BTreeSet;

use signex_types::schematic::{Point, SchDrawing, SchematicSheet, SelectedItem, SelectedKind};
use uuid::Uuid;

use crate::RuleKind;
use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;

/// An image on the sheet as `image_file_missing` reads it.
#[derive(Debug, Clone)]
pub struct ErcImage {
    pub uuid: Uuid,
    /// The project-relative file it names.
    pub file: String,
    /// The content hash it names: an image of the same file and another
    /// hash may be healthy while this one is not.
    pub hash: String,
    /// Its centre, where a finding points.
    pub centre: Point,
    /// Known missing when the context was built. A context built from a
    /// sheet leaves it `false`; the run names missing files in
    /// [`crate::ErcConfig::missing_images`].
    pub missing: bool,
}

impl ErcImage {
    /// The images among `drawings`.
    pub fn of_sheet(drawings: &[SchDrawing]) -> Vec<Self> {
        drawings
            .iter()
            .filter_map(|d| match d {
                SchDrawing::Image(image) => Some(Self {
                    uuid: image.uuid,
                    file: image.file.clone(),
                    hash: image.hash.clone(),
                    centre: image.centre(),
                    missing: false,
                }),
                _ => None,
            })
            .collect()
    }

    /// The pictures the placed parts of `sheet` draw (#4367), one per part
    /// and picture, each under the part's uuid so a finding selects the
    /// part.
    pub fn of_parts(sheet: &SchematicSheet) -> Vec<Self> {
        let mut out = Vec::new();
        for sym in &sheet.symbols {
            for placed in sheet.part_images(sym) {
                let (a, b) = (placed.top_left, placed.bottom_right());
                out.push(Self {
                    uuid: sym.uuid,
                    file: placed.image.file.clone(),
                    hash: placed.image.hash.clone(),
                    centre: Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
                    missing: false,
                });
            }
        }
        out
    }
}

/// One finding per image whose `(file, hash)` is missing. An image under a
/// part's uuid is a picture of that part ([`ErcImage::of_parts`]): its
/// finding selects the part.
pub(crate) fn image_file_missing(
    ctx: &ErcContext,
    missing: &BTreeSet<(String, String)>,
    out: &mut Vec<Diagnostic>,
) {
    for image in &ctx.images {
        let named = missing
            .iter()
            .any(|(file, hash)| *file == image.file && *hash == image.hash);
        if !(image.missing || named) {
            continue;
        }
        let message = format!(
            "Image file missing: {}. The image keeps its place and draws a placeholder.",
            image.file
        );
        let kind = if ctx.symbols.iter().any(|sym| sym.uuid == image.uuid) {
            SelectedKind::Symbol
        } else {
            SelectedKind::Drawing
        };
        out.push(
            Diagnostic::new(RuleKind::ImageFileMissing, message, image.centre)
                .with_primary(SelectedItem::new(image.uuid, kind)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::run_all_with_config;
    use crate::pin_matrix::ErcConfig;

    fn context_with(file: &str, missing: bool) -> ErcContext {
        let mut ctx = crate::fixtures::empty();
        ctx.images.push(ErcImage {
            uuid: Uuid::from_u128(4),
            file: file.into(),
            hash: "aa".into(),
            centre: Point::new(12.0, 8.0),
            missing,
        });
        ctx
    }

    fn found(ctx: &ErcContext, config: &ErcConfig) -> Vec<Diagnostic> {
        run_all_with_config(ctx, config)
            .into_iter()
            .filter(|d| d.rule_kind == RuleKind::ImageFileMissing)
            .collect()
    }

    fn missing(file: &str, hash: &str) -> BTreeSet<(String, String)> {
        [(file.to_string(), hash.to_string())].into_iter().collect()
    }

    #[test]
    fn a_file_the_run_names_missing_is_one_warning_at_the_image() {
        let ctx = context_with("assets/images/plot.png", false);
        assert!(found(&ctx, &ErcConfig::default()).is_empty());
        let config =
            ErcConfig::default().with_missing_images(missing("assets/images/plot.png", "aa"));
        let hits = found(&ctx, &config);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].location, Point::new(12.0, 8.0));
        assert_eq!(hits[0].severity, crate::Severity::Warning);
        assert!(hits[0].message.contains("assets/images/plot.png"));
        assert_eq!(
            hits[0].primary,
            Some(SelectedItem::new(Uuid::from_u128(4), SelectedKind::Drawing))
        );
    }

    #[test]
    fn another_file_or_a_present_one_finds_nothing() {
        let ctx = context_with("assets/images/plot.png", false);
        let config =
            ErcConfig::default().with_missing_images(missing("assets/images/other.png", "aa"));
        assert!(found(&ctx, &config).is_empty());
    }

    /// #3249: an image naming the file with the content it holds is healthy
    /// while another image of the same path names a stale hash.
    #[test]
    fn the_same_path_with_another_hash_finds_nothing() {
        let ctx = context_with("assets/images/plot.png", false);
        let config =
            ErcConfig::default().with_missing_images(missing("assets/images/plot.png", "stale"));
        assert!(found(&ctx, &config).is_empty());
    }

    /// #4367: a part drawn with a missing picture is one finding at the
    /// picture, selecting the part.
    #[test]
    fn a_missing_picture_of_a_part_is_one_finding_on_the_part() {
        use signex_types::schematic::{Graphic, LibGraphic, LibSymbol, SchImage, Symbol};

        let picture = SchImage::new(
            Uuid::from_u128(7),
            Point::new(-2.0, -1.0),
            (4.0, 2.0),
            "assets/images/logo.png".into(),
            "ab".into(),
        );
        let mut body: LibSymbol = serde_json::from_str(r#"{"id":"lib:logo"}"#).unwrap();
        body.graphics.push(LibGraphic {
            unit: 0,
            body_style: 1,
            graphic: Graphic::Image(picture),
            authored_fill: None,
        });
        let mut sheet = SchematicSheet::default();
        sheet.lib_symbols.insert("lib:logo".into(), body);
        let part = Uuid::from_u128(0x4367);
        sheet.symbols.push(Symbol {
            uuid: part,
            lib_id: "lib:logo".into(),
            reference: "LOGO1".into(),
            position: Point::new(50.0, 50.0),
            unit: 1,
            ..Default::default()
        });
        let ctx = ErcContext::from_snapshot(&sheet);
        assert!(found(&ctx, &ErcConfig::default()).is_empty());
        let config =
            ErcConfig::default().with_missing_images(missing("assets/images/logo.png", "ab"));
        let hits = found(&ctx, &config);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].location, Point::new(50.0, 50.0));
        assert_eq!(
            hits[0].primary,
            Some(SelectedItem::new(part, SelectedKind::Symbol))
        );
    }

    #[test]
    fn the_images_of_a_sheet_are_read_from_its_drawings() {
        let image = signex_types::schematic::SchImage::new(
            Uuid::from_u128(9),
            Point::new(0.0, 0.0),
            (10.0, 4.0),
            "assets/images/a.svg".into(),
            "aa".into(),
        );
        let read = ErcImage::of_sheet(&[SchDrawing::Image(image)]);
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].file, "assets/images/a.svg");
        assert_eq!(read[0].hash, "aa");
        assert_eq!(read[0].centre, Point::new(5.0, 2.0));
        assert!(!read[0].missing);
    }
}
