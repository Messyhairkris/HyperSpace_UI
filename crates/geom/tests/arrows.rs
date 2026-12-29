//! The Crew's hidden tests for hs_geom::arrows (Gordon, as the PA), kept with the module.
#![allow(clippy::float_cmp)]

use hs_geom::arrows::{Arrow, Rect, Route, Side, routes, sides, spread};

fn r(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn a(from: usize, to: usize) -> Arrow {
    Arrow { from, to }
}

fn some(leaves: Side, enters: Side, points: Vec<(f64, f64)>, label: (f64, f64)) -> Option<Route> {
    Some(Route { leaves, enters, points, label })
}

// ---- A1 normalisation ----

#[test]
fn a1_inverted_box_is_normalised_in_sides() {
    assert_eq!(sides(r(10.0, 10.0, 0.0, 0.0), r(40.0, 10.0, 30.0, 0.0)), (Side::Right, Side::Left));
}

#[test]
fn a1_inverted_one_axis_in_routes() {
    let boxes = vec![r(0.0, 10.0, 10.0, 0.0), r(30.0, 0.0, 40.0, 10.0)];
    let out = routes(&boxes, &[a(0, 1)], 4.0);
    assert_eq!(out, vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))]);
}

#[test]
fn a1_negative_zero_and_equal_coords_unchanged() {
    assert_eq!(sides(r(-0.0, 0.0, 10.0, 10.0), r(20.0, 0.0, 30.0, 10.0)), (Side::Right, Side::Left));
    assert_eq!(sides(r(0.0, 0.0, 0.0, 0.0), r(5.0, 0.0, 6.0, 1.0)), (Side::Right, Side::Left));
}

// ---- A2 valid arrows ----

#[test]
fn a2_out_of_range_to_gives_none_and_counts_nowhere() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0)];
    let out = routes(&boxes, &[a(0, 2), a(0, 1)], 4.0);
    assert_eq!(out, vec![None, some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))]);
}

#[test]
fn a2_out_of_range_from_gives_none_only() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0)];
    let out = routes(&boxes, &[a(0, 1), a(5, 0)], 4.0);
    assert_eq!(out, vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0)), None]);
}

#[test]
fn a2_nan_box_gives_none_and_counts_nowhere() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0), r(f64::NAN, 0.0, 10.0, 10.0)];
    let out = routes(&boxes, &[a(0, 2), a(0, 1)], 4.0);
    assert_eq!(out, vec![None, some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))]);
}

#[test]
fn a2_infinite_box_gives_none_and_counts_nowhere() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0), r(0.0, 0.0, f64::INFINITY, 10.0), r(0.0, f64::NEG_INFINITY, 10.0, 10.0)];
    let out = routes(&boxes, &[a(0, 2), a(3, 1), a(0, 1)], 4.0);
    assert_eq!(out, vec![None, None, some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))]);
}

#[test]
fn a2_any_non_finite_coordinate_invalidates_every_arrow_touching_it() {
    for bad in [
        r(f64::NAN, 0.0, 10.0, 10.0),
        r(0.0, f64::NAN, 10.0, 10.0),
        r(0.0, 0.0, f64::NAN, 10.0),
        r(0.0, 0.0, 10.0, f64::NAN),
        r(f64::INFINITY, 0.0, 10.0, 10.0),
        r(0.0, 0.0, 10.0, f64::NEG_INFINITY),
    ] {
        let boxes = vec![r(0.0, 0.0, 10.0, 10.0), bad];
        let out = routes(&boxes, &[a(0, 1), a(1, 0), a(1, 1)], 2.0);
        assert_eq!(out, vec![None, None, None]);
    }
}

// ---- A3 stub ----

#[test]
fn a3_negative_stub_counts_as_zero() {
    let boxes = vec![r(0.0, 0.0, 20.0, 20.0), r(10.0, 10.0, 30.0, 30.0)];
    let out = routes(&boxes, &[a(0, 1)], -5.0);
    assert_eq!(out, vec![some(Side::Right, Side::Right, vec![(20.0, 10.0), (30.0, 10.0), (30.0, 20.0), (30.0, 20.0)], (25.0, 10.0))]);
}

#[test]
fn a3_non_finite_stub_counts_as_zero() {
    let boxes = vec![r(0.0, 0.0, 20.0, 20.0), r(10.0, 10.0, 30.0, 30.0)];
    let arrows = vec![a(0, 1)];
    let zero = routes(&boxes, &arrows, 0.0);
    assert_eq!(routes(&boxes, &arrows, f64::NAN), zero);
    assert_eq!(routes(&boxes, &arrows, f64::INFINITY), zero);
    assert_eq!(routes(&boxes, &arrows, f64::NEG_INFINITY), zero);
}

#[test]
fn a3_stub_unused_by_straight_r1() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0)];
    let expected = vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))];
    assert_eq!(routes(&boxes, &[a(0, 1)], 0.0), expected);
    assert_eq!(routes(&boxes, &[a(0, 1)], 100.0), expected);
}

// ---- A4 sides ----

#[test]
fn a4_s1_right_left() {
    assert_eq!(sides(r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0)), (Side::Right, Side::Left));
}

#[test]
fn a4_s1_touching_x_is_right_left() {
    assert_eq!(sides(r(0.0, 0.0, 10.0, 10.0), r(10.0, 0.0, 20.0, 10.0)), (Side::Right, Side::Left));
}

#[test]
fn a4_s2_left_right() {
    assert_eq!(sides(r(30.0, 0.0, 40.0, 10.0), r(0.0, 0.0, 10.0, 10.0)), (Side::Left, Side::Right));
}

#[test]
fn a4_s2_touching_x_is_left_right() {
    assert_eq!(sides(r(10.0, 0.0, 20.0, 10.0), r(0.0, 0.0, 10.0, 10.0)), (Side::Left, Side::Right));
}

#[test]
fn a4_s3_bottom_top() {
    assert_eq!(sides(r(0.0, 0.0, 10.0, 10.0), r(0.0, 30.0, 10.0, 40.0)), (Side::Bottom, Side::Top));
}

#[test]
fn a4_s3_touching_y_is_bottom_top() {
    assert_eq!(sides(r(0.0, 0.0, 10.0, 10.0), r(0.0, 10.0, 10.0, 20.0)), (Side::Bottom, Side::Top));
}

#[test]
fn a4_s4_top_bottom() {
    assert_eq!(sides(r(0.0, 30.0, 10.0, 40.0), r(0.0, 0.0, 10.0, 10.0)), (Side::Top, Side::Bottom));
}

#[test]
fn a4_s4_touching_y_is_top_bottom() {
    assert_eq!(sides(r(0.0, 10.0, 10.0, 20.0), r(0.0, 0.0, 10.0, 10.0)), (Side::Top, Side::Bottom));
}

#[test]
fn a4_s5_overlap_is_right_right() {
    assert_eq!(sides(r(0.0, 0.0, 20.0, 20.0), r(10.0, 10.0, 30.0, 30.0)), (Side::Right, Side::Right));
}

#[test]
fn a4_s5_equal_rects_are_right_right() {
    assert_eq!(sides(r(0.0, 0.0, 10.0, 10.0), r(0.0, 0.0, 10.0, 10.0)), (Side::Right, Side::Right));
}

#[test]
fn a4_s1_wins_over_s3_and_s4() {
    assert_eq!(sides(r(0.0, 0.0, 10.0, 10.0), r(20.0, 30.0, 30.0, 40.0)), (Side::Right, Side::Left));
    assert_eq!(sides(r(0.0, 10.0, 10.0, 20.0), r(20.0, 0.0, 30.0, 10.0)), (Side::Right, Side::Left));
}

#[test]
fn a4_s2_wins_over_s3_and_s4() {
    assert_eq!(sides(r(20.0, 0.0, 30.0, 10.0), r(0.0, 30.0, 10.0, 40.0)), (Side::Left, Side::Right));
    assert_eq!(sides(r(20.0, 10.0, 30.0, 20.0), r(0.0, 0.0, 10.0, 10.0)), (Side::Left, Side::Right));
}

#[test]
fn a4_nan_makes_comparisons_false_then_s5() {
    assert_eq!(sides(r(f64::NAN, f64::NAN, f64::NAN, f64::NAN), r(f64::NAN, f64::NAN, f64::NAN, f64::NAN)), (Side::Right, Side::Right));
    assert_eq!(sides(r(0.0, 0.0, 10.0, 10.0), r(f64::NAN, f64::NAN, f64::NAN, f64::NAN)), (Side::Right, Side::Right));
}

// ---- A6 spread ----

#[test]
fn a6_spread_n_zero_is_middle_whatever_k() {
    assert_eq!(spread(0, 0, 0.0, 10.0), 5.0);
    assert_eq!(spread(0, 3, 2.0, 6.0), 4.0);
    assert_eq!(spread(0, usize::MAX, -4.0, 4.0), 0.0);
}

#[test]
fn a6_spread_one_end() {
    assert_eq!(spread(1, 0, 0.0, 10.0), 5.0);
    assert_eq!(spread(1, 0, 20.0, 30.0), 25.0);
}

#[test]
fn a6_spread_two_ends() {
    assert_eq!(spread(2, 0, 20.0, 50.0), 30.0);
    assert_eq!(spread(2, 1, 20.0, 50.0), 40.0);
}

#[test]
fn a6_spread_three_ends() {
    assert_eq!(spread(3, 0, 0.0, 40.0), 10.0);
    assert_eq!(spread(3, 1, 0.0, 40.0), 20.0);
    assert_eq!(spread(3, 2, 0.0, 40.0), 30.0);
}

#[test]
fn a6_spread_does_not_clamp_k() {
    assert_eq!(spread(2, 5, 0.0, 30.0), 60.0);
    assert_eq!(spread(1, 1, 0.0, 10.0), 10.0);
}

// ---- Worked examples, rows 1-24 ----

#[test]
fn worked_01_sides_s1() {
    assert_eq!(sides(r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0)), (Side::Right, Side::Left));
}

#[test]
fn worked_02_sides_s2() {
    assert_eq!(sides(r(30.0, 0.0, 40.0, 10.0), r(0.0, 0.0, 10.0, 10.0)), (Side::Left, Side::Right));
}

#[test]
fn worked_03_sides_s3() {
    assert_eq!(sides(r(0.0, 0.0, 10.0, 10.0), r(0.0, 30.0, 10.0, 40.0)), (Side::Bottom, Side::Top));
}

#[test]
fn worked_04_sides_s4() {
    assert_eq!(sides(r(0.0, 30.0, 10.0, 40.0), r(0.0, 0.0, 10.0, 10.0)), (Side::Top, Side::Bottom));
}

#[test]
fn worked_05_sides_s5() {
    assert_eq!(sides(r(0.0, 0.0, 20.0, 20.0), r(10.0, 10.0, 30.0, 30.0)), (Side::Right, Side::Right));
}

#[test]
fn worked_06_spread_n_zero() {
    assert_eq!(spread(0, 3, 2.0, 6.0), 4.0);
}

#[test]
fn worked_07_spread_two_ends_first() {
    assert_eq!(spread(2, 0, 20.0, 50.0), 30.0);
}

#[test]
fn worked_08_spread_two_ends_second() {
    assert_eq!(spread(2, 1, 20.0, 50.0), 40.0);
}

#[test]
fn worked_09_r1_straight_two_points() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0)];
    assert_eq!(routes(&boxes, &[a(0, 1)], 4.0), vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))]);
}

#[test]
fn worked_10_r1_four_points_second_lower() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 20.0, 40.0, 30.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1)], 4.0),
        vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (20.0, 5.0), (20.0, 25.0), (30.0, 25.0)], (20.0, 15.0))]
    );
}

#[test]
fn worked_11_to_left() {
    let boxes = vec![r(30.0, 0.0, 40.0, 10.0), r(0.0, 0.0, 10.0, 10.0)];
    assert_eq!(routes(&boxes, &[a(0, 1)], 4.0), vec![some(Side::Left, Side::Right, vec![(30.0, 5.0), (10.0, 5.0)], (20.0, 5.0))]);
}

#[test]
fn worked_12_r2_four_points_below() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(5.0, 30.0, 15.0, 40.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1)], 4.0),
        vec![some(Side::Bottom, Side::Top, vec![(5.0, 10.0), (5.0, 20.0), (10.0, 20.0), (10.0, 30.0)], (5.0, 15.0))]
    );
}

#[test]
fn worked_13_r2_two_points_above() {
    let boxes = vec![r(0.0, 30.0, 10.0, 40.0), r(0.0, 0.0, 10.0, 10.0)];
    assert_eq!(routes(&boxes, &[a(0, 1)], 4.0), vec![some(Side::Top, Side::Bottom, vec![(5.0, 30.0), (5.0, 10.0)], (5.0, 20.0))]);
}

#[test]
fn worked_14_r3_overlapping() {
    let boxes = vec![r(0.0, 0.0, 20.0, 20.0), r(10.0, 10.0, 30.0, 30.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1)], 5.0),
        vec![some(Side::Right, Side::Right, vec![(20.0, 10.0), (35.0, 10.0), (35.0, 20.0), (30.0, 20.0)], (27.5, 10.0))]
    );
}

#[test]
fn worked_15_r4_self() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 0)], 4.0),
        vec![some(Side::Right, Side::Bottom, vec![(10.0, 5.0), (14.0, 5.0), (14.0, 14.0), (5.0, 14.0), (5.0, 10.0)], (14.0, 9.5))]
    );
}

#[test]
fn worked_16_two_arrows_sorted_by_other_centre() {
    let boxes = vec![r(0.0, 20.0, 10.0, 50.0), r(40.0, 0.0, 50.0, 20.0), r(40.0, 60.0, 50.0, 80.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 2), a(0, 1)], 4.0),
        vec![
            some(Side::Right, Side::Left, vec![(10.0, 40.0), (25.0, 40.0), (25.0, 70.0), (40.0, 70.0)], (25.0, 55.0)),
            some(Side::Right, Side::Left, vec![(10.0, 30.0), (25.0, 30.0), (25.0, 10.0), (40.0, 10.0)], (25.0, 20.0))
        ]
    );
}

#[test]
fn worked_17_there_and_back_by_index() {
    let boxes = vec![r(0.0, 0.0, 10.0, 30.0), r(40.0, 0.0, 50.0, 30.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1), a(1, 0)], 4.0),
        vec![
            some(Side::Right, Side::Left, vec![(10.0, 10.0), (40.0, 10.0)], (25.0, 10.0)),
            some(Side::Left, Side::Right, vec![(40.0, 20.0), (10.0, 20.0)], (25.0, 20.0))
        ]
    );
}

#[test]
fn worked_18_touching_boxes() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(10.0, 0.0, 20.0, 10.0)];
    assert_eq!(routes(&boxes, &[a(0, 1)], 4.0), vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (10.0, 5.0)], (10.0, 5.0))]);
}

#[test]
fn worked_19_index_out_of_range_to() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0)];
    assert_eq!(routes(&boxes, &[a(0, 2), a(0, 1)], 4.0), vec![None, some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))]);
}

#[test]
fn worked_20_index_out_of_range_from() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0)];
    assert_eq!(routes(&boxes, &[a(0, 1), a(5, 0)], 4.0), vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0)), None]);
}

#[test]
fn worked_21_nan_box() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 0.0, 40.0, 10.0), r(f64::NAN, 0.0, 10.0, 10.0)];
    assert_eq!(routes(&boxes, &[a(0, 2), a(0, 1)], 4.0), vec![None, some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))]);
}

#[test]
fn worked_22_inverted_box() {
    let boxes = vec![r(10.0, 10.0, 0.0, 0.0), r(40.0, 10.0, 30.0, 0.0)];
    assert_eq!(routes(&boxes, &[a(0, 1)], 4.0), vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (30.0, 5.0)], (20.0, 5.0))]);
}

#[test]
fn worked_23_negative_stub() {
    let boxes = vec![r(0.0, 0.0, 20.0, 20.0), r(10.0, 10.0, 30.0, 30.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1)], -5.0),
        vec![some(Side::Right, Side::Right, vec![(20.0, 10.0), (30.0, 10.0), (30.0, 20.0), (30.0, 20.0)], (25.0, 10.0))]
    );
}

#[test]
fn worked_24_no_arrows() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0)];
    let empty: Vec<Arrow> = Vec::new();
    assert!(routes(&boxes, &empty, 4.0).is_empty());
}

// ---- E rules on their own ----

#[test]
fn a5_self_arrow_leaves_right_enters_bottom() {
    let out = routes(&[r(0.0, 0.0, 10.0, 10.0)], &[a(0, 0)], 2.0);
    assert_eq!(out, vec![some(Side::Right, Side::Bottom, vec![(10.0, 5.0), (12.0, 5.0), (12.0, 12.0), (5.0, 12.0), (5.0, 10.0)], (12.0, 8.5))]);
    let route = out[0].as_ref().unwrap();
    assert!(route.leaves == Side::Right);
    assert!(route.enters == Side::Bottom);
}

#[test]
fn e1_self_arrow_end_uses_own_centre_for_ordering() {
    let boxes = vec![r(0.0, 0.0, 10.0, 30.0), r(30.0, 0.0, 40.0, 10.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 0), a(0, 1)], 4.0),
        vec![
            some(Side::Right, Side::Bottom, vec![(10.0, 20.0), (14.0, 20.0), (14.0, 34.0), (5.0, 34.0), (5.0, 30.0)], (14.0, 27.0)),
            some(Side::Right, Side::Left, vec![(10.0, 10.0), (20.0, 10.0), (20.0, 5.0), (30.0, 5.0)], (15.0, 10.0))
        ]
    );
}

#[test]
fn e2_entering_and_leaving_sorted_together() {
    let boxes = vec![r(0.0, 0.0, 10.0, 30.0), r(30.0, 0.0, 40.0, 10.0), r(30.0, 50.0, 40.0, 60.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1), a(2, 0)], 4.0),
        vec![
            some(Side::Right, Side::Left, vec![(10.0, 10.0), (20.0, 10.0), (20.0, 5.0), (30.0, 5.0)], (15.0, 10.0)),
            some(Side::Left, Side::Right, vec![(30.0, 55.0), (20.0, 55.0), (20.0, 20.0), (10.0, 20.0)], (20.0, 37.5))
        ]
    );
}

#[test]
fn e3_top_bottom_placement_sorted_by_x_centre() {
    let boxes = vec![r(0.0, 0.0, 30.0, 10.0), r(0.0, 40.0, 10.0, 50.0), r(20.0, 40.0, 30.0, 50.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 2), a(0, 1)], 4.0),
        vec![
            some(Side::Bottom, Side::Top, vec![(20.0, 10.0), (20.0, 25.0), (25.0, 25.0), (25.0, 40.0)], (20.0, 17.5)),
            some(Side::Bottom, Side::Top, vec![(10.0, 10.0), (10.0, 25.0), (5.0, 25.0), (5.0, 40.0)], (10.0, 17.5))
        ]
    );
}

#[test]
fn e4_r1_four_points_midpoint_x() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 6.0, 40.0, 14.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1)], 4.0),
        vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (20.0, 5.0), (20.0, 10.0), (30.0, 10.0)], (15.0, 5.0))]
    );
}

#[test]
fn e4_r2_four_points_midpoint_y() {
    let boxes = vec![r(0.0, 0.0, 10.0, 20.0), r(4.0, 40.0, 14.0, 60.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1)], 4.0),
        vec![some(Side::Bottom, Side::Top, vec![(5.0, 20.0), (5.0, 30.0), (9.0, 30.0), (9.0, 40.0)], (5.0, 25.0))]
    );
}

#[test]
fn e4_r3_uses_larger_x1_plus_stub() {
    let boxes = vec![r(0.0, 0.0, 20.0, 20.0), r(10.0, 10.0, 40.0, 30.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1)], 3.0),
        vec![some(Side::Right, Side::Right, vec![(20.0, 10.0), (43.0, 10.0), (43.0, 20.0), (40.0, 20.0)], (31.5, 10.0))]
    );
}

#[test]
fn e5_label_longest_first_tie_horizontal() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0), r(30.0, 4.0, 40.0, 10.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1)], 4.0),
        vec![some(Side::Right, Side::Left, vec![(10.0, 5.0), (20.0, 5.0), (20.0, 7.0), (30.0, 7.0)], (15.0, 5.0))]
    );
}

#[test]
fn e5_label_skips_zero_length_first_segment() {
    let boxes = vec![r(0.0, 0.0, 20.0, 20.0), r(10.0, 10.0, 20.0, 30.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1)], 0.0),
        vec![some(Side::Right, Side::Right, vec![(20.0, 10.0), (20.0, 10.0), (20.0, 20.0), (20.0, 20.0)], (20.0, 15.0))]
    );
}

#[test]
fn e6_one_entry_per_arrow_in_order() {
    let boxes = vec![r(0.0, 0.0, 10.0, 30.0), r(30.0, 0.0, 40.0, 30.0), r(30.0, 60.0, 40.0, 90.0)];
    assert_eq!(
        routes(&boxes, &[a(0, 1), a(0, 7), a(0, 2)], 4.0),
        vec![
            some(Side::Right, Side::Left, vec![(10.0, 10.0), (20.0, 10.0), (20.0, 15.0), (30.0, 15.0)], (15.0, 10.0)),
            None,
            some(Side::Right, Side::Left, vec![(10.0, 20.0), (20.0, 20.0), (20.0, 75.0), (30.0, 75.0)], (20.0, 47.5))
        ]
    );
}

// ---- Never panics ----

#[test]
fn never_panics_empty_inputs() {
    let no_boxes: &[Rect] = &[];
    let no_arrows: &[Arrow] = &[];
    assert!(routes(no_boxes, no_arrows, 0.0).is_empty());
    let out = routes(no_boxes, &[a(0, 0)], 5.0);
    assert!(out.len() == 1);
    assert!(out[0].is_none());
    assert!(routes(&[r(0.0, 0.0, 10.0, 10.0)], no_arrows, -1.0).is_empty());
    assert!(sides(r(0.0, 0.0, 10.0, 10.0), r(0.0, 0.0, 10.0, 10.0)) == (Side::Right, Side::Right));
}

#[test]
fn never_panics_nan_and_infinite_boxes_and_stubs() {
    let boxes = vec![
        r(f64::NAN, 0.0, 10.0, 10.0),
        r(0.0, f64::INFINITY, 10.0, 10.0),
        r(0.0, 0.0, f64::NEG_INFINITY, 10.0),
        r(0.0, 0.0, 10.0, 10.0),
        r(f64::NAN, f64::NAN, f64::NAN, f64::NAN),
    ];
    let arrows = vec![a(0, 1), a(2, 3), a(3, 3), a(0, 0), a(1, 2), a(3, 0), a(4, 3)];
    for &stub in &[f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, 5.0] {
        let out = routes(&boxes, &arrows, stub);
        assert!(out.len() == arrows.len());
    }
    assert!(sides(r(f64::NAN, f64::NAN, f64::NAN, f64::NAN), r(0.0, 0.0, 1.0, 1.0)) == (Side::Right, Side::Right));
    assert!(spread(2, 0, f64::NAN, 10.0).is_nan());
}

#[test]
fn never_panics_extreme_finite_coordinates() {
    let boxes = vec![
        r(f64::MAX, f64::MAX, -f64::MAX, -f64::MAX),
        r(-f64::MAX, -f64::MAX, f64::MAX, f64::MAX),
        r(1e308, -1e308, 1e308, 1e308),
        r(0.0, 0.0, 0.0, 0.0),
    ];
    let arrows = vec![a(0, 1), a(1, 0), a(0, 0), a(2, 3), a(3, 2), a(1, 1)];
    for &stub in &[0.0, 1.0, 1e308, f64::MAX] {
        let out = routes(&boxes, &arrows, stub);
        assert!(out.len() == arrows.len());
        for entry in out.into_iter().flatten() {
            assert!(entry.points.len() >= 2);
        }
    }
}

#[test]
fn never_panics_huge_indices_and_spread_arguments() {
    let boxes = vec![r(0.0, 0.0, 10.0, 10.0)];
    let arrows = vec![a(usize::MAX, 0), a(0, usize::MAX), a(usize::MAX, usize::MAX)];
    let out = routes(&boxes, &arrows, 1.0);
    assert!(out.len() == 3);
    assert!(out.iter().all(|entry| entry.is_none()));
    assert!(spread(0, usize::MAX, 0.0, 10.0) == 5.0);
    let y = spread(usize::MAX, usize::MAX, 0.0, 1.0);
    assert!(y.is_finite());
    let z = spread(3, usize::MAX, 0.0, 10.0);
    assert!(z.is_finite());
}

#[test]
fn never_panics_degenerate_and_coincident_boxes() {
    let boxes = vec![r(0.0, 0.0, 0.0, 0.0), r(0.0, 0.0, 0.0, 0.0), r(5.0, 5.0, 5.0, 10.0), r(5.0, 5.0, 10.0, 5.0)];
    let arrows = vec![a(0, 1), a(1, 0), a(0, 0), a(2, 3), a(3, 2), a(2, 2), a(3, 3)];
    let out = routes(&boxes, &arrows, 2.0);
    assert!(out.len() == arrows.len());
    for entry in out {
        assert!(entry.is_some());
        if let Some(route) = entry {
            assert!(route.points.len() >= 2);
        }
    }
}
