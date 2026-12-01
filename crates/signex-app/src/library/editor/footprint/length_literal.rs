//! Reading a length expression that needs no parameter as a number: the
//! one reader the Properties sub-forms, the cutout Depth field and the
//! pad-to-sketch seeding share. It lives in the UI-free
//! `crate::app::footprint_pad` (#3314), re-exported here at its old path.

pub use crate::app::footprint_pad::literal_mm;

#[cfg(test)]
mod tests {
    use super::literal_mm;

    #[test]
    fn plain_lengths_read_in_millimetres() {
        assert_eq!(literal_mm("0.05mm"), Some(0.05));
        assert_eq!(literal_mm("-0.04"), Some(-0.04));
        assert_eq!(literal_mm("=0.1mm"), Some(0.1));
    }

    #[test]
    fn a_parameter_or_broken_text_has_no_literal_value() {
        assert_eq!(literal_mm("mask_margin"), None);
        assert_eq!(literal_mm("0.1 +"), None);
    }
}
