//! Back Annotate's row wording (#3459, mockup rows 81 and 82): a rename and
//! a value change read old → new, as Update PCB's rows do.

use signex_engine::pcb::eco::BackChange;
use signex_i18n::I18n;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::change_text;

fn plain(i18n: &I18n, change: &BackChange) -> String {
    change_text(i18n, change)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn a_rename_and_a_value_change_read_old_arrow_new() {
    let en = I18n::en_us_ref();
    let rename = BackChange::Designator {
        footprint: Uuid::nil(),
        sheet: InstancePath::default(),
        units: Vec::new(),
        from: "J1".into(),
        to: "J19".into(),
    };
    assert_eq!(plain(en, &rename), "Rename J1 → J19");
    let value = BackChange::Value {
        footprint: Uuid::nil(),
        sheet: InstancePath::default(),
        units: Vec::new(),
        reference: "C1".into(),
        from: "10uF".into(),
        to: "22k".into(),
    };
    assert_eq!(plain(en, &value), "C1: value 10uF → 22k");
}
