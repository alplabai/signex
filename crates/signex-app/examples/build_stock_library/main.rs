//! Seed the reference parametric footprints and the passive/discrete
//! symbols of `assets/stock-library/`, wrapped by `Stock.snxlib`.
//!
//! Since #1892 the committed files, not this generator, are the source of
//! truth: maintainers edit them in Signex (`SIGNEX_EDIT_STOCK=1`, see
//! `panels/components_panel/stock.rs`). The pinned ids in [`ids`] and
//! [`rows`] stay the contract the stock tests check. Reseeding discards
//! those edits, so it needs `--force`:
//!
//! ```text
//! cargo run --example build_stock_library -p signex-app -- --force
//! ```
//!
//! Each footprint authors a single `BoardTopPlane`, parameterises the
//! interesting dimensions through `SketchData::parameters`, and lays
//! down one Point per pad with the per-pad delta carried on
//! `offset_x_expr` / `offset_y_expr`. The generator then runs the same
//! bake the footprint editor runs (`bake_pads`, `bake_silk`) so the file
//! carries its pads and silkscreen for consumers that never open the editor.
//!
//! Clean-room: industry-standard footprint dimensions (JEDEC
//! SOIC-8 / QFN-16 / chip lands at IPC-7351 Density Level B (manufacturer
//! tables)) and, since #3285, lands taken from public maker data sheets
//! (`land::source` names each one) only. No third-party EDA-tool
//! source / file-format docs / wikis consulted.

pub mod chip;
pub mod crystal;
pub mod header;
pub mod ids;
pub mod land;
pub mod manifest;
pub mod rows;
pub mod screw;
pub mod soic;
pub mod sot23;
pub mod symbols;
pub mod write;

pub use write::write_library;

use std::error::Error;
use std::path::Path;

use chrono::{DateTime, TimeZone, Utc};
use signex_library::primitive::footprint::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::attr::{DrillSpec, PadAttr, PadKind, PadShape, PadSide, PasteAperturePattern};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use ids::{STOCK_IDS, StockIds, StockKind};

/// Fixed `created` / `updated` stamp for every stock footprint, so a
/// regeneration never rewrites the files just because the clock moved.
fn stock_timestamp() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 5, 4, 19, 1, 13)
        .single()
        .expect("constant stock timestamp is a valid UTC instant")
}

/// Next pinned sketch-entity id from the footprint's id table. The
/// table is sized to the builder; running out is a programming error
/// caught by the determinism test.
fn next_id(ids: &mut impl Iterator<Item = SketchEntityId>) -> SketchEntityId {
    ids.next()
        .expect("stock id table lists one entity id per sketch entity")
}

/// Author the footprint named by one id-table row, then bake the sketch
/// into `pads` and `silk_f` so a consumer that never opens the footprint
/// editor (the only other place that bakes) still sees the pads and the
/// polarity mark.
fn build(ids: &StockIds) -> Footprint {
    let mut fp = match ids.kind {
        StockKind::Soic8 => build_soic8(ids),
        StockKind::Qfn16 => build_qfn16(ids),
        StockKind::MountingHole3p2 => build_mounting_hole_3p2(ids),
        StockKind::Fiducial1mm => build_fiducial_1mm(ids),
        StockKind::Sot23 => sot23::build(ids),
        StockKind::Soic14 | StockKind::Soic16 => {
            let spec = soic::lookup(ids.kind).expect("the caller passes a SOIC kind");
            soic::build(ids, &spec)
        }
        StockKind::Screw1x02 | StockKind::Screw1x03 => {
            let ways = screw::lookup(ids.kind).expect("the caller passes a screw kind");
            screw::build(ids, ways)
        }
        StockKind::CrystalHc49Smd => crystal::build_hc49_smd(ids),
        StockKind::Crystal3225 => crystal::build_3225(ids),
        StockKind::Header1x02
        | StockKind::Header1x03
        | StockKind::Header1x04
        | StockKind::Header1x05
        | StockKind::Header1x06
        | StockKind::Header1x07
        | StockKind::Header1x08
        | StockKind::Header1x09
        | StockKind::Header1x10
        | StockKind::Header2x05
        | StockKind::Header2x10 => {
            let spec = header::lookup(ids.kind).expect("the caller passes a header kind");
            header::build(ids, &spec)
        }
        StockKind::Chip0805
        | StockKind::Chip0805Polarised
        | StockKind::Chip0201
        | StockKind::Chip0402
        | StockKind::Chip0603
        | StockKind::Chip1206
        | StockKind::Chip1210
        | StockKind::Chip2512
        | StockKind::Chip0201Polarised
        | StockKind::Chip0402Polarised
        | StockKind::Chip0603Polarised
        | StockKind::Chip1206Polarised
        | StockKind::Chip1210Polarised
        | StockKind::Chip2512Polarised => build_chip(ids.kind, ids),
    };
    bake_sketch(&mut fp);
    describe(&mut fp, ids.kind);
    revise(&mut fp, ids.kind);
    fp
}

/// The lands redrawn as seen from the top (their pads had been mirrored)
/// ship at 0.0.2, so Update PCB offers them to a board that placed the old
/// pads; every other land stays at the version it was created with.
fn revise(fp: &mut Footprint, kind: StockKind) {
    use StockKind::*;
    if matches!(
        kind,
        Soic8 | Qfn16 | Soic14 | Soic16 | Sot23 | Crystal3225 | Header2x05 | Header2x10
    ) {
        fp.version = "0.0.2".into();
    }
}

/// The Description and Default Designator the footprint editor shows. A
/// chip land serves resistors, capacitors, inductors and diodes alike, so
/// it names no designator; the placed part's symbol supplies it.
fn describe(fp: &mut Footprint, kind: StockKind) {
    let (description, designator) = match kind {
        StockKind::Soic8 => ("SOIC-8, 1.27 mm pitch, 3.9 x 4.9 mm body.".into(), "U?"),
        StockKind::Qfn16 => ("QFN-16, 0.5 mm pitch, 3 x 3 mm body.".into(), "U?"),
        StockKind::Sot23 => ("SOT-23, three leads, 0.95 mm pitch.".into(), "Q?"),
        StockKind::MountingHole3p2 => ("Mounting hole, 3.2 mm unplated drill.".into(), "H?"),
        StockKind::Fiducial1mm => (
            "Fiducial, 1 mm copper in a 2 mm mask opening.".into(),
            "FID?",
        ),
        _ => match chip::lookup(kind) {
            Some((size, true)) => (
                format!("{} chip land, two pads; pad 1 is marked.", size.code),
                "",
            ),
            Some((size, false)) => (format!("{} chip land, two pads.", size.code), ""),
            None => match describe_other(kind) {
                Some(described) => described,
                None => return,
            },
        },
    };
    fp.description = description;
    fp.default_designator = designator.to_string();
}

/// Description and designator of the datasheet-derived lands (#3285): the
/// shape, then the data sheet the land is taken from.
fn describe_other(kind: StockKind) -> Option<(String, &'static str)> {
    let (shape, designator) = describe_shape(kind)?;
    let source = land::source(kind).expect("every datasheet-derived land names its source");
    Some((format!("{shape} {}.", source.label()), designator))
}

/// Shape and designator of a datasheet-derived land.
fn describe_shape(kind: StockKind) -> Option<(String, &'static str)> {
    if let Some(spec) = soic::lookup(kind) {
        let text = format!(
            "SOIC-{}, 1.27 mm pitch, 3.9 x {} mm body.",
            spec.pins, spec.body_len
        );
        return Some((text, "U?"));
    }
    if let Some(ways) = screw::lookup(kind) {
        let text = format!(
            "{ways}-way screw terminal, 5.08 mm pitch, through hole, pad 1 square, wire entry on the -Y side."
        );
        return Some((text, "J?"));
    }
    if let Some(text) = crystal::shape(kind) {
        return Some((text.into(), "Y?"));
    }
    header::lookup(kind).map(|spec| {
        let text = format!(
            "{} pads at 2.54 mm pitch, through hole, pad 1 square.",
            spec.rows * spec.cols
        );
        (text, "J?")
    })
}

/// Build every stock footprint, in [`ids::STOCK_IDS`] order, for the tests
/// that check the lands against `docs/STOCK_LIBRARY.md`.
#[allow(dead_code, reason = "called by the stock tests only")]
pub fn build_all() -> Vec<Footprint> {
    STOCK_IDS.iter().map(build).collect()
}

fn build_chip(kind: StockKind, ids: &StockIds) -> Footprint {
    let (size, polarised) = chip::lookup(kind).expect("the caller passes a chip kind");
    chip::build(ids, size, polarised)
}

/// The same bake the footprint editor runs on a solved sketch.
fn bake_sketch(fp: &mut Footprint) {
    let sketch = fp
        .sketch
        .as_ref()
        .expect("every stock footprint is a sketch");
    let resolved = signex_sketch::parameter::resolve(&sketch.parameters)
        .expect("stock footprint parameters resolve");
    let solved = signex_sketch::solver::Solver::default()
        .solve(sketch, &resolved)
        .expect("stock footprint sketch solves");
    let mut warnings = Vec::new();
    let (mut pads, mut silk_f, mut silk_b) = (Vec::new(), Vec::new(), Vec::new());
    signex_bake::bake_pads(sketch, &solved, &resolved, &mut pads, &mut warnings)
        .expect("stock pads bake");
    signex_bake::bake_silk(sketch, &solved, &mut silk_f, &mut silk_b, &mut warnings)
        .expect("stock silkscreen bakes");
    assert!(warnings.is_empty(), "stock bake warnings: {warnings:?}");
    fp.pads = pads;
    fp.silk_f = silk_f;
    fp.silk_b = silk_b;
}

/// One rendered stock file: its name, serialised text and pad count.
pub struct RenderedStockFile {
    pub file_name: String,
    pub footprint_name: String,
    pub pad_count: usize,
    pub text: String,
    /// Set by [`write_library`]: the file on disk already held this
    /// content, so it was left as committed (its token included).
    pub kept_committed: bool,
}

/// Render every stock footprint to its `.snxfpt` text. Pure and
/// deterministic: identity comes from [`ids::STOCK_IDS`] and
/// [`stock_timestamp`], never from the clock or a fresh UUID.
pub fn render_all() -> Result<Vec<RenderedStockFile>, Box<dyn Error>> {
    let mut out = Vec::with_capacity(STOCK_IDS.len());
    for row in STOCK_IDS {
        let fp = build(row);
        let pad_count = count_sketch_pads(&fp);
        // v0.18.4 — emit TOML+TSV envelope (`snxfpt/1`). Pads land
        // in the per-footprint `pads_tsv = '''…'''` literal multi-
        // line block; the legacy JSON path was dropped.
        let footprint_name = fp.name.clone();
        let file = FootprintFile::with_identity(fp, row.file_uuid(), stock_timestamp());
        out.push(RenderedStockFile {
            file_name: row.file_name(),
            footprint_name,
            pad_count,
            text: file.to_toml_string()?,
            kept_committed: false,
        });
    }
    Ok(out)
}

#[allow(
    dead_code,
    reason = "the determinism test includes this file and never runs main"
)]
fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new("assets/stock-library");
    // The committed files are the source of truth (#1892): they are edited
    // in Signex with `SIGNEX_EDIT_STOCK=1`. This generator only seeded them,
    // and a rerun would overwrite those edits, so it asks for `--force`.
    let forced = std::env::args().any(|a| a == "--force");
    if root.join(manifest::SNXLIB_FILE_NAME).exists() && !forced {
        eprintln!(
            "{} already exists and is edited in Signex (SIGNEX_EDIT_STOCK=1).\n\
             Rerunning the seed generator discards those edits. Pass --force to do it anyway.",
            root.join(manifest::SNXLIB_FILE_NAME).display()
        );
        std::process::exit(2);
    }
    let written = write_library(root)?;
    let written_or_unchanged = |written: bool| if written { "wrote    " } else { "unchanged" };
    for file in &written.footprints {
        let verb = if file.kept_committed {
            "kept "
        } else {
            "wrote"
        };
        println!(
            "{verb} {:<44} name={:<22} pads={}",
            file.file_name, file.footprint_name, file.pad_count
        );
    }
    for sym in &written.symbols {
        println!(
            "{} {:<44} name={:<22} pins={} designator={}",
            written_or_unchanged(sym.written),
            sym.file_name,
            sym.symbol_name,
            sym.pin_count,
            sym.designator
        );
    }
    println!(
        "{} {}",
        written_or_unchanged(written.manifest_written),
        manifest::SNXLIB_FILE_NAME
    );
    println!(
        "\n{} footprint(s), {} symbol(s) and {} in {}",
        written.footprints.len(),
        written.symbols.len(),
        manifest::SNXLIB_FILE_NAME,
        root.display()
    );
    Ok(())
}

/// Count Points in `sketch.entities` carrying a `pad` attribute.
fn count_sketch_pads(fp: &Footprint) -> usize {
    fp.sketch
        .as_ref()
        .map(|s| {
            s.entities
                .iter()
                .filter(|e| e.pad.is_some() && matches!(e.kind, EntityKind::Point { .. }))
                .count()
        })
        .unwrap_or(0)
}

/// Helper: author one SMD Point with a `PadAttr`. Anchored at
/// `(anchor_x, anchor_y)`, with optional per-pad relative offsets.
#[expect(
    clippy::too_many_arguments,
    reason = "14 arguments: an example builder that mirrors the stock-library row schema one field per parameter"
)]
fn smd_pad(
    id: SketchEntityId,
    plane: PlaneId,
    anchor_x: f64,
    anchor_y: f64,
    number: &str,
    size_x_expr: &str,
    size_y_expr: &str,
    offset_x_expr: Option<&str>,
    offset_y_expr: Option<&str>,
    rotation_expr: Option<&str>,
    side: PadSide,
    shape: PadShape,
    mask_margin_expr: Option<&str>,
    paste_margin_expr: Option<&str>,
) -> Entity {
    let mut e = Entity::new(
        id,
        plane,
        EntityKind::Point {
            x: anchor_x,
            y: anchor_y,
        },
    );
    e.pad = Some(PadAttr {
        number: number.into(),
        kind: PadKind::Smd,
        side,
        shape,
        size_x_expr: size_x_expr.into(),
        size_y_expr: size_y_expr.into(),
        rotation_expr: rotation_expr.map(str::to_string),
        offset_x_expr: offset_x_expr.map(str::to_string),
        offset_y_expr: offset_y_expr.map(str::to_string),
        drill: None,
        mask_margin_expr: mask_margin_expr.map(str::to_string),
        paste_margin_expr: paste_margin_expr.map(str::to_string),
        paste_apertures: PasteAperturePattern::Single,
        ..PadAttr::default()
    });
    e
}

// ───────────────────── SOIC-8 ─────────────────────

/// JEDEC SOIC-8: 1.27 mm pitch, body ≈ 3.9 × 4.9 mm, two rows of 4
/// pads with 5.4 mm row-to-row centre spacing (IPC-7351 nominal).
/// Pad copper 0.6 × 1.55 mm, mask margin 0.05 mm.
fn build_soic8(ids: &StockIds) -> Footprint {
    let mut fp = Footprint::with_identity("SOIC-8", ids.footprint_uuid(), stock_timestamp());
    let plane = ids.plane_id();
    let mut eids = ids.entity_ids();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };

    // Parameters: pitch, half-row spacing, pad size, body envelope.
    sketch.parameters.insert("pad_pitch", "1.27mm");
    sketch.parameters.insert("row_half", "2.7mm"); // 5.4 mm row-to-row → ±2.7 mm.
    sketch.parameters.insert("pad_w", "1.55mm");
    sketch.parameters.insert("pad_h", "0.6mm");
    sketch.parameters.insert("body_w", "3.9mm");
    sketch.parameters.insert("body_h", "4.9mm");

    // Seen from the top, in the footprint frame (+y down,
    // docs/LIBRARY_FORMAT.md §4): pin 1 top-left, 2..4 down the left side,
    // 5 bottom-right, 6..8 up the right side, counter-clockwise.
    //   left  pads (1..4): y = -1.5, -0.5, +0.5, +1.5 × pad_pitch
    //   right pads (5..8): y = +1.5, +0.5, -0.5, -1.5 × pad_pitch
    let left = [(-1.5_f64, "1"), (-0.5, "2"), (0.5, "3"), (1.5, "4")];
    let right = [(1.5_f64, "5"), (0.5, "6"), (-0.5, "7"), (-1.5, "8")];

    for (idx, label) in left {
        let e = smd_pad(
            next_id(&mut eids),
            plane,
            0.0,
            0.0,
            label,
            "pad_w",
            "pad_h",
            Some("-row_half"),
            Some(&format!("{idx} * pad_pitch")),
            None,
            PadSide::Top,
            PadShape::Rect,
            Some("0.05mm"),
            Some("0mm"),
        );
        sketch.entities.push(e);
    }
    for (idx, label) in right {
        let e = smd_pad(
            next_id(&mut eids),
            plane,
            0.0,
            0.0,
            label,
            "pad_w",
            "pad_h",
            Some("row_half"),
            Some(&format!("{idx} * pad_pitch")),
            None,
            PadSide::Top,
            PadShape::Rect,
            Some("0.05mm"),
            Some("0mm"),
        );
        sketch.entities.push(e);
    }

    fp.sketch = Some(sketch);
    fp
}

// ───────────────────── QFN-16 ─────────────────────

/// QFN-16: 0.5 mm pitch, 4 pads per side around a 3 × 3 mm body.
/// Side rows are at ±row_offset from origin; pad copper 0.3 × 0.6 mm
/// (long axis radial). Seen from the top, pin 1 is the top of the west
/// side and the numbers run counter-clockwise: west, south, east, north.
fn build_qfn16(ids: &StockIds) -> Footprint {
    let mut fp = Footprint::with_identity("QFN-16", ids.footprint_uuid(), stock_timestamp());
    let plane = ids.plane_id();
    let mut eids = ids.entity_ids();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };

    sketch.parameters.insert("pad_pitch", "0.5mm");
    sketch.parameters.insert("row_offset", "1.6mm"); // pad-centre offset from die centre
    sketch.parameters.insert("pad_long", "0.6mm"); // radial length
    sketch.parameters.insert("pad_short", "0.3mm"); // tangential width
    sketch.parameters.insert("body_w", "3.0mm");
    sketch.parameters.insert("body_h", "3.0mm");

    // Numbering (CCW from top of west side), footprint frame +y down
    // (docs/LIBRARY_FORMAT.md §4), so south is +row_offset:
    //   1..4   = West side, y = -1.5, -0.5, +0.5, +1.5 × pitch (going down)
    //   5..8   = South side, x = -1.5, -0.5, +0.5, +1.5 × pitch (going right)
    //   9..12  = East side, y = +1.5, +0.5, -0.5, -1.5 × pitch (going up)
    //  13..16  = North side, x = +1.5, +0.5, -0.5, -1.5 × pitch (going left)
    // West row: long axis runs east-west → size_x = pad_long, size_y = pad_short.
    let west = [(-1.5_f64, "1"), (-0.5, "2"), (0.5, "3"), (1.5, "4")];
    for (idx, label) in west {
        let e = smd_pad(
            next_id(&mut eids),
            plane,
            0.0,
            0.0,
            label,
            "pad_long",
            "pad_short",
            Some("-row_offset"),
            Some(&format!("{idx} * pad_pitch")),
            None,
            PadSide::Top,
            PadShape::Rect,
            Some("0.05mm"),
            Some("0mm"),
        );
        sketch.entities.push(e);
    }
    let south = [(-1.5_f64, "5"), (-0.5, "6"), (0.5, "7"), (1.5, "8")];
    for (idx, label) in south {
        let e = smd_pad(
            next_id(&mut eids),
            plane,
            0.0,
            0.0,
            label,
            "pad_short",
            "pad_long",
            Some(&format!("{idx} * pad_pitch")),
            Some("row_offset"),
            None,
            PadSide::Top,
            PadShape::Rect,
            Some("0.05mm"),
            Some("0mm"),
        );
        sketch.entities.push(e);
    }
    let east = [(1.5_f64, "9"), (0.5, "10"), (-0.5, "11"), (-1.5, "12")];
    for (idx, label) in east {
        let e = smd_pad(
            next_id(&mut eids),
            plane,
            0.0,
            0.0,
            label,
            "pad_long",
            "pad_short",
            Some("row_offset"),
            Some(&format!("{idx} * pad_pitch")),
            None,
            PadSide::Top,
            PadShape::Rect,
            Some("0.05mm"),
            Some("0mm"),
        );
        sketch.entities.push(e);
    }
    let north = [(1.5_f64, "13"), (0.5, "14"), (-0.5, "15"), (-1.5, "16")];
    for (idx, label) in north {
        let e = smd_pad(
            next_id(&mut eids),
            plane,
            0.0,
            0.0,
            label,
            "pad_short",
            "pad_long",
            Some(&format!("{idx} * pad_pitch")),
            Some("-row_offset"),
            None,
            PadSide::Top,
            PadShape::Rect,
            Some("0.05mm"),
            Some("0mm"),
        );
        sketch.entities.push(e);
    }

    fp.sketch = Some(sketch);
    fp
}

// ───────────────────── Mounting Hole 3.2 mm ─────────────────────

/// Single non-plated through-hole at the origin. 3.2 mm drill
/// (clearance for an M3 fastener). The "pad" copper is suppressed by
/// using a copper-free annular zone equal to the pad size: we set the
/// pad outer to 6.0 mm round but the kind=NptHole means the bake
/// emits an unplated hole. Side=All (drill cuts both copper sides).
fn build_mounting_hole_3p2(ids: &StockIds) -> Footprint {
    let mut fp = Footprint::with_identity(
        "MountingHole-3.2mm",
        ids.footprint_uuid(),
        stock_timestamp(),
    );
    let plane = ids.plane_id();
    let mut eids = ids.entity_ids();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };

    sketch.parameters.insert("drill_dia", "3.2mm");
    sketch.parameters.insert("clearance_dia", "6.0mm");

    let mut e = Entity::new(
        next_id(&mut eids),
        plane,
        EntityKind::Point { x: 0.0, y: 0.0 },
    );
    e.pad = Some(PadAttr {
        number: "MH1".into(),
        kind: PadKind::NptHole,
        side: PadSide::All,
        shape: PadShape::Round,
        size_x_expr: "clearance_dia".into(),
        size_y_expr: "clearance_dia".into(),
        rotation_expr: None,
        offset_x_expr: None,
        offset_y_expr: None,
        drill: Some(DrillSpec {
            diameter_expr: "drill_dia".into(),
            slot_length_expr: None,
            plated: false,
        }),
        mask_margin_expr: Some("0.05mm".into()),
        paste_margin_expr: None,
        paste_apertures: PasteAperturePattern::Single,
        ..PadAttr::default()
    });
    sketch.entities.push(e);

    fp.sketch = Some(sketch);
    fp
}

// ───────────────────── Fiducial 1 mm ─────────────────────

/// Single fiducial vision-alignment marker at the origin.
/// 1 mm round copper, 2 mm mask opening (ring of bare substrate
/// around the copper dot — required for camera contrast). No paste,
/// no drill.
fn build_fiducial_1mm(ids: &StockIds) -> Footprint {
    let mut fp = Footprint::with_identity("Fiducial-1mm", ids.footprint_uuid(), stock_timestamp());
    let plane = ids.plane_id();
    let mut eids = ids.entity_ids();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };

    sketch.parameters.insert("copper_dia", "1.0mm");
    sketch.parameters.insert("mask_dia", "2.0mm");

    // Mask margin = (mask_dia − copper_dia) / 2 = 0.5 mm.
    let mut e = Entity::new(
        next_id(&mut eids),
        plane,
        EntityKind::Point { x: 0.0, y: 0.0 },
    );
    e.pad = Some(PadAttr {
        number: "FID1".into(),
        kind: PadKind::Fiducial,
        side: PadSide::Top,
        shape: PadShape::Round,
        size_x_expr: "copper_dia".into(),
        size_y_expr: "copper_dia".into(),
        rotation_expr: None,
        offset_x_expr: None,
        offset_y_expr: None,
        drill: None,
        mask_margin_expr: Some("0.5mm".into()),
        paste_margin_expr: None,
        paste_apertures: PasteAperturePattern::Single,
        ..PadAttr::default()
    });
    sketch.entities.push(e);

    fp.sketch = Some(sketch);
    fp
}
