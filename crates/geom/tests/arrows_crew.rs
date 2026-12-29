//! Tests for hs_geom::arrows written from its contract alone (Kimi, of the Crew).
#![allow(clippy::float_cmp)]

use hs_geom::arrows::{Arrow, Rect, Route, Side, routes, sides, spread};

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn arrow(from: usize, to: usize) -> Arrow {
    Arrow { from, to }
}

fn route(leaves: Side, enters: Side, points: &[(f64, f64)], label: (f64, f64)) -> Route {
    Route { leaves, enters, points: points.to_vec(), label }
}

#[test]
fn a4_worked_example_01_right_to_left() {
    assert_eq!(sides(rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 0.0, 40.0, 10.0)), (Side::Right, Side::Left));
}

#[test]
fn a4_worked_example_02_left_to_right() {
    assert_eq!(sides(rect(30.0, 0.0, 40.0, 10.0), rect(0.0, 0.0, 10.0, 10.0)), (Side::Left, Side::Right));
}

#[test]
fn a4_worked_example_03_bottom_to_top() {
    assert_eq!(sides(rect(0.0, 0.0, 10.0, 10.0), rect(0.0, 30.0, 10.0, 40.0)), (Side::Bottom, Side::Top));
}

#[test]
fn a4_worked_example_04_top_to_bottom() {
    assert_eq!(sides(rect(0.0, 30.0, 10.0, 40.0), rect(0.0, 0.0, 10.0, 10.0)), (Side::Top, Side::Bottom));
}

#[test]
fn a4_worked_example_05_overlap_uses_right_right() {
    assert_eq!(sides(rect(0.0, 0.0, 20.0, 20.0), rect(10.0, 10.0, 30.0, 30.0)), (Side::Right, Side::Right));
}

#[test]
fn a6_worked_example_06_zero_ends_use_middle() {
    assert_eq!(spread(0, 3, 2.0, 6.0), 4.0);
}

#[test]
fn a6_worked_example_07_first_of_two_ends() {
    assert_eq!(spread(2, 0, 20.0, 50.0), 30.0);
}

#[test]
fn a6_worked_example_08_second_of_two_ends() {
    assert_eq!(spread(2, 1, 20.0, 50.0), 40.0);
}

#[test]
fn e4_worked_example_09_horizontal_straight_route() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 0.0, 40.0, 10.0)];
    let expected = vec![Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0)))];
    assert_eq!(routes(&boxes, &[arrow(0, 1)], 4.0), expected);
}

#[test]
fn e4_worked_example_10_horizontal_bent_route() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 20.0, 40.0, 30.0)];
    let expected = vec![Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (20.0, 5.0), (20.0, 25.0), (30.0, 25.0)], (20.0, 15.0)))];
    assert_eq!(routes(&boxes, &[arrow(0, 1)], 4.0), expected);
}

#[test]
fn e4_worked_example_11_reverse_horizontal_straight_route() {
    let boxes = [rect(30.0, 0.0, 40.0, 10.0), rect(0.0, 0.0, 10.0, 10.0)];
    let expected = vec![Some(route(Side::Left, Side::Right, &[(30.0, 5.0), (10.0, 5.0)], (20.0, 5.0)))];
    assert_eq!(routes(&boxes, &[arrow(0, 1)], 4.0), expected);
}

#[test]
fn e4_worked_example_12_vertical_bent_route() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0), rect(5.0, 30.0, 15.0, 40.0)];
    let expected = vec![Some(route(Side::Bottom, Side::Top, &[(5.0, 10.0), (5.0, 20.0), (10.0, 20.0), (10.0, 30.0)], (5.0, 15.0)))];
    assert_eq!(routes(&boxes, &[arrow(0, 1)], 4.0), expected);
}

#[test]
fn e4_worked_example_13_vertical_straight_route() {
    let boxes = [rect(0.0, 30.0, 10.0, 40.0), rect(0.0, 0.0, 10.0, 10.0)];
    let expected = vec![Some(route(Side::Top, Side::Bottom, &[(5.0, 30.0), (5.0, 10.0)], (5.0, 20.0)))];
    assert_eq!(routes(&boxes, &[arrow(0, 1)], 4.0), expected);
}

#[test]
fn e4_worked_example_14_overlapping_boxes_use_right_side_detour() {
    let boxes = [rect(0.0, 0.0, 20.0, 20.0), rect(10.0, 10.0, 30.0, 30.0)];
    let expected = vec![Some(route(Side::Right, Side::Right, &[(20.0, 10.0), (35.0, 10.0), (35.0, 20.0), (30.0, 20.0)], (27.5, 10.0)))];
    assert_eq!(routes(&boxes, &[arrow(0, 1)], 5.0), expected);
}

#[test]
fn e4_worked_example_15_self_arrow_loops_right_and_bottom() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0)];
    let expected = vec![Some(route(Side::Right, Side::Bottom, &[(10.0, 5.0), (14.0, 5.0), (14.0, 14.0), (5.0, 14.0), (5.0, 10.0)], (14.0, 9.5)))];
    assert_eq!(routes(&boxes, &[arrow(0, 0)], 4.0), expected);
}

#[test]
fn e2_worked_example_16_other_box_centres_control_order() {
    let boxes = [rect(0.0, 20.0, 10.0, 50.0), rect(40.0, 0.0, 50.0, 20.0), rect(40.0, 60.0, 50.0, 80.0)];
    let arrows = [arrow(0, 2), arrow(0, 1)];
    let expected = vec![
        Some(route(Side::Right, Side::Left, &[(10.0, 40.0), (25.0, 40.0), (25.0, 70.0), (40.0, 70.0)], (25.0, 55.0))),
        Some(route(Side::Right, Side::Left, &[(10.0, 30.0), (25.0, 30.0), (25.0, 10.0), (40.0, 10.0)], (25.0, 20.0))),
    ];
    assert_eq!(routes(&boxes, &arrows, 4.0), expected);
}

#[test]
fn e2_worked_example_17_equal_centres_fall_through_to_arrow_index() {
    let boxes = [rect(0.0, 0.0, 10.0, 30.0), rect(40.0, 0.0, 50.0, 30.0)];
    let arrows = [arrow(0, 1), arrow(1, 0)];
    let expected = vec![
        Some(route(Side::Right, Side::Left, &[(10.0, 10.0), (40.0, 10.0)], (25.0, 10.0))),
        Some(route(Side::Left, Side::Right, &[(40.0, 20.0), (10.0, 20.0)], (25.0, 20.0))),
    ];
    assert_eq!(routes(&boxes, &arrows, 4.0), expected);
}

#[test]
fn e4_worked_example_18_touching_aligned_boxes_allow_zero_length_path() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0), rect(10.0, 0.0, 20.0, 10.0)];
    let expected = vec![Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (10.0, 5.0)], (10.0, 5.0)))];
    assert_eq!(routes(&boxes, &[arrow(0, 1)], 4.0), expected);
}

#[test]
fn a2_worked_example_19_invalid_first_arrow_adds_no_end() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 0.0, 40.0, 10.0)];
    let arrows = [arrow(0, 2), arrow(0, 1)];
    let expected = vec![None, Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0)))];
    assert_eq!(routes(&boxes, &arrows, 4.0), expected);
}

#[test]
fn a2_worked_example_20_invalid_last_arrow_does_not_change_valid_route() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 0.0, 40.0, 10.0)];
    let arrows = [arrow(0, 1), arrow(5, 0)];
    let expected = vec![Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))), None];
    assert_eq!(routes(&boxes, &arrows, 4.0), expected);
}

#[test]
fn a2_worked_example_21_nan_box_invalidates_only_arrows_touching_it() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 0.0, 40.0, 10.0), rect(f64::NAN, 0.0, 10.0, 10.0)];
    let arrows = [arrow(0, 2), arrow(0, 1)];
    let expected = vec![None, Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0)))];
    assert_eq!(routes(&boxes, &arrows, 4.0), expected);
}

#[test]
fn a1_worked_example_22_routes_normalise_both_boxes() {
    let boxes = [rect(10.0, 10.0, 0.0, 0.0), rect(40.0, 10.0, 30.0, 0.0)];
    let expected = vec![Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0)))];
    assert_eq!(routes(&boxes, &[arrow(0, 1)], 4.0), expected);
}

#[test]
fn a3_worked_example_23_negative_stub_becomes_zero() {
    let boxes = [rect(0.0, 0.0, 20.0, 20.0), rect(10.0, 10.0, 30.0, 30.0)];
    let expected = vec![Some(route(Side::Right, Side::Right, &[(20.0, 10.0), (30.0, 10.0), (30.0, 20.0), (30.0, 20.0)], (25.0, 10.0)))];
    assert_eq!(routes(&boxes, &[arrow(0, 1)], -5.0), expected);
}

#[test]
fn e6_worked_example_24_no_arrows_return_empty_vector() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0)];
    let expected: Vec<Option<Route>> = Vec::new();
    assert_eq!(routes(&boxes, &[], 4.0), expected);
}

#[test]
fn a1_normalisation_precedes_side_comparisons_and_arithmetic() {
    let from = rect(10.0, 10.0, 0.0, 0.0);
    let to = rect(40.0, 10.0, 30.0, 0.0);
    assert_eq!(sides(from, to), (Side::Right, Side::Left));

    let expected = vec![Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0)))];
    assert_eq!(routes(&[from, to], &[arrow(0, 1)], 4.0), expected);
}

#[test]
fn a2_every_invalid_arrow_is_none_and_counts_nowhere() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 0.0, 40.0, 10.0), rect(f64::NAN, 0.0, 10.0, 10.0), rect(0.0, 0.0, f64::INFINITY, 10.0)];
    let arrows = [arrow(0, 1), arrow(0, 2), arrow(0, 3), arrow(2, 1), arrow(usize::MAX, 1), arrow(0, usize::MAX)];
    let expected = vec![Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))), None, None, None, None, None];
    assert_eq!(routes(&boxes, &arrows, 4.0), expected);
}

#[test]
fn a3_negative_and_non_finite_stubs_all_become_zero() {
    let boxes = [rect(0.0, 0.0, 20.0, 20.0), rect(10.0, 10.0, 30.0, 30.0)];
    let arrows = [arrow(0, 1)];
    let expected = vec![Some(route(Side::Right, Side::Right, &[(20.0, 10.0), (30.0, 10.0), (30.0, 20.0), (30.0, 20.0)], (25.0, 10.0)))];

    for stub in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(routes(&boxes, &arrows, stub), expected);
    }
}

#[test]
fn a4_first_match_wins_and_s5_handles_equal_and_nan_boxes() {
    assert_eq!(sides(rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 30.0, 40.0, 40.0)), (Side::Right, Side::Left));
    assert_eq!(sides(rect(30.0, 30.0, 40.0, 40.0), rect(0.0, 0.0, 10.0, 10.0)), (Side::Left, Side::Right));

    let equal = rect(0.0, 0.0, 10.0, 10.0);
    assert_eq!(sides(equal, equal), (Side::Right, Side::Right));
    assert_eq!(sides(rect(f64::NAN, 0.0, 10.0, 10.0), equal), (Side::Right, Side::Right));
}

#[test]
fn a5_self_arrow_overrides_sides_regardless_of_box_shape() {
    let card = rect(10.0, 30.0, 0.0, 0.0);
    assert_eq!(sides(card, card), (Side::Right, Side::Right));

    let expected = vec![Some(route(Side::Right, Side::Bottom, &[(10.0, 15.0), (12.0, 15.0), (12.0, 32.0), (5.0, 32.0), (5.0, 30.0)], (12.0, 23.5)))];
    assert_eq!(routes(&[card], &[arrow(0, 0)], 2.0), expected);
}

#[test]
fn a6_spread_does_not_clamp_k_and_zero_n_ignores_k() {
    assert_eq!(spread(0, 0, 2.0, 6.0), 4.0);
    assert_eq!(spread(0, usize::MAX, 2.0, 6.0), 4.0);
    assert_eq!(spread(1, 0, 0.0, 10.0), 5.0);
    assert_eq!(spread(2, 2, 20.0, 50.0), 50.0);
    assert_eq!(spread(2, 3, 20.0, 50.0), 60.0);
}

#[test]
fn e1_valid_self_and_ordinary_arrows_each_contribute_two_ends() {
    let boxes = [rect(0.0, 0.0, 10.0, 12.0), rect(30.0, 0.0, 40.0, 12.0)];
    let arrows = [arrow(0, 0), arrow(0, 1), arrow(0, 9)];

    // Box 0's Right ends tie on other-box centre. Arrow 0 gets y=4 and
    // arrow 1 gets y=8; the invalid third arrow contributes no third end.
    let expected = vec![
        Some(route(Side::Right, Side::Bottom, &[(10.0, 4.0), (12.0, 4.0), (12.0, 14.0), (5.0, 14.0), (5.0, 12.0)], (12.0, 9.0))),
        Some(route(Side::Right, Side::Left, &[(10.0, 8.0), (20.0, 8.0), (20.0, 6.0), (30.0, 6.0)], (15.0, 8.0))),
        None,
    ];
    assert_eq!(routes(&boxes, &arrows, 2.0), expected);
}

#[test]
fn e2_sorting_uses_other_centre_not_input_order() {
    let boxes = [rect(0.0, 0.0, 12.0, 12.0), rect(30.0, 0.0, 42.0, 12.0), rect(30.0, 24.0, 42.0, 36.0)];
    let arrows = [arrow(0, 2), arrow(0, 1)];

    // Box 1's centre y=6 sorts before box 2's centre y=30, so arrow 1
    // receives rank 0 (y=4), despite arrow 0 appearing first in the input.
    let expected = vec![
        Some(route(Side::Right, Side::Left, &[(12.0, 8.0), (21.0, 8.0), (21.0, 30.0), (30.0, 30.0)], (21.0, 19.0))),
        Some(route(Side::Right, Side::Left, &[(12.0, 4.0), (21.0, 4.0), (21.0, 6.0), (30.0, 6.0)], (16.5, 4.0))),
    ];
    assert_eq!(routes(&boxes, &arrows, 4.0), expected);
}

#[test]
fn e3_top_and_bottom_groups_use_horizontal_spread_positions() {
    let boxes = [rect(0.0, 0.0, 12.0, 12.0), rect(0.0, 30.0, 12.0, 42.0)];
    let arrows = [arrow(0, 1), arrow(1, 0)];

    // Both relevant groups have equal other-box centres. Arrow index gives
    // ranks 0 and 1, hence x=4 and x=8 on both Top and Bottom sides.
    let expected = vec![
        Some(route(Side::Bottom, Side::Top, &[(4.0, 12.0), (4.0, 30.0)], (4.0, 21.0))),
        Some(route(Side::Top, Side::Bottom, &[(8.0, 30.0), (8.0, 12.0)], (8.0, 21.0))),
    ];
    assert_eq!(routes(&boxes, &arrows, 0.0), expected);
}

#[test]
fn e4_each_path_rule_uses_its_exact_point_shape() {
    let horizontal = [rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 0.0, 40.0, 10.0)];
    assert_eq!(routes(&horizontal, &[arrow(0, 1)], 4.0), vec![Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0),))]);

    let vertical = [rect(0.0, 30.0, 10.0, 40.0), rect(0.0, 0.0, 10.0, 10.0)];
    assert_eq!(routes(&vertical, &[arrow(0, 1)], 4.0), vec![Some(route(Side::Top, Side::Bottom, &[(5.0, 30.0), (5.0, 10.0)], (5.0, 20.0),))]);

    let overlap = [rect(0.0, 0.0, 20.0, 20.0), rect(10.0, 10.0, 30.0, 30.0)];
    assert_eq!(
        routes(&overlap, &[arrow(0, 1)], 5.0),
        vec![Some(route(Side::Right, Side::Right, &[(20.0, 10.0), (35.0, 10.0), (35.0, 20.0), (30.0, 20.0)], (27.5, 10.0),))]
    );

    assert_eq!(
        routes(&[rect(0.0, 0.0, 10.0, 10.0)], &[arrow(0, 0)], 4.0),
        vec![Some(route(Side::Right, Side::Bottom, &[(10.0, 5.0), (14.0, 5.0), (14.0, 14.0), (5.0, 14.0), (5.0, 10.0),], (14.0, 9.5),))]
    );
}

#[test]
fn e5_label_uses_first_longest_segment_and_its_midpoint() {
    let wide_card = rect(0.0, 0.0, 30.0, 10.0);
    let expected = vec![Some(route(Side::Right, Side::Bottom, &[(30.0, 5.0), (31.0, 5.0), (31.0, 11.0), (15.0, 11.0), (15.0, 10.0)], (23.0, 11.0)))];
    assert_eq!(routes(&[wide_card], &[arrow(0, 0)], 1.0), expected);

    // The two vertical segments both have length 9; the first keeps the label.
    let tied = vec![Some(route(Side::Right, Side::Bottom, &[(10.0, 5.0), (14.0, 5.0), (14.0, 14.0), (5.0, 14.0), (5.0, 10.0)], (14.0, 9.5)))];
    assert_eq!(routes(&[rect(0.0, 0.0, 10.0, 10.0)], &[arrow(0, 0)], 4.0), tied);
}

#[test]
fn e6_results_preserve_arrow_order_and_unused_boxes_have_no_effect() {
    let boxes = [rect(0.0, 0.0, 10.0, 10.0), rect(30.0, 0.0, 40.0, 10.0), rect(f64::INFINITY, f64::NAN, 0.0, 0.0)];
    let arrows = [arrow(0, 9), arrow(0, 1), arrow(9, 1)];
    let expected = vec![None, Some(route(Side::Right, Side::Left, &[(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))), None];
    assert_eq!(routes(&boxes, &arrows, 4.0), expected);
}

#[test]
fn no_panics_on_nan_infinities_empty_huge_indices_and_degenerate_boxes() {
    assert_eq!(routes(&[], &[arrow(0, 0), arrow(usize::MAX, 0)], f64::NAN), vec![None, None]);

    let boxes = [
        rect(f64::NAN, f64::NAN, f64::NAN, f64::NAN),
        rect(0.0, 0.0, f64::INFINITY, 10.0),
        rect(0.0, 0.0, 10.0, f64::NEG_INFINITY),
        rect(0.0, 0.0, 0.0, 0.0),
    ];
    let arrows = [arrow(0, 1), arrow(1, 0), arrow(2, 3), arrow(0, 3), arrow(3, 3), arrow(usize::MAX, usize::MAX), arrow(0, usize::MAX)];
    let zero = (0.0, 0.0);
    let expected = vec![None, None, None, None, Some(route(Side::Right, Side::Bottom, &[zero, zero, zero, zero, zero], zero)), None, None];
    assert_eq!(routes(&boxes, &arrows, f64::NAN), expected);

    assert!(spread(0, usize::MAX, f64::NAN, f64::INFINITY).is_nan());
    assert!(spread(1, 0, 0.0, f64::INFINITY).is_infinite());
    assert!(spread(1, 0, f64::INFINITY, f64::NEG_INFINITY).is_nan());
    assert!(spread(usize::MAX, usize::MAX, 0.0, 1.0).is_finite());
}
