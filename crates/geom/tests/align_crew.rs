//! The Crew's hidden tests for hs_geom::align (Gordon, as the PA), kept with the module.
#![allow(clippy::float_cmp)]

use hs_geom::align::{Align, Axis, Rect, align, distribute, space};

fn r(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

#[test]
fn a1_normalises_inverted_box_before_aligning() {
    let boxes = [r(30.0, 5.0, 10.0, 15.0), r(0.0, 0.0, 5.0, 5.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(-10.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn a1_normalises_inverted_within() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0)];
    let within = Some(r(100.0, 100.0, 50.0, 50.0));
    assert_eq!(align(&boxes, Align::Left, within), vec![(50.0, 0.0)]);
}

#[test]
fn a2_ignores_nan_box_and_excludes_it_from_target() {
    let boxes = [r(f64::NAN, 0.0, 10.0, 10.0), r(5.0, 0.0, 15.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(0.0, 0.0), (0.0, 0.0), (-15.0, 0.0)]);
}

#[test]
fn a2_ignores_infinite_coordinates() {
    let boxes = [r(f64::NEG_INFINITY, 0.0, 10.0, 10.0), r(5.0, 0.0, 15.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(0.0, 0.0), (0.0, 0.0), (-15.0, 0.0)]);
}

#[test]
fn a2_nonfinite_within_counts_as_absent() {
    let boxes = [r(5.0, 0.0, 15.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    let within = Some(r(f64::INFINITY, 0.0, 0.0, 10.0));
    assert_eq!(align(&boxes, Align::Left, within), vec![(0.0, 0.0), (-15.0, 0.0)]);
}

#[test]
fn a3_result_is_in_input_order_with_one_move_per_box() {
    let boxes = [r(40.0, 0.0, 60.0, 10.0), r(0.0, 0.0, 10.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(-40.0, 0.0), (0.0, 0.0), (-20.0, 0.0)]);
}

#[test]
fn a4_union_is_smallest_box_holding_finite_boxes() {
    let boxes = [r(10.0, 0.0, 20.0, 10.0), r(5.0, 5.0, 15.0, 20.0), r(12.0, -5.0, 18.0, 8.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(-5.0, 0.0), (0.0, 0.0), (-7.0, 0.0)]);
}

#[test]
fn a4_within_overrides_union_target() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 20.0, 30.0, 40.0)];
    let within = Some(r(100.0, 0.0, 110.0, 100.0));
    assert_eq!(align(&boxes, Align::Left, within), vec![(100.0, 0.0), (80.0, 0.0)]);
}

#[test]
fn a5_left_uses_target_x0_and_zero_dy() {
    let boxes = [r(3.0, 7.0, 8.0, 9.0), r(10.0, 2.0, 14.0, 4.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(0.0, 0.0), (-7.0, 0.0)]);
}

#[test]
fn a5_center_x_uses_centres_and_zero_dy() {
    let boxes = [r(0.0, 0.0, 4.0, 10.0), r(10.0, 0.0, 14.0, 10.0)];
    assert_eq!(align(&boxes, Align::CenterX, None), vec![(5.0, 0.0), (-5.0, 0.0)]);
}

#[test]
fn a5_right_uses_target_x1_and_zero_dy() {
    let boxes = [r(0.0, 0.0, 4.0, 10.0), r(10.0, 0.0, 14.0, 10.0)];
    assert_eq!(align(&boxes, Align::Right, None), vec![(10.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn a6_top_uses_target_y0_and_zero_dx() {
    let boxes = [r(0.0, 0.0, 10.0, 4.0), r(0.0, 10.0, 10.0, 14.0)];
    assert_eq!(align(&boxes, Align::Top, None), vec![(0.0, 0.0), (0.0, -10.0)]);
}

#[test]
fn a6_center_y_uses_centres_and_zero_dx() {
    let boxes = [r(0.0, 0.0, 10.0, 4.0), r(0.0, 10.0, 10.0, 14.0)];
    assert_eq!(align(&boxes, Align::CenterY, None), vec![(0.0, 5.0), (0.0, -5.0)]);
}

#[test]
fn a6_bottom_uses_target_y1_and_zero_dx() {
    let boxes = [r(0.0, 0.0, 10.0, 4.0), r(0.0, 10.0, 10.0, 14.0)];
    assert_eq!(align(&boxes, Align::Bottom, None), vec![(0.0, 10.0), (0.0, 0.0)]);
}

#[test]
fn a7_no_target_when_all_boxes_ignored_and_no_finite_within() {
    let boxes = [r(f64::NAN, 0.0, 10.0, 10.0), r(0.0, f64::INFINITY, 10.0, 10.0)];
    assert_eq!(align(&boxes, Align::CenterX, None), vec![(0.0, 0.0), (0.0, 0.0)]);
    let within = Some(r(0.0, 0.0, f64::NAN, 10.0));
    assert_eq!(align(&boxes, Align::Bottom, within), vec![(0.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn a8_distribute_two_boxes_do_not_move() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(50.0, 0.0, 60.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn a8_distribute_ties_break_by_input_index() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(0.0, 0.0, 20.0, 10.0), r(100.0, 0.0, 110.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (45.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn a8_distribute_counts_only_finite_boxes() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(f64::NAN, 0.0, 20.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (0.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn a8_distribute_returns_moves_in_input_order() {
    let boxes = [r(100.0, 0.0, 110.0, 10.0), r(0.0, 0.0, 10.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (0.0, 0.0), (30.0, 0.0)]);
}

#[test]
fn a2_ignored_box_stays_zero_while_other_boxes_distribute() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(f64::NAN, 0.0, 10.0, 10.0), r(20.0, 0.0, 30.0, 10.0), r(100.0, 0.0, 110.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (0.0, 0.0), (30.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn a8_distribute_vertical_ties_break_by_input_index() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(0.0, 0.0, 10.0, 20.0), r(0.0, 100.0, 10.0, 110.0)];
    assert_eq!(distribute(&boxes, Axis::Vertical), vec![(0.0, 0.0), (0.0, 45.0), (0.0, 0.0)]);
}

#[test]
fn a9_distribute_gap_uses_middle_widths_and_can_be_negative() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(5.0, 0.0, 15.0, 10.0), r(12.0, 0.0, 22.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (1.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn a10_distribute_vertical_uses_heights_and_leaves_outer_boxes() {
    let boxes = [r(0.0, 0.0, 100.0, 10.0), r(0.0, 20.0, 5.0, 30.0), r(0.0, 100.0, 100.0, 120.0)];
    assert_eq!(distribute(&boxes, Axis::Vertical), vec![(0.0, 0.0), (0.0, 30.0), (0.0, 0.0)]);
}

#[test]
fn a11_space_fewer_than_two_finite_boxes_do_not_move() {
    let one = [r(10.0, 10.0, 20.0, 20.0)];
    assert_eq!(space(&one, Axis::Horizontal, 5.0), vec![(0.0, 0.0)]);
    let ignored = [r(f64::NAN, 0.0, 10.0, 10.0), r(10.0, 10.0, 20.0, 20.0)];
    assert_eq!(space(&ignored, Axis::Vertical, 5.0), vec![(0.0, 0.0), (0.0, 0.0)]);
    let empty: [Rect; 0] = [];
    assert!(space(&empty, Axis::Horizontal, 5.0).is_empty());
}

#[test]
fn a11_space_orders_like_distribute_and_breaks_ties_by_input_index() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(0.0, 0.0, 20.0, 10.0), r(100.0, 0.0, 110.0, 10.0)];
    assert_eq!(space(&boxes, Axis::Horizontal, 10.0), vec![(0.0, 0.0), (20.0, 0.0), (-50.0, 0.0)]);
}

#[test]
fn a12_space_nonfinite_gap_counts_as_zero() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    let expected = vec![(0.0, 0.0), (-10.0, 0.0)];
    assert_eq!(space(&boxes, Axis::Horizontal, f64::NAN), expected);
    assert_eq!(space(&boxes, Axis::Horizontal, f64::INFINITY), vec![(0.0, 0.0), (-10.0, 0.0)]);
    assert_eq!(space(&boxes, Axis::Horizontal, f64::NEG_INFINITY), vec![(0.0, 0.0), (-10.0, 0.0)]);
}

#[test]
fn a12_space_negative_gap_is_kept() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    assert_eq!(space(&boxes, Axis::Horizontal, -5.0), vec![(0.0, 0.0), (-15.0, 0.0)]);
}

#[test]
fn a13_space_moves_each_box_after_previous_new_end_horizontally() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(100.0, 0.0, 110.0, 10.0), r(200.0, 0.0, 220.0, 10.0)];
    assert_eq!(space(&boxes, Axis::Horizontal, 10.0), vec![(0.0, 0.0), (-80.0, 0.0), (-160.0, 0.0)]);
}

#[test]
fn a13_space_moves_each_box_after_previous_new_end_vertically() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(0.0, 50.0, 10.0, 60.0), r(0.0, 100.0, 10.0, 130.0)];
    assert_eq!(space(&boxes, Axis::Vertical, 10.0), vec![(0.0, 0.0), (0.0, -30.0), (0.0, -60.0)]);
}

#[test]
fn a13_space_ignores_nonfinite_and_keeps_output_order() {
    let boxes = [r(100.0, 0.0, 110.0, 10.0), r(f64::NAN, 0.0, 10.0, 10.0), r(0.0, 0.0, 10.0, 10.0)];
    assert_eq!(space(&boxes, Axis::Horizontal, 10.0), vec![(-80.0, 0.0), (0.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn a14_does_not_round_moves() {
    let boxes = [r(0.0, 0.0, 0.5, 1.0), r(2.0, 0.0, 2.75, 1.0), r(10.0, 0.0, 10.5, 1.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (2.875, 0.0), (0.0, 0.0)]);
}

#[test]
fn a15_odd_inputs_never_panic_and_keep_length() {
    let boxes = [
        r(f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0),
        r(10.0, 10.0, 0.0, 0.0),
        r(5.0, 5.0, 5.0, 5.0),
        r(-1.0e300, -1.0e300, 1.0e300, 1.0e300),
        r(0.0, 0.0, 1.0, 1.0),
        r(2.0, 2.0, 3.0, 3.0),
    ];
    let alignments = [Align::Left, Align::CenterX, Align::Right, Align::Top, Align::CenterY, Align::Bottom];
    for &to in &alignments {
        assert_eq!(align(&boxes, to, None).len(), boxes.len());
        let within = Some(r(0.0, 0.0, 100.0, 100.0));
        assert_eq!(align(&boxes, to, within).len(), boxes.len());
    }
    let axes = [Axis::Horizontal, Axis::Vertical];
    for &axis in &axes {
        assert_eq!(distribute(&boxes, axis).len(), boxes.len());
        assert_eq!(space(&boxes, axis, 0.0).len(), boxes.len());
        assert_eq!(space(&boxes, axis, f64::NAN).len(), boxes.len());
        assert_eq!(space(&boxes, axis, f64::INFINITY).len(), boxes.len());
    }
    let empty: [Rect; 0] = [];
    assert!(align(&empty, Align::Left, None).is_empty());
    assert!(distribute(&empty, Axis::Horizontal).is_empty());
    assert!(space(&empty, Axis::Vertical, 10.0).is_empty());
}

#[test]
fn worked_example_01_align_left_without_within() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 20.0, 30.0, 40.0), r(40.0, 50.0, 60.0, 60.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(0.0, 0.0), (-20.0, 0.0), (-40.0, 0.0)]);
}

#[test]
fn worked_example_02_align_center_x_without_within() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 20.0, 30.0, 40.0), r(40.0, 50.0, 60.0, 60.0)];
    assert_eq!(align(&boxes, Align::CenterX, None), vec![(25.0, 0.0), (5.0, 0.0), (-20.0, 0.0)]);
}

#[test]
fn worked_example_03_align_right_without_within() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 20.0, 30.0, 40.0), r(40.0, 50.0, 60.0, 60.0)];
    assert_eq!(align(&boxes, Align::Right, None), vec![(50.0, 0.0), (30.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_04_align_top_without_within() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 20.0, 30.0, 40.0), r(40.0, 50.0, 60.0, 60.0)];
    assert_eq!(align(&boxes, Align::Top, None), vec![(0.0, 0.0), (0.0, -20.0), (0.0, -50.0)]);
}

#[test]
fn worked_example_05_align_center_y_without_within() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 20.0, 30.0, 40.0), r(40.0, 50.0, 60.0, 60.0)];
    assert_eq!(align(&boxes, Align::CenterY, None), vec![(0.0, 25.0), (0.0, 0.0), (0.0, -25.0)]);
}

#[test]
fn worked_example_06_align_bottom_without_within() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 20.0, 30.0, 40.0), r(40.0, 50.0, 60.0, 60.0)];
    assert_eq!(align(&boxes, Align::Bottom, None), vec![(0.0, 50.0), (0.0, 20.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_07_align_left_within() {
    let boxes = [r(10.0, 10.0, 20.0, 20.0), r(30.0, 40.0, 40.0, 50.0)];
    let within = Some(r(100.0, 0.0, 200.0, 100.0));
    assert_eq!(align(&boxes, Align::Left, within), vec![(90.0, 0.0), (70.0, 0.0)]);
}

#[test]
fn worked_example_08_align_center_y_within() {
    let boxes = [r(0.0, 10.0, 10.0, 20.0), r(20.0, 30.0, 30.0, 50.0)];
    let within = Some(r(0.0, 100.0, 10.0, 200.0));
    assert_eq!(align(&boxes, Align::CenterY, within), vec![(0.0, 135.0), (0.0, 110.0)]);
}

#[test]
fn worked_example_09_one_box_without_within() {
    let boxes = [r(5.0, 6.0, 15.0, 26.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(0.0, 0.0)]);
}

#[test]
fn worked_example_10_inverted_box() {
    let boxes = [r(30.0, 5.0, 10.0, 15.0), r(0.0, 0.0, 5.0, 5.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(-10.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_11_nan_box_ignored() {
    let boxes = [r(f64::NAN, 0.0, 10.0, 10.0), r(5.0, 0.0, 15.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(0.0, 0.0), (0.0, 0.0), (-15.0, 0.0)]);
}

#[test]
fn worked_example_12_empty_input() {
    let empty: [Rect; 0] = [];
    assert!(align(&empty, Align::Left, None).is_empty());
}

#[test]
fn worked_example_13_infinite_box_coordinate_ignored() {
    let boxes = [r(5.0, 0.0, 15.0, 10.0), r(f64::NEG_INFINITY, 0.0, 10.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    assert_eq!(align(&boxes, Align::Left, None), vec![(0.0, 0.0), (0.0, 0.0), (-15.0, 0.0)]);
}

#[test]
fn worked_example_14_infinite_within_counts_as_absent() {
    let boxes = [r(5.0, 0.0, 15.0, 10.0), r(20.0, 0.0, 30.0, 10.0)];
    let within = Some(r(f64::INFINITY, 0.0, 0.0, 10.0));
    assert_eq!(align(&boxes, Align::Left, within), vec![(0.0, 0.0), (-15.0, 0.0)]);
}

#[test]
fn worked_example_15_distribute_three_uneven_horizontal() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(20.0, 0.0, 30.0, 10.0), r(100.0, 0.0, 110.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (30.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_16_distribute_four_uneven_horizontal() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(22.0, 0.0, 32.0, 10.0), r(70.0, 0.0, 90.0, 10.0), r(100.0, 0.0, 110.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (8.0, 0.0), (-10.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_17_distribute_three_uneven_vertical() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(0.0, 20.0, 10.0, 30.0), r(0.0, 100.0, 10.0, 110.0)];
    assert_eq!(distribute(&boxes, Axis::Vertical), vec![(0.0, 0.0), (0.0, 30.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_18_distribute_four_uneven_vertical() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(0.0, 22.0, 10.0, 32.0), r(0.0, 70.0, 10.0, 90.0), r(0.0, 100.0, 10.0, 110.0)];
    assert_eq!(distribute(&boxes, Axis::Vertical), vec![(0.0, 0.0), (0.0, 8.0), (0.0, -10.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_19_distribute_overlap_negative_gap() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(5.0, 0.0, 15.0, 10.0), r(12.0, 0.0, 22.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (1.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_20_distribute_same_x0_tie() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(0.0, 0.0, 20.0, 10.0), r(100.0, 0.0, 110.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (45.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_21_distribute_two_boxes_zero() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(50.0, 0.0, 60.0, 10.0)];
    assert_eq!(distribute(&boxes, Axis::Horizontal), vec![(0.0, 0.0), (0.0, 0.0)]);
}

#[test]
fn worked_example_22_space_gap_ten() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(100.0, 0.0, 110.0, 10.0), r(200.0, 0.0, 220.0, 10.0)];
    assert_eq!(space(&boxes, Axis::Horizontal, 10.0), vec![(0.0, 0.0), (-80.0, 0.0), (-160.0, 0.0)]);
}

#[test]
fn worked_example_23_space_gap_nan() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(100.0, 0.0, 110.0, 10.0), r(200.0, 0.0, 220.0, 10.0)];
    assert_eq!(space(&boxes, Axis::Horizontal, f64::NAN), vec![(0.0, 0.0), (-90.0, 0.0), (-180.0, 0.0)]);
}

#[test]
fn worked_example_24_space_vertical_gap_ten() {
    let boxes = [r(0.0, 0.0, 10.0, 10.0), r(0.0, 50.0, 10.0, 60.0), r(0.0, 100.0, 10.0, 130.0)];
    assert_eq!(space(&boxes, Axis::Vertical, 10.0), vec![(0.0, 0.0), (0.0, -30.0), (0.0, -60.0)]);
}
