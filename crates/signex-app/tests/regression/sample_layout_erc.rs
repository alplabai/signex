//! #3665: the five layout rules over the bundled sample project, measured as
//! Run ERC measures it (`signex_output::erc_layout::sheet_layout`), on the
//! frame it draws (it names no template, so the standard one) and on every
//! built-in template. Its findings are pinned as they are: it has none. A
//! change that gives it one shows here, to be judged, not silenced.

use signex_erc::{ErcContext, RuleKind, Violation, engine};
use signex_output::template::{Template, all_builtin_ids, load_builtin};
use signex_types::format::SnxSchematic;

const SAMPLE: &str = include_str!("../../assets/sample-project/linear-regulator.snxsch");

const LAYOUT_RULES: [RuleKind; 5] = [
    RuleKind::PartOverlap,
    RuleKind::TextOverlap,
    RuleKind::ObjectOutsideBorder,
    RuleKind::TitleBlockCollision,
    RuleKind::UnnamedLabel,
];

/// The layout findings on the sample drawn on `template`, as
/// `rule id: message`.
fn layout_findings(template: &Template) -> Vec<String> {
    let sheet = SnxSchematic::parse(SAMPLE)
        .expect("the sample sheet opens")
        .sheet;
    let mut ctx = ErcContext::from_snapshot(&sheet);
    ctx.layout = signex_output::erc_layout::sheet_layout(&sheet, Some(template));
    assert!(ctx.layout.inner_border.is_some() && ctx.layout.title_block.is_some());
    engine::run_all(&ctx)
        .into_iter()
        .map(Violation::from)
        .filter(|v| LAYOUT_RULES.contains(&v.rule))
        .map(|v| format!("{}: {}", v.rule_id, v.message))
        .collect()
}

#[test]
fn the_sample_project_has_no_layout_finding_on_its_frame() {
    assert_eq!(layout_findings(&Template::standard()), Vec::<String>::new());
}

#[test]
fn the_sample_project_has_no_layout_finding_on_any_built_in_template() {
    for id in all_builtin_ids() {
        let template = load_builtin(&id).expect("a built-in loads");
        assert_eq!(layout_findings(&template), Vec::<String>::new(), "{}", id.0);
    }
}
