//! The board GLB file at its edges: an empty board, no outline, an index
//! type past 16 bits, a turned part, a bottom part, a library 3D Body, and
//! numbers the file cannot hold.

use super::*;

/// The x, y and z extent (max minus min) of `points`.
fn spans(points: &[[f32; 3]]) -> [f32; 3] {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in points {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(p[axis]);
            hi[axis] = hi[axis].max(p[axis]);
        }
    }
    [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
}

/// Every corner of `node`'s triangles, in the file's frame.
fn corners(glb: &Glb, node: &Value) -> Vec<[f32; 3]> {
    glb.triangles(node).into_iter().flatten().collect()
}

/// A part's triangles sit in board coordinates: its node carries no
/// transform of its own.
fn assert_no_transform(node: &Value) {
    for key in ["matrix", "translation", "rotation", "scale"] {
        assert!(node.get(key).is_none(), "{key} on {node}");
    }
}

/// The names of the root node's children.
fn root_children(glb: &Glb) -> Vec<String> {
    let root = glb.json["scenes"][0]["nodes"][0].clone();
    let root = &glb.json["nodes"][root.as_u64().expect("a root") as usize];
    root["children"]
        .as_array()
        .map(|children| children.iter().map(|c| glb.named(c).to_owned()).collect())
        .unwrap_or_default()
}

#[test]
fn an_empty_board_writes_its_nodes_and_no_buffer() {
    let mut board = board();
    board.outline.clear();
    board.footprints.clear();
    board.vias.clear();
    board.segments.clear();
    let scene = scene_of(&board);
    assert!(!scene.outline_from_copper, "nothing to frame");
    let (file, glb) = glb_with(&scene, &BTreeSet::new());
    assert_eq!(file.parts, 0);
    assert_eq!(root_children(&glb), ["PCB"]);
    let layers = glb.node("PCB")["children"].as_array().cloned();
    let layers = layers.unwrap_or_default();
    assert_eq!(layers.len(), scene.layer_ranges.len(), "a node per layer");
    for layer in &layers {
        let node = glb.node(glb.named(layer));
        assert!(node.get("mesh").is_none(), "{node}: nothing to draw");
    }
    for key in ["meshes", "accessors", "bufferViews", "buffers"] {
        assert!(glb.json.get(key).is_none(), "no empty `{key}`");
    }
    assert!(glb.bin.is_empty(), "no BIN chunk");
}

/// With no outline the slab goes round the copper, as in the 3D view, and
/// the file's core is that slab.
#[test]
fn a_board_without_an_outline_writes_the_slab_round_its_copper() {
    let mut board = board();
    board.outline.clear();
    let scene = scene_of(&board);
    assert!(scene.outline_from_copper, "the scene says so");
    let glb = all_fitted(&scene);
    let (name, range) = scene.layer_ranges.first().expect("the core");
    assert_eq!(name.as_str(), "Core");
    let core = glb.node("PCB/Core");
    let want = scene_triangles(&scene, range.clone());
    assert!(!want.is_empty(), "a slab");
    assert_same_triangles(&glb.triangles(core), &want, "PCB/Core");
}

/// `count` vertices (a multiple of 3) in one colour, each its own corner.
fn strip(count: u32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let positions = (0..count)
        .map(|i| [i as f32 * 0.001, (i % 3) as f32, 0.0])
        .collect();
    let triangles = (0..count / 3)
        .map(|t| [3 * t, 3 * t + 1, 3 * t + 2])
        .collect();
    (positions, triangles)
}

/// A scene of parts alone, one per vertex count, named by it.
fn parts_scene(counts: &[u32]) -> BoardScene3d {
    let mut scene = BoardScene3d::default();
    for (n, &count) in counts.iter().enumerate() {
        let (positions, triangles) = strip(count);
        let indices = scene.scene.append(&positions, &triangles, grey(0.5));
        scene.parts.push(Part3d {
            footprint: Uuid::from_u128(100 + n as u128),
            name: count.to_string(),
            indices,
            face: Face::Top,
            shape: PartShape::Placeholder,
        });
    }
    scene
}

/// Up to 65535 vertices a primitive's indices are 16-bit (65535 itself is
/// never an index); above, 32-bit, every index still in range.
#[test]
fn the_index_type_widens_past_65535_vertices() {
    let scene = parts_scene(&[65_535, 65_538]);
    let glb = all_fitted(&scene);
    for (name, count, want) in [
        ("65535", 65_535_u32, UNSIGNED_SHORT),
        ("65538", 65_538, UNSIGNED_INT),
    ] {
        let primitives = glb.mesh_primitives(glb.node(name));
        assert_eq!(primitives.len(), 1, "{name}: one colour");
        let indices = &primitives[0]["indices"];
        assert_eq!(glb.accessor(indices)["componentType"].as_u64(), Some(want));
        let read = glb.indices(indices);
        assert_eq!(read.len() as u32, count, "{name}: every corner");
        assert_eq!(read.iter().max().copied(), Some(count - 1), "{name}");
        let at = &primitives[0]["attributes"]["POSITION"];
        assert_eq!(glb.accessor(at)["count"].as_u64(), Some(u64::from(count)));
    }
    let part = &scene.parts[1];
    let want = scene_triangles(&scene, part.indices.clone());
    assert_same_triangles(&glb.triangles(glb.node("65538")), &want, "65538");
}

/// A part turned 90 degrees is turned in the file: its body is baked in
/// board coordinates, so the part's x and depth spans swap and its node
/// has no transform.
#[test]
fn a_turned_part_is_turned_in_the_file() {
    let mut board = board();
    board.footprints[0].reference = "R1".into();
    let mut turned = footprint(U3, (20.0, 20.0), "TopCopper", 2.0);
    turned.reference = "R2".into();
    turned.rotation = 90.0;
    board.footprints.push(turned);
    let scene = scene_of(&board);
    let glb = all_fitted(&scene);
    let plain = glb.node("R1");
    let turned = glb.node("R2");
    assert_no_transform(plain);
    assert_no_transform(turned);
    let [px, _, pz] = spans(&corners(&glb, plain));
    let [tx, _, tz] = spans(&corners(&glb, turned));
    assert!(px > pz, "the plain body is longer along x: {px} {pz}");
    assert!((tx - pz).abs() < 1e-6 && (tz - px).abs() < 1e-6, "swapped");
    let part = scene.part(U3).expect("R2 has a part");
    let want = scene_triangles(&scene, part.indices.clone());
    assert_same_triangles(&glb.triangles(turned), &want, "R2");
}

/// The bottom part hangs below the board (file y under 0, 1 mm tall); the
/// top part stands on the top face.
#[test]
fn a_bottom_part_hangs_below_the_board_in_the_file() {
    let scene = scene_of(&board());
    let glb = all_fitted(&scene);
    let bottom = glb.node("Part 2");
    assert_no_transform(bottom);
    let low = corners(&glb, bottom);
    let top = (low.iter().map(|p| p[1])).fold(f32::NEG_INFINITY, f32::max);
    let floor = (low.iter().map(|p| p[1])).fold(f32::INFINITY, f32::min);
    assert!(top.abs() < 1e-6, "it starts at the bottom face: {top}");
    assert!((floor + 0.001).abs() < 1e-6, "1 mm below it: {floor}");
    let high = corners(&glb, glb.node("Part 1"));
    let lowest = (high.iter().map(|p| p[1])).fold(f32::INFINITY, f32::min);
    assert!((lowest - 0.0016).abs() < 1e-6, "on the top face: {lowest}");
}

/// A library 3D Body is written as its own outline and height, not as the
/// plain body box.
#[test]
fn a_library_3d_body_is_written_as_its_outline() {
    let mut board = board();
    let mut part = footprint(U3, (20.0, 20.0), "TopCopper", 0.0);
    part.library_ref = Some(source());
    board.footprints.push(part);
    let models = HashMap::from([(
        source(),
        ComponentModel::Body(BodyExtrusion {
            outline: Some(vec![[-3.0, -1.0], [3.0, -1.0], [3.0, 1.0], [-3.0, 1.0]]),
            height_mm: 4.0,
            offset_z_mm: 0.5,
            colors: None,
        }),
    )]);
    let scene = build(&board, &PcbLayerView::default(), &models);
    let glb = all_fitted(&scene);
    let body = glb.node("Part 3");
    let [x, y, z] = spans(&corners(&glb, body));
    assert!((x - 0.006).abs() < 1e-6, "6 mm wide: {x}");
    assert!((y - 0.004).abs() < 1e-6, "4 mm tall: {y}");
    assert!((z - 0.002).abs() < 1e-6, "2 mm deep: {z}");
    assert_eq!(body["extras"]["shape"], "body", "{body}");
    assert_eq!(glb.node("Part 1")["extras"]["shape"], "placeholder");
}

/// `asset.extras` records the variant, whether the via drills are cut and
/// the warnings, a quote, a backslash, a line break and a non-ASCII letter
/// read back as written; each part node records whether it is a
/// placeholder.
#[test]
fn the_file_records_its_limits() {
    let scene = scene_of(&board());
    let escaped = "a \"quoted\" name, a back\\slash,\na second line, Größe";
    let warnings = vec!["one".to_owned(), "two".to_owned(), escaped.to_owned()];
    let not_fitted = BTreeSet::new();
    let file = board_glb(&BoardGlbInput {
        scene: &scene,
        name: "board",
        not_fitted: &not_fitted,
        limits: GlbLimits {
            variant: Some("Lite"),
            vias: true,
            warnings: &warnings,
        },
    })
    .expect("the file is written");
    let glb = parse(&file.bytes);
    let extras = &glb.json["asset"]["extras"];
    assert_eq!(extras["variant"], "Lite", "{extras}");
    assert_eq!(extras["vias"], true, "{extras}");
    assert_eq!(
        extras["warnings"],
        serde_json::json!(["one", "two", escaped])
    );
    assert_eq!(extras["warnings"][2].as_str(), Some(escaped), "{extras}");
    for name in ["Part 1", "Part 2"] {
        assert_eq!(glb.node(name)["extras"]["shape"], "placeholder", "{name}");
    }
    let plain = all_fitted(&scene);
    let extras = &plain.json["asset"]["extras"];
    assert!(extras["variant"].is_null(), "no project: {extras}");
    assert_eq!(extras["vias"], false, "{extras}");
    assert_eq!(extras["warnings"], serde_json::json!([]), "{extras}");
}

/// The error `scene` is refused with.
fn refusal(scene: &BoardScene3d) -> BoardGlbError {
    let not_fitted = BTreeSet::new();
    let made = board_glb(&BoardGlbInput {
        scene,
        name: "board",
        not_fitted: &not_fitted,
        limits: GlbLimits::default(),
    });
    match made {
        Ok(_) => panic!("a file was written"),
        Err(e) => e,
    }
}

fn refused_node(e: &BoardGlbError) -> &str {
    match e {
        BoardGlbError::NonFinite { node } => node,
        other => panic!("{other}"),
    }
}

/// A coordinate too large for single precision, a NaN and a NaN colour
/// refuse the file with the node they are on; a part left unfitted is not
/// written, so its numbers are not read.
#[test]
fn numbers_the_file_cannot_hold_refuse_it() {
    let mut scene = parts_scene(&[3]);
    let big = 1.0e39_f64;
    scene.scene.vertices[0].position[0] = big as f32;
    assert_eq!(refused_node(&refusal(&scene)), "3", "past f32::MAX");
    scene.scene.vertices[0].position[0] = f32::NAN;
    let e = refusal(&scene);
    assert_eq!(refused_node(&e), "3");
    assert!(e.to_string().contains("not a finite number"), "{e}");
    let not_fitted = BTreeSet::from([scene.parts[0].footprint]);
    let (file, _) = glb_with(&scene, &not_fitted);
    assert_eq!(file.parts, 1, "an unfitted part's numbers are not written");

    let mut layered = scene_of(&board());
    let core = layered.layer_ranges[0].1.clone();
    let at = layered.scene.indices[core.start as usize] as usize;
    layered.scene.vertices[at].color[0] = f32::NAN;
    assert_eq!(refused_node(&refusal(&layered)), "PCB/Core");
}

/// A body height that is finite on the board but past single precision
/// reaches the scene as infinity; the file refuses it, naming the part.
#[test]
fn a_body_too_tall_for_the_file_refuses_it() {
    let mut board = board();
    board.footprints[0].component.height_mm = 1.0e300;
    let scene = scene_of(&board);
    assert_eq!(refused_node(&refusal(&scene)), "Part 1");
}
