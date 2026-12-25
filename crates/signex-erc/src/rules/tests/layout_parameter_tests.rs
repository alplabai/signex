//! #4070: a part's shown parameter text is checked by the layout rules as
//! its value is: never against its own part, a finding over another part's
//! body or the title block, each text's finding tagged apart.

use signex_types::schematic::{Aabb, Point, SelectedKind};
use uuid::Uuid;

use crate::context::ErcContext;
use crate::layout_fixtures::{TITLE_BLOCK, framed, part};
use crate::{LayoutText, RuleKind, Violation, engine, sel};

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn found(ctx: &ErcContext, kind: RuleKind) -> Vec<Violation> {
    engine::run_all(ctx)
        .into_iter()
        .map(Violation::from)
        .filter(|v| v.rule == kind)
        .collect()
}

#[test]
fn a_parameter_text_on_its_own_body_is_not_an_overlap_but_on_another_part_it_is() {
    let mut ctx = framed();
    let u1 = part(
        &mut ctx,
        "U1",
        pt(50.0, 50.0),
        Aabb::new(45.0, 45.0, 55.0, 55.0),
    );
    part(
        &mut ctx,
        "U2",
        pt(70.0, 50.0),
        Aabb::new(65.0, 45.0, 75.0, 55.0),
    );
    let (own, over) = (Uuid::from_u128(0x4070_0001), Uuid::from_u128(0x4070_0002));
    let texts = &mut ctx.layout.text_boxes;
    texts.insert(
        (u1, LayoutText::Parameter(own)),
        Aabb::new(46.0, 46.0, 50.0, 48.0),
    );
    texts.insert(
        (u1, LayoutText::Parameter(over)),
        Aabb::new(66.0, 46.0, 70.0, 48.0),
    );

    let list = found(&ctx, RuleKind::TextOverlap);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(
        list[0].message,
        "Parameter text of 'U1' overlaps the body of 'U2'"
    );
    assert_eq!(list[0].primary, Some(sel(u1, SelectedKind::Symbol)));
    assert_eq!(
        list[0].tag.as_deref(),
        Some(&*format!("parameter:{over}:body"))
    );
}

#[test]
fn two_parameter_texts_of_one_part_on_the_title_block_are_two_findings() {
    let mut ctx = framed();
    let u1 = part(
        &mut ctx,
        "U1",
        pt(150.0, 150.0),
        Aabb::new(145.0, 145.0, 155.0, 155.0),
    );
    let (a, b) = (Uuid::from_u128(0x4070_0003), Uuid::from_u128(0x4070_0004));
    let inside = |dx: f64| {
        let (x, y) = (TITLE_BLOCK.min_x + 5.0 + dx, TITLE_BLOCK.min_y + 5.0);
        Aabb::new(x, y, x + 4.0, y + 2.0)
    };
    let texts = &mut ctx.layout.text_boxes;
    texts.insert((u1, LayoutText::Parameter(a)), inside(0.0));
    texts.insert((u1, LayoutText::Parameter(b)), inside(10.0));

    let list = found(&ctx, RuleKind::TitleBlockCollision);
    let tags: Vec<Option<String>> = list.iter().map(|v| v.tag.clone()).collect();
    assert_eq!(
        tags,
        vec![
            Some(format!("parameter:{a}")),
            Some(format!("parameter:{b}"))
        ],
        "{list:?}"
    );
    assert_eq!(
        list[0].message,
        "Parameter text of 'U1' overlaps the title block"
    );
}
