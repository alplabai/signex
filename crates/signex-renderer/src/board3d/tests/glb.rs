//! The board as a binary glTF file: its framing, its nodes, its units and
//! frame, and its colours, read back from the bytes.

use std::ops::Range;

use serde_json::Value;
use signex_types::pcb::LayerStack;
use signex_types::pcb_stack::{StackLayer, StackLayerKind};

use super::*;

mod cases;

const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;
const FLOAT: u64 = 5126;
const UNSIGNED_SHORT: u64 = 5123;
const UNSIGNED_INT: u64 = 5125;

type Triangle = [[f32; 3]; 3];

/// A GLB file taken apart.
struct Glb {
    json: Value,
    bin: Vec<u8>,
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

/// The header checked, the JSON chunk parsed and the BIN chunk cut out.
fn parse(bytes: &[u8]) -> Glb {
    assert_eq!(&bytes[0..4], b"glTF", "magic");
    assert_eq!(u32_at(bytes, 4), 2, "version");
    assert_eq!(u32_at(bytes, 8) as usize, bytes.len(), "total length");
    let json_len = u32_at(bytes, 12) as usize;
    assert_eq!(u32_at(bytes, 16), CHUNK_JSON, "the JSON chunk comes first");
    let json = serde_json::from_slice(&bytes[20..20 + json_len]).expect("the JSON parses");
    let at = 20 + json_len;
    let bin = if at < bytes.len() {
        let bin_len = u32_at(bytes, at) as usize;
        assert_eq!(u32_at(bytes, at + 4), CHUNK_BIN, "then the BIN chunk");
        assert_eq!(at + 8 + bin_len, bytes.len(), "nothing after the BIN chunk");
        bytes[at + 8..at + 8 + bin_len].to_vec()
    } else {
        Vec::new()
    };
    Glb { json, bin }
}

fn glb_with(scene: &BoardScene3d, not_fitted: &BTreeSet<Uuid>) -> (BoardGlb, Glb) {
    let file = board_glb(&BoardGlbInput {
        scene,
        name: "board",
        not_fitted,
        limits: GlbLimits::default(),
    })
    .expect("the file is written");
    let parsed = parse(&file.bytes);
    (file, parsed)
}

fn all_fitted(scene: &BoardScene3d) -> Glb {
    glb_with(scene, &BTreeSet::new()).1
}

impl Glb {
    fn array(&self, key: &str) -> &[Value] {
        self.json[key]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn node(&self, name: &str) -> &Value {
        self.array("nodes")
            .iter()
            .find(|node| node["name"] == name)
            .unwrap_or_else(|| panic!("no node {name}"))
    }

    fn named(&self, index: &Value) -> &str {
        let node = &self.json["nodes"][index.as_u64().expect("a node index") as usize];
        node["name"].as_str().expect("a named node")
    }

    fn accessor(&self, index: &Value) -> &Value {
        &self.json["accessors"][index.as_u64().expect("an accessor index") as usize]
    }

    fn view_bytes(&self, accessor: &Value) -> &[u8] {
        let index = accessor["bufferView"].as_u64().expect("a buffer view") as usize;
        let view = &self.json["bufferViews"][index];
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = view["byteLength"].as_u64().expect("a length") as usize;
        &self.bin[start..start + len]
    }

    fn positions(&self, index: &Value) -> Vec<[f32; 3]> {
        let accessor = self.accessor(index);
        assert_eq!(accessor["componentType"].as_u64(), Some(FLOAT));
        let floats: Vec<f32> = self
            .view_bytes(accessor)
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        floats.as_chunks::<3>().0.to_vec()
    }

    fn indices(&self, index: &Value) -> Vec<u32> {
        let accessor = self.accessor(index);
        let bytes = self.view_bytes(accessor);
        match accessor["componentType"].as_u64() {
            Some(UNSIGNED_SHORT) => bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u32::from(u16::from_le_bytes(*b)))
                .collect(),
            Some(UNSIGNED_INT) => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| u32::from_le_bytes(*b))
                .collect(),
            other => panic!("index type {other:?}"),
        }
    }

    fn mesh_primitives(&self, node: &Value) -> &[Value] {
        node["mesh"]
            .as_u64()
            .and_then(|mesh| self.json["meshes"][mesh as usize]["primitives"].as_array())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// The triangles of `node`'s mesh, in the file's frame.
    fn triangles(&self, node: &Value) -> Vec<Triangle> {
        self.mesh_primitives(node)
            .iter()
            .flat_map(|primitive| self.primitive_triangles(primitive))
            .collect()
    }

    /// The triangles of one primitive, in the file's frame.
    fn primitive_triangles(&self, primitive: &Value) -> Vec<Triangle> {
        let positions = self.positions(&primitive["attributes"]["POSITION"]);
        self.indices(&primitive["indices"])
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [0usize, 1, 2].map(|k| positions[t[k] as usize]))
            .collect()
    }

    fn triangle_total(&self) -> usize {
        self.array("nodes")
            .iter()
            .map(|n| self.triangles(n).len())
            .sum()
    }

    fn material(&self, primitive: &Value) -> &Value {
        &self.json["materials"][primitive["material"].as_u64().expect("a material") as usize]
    }
}

/// A scene point (mm, z up) where the file must put it (m, y up).
fn in_file(p: [f32; 3]) -> [f32; 3] {
    [p[0] * 0.001, p[2] * 0.001, -(p[1] * 0.001)]
}

/// A file point back in scene millimetres.
fn in_scene_mm(p: [f32; 3]) -> [f32; 3] {
    [p[0] / 0.001, -p[2] / 0.001, p[1] / 0.001]
}

fn scene_triangles(scene: &BoardScene3d, range: Range<u32>) -> Vec<Triangle> {
    scene.scene.indices[range.start as usize..range.end as usize]
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [0usize, 1, 2].map(|k| scene.scene.vertices[t[k] as usize].position))
        .collect()
}

/// A triangle's exact bits, turned so its least corner is first (the
/// winding kept).
fn canonical(t: Triangle) -> [[u32; 3]; 3] {
    let bits = t.map(|p| p.map(f32::to_bits));
    let first = (0..3usize).min_by_key(|&k| bits[k]).expect("three corners");
    [bits[first], bits[(first + 1) % 3], bits[(first + 2) % 3]]
}

/// The file's triangles are the scene's, as a multiset: matched exactly in
/// the file's frame, then each corner read back to within 1e-4 mm.
fn assert_same_triangles(file: &[Triangle], scene: &[Triangle], what: &str) {
    assert_eq!(file.len(), scene.len(), "{what}: triangle count");
    let mut expected: HashMap<[[u32; 3]; 3], Vec<Triangle>> = HashMap::new();
    for t in scene {
        expected
            .entry(canonical(t.map(in_file)))
            .or_default()
            .push(*t);
    }
    for t in file {
        let mm = expected
            .get_mut(&canonical(*t))
            .and_then(Vec::pop)
            .unwrap_or_else(|| panic!("{what}: {t:?} is not in the scene"));
        for (got, want) in t.iter().zip(&mm) {
            let got = in_scene_mm(*got);
            let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-4);
            assert!(near, "{what}: {got:?} {want:?}");
        }
    }
}

/// The test board with four copper layers, inner ones named in the stack.
fn four_layer_board() -> PcbBoard {
    let copper = |layer: &str| StackLayer {
        layer: layer.into(),
        ..StackLayer::new(StackLayerKind::Signal)
    };
    let core = || StackLayer {
        thickness_mm: 0.5,
        ..StackLayer::new(StackLayerKind::Dielectric)
    };
    let mask = || StackLayer::new(StackLayerKind::SolderMask);
    let mut board = board();
    board.stackup = Some(LayerStack {
        layers: vec![
            mask(),
            copper("TopCopper"),
            core(),
            copper("Inner1Copper"),
            core(),
            copper("Inner2Copper"),
            core(),
            copper("BottomCopper"),
            mask(),
        ],
        ..LayerStack::default()
    });
    board
}

#[test]
fn the_header_and_json_round_trip() {
    let scene = scene_of(&board());
    let (file, glb) = glb_with(&scene, &BTreeSet::new());
    assert_eq!(file.parts, 2);
    assert_eq!(glb.json["asset"]["version"], "2.0");
    assert_eq!(
        glb.json["buffers"][0]["byteLength"].as_u64(),
        Some(glb.bin.len() as u64)
    );
    for view in glb.array("bufferViews") {
        let start = view["byteOffset"].as_u64().expect("an offset") as usize;
        let len = view["byteLength"].as_u64().expect("a length") as usize;
        assert_eq!(start % 4, 0, "views start aligned");
        assert!(start + len <= glb.bin.len(), "{view} inside BIN");
    }
    for node in glb.array("nodes") {
        for primitive in glb.mesh_primitives(node) {
            let at = &primitive["attributes"]["POSITION"];
            let positions = glb.positions(at);
            assert_eq!(
                glb.accessor(at)["count"].as_u64(),
                Some(positions.len() as u64)
            );
            let indices = glb.indices(&primitive["indices"]);
            assert!(indices.iter().all(|&i| (i as usize) < positions.len()));
            for axis in [0usize, 1, 2] {
                let lo = positions
                    .iter()
                    .map(|p| p[axis])
                    .fold(f32::INFINITY, f32::min);
                let hi = positions
                    .iter()
                    .map(|p| p[axis])
                    .fold(f32::NEG_INFINITY, f32::max);
                let stored = |key: &str| glb.accessor(at)[key][axis].as_f64().map(|v| v as f32);
                assert_eq!(stored("min"), Some(lo), "min is the data's");
                assert_eq!(stored("max"), Some(hi), "max is the data's");
            }
        }
    }
}

#[test]
fn one_node_per_part_named_by_designator() {
    let mut board = board();
    board.footprints[0].reference = "R1".into();
    board.footprints[1].reference = "C1".into();
    board
        .footprints
        .push(footprint(U3, (20.0, 20.0), "TopCopper", 1.0));
    let glb = all_fitted(&scene_of(&board));
    let root = &glb.array("nodes")[glb.json["scenes"][0]["nodes"][0].as_u64().unwrap() as usize];
    let children: Vec<&str> = root["children"]
        .as_array()
        .expect("children")
        .iter()
        .map(|c| glb.named(c))
        .collect();
    assert_eq!(children, ["PCB", "R1", "C1", "Part 3"]);
    let mut footprints = BTreeSet::new();
    for (name, uuid) in [("R1", U1), ("C1", U2), ("Part 3", U3)] {
        let node = glb.node(name);
        assert_eq!(node["extras"]["footprint"], uuid.to_string().as_str());
        assert_eq!(node["extras"]["fitted"], true);
        assert!(node["mesh"].is_u64(), "{name} has a body");
        footprints.insert(node["extras"]["footprint"].as_str().unwrap().to_owned());
    }
    assert_eq!(
        footprints.len(),
        3,
        "every part node names its own footprint"
    );
}

#[test]
fn a_not_fitted_part_keeps_its_node_without_a_body() {
    let scene = scene_of(&board());
    let not_fitted = BTreeSet::from([U2]);
    let (file, glb) = glb_with(&scene, &not_fitted);
    assert_eq!(file.parts, 2, "the not-fitted part is still counted");
    let fitted = glb.node("Part 1");
    assert_eq!(fitted["extras"]["footprint"], U1.to_string().as_str());
    assert_eq!(fitted["extras"]["fitted"], true);
    assert!(fitted["mesh"].is_u64());
    let left_out = glb.node("Part 2");
    assert_eq!(left_out["extras"]["footprint"], U2.to_string().as_str());
    assert_eq!(left_out["extras"]["fitted"], false);
    assert!(left_out.get("mesh").is_none(), "no body");
    let body = scene.part(U2).expect("U2 has a part").indices.len() / 3;
    assert_eq!(glb.triangle_total(), scene.scene.triangle_count() - body);
}

#[test]
fn the_bounds_are_the_board_outline_in_metres() {
    let glb = all_fitted(&scene_of(&board()));
    let core = glb.node("PCB/Core");
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for primitive in glb.mesh_primitives(core) {
        let accessor = glb.accessor(&primitive["attributes"]["POSITION"]);
        for axis in [0usize, 1, 2] {
            lo[axis] = lo[axis].min(accessor["min"][axis].as_f64().unwrap());
            hi[axis] = hi[axis].max(accessor["max"][axis].as_f64().unwrap());
        }
    }
    let near =
        |got: [f64; 3], want: [f64; 3]| got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-6);
    assert!(near(lo, [0.0, 0.0, 0.0]), "{lo:?}");
    assert!(near(hi, [0.050, 0.0016, 0.030]), "{hi:?}");
}

#[test]
fn every_layer_is_its_own_primitive_and_material() {
    let scene = scene_of(&board());
    let glb = all_fitted(&scene);
    let mut materials = BTreeSet::new();
    for (name, _) in &scene.layer_ranges {
        let node_name = format!("PCB/{}", name.as_str());
        let primitives = glb.mesh_primitives(glb.node(&node_name));
        if name.as_str() != "Core" {
            assert!(primitives.len() <= 1, "{node_name}: one colour");
        }
        for primitive in primitives {
            let index = primitive["material"].as_u64().expect("a material");
            assert!(
                materials.insert(index),
                "{node_name}: a material of its own"
            );
            let material = glb.material(primitive);
            let alpha = material["pbrMetallicRoughness"]["baseColorFactor"][3]
                .as_f64()
                .unwrap();
            let blend = material["alphaMode"] == "BLEND";
            assert_eq!(blend, alpha < 1.0, "{node_name}");
            assert_eq!(material["doubleSided"], true);
        }
    }
    let mask = glb.mesh_primitives(glb.node("PCB/Top/Mask"));
    assert_eq!(mask.len(), 1, "the mask is drawn");
    assert_eq!(glb.material(&mask[0])["alphaMode"], "BLEND");
    assert_eq!(glb.material(&mask[0])["name"], "PCB/Top/Mask");
}

#[test]
fn every_layer_is_its_own_node() {
    // An inner row with its own name keeps it; one without takes its copper
    // order name (Inner2Copper is the third copper layer).
    let mut board = four_layer_board();
    let stack = board.stackup.as_mut().expect("the stack");
    let inner1 = (stack.layers.iter_mut())
        .find(|row| row.layer == "Inner1Copper")
        .expect("Inner1Copper");
    inner1.name = "GND".into();
    let scene = scene_of(&board);
    let glb = all_fitted(&scene);
    let pcb = glb.node("PCB");
    let layers: Vec<&str> = pcb["children"]
        .as_array()
        .expect("layer nodes")
        .iter()
        .map(|c| glb.named(c))
        .collect();
    let want: Vec<String> = scene
        .layer_ranges
        .iter()
        .map(|(name, _)| format!("PCB/{}", name.as_str()))
        .collect();
    assert_eq!(layers, want);
    for name in [
        "PCB/Core",
        "PCB/Inner/GND",
        "PCB/Inner/L3",
        "PCB/Top/Copper",
        "PCB/Top/Finish",
        "PCB/Top/Mask",
        "PCB/Top/MaskOverCopper",
        "PCB/Top/Silk",
        "PCB/Bottom/Copper",
        "PCB/Bottom/Finish",
        "PCB/Bottom/Mask",
        "PCB/Bottom/MaskOverCopper",
        "PCB/Bottom/Silk",
    ] {
        assert_eq!(
            layers.iter().filter(|n| **n == name).count(),
            1,
            "{name} once"
        );
    }
    assert_eq!(layers.len(), 13);
}

#[test]
fn triangle_count_matches_the_scene() {
    let scene = scene_of(&four_layer_board());
    let glb = all_fitted(&scene);
    assert_eq!(glb.triangle_total(), scene.scene.triangle_count());
}

#[test]
fn positions_per_layer_match_the_scene() {
    let scene = scene_of(&four_layer_board());
    let glb = all_fitted(&scene);
    for (name, range) in &scene.layer_ranges {
        let node = glb.node(&format!("PCB/{}", name.as_str()));
        let want = scene_triangles(&scene, range.clone());
        assert_same_triangles(&glb.triangles(node), &want, name.as_str());
    }
    for part in &scene.parts {
        let want = scene_triangles(&scene, part.indices.clone());
        assert_same_triangles(&glb.triangles(glb.node(&part.name)), &want, &part.name);
    }
}

/// Whether `t`, in the file's frame, covers the scene point `at` (mm) in
/// plan; a wall, on edge in plan, covers nothing.
fn covers_in_plan(t: Triangle, at: [f32; 2]) -> bool {
    let plan = t.map(|corner| {
        let mm = in_scene_mm(corner);
        [mm[0], mm[1]]
    });
    let turn =
        |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0]);
    let turns = [
        turn(plan[0], plan[1]),
        turn(plan[1], plan[2]),
        turn(plan[2], plan[0]),
    ];
    turns.iter().all(|&s| s > 0.0) || turns.iter().all(|&s| s < 0.0)
}

/// A non-plated mounting hole, from the board sketch or a footprint's pad,
/// is open in the file as in the scene: no triangle of any board layer
/// covers its centre, and the core holds its wall in the laminate's
/// material, not the plating's.
#[test]
fn a_non_plated_mounting_hole_is_open_in_the_file() {
    use signex_types::theme::srgb_to_linear;
    let centre = [HOLE_AT.0 as f32, -(HOLE_AT.1 as f32)];
    let radius = (HOLE_DRILL * 0.5) as f32;
    let laminate = colors().substrate.map(srgb_to_linear);
    for board in [sketch_mounting_hole(), npth_mounting_hole()] {
        let glb = all_fitted(&scene_of(&board));
        let layers = glb.node("PCB")["children"].as_array().expect("layers");
        for layer in layers {
            let name = glb.named(layer);
            let triangles = glb.triangles(glb.node(name));
            let covered = triangles.iter().any(|t| covers_in_plan(*t, centre));
            assert!(!covered, "{name} covers the hole");
        }
        let on_the_wall = |t: &Triangle| {
            let mm = t.map(in_scene_mm);
            let at_drill = mm
                .iter()
                .all(|p| ((p[0] - centre[0]).hypot(p[1] - centre[1]) - radius).abs() < 1e-3);
            at_drill && mm.iter().any(|p| (p[2] - mm[0][2]).abs() > 1e-3)
        };
        let mut walls = 0;
        for primitive in glb.mesh_primitives(glb.node("PCB/Core")) {
            let wall = glb.primitive_triangles(primitive);
            let wall = wall.iter().filter(|&t| on_the_wall(t)).count();
            if wall == 0 {
                continue;
            }
            walls += wall;
            let factor = &glb.material(primitive)["pbrMetallicRoughness"]["baseColorFactor"];
            for (k, want) in laminate[..3].iter().enumerate() {
                let got = factor[k].as_f64().expect("a channel") as f32;
                assert!((got - want).abs() < 1e-5, "the wall is laminate: {factor}");
            }
        }
        assert!(walls > 0, "the hole has its wall");
    }
}

/// A view colour as the 3D view holds it: sRGB channels and alpha.
fn srgb(red: f32, green: f32, blue: f32, alpha: f32) -> [f32; 4] {
    [red, green, blue, alpha]
}

#[test]
fn colours_are_written_linear() {
    let board = board();
    let scene = build_board_scene(&Board3dInput {
        board: &board,
        view: &PcbLayerView::default(),
        models: &HashMap::new(),
        colors: Board3dColors {
            substrate: srgb(0.63, 0.58, 0.40, 1.0),
            mask: srgb(0.05, 0.32, 0.16, 0.88),
            ..colors()
        },
        include_vias: true,
        edge_gaps: &pcb_geom::EdgeGaps::none(),
    });
    let glb = all_fitted(&scene);
    let factor = |primitive: &Value| -> Vec<f64> {
        glb.material(primitive)["pbrMetallicRoughness"]["baseColorFactor"]
            .as_array()
            .expect("a colour")
            .iter()
            .map(|c| c.as_f64().unwrap())
            .collect()
    };
    // The wanted linear channels and alpha, each within 1e-3.
    let near = |got: &[f64], red: f64, green: f64, blue: f64, alpha: f64| {
        got.iter()
            .zip([red, green, blue, alpha])
            .all(|(g, w)| (g - w).abs() < 1e-3)
    };
    let core: Vec<Vec<f64>> = glb
        .mesh_primitives(glb.node("PCB/Core"))
        .iter()
        .map(&factor)
        .collect();
    assert!(
        core.iter().any(|c| near(c, 0.3547, 0.2961, 0.1329, 1.0)),
        "{core:?}"
    );
    let mask = factor(&glb.mesh_primitives(glb.node("PCB/Top/Mask"))[0]);
    assert!((mask[0] - 0.0039).abs() < 1e-3, "{mask:?}");
    assert!((mask[3] - 0.88).abs() < 1e-6, "alpha stays: {mask:?}");
    assert!(
        !glb.json.to_string().contains("COLOR_0"),
        "no vertex colours"
    );
}
