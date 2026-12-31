use signex_i18n::RenderTranslatable;

use super::{PlanRefusal, target_length};

/// #2182: the tune length operand refuses a comma with the reason.
#[test]
fn a_comma_length_is_refused_with_the_reason() {
    for typed in ["1,27", "1,000"] {
        let Err(PlanRefusal::Named(why)) = target_length(typed) else {
            panic!("`{typed}` was not refused by name");
        };
        assert_eq!(
            why.render_en_us(),
            format!("operand `value` got `{typed}`: Use '.' as the decimal separator.")
        );
    }
    assert_eq!(target_length("1.27").ok(), Some(1.27));
    assert_eq!(target_length("1.27mm").ok(), Some(1.27));
}
