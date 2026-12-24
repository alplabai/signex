//! The sRGB transfer curve (IEC 61966-2-1), one copy for the whole
//! workspace: the chrome's colour maths and the board files that store
//! linear colours both call it.

/// An sRGB-encoded channel (0..1) as linear light.
pub fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::srgb_to_linear;

    #[test]
    fn the_curve_keeps_its_ends_and_its_knee() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_to_linear(0.04045) - 0.04045 / 12.92).abs() < 1e-9);
        assert!((srgb_to_linear(0.5) - 0.214_041).abs() < 1e-5);
    }
}
