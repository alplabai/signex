// Ported from WaveDrom (github.com/wavedrom/wavedrom @ bba370ba8d56: lib/find-lane-markers.js).
// Copyright (c) 2011-2026 Aliaksei Chapyzhenka. MIT licence; see THIRD_PARTY_NOTICES.md, "WaveDrom and bit-field".

//! Where data labels go: the middle of each run of steady data bricks.

/// The brick position (possibly half-way) of the middle of each run of
/// `vvv-N` bricks.
pub(crate) fn data_markers<S: AsRef<str>>(bricks: &[S]) -> Vec<f64> {
    let mut markers = Vec::new();
    let mut run = 0usize;
    for (index, brick) in bricks.iter().enumerate() {
        if brick.as_ref().starts_with("vvv-") {
            run += 1;
        } else if run != 0 {
            markers.push(index as f64 - (run as f64 + 1.0) / 2.0);
            run = 0;
        }
    }
    if run != 0 {
        markers.push(bricks.len() as f64 - (run as f64 + 1.0) / 2.0);
    }
    markers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_label_centres_sit_mid_run() {
        let bricks = ["000", "0mv-2", "vvv-2", "vvv-2", "vmv-2-3", "vvv-3"];
        assert_eq!(data_markers(&bricks), vec![2.5, 5.0]);
    }
}
