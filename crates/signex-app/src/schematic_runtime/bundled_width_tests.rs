//! The widths texts have in the bundled faces, as numbers, on the sheet, in
//! SVG and in PDF (#3483): replacing the process-wide font resolvers may not
//! move them. The numbers are the font files' own advances (`hb-shape`), so
//! the tests do not ask the code they pin.

use signex_output::svg::{SvgElement, SvgPathCommand, SvgRenderContext};
use signex_output::{ExportContext, Exporter, PdfExporter, PdfOptions, PdfScale, SheetSnapshot};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};

const TEXT: &str = "MIMO1234";
const TOLERANCE_MM: f64 = 0.01;
const MM_PER_PT: f64 = 25.4 / 72.0;
/// Corners of a flag with two flat ends, its anchor included.
const FLAG_POINTS: usize = 5;

struct Pin {
    family: &'static str,
    /// `TEXT` at the default 1.27 mm capitals: 10146/2048 em over a cap
    /// height of 1456/2048 in Roboto, 4 em over 735/1000 in Iosevka.
    text_mm: f64,
    /// The text and 0.325 em of padding on each side.
    flag_mm: f64,
}

const PINS: [Pin; 2] = [
    Pin {
        family: "Roboto",
        text_mm: 8.8499,
        flag_mm: 10.0110,
    },
    Pin {
        family: "Iosevka",
        text_mm: 6.9116,
        flag_mm: 8.0347,
    },
];

fn label(label_type: LabelType, family: &str) -> Label {
    crate::fonts::measure::install_hermetic();
    Label {
        font_family: Some(family.to_string()),
        ..Label::new(TEXT, Point::new(40.0, 40.0), label_type)
    }
}

/// A page that holds only a port flag reading `TEXT` in `family`.
fn flag_page(family: &str) -> SheetSnapshot {
    SheetSnapshot {
        path: "t.snxsch".into(),
        schematic: SchematicSheet {
            labels: vec![label(LabelType::Global, family)],
            ..Default::default()
        },
        sheet_name: "t".into(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    }
}

fn one_to_one() -> PdfOptions {
    PdfOptions {
        scale: PdfScale::OneToOne,
        include_title_block: false,
        ..PdfOptions::default()
    }
}

fn extent(xs: &[f64]) -> f64 {
    let (min, max) = xs
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &x| {
            (lo.min(x), hi.max(x))
        });
    max - min
}

fn assert_mm(what: &str, family: &str, got: f64, want: f64) {
    assert!(
        (got - want).abs() < TOLERANCE_MM,
        "{what} in {family}: {got} mm, pinned {want} mm"
    );
}

#[test]
fn a_sheets_text_box_and_flag_have_the_bundled_widths() {
    for pin in PINS {
        let net = super::super::label_aabb(&label(LabelType::Net, pin.family), None);
        assert_mm("text box", pin.family, net.max_x - net.min_x, pin.text_mm);
        let flag = super::super::label_aabb(&label(LabelType::Global, pin.family), None);
        assert_mm("flag", pin.family, flag.max_x - flag.min_x, pin.flag_mm);
    }
}

#[test]
fn an_svg_pages_flag_has_the_bundled_width() {
    for pin in PINS {
        let page = flag_page(pin.family);
        let page = SvgRenderContext::from_sheet(&page, &one_to_one(), 297.0, 210.0, 1.0, None);
        let flag = page.elements.iter().find_map(|element| {
            let SvgElement::Path { commands, .. } = element else {
                return None;
            };
            let xs: Vec<f64> = (commands.iter())
                .filter_map(|command| match command {
                    SvgPathCommand::MoveTo(p) | SvgPathCommand::LineTo(p) => Some(f64::from(p.x)),
                    _ => None,
                })
                .collect();
            (xs.len() == FLAG_POINTS).then_some(xs)
        });
        let xs = flag.expect("the flag's outline");
        assert_mm("SVG flag", pin.family, extent(&xs), pin.flag_mm);
    }
}

/// The x of each path of the content streams, one list per `m`.
fn pdf_paths(bytes: &[u8]) -> Vec<Vec<f64>> {
    let text = String::from_utf8_lossy(bytes);
    let mut paths: Vec<Vec<f64>> = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let [x, _, op @ ("m" | "l")] = parts[..] else {
            continue;
        };
        let x: f64 = x.parse().expect("a coordinate");
        match paths.last_mut() {
            Some(path) if op == "l" => path.push(x),
            _ => paths.push(vec![x]),
        }
    }
    paths
}

#[test]
fn a_pdf_pages_flag_has_the_bundled_width() {
    for pin in PINS {
        let ctx = ExportContext {
            sheets: vec![flag_page(pin.family)],
            metadata: Default::default(),
            netlist: None,
            netlist_sheets: Vec::new(),
            netlist_placements: Vec::new(),
            current_sheet: None,
        };
        let pdf = PdfExporter.export(&ctx, &one_to_one()).expect("exports");
        let flag = pdf_paths(&pdf.bytes)
            .into_iter()
            .find(|xs| xs.len() == FLAG_POINTS)
            .expect("the flag's outline");
        assert_mm(
            "PDF flag",
            pin.family,
            extent(&flag) * MM_PER_PT,
            pin.flag_mm,
        );
    }
}
