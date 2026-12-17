//! #3715: an `mpn:` entry left without a line is reported as a stranded
//! approved list only when it holds a list; one that holds only a line's
//! overage is no list and is not reported as one.

use signex_types::project::{BomLineAlternates, BomPickRule};

use super::stranded::stranded_keys;
use crate::app::bom_tab::tests_data::built;

const ALT: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae/019df45d-af5e-7a00-8c3b-00000000000a";

#[test]
fn an_entry_holding_only_an_overage_is_no_stranded_list() {
    let model = built().model;
    let with_overage = |mut entry: BomLineAlternates| {
        entry.set_overage(Some(500));
        entry
    };
    let entries = vec![
        with_overage(BomLineAlternates {
            line: "mpn:GONE-1".into(),
            ..Default::default()
        }),
        with_overage(BomLineAlternates {
            line: "mpn:GONE-2".into(),
            rows: vec![ALT.into()],
            ..Default::default()
        }),
        BomLineAlternates {
            line: "mpn:GONE-3".into(),
            pick: BomPickRule::CheapestInStock,
            ..Default::default()
        },
    ];
    assert_eq!(
        stranded_keys(&entries, &model),
        vec!["mpn:GONE-2".to_string(), "mpn:GONE-3".to_string()]
    );
}
