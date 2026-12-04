//! Text placement in every register input (`testdata/reg/`): every text
//! lies inside the drawing, legend items do not overlap, and attribute
//! rows stay inside their field. Text boxes are measured with the theme's
//! monospace advance (1233/2048 em), as the renderer measures them.

mod common;

use roxmltree::{Document, Node};
use signex_wavedrom::render;

const ADVANCE_EM: f64 = 1233.0 / 2048.0;
/// Rounding slack: the renderer rounds text positions to whole units.
const SLACK: f64 = 0.5;

#[derive(Debug, Clone, Copy)]
struct Box2 {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Box2 {
    fn overlaps(self, other: Box2) -> bool {
        self.left < other.right - SLACK
            && other.left < self.right - SLACK
            && self.top < other.bottom - SLACK
            && other.top < self.bottom - SLACK
    }
}

/// The numbers of `name(…)` in a `transform` value.
fn function_args(transform: &str, name: &str) -> Option<Vec<f64>> {
    let start = transform.find(&format!("{name}("))? + name.len() + 1;
    let rest = transform.get(start..)?;
    let end = rest.find(')')?;
    rest.get(..end)?
        .split(',')
        .map(|value| value.trim().parse().ok())
        .collect()
}

/// The translation of `node` itself.
fn offset(node: Node<'_, '_>) -> (f64, f64) {
    let args = node
        .attribute("transform")
        .and_then(|transform| function_args(transform, "translate"))
        .unwrap_or_default();
    (
        args.first().copied().unwrap_or(0.0),
        args.get(1).copied().unwrap_or(0.0),
    )
}

/// The nearest value of `attribute` on `node` or an ancestor.
fn inherited<'a>(node: Node<'a, '_>, attribute: &str) -> Option<&'a str> {
    node.ancestors().find_map(|n| n.attribute(attribute))
}

/// The box of a `<text>` in the coordinates of `frame` (an ancestor), or
/// of the whole drawing when `frame` is `None`.
fn text_box(text: Node<'_, '_>, frame: Option<Node<'_, '_>>) -> Box2 {
    let (mut x, mut y) = (0.0, 0.0);
    for ancestor in text.ancestors().skip(1) {
        if Some(ancestor) == frame {
            break;
        }
        let (dx, dy) = offset(ancestor);
        x += dx;
        y += dy;
    }
    let size: f64 = inherited(text, "font-size")
        .and_then(|size| size.parse().ok())
        .expect("a font size");
    let chars = text.text().unwrap_or("").chars().count() as f64;
    let width = chars * ADVANCE_EM * size;
    let rotate = text
        .attribute("transform")
        .and_then(|transform| function_args(transform, "rotate"))
        .and_then(|args| args.first().copied());
    let (left, right) = match (inherited(text, "text-anchor"), rotate) {
        (Some("start"), _) => (x, x + width),
        (Some("end"), _) => (x - width, x),
        (_, angle) => {
            let radians = angle.unwrap_or(0.0).to_radians();
            let half = (radians.cos().abs() * width + radians.sin().abs() * size) / 2.0;
            (x - half, x + half)
        }
    };
    let baseline = y + number(text, "y");
    Box2 {
        left,
        right,
        top: baseline - 0.8 * size,
        bottom: baseline + 0.2 * size,
    }
}

fn elements<'a, 'input>(node: Node<'a, 'input>) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children().filter(Node::is_element)
}

fn number(node: Node<'_, '_>, attribute: &str) -> f64 {
    node.attribute(attribute)
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0)
}

/// The x of every full-height border in a lane's cage: the field borders.
fn borders(cage: Node<'_, '_>) -> Vec<f64> {
    let verticals: Vec<(f64, f64)> = elements(cage)
        .filter(|line| number(*line, "x1") == number(*line, "x2"))
        .map(|line| {
            let length = (number(line, "y2") - number(line, "y1")).abs();
            (number(line, "x1"), length)
        })
        .collect();
    let height = verticals.iter().map(|(_, h)| *h).fold(0.0, f64::max);
    let mut xs: Vec<f64> = verticals
        .into_iter()
        .filter(|(_, h)| *h == height)
        .map(|(x, _)| x)
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    xs
}

fn check(name: &str, svg: &str, width: f64) {
    let document = Document::parse(svg).unwrap_or_else(|e| panic!("{name}: {e}"));
    for text in document.descendants().filter(|n| n.has_tag_name("text")) {
        let found = text_box(text, None);
        assert!(
            found.left >= -SLACK && found.right <= width + SLACK,
            "{name}: {:?} {found:?} passes the drawing width {width}",
            text.text()
        );
    }
    let body = elements(document.root_element()).last().expect("the body");
    for group in elements(body) {
        if elements(group).any(|n| n.has_tag_name("rect")) {
            check_legend(name, group);
        } else if elements(group)
            .next()
            .is_some_and(|cage| cage.attribute("stroke-linecap").is_some())
        {
            check_attributes(name, group);
            check_binary_rows(name, group);
        }
    }
}

fn check_legend(name: &str, legend: Node<'_, '_>) {
    let mut boxes = Vec::new();
    for item in elements(legend) {
        if item.has_tag_name("rect") {
            let (x, y) = (number(item, "x"), number(item, "y"));
            let (w, h) = (number(item, "width"), number(item, "height"));
            boxes.push(Box2 {
                left: x,
                right: x + w,
                top: y,
                bottom: y + h,
            });
        }
        for text in item.descendants().filter(|n| n.has_tag_name("text")) {
            boxes.push(text_box(text, Some(legend)));
        }
    }
    for (i, a) in boxes.iter().enumerate() {
        for b in boxes.iter().skip(i + 1) {
            let clear = !a.overlaps(*b);
            assert!(clear, "{name}: legend items {a:?} and {b:?} overlap");
        }
    }
}

fn check_attributes(name: &str, lane: Node<'_, '_>) {
    let mut parts = elements(lane);
    let cage = parts.next().expect("the cage");
    let labels = parts.next().expect("the labels");
    let Some(attrs) = elements(labels).nth(3) else {
        return;
    };
    let edges = borders(cage);
    for text in attrs.descendants().filter(|n| n.has_tag_name("text")) {
        let found = text_box(text, Some(lane));
        let centre = (found.left + found.right) / 2.0;
        let field = edges
            .windows(2)
            .find(|pair| pair[0] <= centre && centre <= pair[1]);
        assert!(
            field.is_some_and(|pair| found.left >= pair[0] - SLACK && found.right <= pair[1] + SLACK),
            "{name}: attribute {:?} {found:?} passes its field {field:?}",
            text.text()
        );
    }
}

/// The x of every vertical cage line, ticks included: the bit cell borders.
fn cell_edges(cage: Node<'_, '_>) -> Vec<f64> {
    let mut xs: Vec<f64> = elements(cage)
        .filter(|line| number(*line, "x1") == number(*line, "x2"))
        .map(|line| number(line, "x1"))
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    xs
}

/// A number drawn in binary: an untranslated group of `0`/`1` texts.
fn is_binary_row(group: Node<'_, '_>) -> bool {
    group.has_tag_name("g")
        && group.attribute("transform").is_none()
        && elements(group).next().is_some()
        && elements(group).all(|digit| {
            let text = digit.descendants().find(|n| n.has_tag_name("text"));
            text.and_then(|text| text.text())
                .is_some_and(|body| body == "0" || body == "1")
        })
}

/// The binary rows of a lane: names are children of the names group,
/// attribute rows children of each field's group under the attrs group.
fn binary_rows<'a, 'input>(lane: Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
    let mut rows = Vec::new();
    let Some(labels) = elements(lane).nth(1) else {
        return rows;
    };
    let mut groups = elements(labels).skip(2);
    if let Some(names) = groups.next() {
        rows.extend(elements(names));
    }
    if let Some(attrs) = groups.next() {
        for field in elements(attrs) {
            rows.extend(elements(field));
        }
    }
    rows.retain(|row| is_binary_row(*row));
    rows
}

fn centre_of(text: Node<'_, '_>, lane: Node<'_, '_>) -> (Box2, f64) {
    let found = text_box(text, Some(lane));
    (found, (found.left + found.right) / 2.0)
}

/// Each binary digit sits inside one bit cell, no two in the same cell,
/// and a row has one digit per bit of its field in the lane.
fn check_binary_rows(name: &str, lane: Node<'_, '_>) {
    let cage = elements(lane).next().expect("the cage");
    let cells = cell_edges(cage);
    let fields = borders(cage);
    for row in binary_rows(lane) {
        let texts: Vec<Node<'_, '_>> = row
            .descendants()
            .filter(|n| n.has_tag_name("text"))
            .collect();
        let mut used = Vec::new();
        for text in &texts {
            let (found, centre) = centre_of(*text, lane);
            let cell = cells
                .windows(2)
                .position(|pair| pair[0] <= centre && centre <= pair[1]);
            let bounds = cell.and_then(|i| cells.get(i..i + 2));
            let inside = bounds.is_some_and(|pair| {
                found.left >= pair[0] - SLACK && found.right <= pair[1] + SLACK
            });
            assert!(inside, "{name}: digit {found:?} is not inside one bit cell");
            assert!(!used.contains(&cell), "{name}: two digits share a cell");
            used.push(cell);
        }
        let centre = texts.first().map_or(0.0, |text| centre_of(*text, lane).1);
        let field = fields
            .windows(2)
            .find(|pair| pair[0] <= centre && centre <= pair[1]);
        let field_cells = field.map_or(0, |pair| {
            let (left, right) = (pair[0] + SLACK, pair[1] - SLACK);
            cells.iter().filter(|x| **x > left && **x < right).count() + 1
        });
        assert_eq!(
            texts.len(),
            field_cells,
            "{name}: a binary row's digits and its field's bits in the lane differ"
        );
    }
}

#[test]
fn rv32i_binary_rows_have_one_digit_per_bit_cell() {
    let source = common::read_input("reg", "upstream_rv32i_alu");
    let (theme, options) = common::style_for("upstream_rv32i_alu");
    let rendered = render(&source, &theme, &options).expect("rv32i renders");
    let document = Document::parse(&rendered.svg).expect("well-formed SVG");
    let body = elements(document.root_element()).last().expect("the body");
    let lane = elements(body).next().expect("the lane");
    let rows = binary_rows(lane);
    let digits = |row: &Node<'_, '_>| -> String {
        row.descendants()
            .filter(|n| n.has_tag_name("text"))
            .filter_map(|n| n.text())
            .collect()
    };
    let drawn: Vec<String> = rows.iter().map(digits).collect();
    // The opcode name 51, then funct7's ten rows; each 7 bits, bit 0
    // written first: 51 = 0110011, 32 = 0100000.
    let mut expected = vec!["1100110"];
    expected.extend(["0000000"; 8]);
    expected.extend(["0000010"; 2]);
    assert_eq!(drawn, expected);
    check_binary_rows("upstream_rv32i_alu", lane);
}

#[test]
fn every_register_keeps_its_text_in_place() {
    let inputs = common::inputs("reg");
    assert!(!inputs.is_empty());
    for (name, _) in inputs {
        let source = common::read_input("reg", &name);
        let (theme, options) = common::style_for(&name);
        let rendered = render(&source, &theme, &options).unwrap_or_else(|e| panic!("{name}: {e}"));
        check(&name, &rendered.svg, rendered.width);
    }
}
