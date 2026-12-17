//! Seeded failures for the layout policy rules (#3666), which the bare
//! engine run of `fixtures::violations_for` cannot reach: the sheet rules
//! need the sheet's rule in the config, the net policies a project.

use signex_types::project::{Keepout, SheetRule, SheetRuleScope};
use signex_types::schematic::{Aabb, Point};

use crate::layout_fixtures::{framed, part};
use crate::{ErcConfig, RuleKind, Violation, engine};

/// Every violation of `kind` its seeded fixture produces.
pub(crate) fn violations_for(kind: RuleKind) -> Vec<Violation> {
    match kind {
        RuleKind::SheetMinSpacing | RuleKind::SheetKeepout => {
            let mut c = framed();
            let at = Point::new(25.0, 20.0);
            part(&mut c, "U1", at, Aabb::new(20.0, 15.0, 30.0, 25.0));
            part(&mut c, "U2", at, Aabb::new(32.0, 15.0, 42.0, 25.0));
            let rule = SheetRule {
                applies: SheetRuleScope::Other,
                min_spacing_mm: Some(5.08),
                keepouts: vec![Keepout {
                    name: "Legend".into(),
                    x: 0.0,
                    y: 0.0,
                    w: 15.0,
                    h: 20.0,
                    unknown: Default::default(),
                }],
                unknown: Default::default(),
            };
            let config = ErcConfig::default().with_sheet_rule(Some(rule));
            engine::run_all_with_config(&c, &config)
                .into_iter()
                .map(Violation::from)
                .filter(|v| v.rule == kind)
                .collect()
        }
        _ => {
            let (sheets, policies) = crate::net_policy::fixtures::seeded(kind);
            crate::net_policy::fixtures::run(sheets, &policies, &[])
                .into_iter()
                .map(|(_, v)| v)
                .filter(|v| v.rule == kind)
                .collect()
        }
    }
}
