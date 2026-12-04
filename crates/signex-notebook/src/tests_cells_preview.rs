//! The preview of a changed value on an out-of-date plot (Q70, #3214):
//! drawn from the cached figure and the design's values without running
//! the cell, only in the tab's preview, never in the PDF, and gone once the
//! cell runs. The figures are real Matplotlib output
//! (`testdata/cell-figures`).

use std::collections::BTreeMap;

use crate::cell::{
    CellCache, CellRunner, DesignValues, Figure, NoRuntime, PREVIEW_GROUP_ID, PREVIEW_INK,
    PageCells, PythonCell, RunContext, RunOutput, SandboxPolicy, Script, ScriptedRunner, Trigger,
    Trust, cell_states, cells_in, preview_svg, run_cells, value_shifts,
};
use crate::export::{ExportCells, ExportOptions, export_pdf_running_cells};
use crate::tests_cells::RIPPLE;
use crate::{CompileOptions, NotebookSources, PACKAGE_IMPORT, compile};

const RIPPLE_VS_C: &str = include_str!("../testdata/cell-figures/ripple-vs-c.svg");
const RIPPLE_VS_VIN: &str = include_str!("../testdata/cell-figures/ripple-vs-vin.svg");
const ESR_VS_FSW: &str = include_str!("../testdata/cell-figures/esr-vs-fsw.svg");

#[derive(Default)]
struct Design {
    values: BTreeMap<String, String>,
    params: BTreeMap<(String, String), String>,
}

impl Design {
    fn buck() -> Self {
        let mut design = Design::default();
        design.values.insert("L1".into(), "4.7µH".into());
        design.values.insert("C15".into(), "22µF".into());
        design.set_param("C15", "ESR", "5mΩ");
        design.set_param("U3", "fsw", "500kHz");
        design
    }

    fn set_param(&mut self, part: &str, name: &str, value: &str) {
        let key = (part.to_string(), name.to_string());
        self.params.insert(key, value.to_string());
    }
}

impl DesignValues for Design {
    fn value(&self, designator: &str) -> Option<String> {
        self.values.get(designator).cloned()
    }

    fn param(&self, designator: &str, name: &str) -> Option<String> {
        let key = (designator.to_string(), name.to_string());
        self.params.get(&key).cloned()
    }
}

/// The ripple cell, run once in the buck design with `figure` as its plot.
struct Bench {
    cells: Vec<PythonCell>,
    design: Design,
    runner: ScriptedRunner,
    cache: CellCache,
}

impl Bench {
    fn ran_with(figure: &str) -> Self {
        let (cells, problems) = cells_in("design.snxnbk", RIPPLE);
        assert!(problems.is_empty(), "{problems:?}");
        let script = Script {
            output: RunOutput {
                figures: vec![Figure {
                    svg: figure.into(),
                    caption: "Ripple versus output capacitance".into(),
                }],
                duration_ms: 212,
                ..RunOutput::default()
            },
            attempts: Vec::new(),
        };
        let mut bench = Bench {
            cells,
            design: Design::buck(),
            runner: ScriptedRunner::new("Python 3.12").with("ripple-vs-vin", script),
            cache: CellCache::default(),
        };
        bench.run();
        bench
    }

    fn run(&mut self) {
        let policy = SandboxPolicy::new("/work/buck-3v3");
        let context = RunContext {
            cells: &self.cells,
            design: &self.design,
            runner: &self.runner,
            policy: &policy,
            trust: Trust::Trusted,
            now: "2026-11-25T14:20",
        };
        let _ = run_cells(&context, &mut self.cache, Trigger::All);
    }

    /// The page as the PDF prints it.
    fn printed(&self) -> PageCells {
        let statuses = cell_states(
            &self.cells,
            &self.cache,
            &self.design,
            &self.runner.status(),
        );
        PageCells::build(&self.cells, &statuses, &self.cache, false)
    }

    /// The page as the tab's preview shows it.
    fn previewed(&self) -> PageCells {
        self.printed()
            .with_change_previews(&self.cache, &self.design)
    }

    fn shifts(&self) -> Vec<crate::cell::ValueShift> {
        let cached = self.cache.get("ripple-vs-vin").expect("the cell ran");
        value_shifts(&cached.inputs, &self.design)
    }
}

fn figure_svg(page: &PageCells) -> &str {
    &page.cells["ripple-vs-vin"].figures[0].svg
}

/// The pixels of the compiled pages within reach of the preview's colour.
fn preview_pixels(page: PageCells) -> usize {
    let text = format!("{PACKAGE_IMPORT}\n{RIPPLE}");
    let options = CompileOptions {
        cells: page,
        ..CompileOptions::default()
    };
    let compilation = compile(&NotebookSources::new("design.snxnbk", text), &options);
    assert!(!compilation.has_errors(), "{:?}", compilation.diagnostics);
    let notebook = compilation.notebook.expect("pages");
    let ink = [0xd9, 0x5f, 0x02];
    assert_eq!(PREVIEW_INK, "#d95f02");
    (0..notebook.page_count())
        .filter_map(|index| notebook.render_page(index, 2.0))
        .map(|image| {
            image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| (0..3).all(|c| pixel[c].abs_diff(ink[c]) <= 24))
                .count()
        })
        .sum()
}

#[test]
fn a_changed_value_on_an_axis_gets_a_dashed_line_at_its_new_value() {
    let mut bench = Bench::ran_with(RIPPLE_VS_C);
    assert!(bench.shifts().is_empty(), "nothing changed yet");
    bench.design.values.insert("C15".into(), "47µF".into());
    let shifts = bench.shifts();
    assert_eq!(shifts.len(), 1, "{shifts:?}");
    assert_eq!(shifts[0].name, "C15");
    assert_eq!(shifts[0].aliases, ["C15", "C"]);

    // The axis reads `Output capacitance C (µF)`: ticks 10 at x 46.145 and
    // 60 at x 249.055, the plot area from y 25.92 to 192.24.
    let svg = preview_svg(RIPPLE_VS_C, &shifts).expect("C has an axis");
    assert!(svg.contains(PREVIEW_GROUP_ID));
    let dashed = "M 196.298 25.920 L 196.298 192.240\" style=\"fill: none; stroke: #d95f02; \
                  stroke-width: 1.2; stroke-dasharray: 4 2\"";
    assert!(svg.contains(dashed), "a dashed line at 47 µF");
    let solid = "M 94.844 25.920 L 94.844 192.240\" style=\"fill: none; stroke: #555555; \
                 stroke-width: 0.8\"";
    assert!(svg.contains(solid), "a solid line at 22 µF");
    assert!(svg.contains(">C15 = 47 µF</text>"));
    assert!(svg.starts_with(&RIPPLE_VS_C[..RIPPLE_VS_C.len() - "</svg>\n".len()]));
    assert!(svg.ends_with("</svg>\n"), "the figure stays whole");
}

#[test]
fn a_log_axis_and_a_side_axis_place_the_new_value_too() {
    let mut bench = Bench::ran_with(ESR_VS_FSW);
    bench.design.set_param("U3", "fsw", "1MHz");
    bench.design.set_param("C15", "ESR", "8mΩ");
    let shifts = bench.shifts();
    assert_eq!(shifts.len(), 2, "{shifts:?}");
    let svg = preview_svg(ESR_VS_FSW, &shifts).expect("both have axes");
    // `fsw (Hz)` is logarithmic, 10^4 at x 46.145 to 10^7 at x 249.055.
    assert!(svg.contains("M 181.418 25.920 L 181.418 192.240"), "1 MHz");
    assert!(
        svg.contains("M 161.058 25.920 L 161.058 192.240"),
        "500 kHz"
    );
    // `ESR (mΩ)` runs up the side, 0 at y 192.24 to 12 at y 25.92.
    assert!(svg.contains("M 36.000 81.360 L 259.200 81.360"), "8 mΩ");
    assert!(svg.contains("M 36.000 122.940 L 259.200 122.940"), "5 mΩ");
    assert!(svg.contains(">U3 fsw = 1 MHz</text>"));
    assert!(svg.contains(">C15 ESR = 8 mΩ</text>"));
}

#[test]
fn a_value_with_no_axis_for_it_leaves_the_figure_as_drawn() {
    let mut bench = Bench::ran_with(RIPPLE_VS_VIN);
    bench.design.values.insert("C15".into(), "47µF".into());
    let shifts = bench.shifts();
    assert_eq!(shifts.len(), 1);
    assert_eq!(preview_svg(RIPPLE_VS_VIN, &shifts), None, "no C axis");
    let plain = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"/>";
    assert_eq!(preview_svg(plain, &shifts), None, "not a Matplotlib figure");
    let page = bench.previewed();
    assert_eq!(
        figure_svg(&page),
        RIPPLE_VS_VIN,
        "shown as the cell drew it"
    );

    // Past the axis: 100 µF is off the 10..60 µF axis.
    bench.design.values.insert("C15".into(), "100µF".into());
    assert_eq!(preview_svg(RIPPLE_VS_C, &bench.shifts()), None);
    // A value that is no longer a quantity has nothing to place.
    bench.design.values.insert("C15".into(), "DNP".into());
    assert!(bench.shifts().is_empty());
}

#[test]
fn the_preview_shows_on_the_tab_never_in_the_pdf_and_goes_once_the_cell_runs() {
    let mut bench = Bench::ran_with(RIPPLE_VS_C);
    assert_eq!(preview_pixels(bench.previewed()), 0, "current: no preview");
    bench.design.values.insert("C15".into(), "47µF".into());

    let previewed = bench.previewed();
    assert!(figure_svg(&previewed).contains(PREVIEW_GROUP_ID));
    assert!(preview_pixels(previewed) > 20, "the raster has the mark");
    let printed = bench.printed();
    assert_eq!(figure_svg(&printed), RIPPLE_VS_C, "the print is untouched");
    assert_eq!(preview_pixels(printed), 0);

    // The PDF of a run that cannot run the cell (Windows, macOS): the same
    // bytes as before the change, so the preview is not in it.
    let pdf_with = |design: &Design, cache: &mut CellCache| {
        let policy = SandboxPolicy::new("/work/buck-3v3");
        let cells = ExportCells {
            design,
            runner: &NoRuntime,
            policy: &policy,
            trust: Trust::Trusted,
            now: "2026-11-26T09:00",
            cache,
            timings: None,
        };
        let sources = NotebookSources::new("design.snxnbk", format!("{PACKAGE_IMPORT}\n{RIPPLE}"));
        let options = ExportOptions::default();
        match export_pdf_running_cells(&sources, &options, "buck-3v3/design", |_| true, cells) {
            Ok((export, _)) => export.pdf,
            Err(error) => panic!("the export failed: {error}"),
        }
    };
    let mut cache = bench.cache.clone();
    let changed = pdf_with(&bench.design, &mut cache);
    assert_eq!(changed, pdf_with(&Design::buck(), &mut cache));

    // Run: the figure is the new one and the preview is gone.
    bench.run();
    assert_eq!(bench.runner.runs(), ["ripple-vs-vin", "ripple-vs-vin"]);
    let ran = bench.previewed();
    assert!(!figure_svg(&ran).contains(PREVIEW_GROUP_ID));
    assert_eq!(preview_pixels(ran), 0);
}
