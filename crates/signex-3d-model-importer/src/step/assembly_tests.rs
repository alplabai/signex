//! A STEP assembly places each part by its transform, once per use, in
//! each part's own length unit. Every file here is written by hand.

mod placements;

use super::assembly::{MAX_ASSEMBLY_DEPTH, MAX_ASSEMBLY_TRIANGLES, MAX_PART_COPIES};
use super::p21::{StepMeshResult, parse_to_meshes};
use super::units_tests::{BOX, BOX_FACES, INCH, MM, Unit, context, corners, faces, points, refs};

/// A frame: origin (mm), axis and x direction.
#[derive(Clone, Copy)]
struct Axis {
    origin: [f64; 3],
    z: [f64; 3],
    x: [f64; 3],
}

const Z: [f64; 3] = [0.0, 0.0, 1.0];
const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];

const fn at(origin: [f64; 3]) -> Axis {
    Axis { origin, z: Z, x: X }
}

/// At `origin`, turned 90 degrees about z (x along +y).
const fn turned(origin: [f64; 3]) -> Axis {
    Axis { origin, z: Z, x: Y }
}

/// The placement `#id` in a representation of `unit` (ids `id..id+3`).
fn axis(id: u32, a: Axis, unit: Unit) -> String {
    let [x, y, z] = a.origin.map(|v| v / unit.mm());
    let (p, d, r) = (id + 1, id + 2, id + 3);
    format!(
        "#{id} = AXIS2_PLACEMENT_3D('',#{p},#{d},#{r});\n\
         #{p} = CARTESIAN_POINT('',({x:?},{y:?},{z:?}));\n\
         #{d} = DIRECTION('',({:?},{:?},{:?}));\n#{r} = DIRECTION('',({:?},{:?},{:?}));\n",
        a.z[0], a.z[1], a.z[2], a.x[0], a.x[1], a.x[2]
    )
}

/// The 1 x 2 x 3 mm box as a part: its representation `#base+70` over
/// `ctx` (in `unit`) holds the solid and the placement `#base+80` at `a`.
fn box_part(base: u32, ctx: u32, unit: Unit, a: Axis) -> String {
    let (body, ids) = faces(base, &corners([0.0; 3], BOX), &BOX_FACES, unit);
    let (shell, solid, rep, place) = (base + 60, base + 61, base + 70, base + 80);
    format!(
        "{body}#{shell} = CLOSED_SHELL('',({}));\n#{solid} = MANIFOLD_SOLID_BREP('',#{shell});\n\
         #{rep} = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{solid},#{place}),#{ctx});\n{}",
        refs(&ids),
        axis(place, a, unit)
    )
}

/// An assembly representation `#rep` over `ctx` holding `places`.
fn assembly_rep(rep: u32, ctx: u32, places: &[u32]) -> String {
    format!(
        "#{rep} = SHAPE_REPRESENTATION('',({}),#{ctx});\n",
        refs(places)
    )
}

/// The product `#id` named `name` whose shape is `rep`; its product
/// definition is `#id+2`.
fn product(id: u32, name: &str, rep: u32) -> String {
    let (f, pd, pds, sdr) = (id + 1, id + 2, id + 3, id + 4);
    format!(
        "#{id} = PRODUCT('{name}','{name}','',(#9000));\n\
         #{f} = PRODUCT_DEFINITION_FORMATION('','',#{id});\n\
         #{pd} = PRODUCT_DEFINITION('design','',#{f},#9001);\n\
         #{pds} = PRODUCT_DEFINITION_SHAPE('','',#{pd});\n\
         #{sdr} = SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep});\n"
    )
}

/// How a placement's relationship lists its two representations.
#[derive(Clone, Copy, PartialEq)]
enum Order {
    /// The part's first, as the standard writes it.
    PartFirst,
    /// The assembly's first, items in the same order.
    AssemblyFirst,
    /// The assembly's first, but the part's item first, against the
    /// representations.
    AssemblyFirstItemsSwapped,
}

/// Places the part `child` (its placement `child_axis`) at the placement
/// `parent_axis` of the assembly `parent`: the transformation `#id`, the
/// complex relationship `#id+1` and, given the product definitions
/// `(assembly, part)`, the usage `#id+2` and its shape `#id+3`, `#id+4`.
fn placed(
    id: u32,
    (child, child_axis): (u32, u32),
    (parent, parent_axis): (u32, u32),
    order: Order,
    usage: Option<(u32, u32)>,
) -> String {
    let rel = id + 1;
    let (rep_1, rep_2, item_1, item_2) = match order {
        Order::PartFirst => (child, parent, child_axis, parent_axis),
        Order::AssemblyFirst => (parent, child, parent_axis, child_axis),
        Order::AssemblyFirstItemsSwapped => (parent, child, child_axis, parent_axis),
    };
    let mut src = format!(
        "#{id} = ITEM_DEFINED_TRANSFORMATION('','',#{item_1},#{item_2});\n\
         #{rel} = ( REPRESENTATION_RELATIONSHIP('','',#{rep_1},#{rep_2}) \
         REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{id}) \
         SHAPE_REPRESENTATION_RELATIONSHIP() );\n"
    );
    if let Some((assembly_pd, part_pd)) = usage {
        let (nauo, pds, cdsr) = (id + 2, id + 3, id + 4);
        src += &format!(
            "#{nauo} = NEXT_ASSEMBLY_USAGE_OCCURRENCE('u{id}','','',#{assembly_pd},#{part_pd},$);\n\
             #{pds} = PRODUCT_DEFINITION_SHAPE('','',#{nauo});\n\
             #{cdsr} = CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{rel},#{pds});\n"
        );
    }
    src
}

/// A file of `body` with an mm context `#1000` and the product contexts.
fn file(body: &str) -> String {
    format!(
        "DATA;\n{}#9000 = PRODUCT_CONTEXT('',#9002,'mechanical');\n\
         #9001 = PRODUCT_DEFINITION_CONTEXT('part definition',#9002,'design');\n\
         #9002 = APPLICATION_CONTEXT('');\n{body}ENDSEC;\n",
        context(1000, MM)
    )
}

/// The part box (`#100..`, rep `#170`, its placement `#180` at
/// `child`) placed by the root `#500` at `parent` (`#510`), relationship
/// listed in `order`.
fn one_part(child: Axis, parent: Axis, order: Order) -> String {
    one_part_with(child, parent, order, Some((602, 612)))
}

/// [`one_part`] with the assembly usage `usage`.
fn one_part_with(child: Axis, parent: Axis, order: Order, usage: Option<(u32, u32)>) -> String {
    let mut body = box_part(100, 1000, MM, child);
    body += &assembly_rep(500, 1000, &[510]);
    body += &axis(510, parent, MM);
    body += &product(600, "root", 500);
    body += &product(610, "part", 170);
    body += &placed(700, (170, 180), (500, 510), order, usage);
    file(&body)
}

fn read(src: &str) -> StepMeshResult {
    match parse_to_meshes(src) {
        Ok(result) => result,
        Err(e) => panic!("{e}"),
    }
}

/// `[min, max]` of the points that pass `keep`.
fn bounds_where(result: &StepMeshResult, keep: impl Fn(&[f64; 3]) -> bool) -> [[f64; 3]; 2] {
    let pts: Vec<[f64; 3]> = points(result).into_iter().filter(|p| keep(p)).collect();
    assert!(!pts.is_empty(), "no points");
    let min = [0, 1, 2].map(|d| pts.iter().map(|p| p[d]).fold(f64::MAX, f64::min));
    let max = [0, 1, 2].map(|d| pts.iter().map(|p| p[d]).fold(f64::MIN, f64::max));
    [min, max]
}

fn bounds(result: &StepMeshResult) -> [[f64; 3]; 2] {
    bounds_where(result, |_| true)
}

#[track_caller]
fn assert_bounds(got: [[f64; 3]; 2], want: [[f64; 3]; 2]) {
    for (g, w) in got.iter().flatten().zip(want.iter().flatten()) {
        assert!((g - w).abs() < 1e-4, "bounds {got:?}, want {want:?}");
    }
}

fn triangles(result: &StepMeshResult) -> usize {
    result.meshes.iter().map(|m| m.indices.len() / 3).sum()
}

fn warned(result: &StepMeshResult, text: &str) -> bool {
    result.unsupported_entities.iter().any(|w| w.contains(text))
}

/// The box (x 0..1, y 0..2, z 0..3) turned 90 degrees about z and moved
/// 10 mm along x: x 8..10, y 0..1.
#[test]
fn a_turned_part_is_turned() {
    let result = read(&one_part(
        at([0.0; 3]),
        turned([10.0, 0.0, 0.0]),
        Order::PartFirst,
    ));
    assert_bounds(bounds(&result), [[8.0, 0.0, 0.0], [10.0, 1.0, 3.0]]);
    assert_eq!(triangles(&result), 12);
}

#[test]
fn a_moved_part_is_moved() {
    let result = read(&one_part(
        at([0.0; 3]),
        at([5.0, 6.0, 7.0]),
        Order::PartFirst,
    ));
    assert_bounds(bounds(&result), [[5.0, 6.0, 7.0], [6.0, 8.0, 10.0]]);
}

/// The part's own placement is not identity: the box is first taken into
/// that frame (x 0..2, y 0..1 about (1,0,0)), then put at the assembly's.
#[test]
fn both_placements_count() {
    let result = read(&one_part(
        turned([1.0, 0.0, 0.0]),
        at([10.0, 0.0, 0.0]),
        Order::PartFirst,
    ));
    assert_bounds(bounds(&result), [[10.0, 0.0, 0.0], [12.0, 1.0, 3.0]]);
}

/// Two equal placements put the part where its file puts it.
#[test]
fn an_identity_transform_leaves_the_part_in_place() {
    let frame = Axis {
        origin: [3.0, 4.0, 5.0],
        z: [0.0, 0.6, 0.8],
        x: X,
    };
    let result = read(&one_part(frame, frame, Order::PartFirst));
    assert_bounds(bounds(&result), [[0.0; 3], BOX]);
}

/// The assembly's representation listed first, with the items in the
/// same order: the usage says which is the part's.
#[test]
fn a_relationship_listing_the_assembly_first_places_the_same() {
    let result = read(&one_part(
        turned([1.0, 0.0, 0.0]),
        at([10.0, 0.0, 0.0]),
        Order::AssemblyFirst,
    ));
    assert_bounds(bounds(&result), [[10.0, 0.0, 0.0], [12.0, 1.0, 3.0]]);
    let turned_part = read(&one_part(
        at([0.0; 3]),
        turned([10.0, 0.0, 0.0]),
        Order::AssemblyFirst,
    ));
    assert_bounds(bounds(&turned_part), [[8.0, 0.0, 0.0], [10.0, 1.0, 3.0]]);
}

/// A second shape representation of the part's solid that no relationship
/// ties to anything (a property shape) adds no copy where the file puts it.
#[test]
fn a_free_representation_of_a_placed_solid_adds_no_copy() {
    let src = one_part(at([0.0; 3]), at([5.0, 0.0, 0.0]), Order::PartFirst).replace(
        "ENDSEC;",
        "#900 = SHAPE_REPRESENTATION('',(#161),#1000);\n\
         #901 = PROPERTY_DEFINITION('','shape for solid data',#612);\n\
         #902 = SHAPE_DEFINITION_REPRESENTATION(#901,#900);\nENDSEC;",
    );
    let result = read(&src);
    assert_eq!(triangles(&result), 12);
    assert_bounds(bounds(&result), [[5.0, 0.0, 0.0], [6.0, 2.0, 3.0]]);
}

/// Two usages of one part, at x 0 and x 20: two boxes.
#[test]
fn a_part_used_twice_appears_twice() {
    let mut body = box_part(100, 1000, MM, at([0.0; 3]));
    body += &assembly_rep(500, 1000, &[510, 520]);
    body += &axis(510, at([0.0; 3]), MM);
    body += &axis(520, at([20.0, 0.0, 0.0]), MM);
    body += &product(600, "root", 500);
    body += &product(610, "part", 170);
    body += &placed(
        700,
        (170, 180),
        (500, 510),
        Order::PartFirst,
        Some((602, 612)),
    );
    body += &placed(
        710,
        (170, 180),
        (500, 520),
        Order::PartFirst,
        Some((602, 612)),
    );
    let result = read(&file(&body));
    assert_eq!(triangles(&result), 24);
    assert_bounds(bounds_where(&result, |p| p[0] < 10.0), [[0.0; 3], BOX]);
    assert_bounds(
        bounds_where(&result, |p| p[0] > 10.0),
        [[20.0, 0.0, 0.0], [21.0, 2.0, 3.0]],
    );
}

/// The root places a sub-assembly turned and moved (T1); the sub-assembly
/// places the part 5 mm along y (T2). The part is at T1(T2(p)): x 3..5.
fn nested_file() -> String {
    let mut body = box_part(100, 1000, MM, at([0.0; 3]));
    body += &assembly_rep(500, 1000, &[510]);
    body += &axis(510, turned([10.0, 0.0, 0.0]), MM);
    body += &assembly_rep(400, 1000, &[410, 420]);
    body += &axis(410, at([0.0; 3]), MM);
    body += &axis(420, at([0.0, 5.0, 0.0]), MM);
    body += &product(600, "root", 500);
    body += &product(610, "sub", 400);
    body += &product(620, "part", 170);
    body += &placed(
        700,
        (400, 410),
        (500, 510),
        Order::PartFirst,
        Some((602, 612)),
    );
    body += &placed(
        710,
        (170, 180),
        (400, 420),
        Order::PartFirst,
        Some((612, 622)),
    );
    file(&body)
}

#[test]
fn a_nested_assembly_composes_outer_after_inner() {
    let result = read(&nested_file());
    assert_bounds(bounds(&result), [[3.0, 0.0, 0.0], [5.0, 1.0, 3.0]]);
    assert_eq!(triangles(&result), 12);
}

/// An inch part placed 1 inch along x in its frame, by an mm assembly at
/// x 10, beside an mm part placed at x 50: each keeps its own unit.
#[test]
fn parts_in_two_units_keep_their_own_factor() {
    let mut body = context(2000, INCH);
    body += &box_part(100, 2000, INCH, at([25.4, 0.0, 0.0]));
    body += &box_part(200, 1000, MM, at([0.0; 3]));
    body += &assembly_rep(500, 1000, &[510, 520]);
    body += &axis(510, at([10.0, 0.0, 0.0]), MM);
    body += &axis(520, at([50.0, 0.0, 0.0]), MM);
    body += &product(600, "root", 500);
    body += &product(610, "inch part", 170);
    body += &product(620, "mm part", 270);
    body += &placed(
        700,
        (170, 180),
        (500, 510),
        Order::PartFirst,
        Some((602, 612)),
    );
    body += &placed(
        710,
        (270, 280),
        (500, 520),
        Order::PartFirst,
        Some((602, 622)),
    );
    let result = read(&file(&body));
    assert_bounds(
        bounds_where(&result, |p| p[0] < 0.0),
        [[-15.4, 0.0, 0.0], [-14.4, 2.0, 3.0]],
    );
    assert_bounds(
        bounds_where(&result, |p| p[0] > 0.0),
        [[50.0, 0.0, 0.0], [51.0, 2.0, 3.0]],
    );
}

/// The records of a complex relationship in another order, and a simple
/// relationship with transformation, place the part the same.
#[test]
fn a_relationship_is_read_in_any_record_order_and_as_a_simple_instance() {
    let standard = one_part(at([0.0; 3]), turned([10.0, 0.0, 0.0]), Order::PartFirst);
    let complex = "#701 = ( REPRESENTATION_RELATIONSHIP('','',#170,#500) \
                   REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#700) \
                   SHAPE_REPRESENTATION_RELATIONSHIP() );";
    assert!(standard.contains(complex));
    let reordered = standard.replace(
        complex,
        "#701 = (shape_representation_relationship() \
         representation_relationship_with_transformation(#700)\
         representation_relationship('a','b',#170,#500));",
    );
    let simple = standard.replace(
        complex,
        "#701 = REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION('','',#170,#500,#700);",
    );
    for src in [reordered, simple] {
        let result = read(&src);
        assert_bounds(bounds(&result), [[8.0, 0.0, 0.0], [10.0, 1.0, 3.0]]);
    }
}

/// A `MAPPED_ITEM` in the root places the mapped representation: its map
/// origin onto the item's target.
#[test]
fn a_mapped_item_places_its_representation() {
    let mut body = box_part(100, 1000, MM, turned([1.0, 0.0, 0.0]));
    body += &assembly_rep(500, 1000, &[530]);
    body += &axis(510, at([10.0, 0.0, 0.0]), MM);
    body += "#520 = REPRESENTATION_MAP(#180,#170);\n#530 = MAPPED_ITEM('',#520,#510);\n";
    let result = read(&file(&body));
    assert_bounds(bounds(&result), [[10.0, 0.0, 0.0], [12.0, 1.0, 3.0]]);
}

/// A transformation that names a placement not in the file is reported
/// with the part's name, and the part stays where its file puts it.
#[test]
fn a_missing_placement_is_reported_and_the_part_stays_unplaced() {
    let src = one_part(at([0.0; 3]), at([5.0, 0.0, 0.0]), Order::PartFirst).replace(
        "ITEM_DEFINED_TRANSFORMATION('','',#180,#510)",
        "ITEM_DEFINED_TRANSFORMATION('','',#180,#99999)",
    );
    let result = read(&src);
    // No placement read: drawn as a file without an assembly is.
    assert_eq!(triangles(&result), 12);
    assert_bounds(bounds(&result), [[0.0; 3], BOX]);
    assert!(
        warned(&result, "a placement of part 'part'") && warned(&result, "#99999"),
        "{:?}",
        result.unsupported_entities
    );
    assert!(warned(
        &result,
        "part 'part' is drawn where its own file puts it"
    ));
}

/// The part places the root that places it: reported, no hang, the part
/// drawn once where the root puts it; a pair placing only each other is
/// drawn where its file puts it.
#[test]
fn a_cycle_is_reported_not_followed() {
    let mut cyclic = one_part(at([0.0; 3]), at([5.0, 0.0, 0.0]), Order::PartFirst);
    let back = placed(800, (500, 510), (170, 180), Order::PartFirst, None);
    // A root above the cycle puts the root's frame at x 20.
    let sub = assembly_rep(300, 1000, &[310]) + &axis(310, at([20.0, 0.0, 0.0]), MM);
    let into_sub = placed(810, (500, 510), (300, 310), Order::PartFirst, None);
    cyclic = cyclic.replace("ENDSEC;", &format!("{back}{sub}{into_sub}ENDSEC;"));
    let result = read(&cyclic);
    assert!(
        warned(&result, "is placed inside itself"),
        "{:?}",
        result.unsupported_entities
    );
    assert_eq!(triangles(&result), 12);
    assert_bounds(bounds(&result), [[20.0, 0.0, 0.0], [21.0, 2.0, 3.0]]);

    let mut pair = box_part(100, 1000, MM, at([0.0; 3]));
    pair += &assembly_rep(500, 1000, &[510]);
    pair += &axis(510, at([5.0, 0.0, 0.0]), MM);
    pair += &placed(700, (170, 180), (500, 510), Order::PartFirst, None);
    pair += &placed(710, (500, 510), (170, 180), Order::PartFirst, None);
    let result = read(&file(&pair));
    assert!(
        warned(&result, "no assembly reaches it"),
        "{:?}",
        result.unsupported_entities
    );
    assert_bounds(bounds(&result), [[0.0; 3], BOX]);
}

/// `levels` assemblies, each placing the next `fan` times along z (copy
/// `k` of level `l` at `k * 2^l`, so no two copies coincide), the last
/// placing the part `#170`.
fn fanned(levels: u32, fan: u32, part: &str) -> String {
    let mut body = part.to_owned();
    for level in 0..levels {
        let (rep, id) = (10_000 + level * 100, 50_000 + level * 1_000);
        let places: Vec<u32> = (0..=fan).map(|k| rep + 10 + 10 * k).collect();
        body += &assembly_rep(rep, 1000, &places);
        // Its own placement first, then one per copy of the next level.
        body += &axis(places[0], at([0.0; 3]), MM);
        let (child, child_axis) = if level + 1 == levels {
            (170, 180)
        } else {
            (rep + 100, rep + 110)
        };
        for k in 1..=fan {
            let z = f64::from(k) * 2f64.powi(level as i32);
            body += &axis(places[k as usize], at([0.0, 0.0, z]), MM);
            let link = (child, child_axis);
            body += &placed(
                id + 10 * k,
                link,
                (rep, places[k as usize]),
                Order::PartFirst,
                None,
            );
        }
    }
    file(&body)
}

/// How many of the first `budget` nodes, in depth-first order, of a full
/// binary tree `depth` levels deep are its leaves.
fn leaves_among_first(budget: &mut usize, depth: u32) -> usize {
    if *budget == 0 {
        return 0;
    }
    *budget -= 1;
    if depth == 0 {
        return 1;
    }
    leaves_among_first(budget, depth - 1) + leaves_among_first(budget, depth - 1)
}

#[test]
fn the_copy_limit_is_reported_and_kept() {
    // 2^14 copies of the box under 2^14 - 1 assembly copies, over the limit:
    // the walk keeps the first copies it meets, assemblies counted too.
    let src = fanned(14, 2, &box_part(100, 1000, MM, at([0.0; 3])));
    let result = read(&src);
    let limit = format!("more than {MAX_PART_COPIES} part copies");
    assert!(warned(&result, &limit), "{:?}", result.unsupported_entities);
    let mut budget = MAX_PART_COPIES;
    let boxes = leaves_among_first(&mut budget, 14);
    assert!(boxes > 0 && boxes < 1 << 14);
    assert_eq!(triangles(&result), boxes * 12);
}

/// `levels` assemblies, each placing the next 1 mm up z, the last placing
/// the box `#170`; the root also places a second box `#270` at x 50.
fn chain(levels: u32) -> String {
    let mut body = box_part(100, 1000, MM, at([0.0; 3]));
    body += &box_part(200, 1000, MM, at([0.0; 3]));
    for level in 0..levels {
        let rep = 10_000 + level * 100;
        let (own, next, beside) = (rep + 10, rep + 20, rep + 30);
        let mut places = vec![own, next];
        if level == 0 {
            places.push(beside);
            body += &axis(beside, at([50.0, 0.0, 0.0]), MM);
            body += &placed(49_000, (270, 280), (rep, beside), Order::PartFirst, None);
        }
        body += &assembly_rep(rep, 1000, &places);
        body += &axis(own, at([0.0; 3]), MM);
        body += &axis(next, at([0.0, 0.0, 1.0]), MM);
        let child = if level + 1 == levels {
            (170, 180)
        } else {
            (rep + 100, rep + 110)
        };
        let id = 50_000 + level * 1_000;
        body += &placed(id, child, (rep, next), Order::PartFirst, None);
    }
    file(&body)
}

/// A part `MAX_ASSEMBLY_DEPTH` placements below the root is drawn, where
/// its assemblies put it; one more level and it is left out.
#[test]
fn the_depth_limit_is_reported() {
    let depth = MAX_ASSEMBLY_DEPTH as u32;
    let deepest = read(&chain(depth));
    assert!(
        !warned(&deepest, "ASSEMBLY"),
        "{:?}",
        deepest.unsupported_entities
    );
    assert_eq!(triangles(&deepest), 24);
    let z = f64::from(depth);
    assert_bounds(
        bounds_where(&deepest, |p| p[0] < 10.0),
        [[0.0, 0.0, z], [1.0, 2.0, z + 3.0]],
    );

    let too_deep = read(&chain(depth + 1));
    let limit = format!("deeper than {MAX_ASSEMBLY_DEPTH} levels");
    assert!(
        warned(&too_deep, &limit),
        "{:?}",
        too_deep.unsupported_entities
    );
    assert_eq!(triangles(&too_deep), 12);
    assert_bounds(bounds(&too_deep), [[50.0, 0.0, 0.0], [51.0, 2.0, 3.0]]);
}

/// A 1,000-sided face placed 2^11 times passes the triangle limit.
#[test]
fn the_triangle_limit_is_reported_and_kept() {
    let n = 1_000usize;
    let ring: Vec<[f64; 3]> = (0..n)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / n as f64;
            [a.cos(), a.sin(), 0.0]
        })
        .collect();
    let mut part = String::new();
    for (k, p) in ring.iter().enumerate() {
        part += &format!(
            "#{} = CARTESIAN_POINT('',({:?},{:?},0.));\n",
            200_000 + k,
            p[0],
            p[1]
        );
    }
    let loop_refs: Vec<u32> = (0..n as u32).map(|k| 200_000 + k).collect();
    part += &format!(
        "#101 = POLY_LOOP('',({}));\n#102 = FACE_OUTER_BOUND('',#101,.T.);\n\
         #103 = ADVANCED_FACE('',(#102),#999,.T.);\n#160 = OPEN_SHELL('',(#103));\n\
         #161 = SHELL_BASED_SURFACE_MODEL('',(#160));\n\
         #170 = MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',(#161,#180),#1000);\n{}",
        refs(&loop_refs),
        axis(180, at([0.0; 3]), MM)
    );
    let result = read(&fanned(11, 2, &part));
    // Each copy is n - 2 triangles; copies are added while they fit.
    let per_copy = n - 2;
    let kept = MAX_ASSEMBLY_TRIANGLES / per_copy;
    let limit = format!(
        "more than {MAX_ASSEMBLY_TRIANGLES} triangles; {} face copies left out",
        (1 << 11) - kept
    );
    assert!(warned(&result, &limit), "{:?}", result.unsupported_entities);
    assert_eq!(triangles(&result), kept * per_copy);
}

/// The same file reads to the same bytes every time.
#[test]
fn an_assembly_reads_the_same_every_time() {
    let src = nested_file();
    let first = read(&src);
    for _ in 0..4 {
        let again = read(&src);
        assert_eq!(first.meshes[0].positions, again.meshes[0].positions);
        assert_eq!(first.meshes[0].indices, again.meshes[0].indices);
        assert_eq!(first.unsupported_entities, again.unsupported_entities);
    }
}
