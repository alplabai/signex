//! One golden SVG per feature (`testdata/features/*.json5`) and per
//! upstream test input (`testdata/upstream/*.json5`). See `common` for how
//! to regenerate.

mod common;

use common::{check_golden, draw, goldens, inputs, updating_goldens};

macro_rules! goldens {
    ($suite:literal: $($name:ident),+ $(,)?) => {
        $(
            #[test]
            fn $name() {
                let name = stringify!($name);
                check_golden($suite, name, &draw($suite, name));
            }
        )+

        /// The tests above, the inputs on disk and the goldens on disk name
        /// the same set.
        #[test]
        fn every_input_has_a_test_and_a_golden() {
            let mut tested = vec![$(stringify!($name).to_string()),+];
            tested.sort();
            let on_disk: Vec<String> = inputs($suite).into_iter().map(|(name, _)| name).collect();
            assert_eq!(tested, on_disk, "testdata/{} and the test list differ", $suite);
            if !updating_goldens() {
                assert_eq!(goldens($suite), on_disk, "tests/golden/{} and testdata differ", $suite);
            }
        }
    };
}

mod features {
    use super::*;

    goldens!("features":
        wave_0, wave_1, wave_x, wave_z, wave_u, wave_d,
        wave_p, wave_cap_p, wave_n, wave_cap_n,
        wave_h, wave_cap_h, wave_l, wave_cap_l,
        wave_eq, wave_2, wave_3, wave_4, wave_5, wave_6, wave_7, wave_8, wave_9,
        wave_dot, wave_gap, wave_unknown_char, wave_transitions_matrix, wave_sub_cycles,
        data_labels_array, data_labels_string, phase_half, period_two,
        hscale_two, hscale_clamped, vscale_double, vscale_half, hbounds, marks_off,
        group_nested, group_unnamed, spacer_rows,
        head_text, foot_text, head_tick, head_tock, foot_tick_every,
        tick_offset_step, tick_word_list,
        edges_spline, edges_sharp, edge_labels, node_letters, arc_font_size,
        signal_cell_edges, signal_cell_quoted, signal_cell_mixed, signal_cell_merged_nodes,
        threshold_high_low, threshold_high_only, threshold_two_lanes, threshold_with_vscale,
        dark_signals, dark_edges, filled_background, highlighted_lane,
        head_rich_headings, head_rich_colours, head_bold_italic,
        head_muted_subtitle, foot_muted_subtitle, dark_rich_colours,
        names_rich, data_labels_rich, edge_labels_markup, text_markup_tags,
        rich_text_dropped,
        over_under_bars, over_under_phase_period,
        gaps_lines, gaps_brackets, gaps_breaks,
        piece_wise_paths, piece_wise_scaled,
        hbounds_marks, hbounds_fraction,
        dark_transitions_matrix, dark_groups, dark_ticks, dark_thresholds,
        dark_edges_sharp, dark_data_labels, dark_bars_gaps_paths, dark_hbounds,
    );
}

mod upstream {
    use super::*;

    goldens!("upstream":
        signal_arcs, signal_arcs1, signal_step4, clocks, bundles, marks,
        over_under_16, over_under_18, piece_wise_a0,
    );
}
