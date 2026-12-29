//! Integration tests for `hs_layout::solver` (the Crew's `flow` module), written from the contract alone.

use hs_layout::solver::{Container, CrossAlign, Direction, FlowResult, Item, MainAlign, flow};

fn it(w: f64, h: f64) -> Item {
    Item { width: w, height: h, fill_width: false, fill_height: false }
}
fn fw(w: f64, h: f64) -> Item {
    Item { width: w, height: h, fill_width: true, fill_height: false }
}
fn fh(w: f64, h: f64) -> Item {
    Item { width: w, height: h, fill_width: false, fill_height: true }
}
fn row(w: Option<f64>, h: Option<f64>) -> Container {
    Container {
        direction: Direction::Row,
        width: w,
        height: h,
        padding: [0.0; 4],
        gap: 0.0,
        main_align: MainAlign::Start,
        cross_align: CrossAlign::Start,
        wrap: false,
    }
}
fn col(w: Option<f64>, h: Option<f64>) -> Container {
    Container { direction: Direction::Column, ..row(w, h) }
}
fn ck(g: &FlowResult, w: &[(f64, f64, f64, f64)], ww: f64, wh: f64) {
    assert_eq!(g.items.len(), w.len(), "placement count");
    for (i, (a, b)) in g.items.iter().zip(w.iter()).enumerate() {
        let ok = (a.x - b.0).abs() < 1e-9 && (a.y - b.1).abs() < 1e-9 && (a.width - b.2).abs() < 1e-9 && (a.height - b.3).abs() < 1e-9;
        assert!(ok, "item {i}: got ({}, {}, {}, {}) want {:?}", a.x, a.y, a.width, a.height, b);
    }
    assert!((g.width - ww).abs() < 1e-9, "width {} want {}", g.width, ww);
    assert!((g.height - wh).abs() < 1e-9, "height {} want {}", g.height, wh);
}

#[test]
fn rule_s1_sanitize_nan_infinite_negative_to_zero() {
    let mut c = row(None, None);
    c.padding = [f64::NAN, -1.0, f64::INFINITY, 2.0];
    c.gap = f64::NAN;
    let out = flow(&c, &[it(10.0, 10.0)]);
    ck(&out, &[(2.0, 0.0, 10.0, 10.0)], 12.0, 10.0);
}

#[test]
fn rule_s1_keeps_finite_non_negative_values() {
    let mut c = row(None, None);
    c.padding = [1.0, 2.0, 3.0, 4.0];
    c.gap = 5.0;
    let out = flow(&c, &[it(10.0, 10.0), it(10.0, 10.0)]);
    ck(&out, &[(4.0, 1.0, 10.0, 10.0), (19.0, 1.0, 10.0, 10.0)], 31.0, 14.0);
}

#[test]
fn rule_s2_items_sanitized_but_fill_flags_survive() {
    let c = row(Some(100.0), Some(20.0));
    let out = flow(&c, &[Item { width: f64::NAN, height: 20.0, fill_width: true, fill_height: false }]);
    ck(&out, &[(0.0, 0.0, 100.0, 20.0)], 100.0, 20.0);
}

#[test]
fn rule_s2_container_sides_are_sanitized() {
    let c = row(Some(f64::NAN), Some(f64::INFINITY));
    let out = flow(&c, &[it(10.0, 10.0)]);
    ck(&out, &[(0.0, 0.0, 10.0, 10.0)], 0.0, 0.0);
}

#[test]
fn rule_s3_inner_box_subtracts_padding() {
    let mut c = row(Some(100.0), Some(20.0));
    c.padding = [0.0, 10.0, 0.0, 10.0];
    c.wrap = true;
    let out = flow(&c, &[it(40.0, 10.0), it(40.0, 10.0), it(40.0, 10.0)]);
    ck(&out, &[(10.0, 0.0, 40.0, 10.0), (50.0, 0.0, 40.0, 10.0), (10.0, 10.0, 40.0, 10.0)], 100.0, 20.0);
}

#[test]
fn rule_a1_row_main_axis_is_x() {
    let mut c = row(Some(100.0), Some(100.0));
    c.gap = 10.0;
    c.main_align = MainAlign::End;
    let out = flow(&c, &[it(20.0, 30.0), it(20.0, 30.0)]);
    ck(&out, &[(50.0, 0.0, 20.0, 30.0), (80.0, 0.0, 20.0, 30.0)], 100.0, 100.0);
}

#[test]
fn rule_a1_column_main_axis_is_y() {
    let mut c = col(Some(100.0), Some(100.0));
    c.gap = 10.0;
    c.main_align = MainAlign::End;
    let out = flow(&c, &[it(30.0, 20.0), it(30.0, 20.0)]);
    ck(&out, &[(0.0, 50.0, 30.0, 20.0), (0.0, 80.0, 30.0, 20.0)], 100.0, 100.0);
}

#[test]
fn rule_a2_row_cross_fill_is_fill_height() {
    let c = row(Some(100.0), Some(100.0));
    let out = flow(&c, &[fh(20.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 20.0, 100.0)], 100.0, 100.0);
}

#[test]
fn rule_a2_column_cross_fill_is_fill_width() {
    let c = col(Some(100.0), Some(100.0));
    let out = flow(&c, &[fw(20.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 100.0, 20.0)], 100.0, 100.0);
}

#[test]
fn rule_h1_hugged_main_and_cross_sides() {
    let mut c = row(None, None);
    c.padding = [2.0, 3.0, 4.0, 5.0];
    c.gap = 7.0;
    let out = flow(&c, &[it(10.0, 20.0), it(15.0, 25.0)]);
    ck(&out, &[(5.0, 2.0, 10.0, 20.0), (22.0, 2.0, 15.0, 25.0)], 40.0, 31.0);
}

#[test]
fn rule_h1_hugged_sides_with_no_items_are_padding_only() {
    let mut c = row(None, None);
    c.padding = [1.0, 2.0, 3.0, 4.0];
    c.gap = 10.0;
    let out = flow(&c, &[]);
    ck(&out, &[], 6.0, 4.0);
}

#[test]
fn rule_h2_hugged_cross_side_stacks_every_line() {
    let mut c = row(Some(100.0), None);
    c.padding = [1.0, 2.0, 3.0, 4.0];
    c.gap = 10.0;
    c.wrap = true;
    let out = flow(&c, &[it(40.0, 20.0), it(40.0, 20.0), it(40.0, 20.0)]);
    ck(&out, &[(4.0, 1.0, 40.0, 20.0), (54.0, 1.0, 40.0, 20.0), (4.0, 31.0, 40.0, 20.0)], 100.0, 54.0);
}

#[test]
fn rule_f1_free_main_space_may_be_negative() {
    let mut c = row(Some(100.0), Some(20.0));
    c.gap = 10.0;
    let out = flow(&c, &[it(60.0, 20.0), it(60.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 60.0, 20.0), (70.0, 0.0, 60.0, 20.0)], 100.0, 20.0);
}

#[test]
fn rule_f2_main_fill_shares_positive_free_space() {
    let c = row(Some(200.0), Some(20.0));
    let out = flow(&c, &[it(20.0, 20.0), fw(0.0, 20.0), fw(0.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 20.0, 20.0), (20.0, 0.0, 90.0, 20.0), (110.0, 0.0, 90.0, 20.0)], 200.0, 20.0);
}

#[test]
fn rule_f2_main_fill_keeps_own_size_when_free_not_positive() {
    let mut c = row(Some(100.0), Some(20.0));
    c.gap = 10.0;
    let out = flow(&c, &[it(60.0, 20.0), fw(60.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 60.0, 20.0), (70.0, 0.0, 60.0, 20.0)], 100.0, 20.0);
}

#[test]
fn rule_f3_main_alignment_offsets() {
    let base = || {
        let mut c = row(Some(200.0), Some(100.0));
        c.padding = [5.0; 4];
        c.gap = 10.0;
        c
    };
    let items = [it(20.0, 10.0), it(20.0, 10.0), it(20.0, 10.0)];
    let out = flow(&base(), &items);
    ck(&out, &[(5.0, 5.0, 20.0, 10.0), (35.0, 5.0, 20.0, 10.0), (65.0, 5.0, 20.0, 10.0)], 200.0, 100.0);
    let mut c = base();
    c.main_align = MainAlign::Center;
    let out = flow(&c, &items);
    ck(&out, &[(60.0, 5.0, 20.0, 10.0), (90.0, 5.0, 20.0, 10.0), (120.0, 5.0, 20.0, 10.0)], 200.0, 100.0);
    let mut c = base();
    c.main_align = MainAlign::End;
    let out = flow(&c, &items);
    ck(&out, &[(115.0, 5.0, 20.0, 10.0), (145.0, 5.0, 20.0, 10.0), (175.0, 5.0, 20.0, 10.0)], 200.0, 100.0);
    let mut c = base();
    c.main_align = MainAlign::SpaceBetween;
    let out = flow(&c, &items);
    ck(&out, &[(5.0, 5.0, 20.0, 10.0), (90.0, 5.0, 20.0, 10.0), (175.0, 5.0, 20.0, 10.0)], 200.0, 100.0);
}

#[test]
fn rule_f3_space_between_with_one_item_is_start() {
    let mut c = row(Some(100.0), Some(20.0));
    c.gap = 10.0;
    c.main_align = MainAlign::SpaceBetween;
    let out = flow(&c, &[it(20.0, 10.0)]);
    ck(&out, &[(0.0, 0.0, 20.0, 10.0)], 100.0, 20.0);
}

#[test]
fn rule_l1_no_wrap_puts_every_item_on_one_line() {
    let c = row(Some(100.0), Some(20.0));
    let out = flow(&c, &[it(60.0, 10.0), it(60.0, 10.0), it(60.0, 10.0)]);
    ck(&out, &[(0.0, 0.0, 60.0, 10.0), (60.0, 0.0, 60.0, 10.0), (120.0, 0.0, 60.0, 10.0)], 100.0, 20.0);
}

#[test]
fn rule_w1_wrap_ignored_when_main_side_hugs() {
    let mut c = row(None, Some(20.0));
    c.gap = 10.0;
    c.wrap = true;
    let out = flow(&c, &[it(40.0, 10.0), it(40.0, 10.0), it(40.0, 10.0)]);
    ck(&out, &[(0.0, 0.0, 40.0, 10.0), (50.0, 0.0, 40.0, 10.0), (100.0, 0.0, 40.0, 10.0)], 140.0, 20.0);
}

#[test]
fn rule_w2_lines_break_when_next_item_would_end_past_inner_size() {
    let mut c = row(Some(100.0), Some(20.0));
    c.gap = 10.0;
    c.wrap = true;
    let out = flow(&c, &[it(40.0, 20.0); 5]);
    ck(
        &out,
        &[(0.0, 0.0, 40.0, 20.0), (50.0, 0.0, 40.0, 20.0), (0.0, 30.0, 40.0, 20.0), (50.0, 30.0, 40.0, 20.0), (0.0, 60.0, 40.0, 20.0)],
        100.0,
        20.0,
    );
}

#[test]
fn rule_w2_first_item_of_a_line_always_goes_on_it() {
    let mut c = row(Some(50.0), Some(20.0));
    c.wrap = true;
    let out = flow(&c, &[it(80.0, 10.0), it(10.0, 10.0)]);
    ck(&out, &[(0.0, 0.0, 80.0, 10.0), (0.0, 10.0, 10.0, 10.0)], 50.0, 20.0);
}

#[test]
fn rule_c1_line_cross_size_is_inner_cross_when_fixed() {
    let mut c = row(Some(100.0), Some(60.0));
    c.cross_align = CrossAlign::Center;
    let out = flow(&c, &[it(20.0, 20.0)]);
    ck(&out, &[(0.0, 20.0, 20.0, 20.0)], 100.0, 60.0);
}

#[test]
fn rule_c1_line_cross_size_is_largest_item_when_hugging() {
    let c = row(Some(100.0), None);
    let out = flow(&c, &[it(20.0, 20.0), it(20.0, 40.0)]);
    ck(&out, &[(0.0, 0.0, 20.0, 20.0), (20.0, 0.0, 20.0, 40.0)], 100.0, 40.0);
}

#[test]
fn rule_c2_each_wrapped_line_uses_its_own_largest_item() {
    let mut c = row(Some(100.0), None);
    c.wrap = true;
    let out = flow(&c, &[it(60.0, 10.0), it(60.0, 30.0), it(60.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 60.0, 10.0), (0.0, 10.0, 60.0, 30.0), (0.0, 40.0, 60.0, 20.0)], 100.0, 60.0);
}

#[test]
fn rule_c3_lines_are_stacked_with_the_gap() {
    let mut c = row(Some(100.0), None);
    c.gap = 5.0;
    c.wrap = true;
    let out = flow(&c, &[it(60.0, 10.0), it(60.0, 20.0), it(60.0, 30.0)]);
    ck(&out, &[(0.0, 0.0, 60.0, 10.0), (0.0, 15.0, 60.0, 20.0), (0.0, 40.0, 60.0, 30.0)], 100.0, 70.0);
}

#[test]
fn rule_c4_cross_stretch_gives_every_item_the_line_size() {
    let mut c = row(Some(100.0), Some(60.0));
    c.cross_align = CrossAlign::Stretch;
    let out = flow(&c, &[it(20.0, 20.0), it(20.0, 30.0)]);
    ck(&out, &[(0.0, 0.0, 20.0, 60.0), (20.0, 0.0, 20.0, 60.0)], 100.0, 60.0);
}

#[test]
fn rule_c4_cross_center_and_end_offsets() {
    let mut c = row(Some(100.0), Some(60.0));
    c.cross_align = CrossAlign::Center;
    let out = flow(&c, &[it(20.0, 20.0)]);
    ck(&out, &[(0.0, 20.0, 20.0, 20.0)], 100.0, 60.0);
    let mut c = row(Some(100.0), Some(60.0));
    c.cross_align = CrossAlign::End;
    let out = flow(&c, &[it(20.0, 20.0)]);
    ck(&out, &[(0.0, 40.0, 20.0, 20.0)], 100.0, 60.0);
}

#[test]
fn rule_c4_cross_filling_item_sits_at_the_line_start() {
    let mut c = row(Some(100.0), Some(60.0));
    c.cross_align = CrossAlign::End;
    let out = flow(&c, &[fh(20.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 20.0, 60.0)], 100.0, 60.0);
}

#[test]
fn rule_p1_placements_are_relative_to_the_container_top_left() {
    let mut c = row(None, None);
    c.padding = [1.0, 2.0, 3.0, 4.0];
    let out = flow(&c, &[it(10.0, 10.0), it(20.0, 20.0)]);
    ck(&out, &[(4.0, 1.0, 10.0, 10.0), (14.0, 1.0, 20.0, 20.0)], 36.0, 24.0);
}

#[test]
fn worked_example_01_row_start() {
    let mut c = row(Some(200.0), Some(100.0));
    c.padding = [5.0; 4];
    c.gap = 10.0;
    let out = flow(&c, &[it(20.0, 10.0); 3]);
    ck(&out, &[(5.0, 5.0, 20.0, 10.0), (35.0, 5.0, 20.0, 10.0), (65.0, 5.0, 20.0, 10.0)], 200.0, 100.0);
}

#[test]
fn worked_example_02_row_center() {
    let mut c = row(Some(200.0), Some(100.0));
    c.padding = [5.0; 4];
    c.gap = 10.0;
    c.main_align = MainAlign::Center;
    let out = flow(&c, &[it(20.0, 10.0); 3]);
    ck(&out, &[(60.0, 5.0, 20.0, 10.0), (90.0, 5.0, 20.0, 10.0), (120.0, 5.0, 20.0, 10.0)], 200.0, 100.0);
}

#[test]
fn worked_example_03_row_end() {
    let mut c = row(Some(200.0), Some(100.0));
    c.padding = [5.0; 4];
    c.gap = 10.0;
    c.main_align = MainAlign::End;
    let out = flow(&c, &[it(20.0, 10.0); 3]);
    ck(&out, &[(115.0, 5.0, 20.0, 10.0), (145.0, 5.0, 20.0, 10.0), (175.0, 5.0, 20.0, 10.0)], 200.0, 100.0);
}

#[test]
fn worked_example_04_row_space_between() {
    let mut c = row(Some(200.0), Some(100.0));
    c.padding = [5.0; 4];
    c.gap = 10.0;
    c.main_align = MainAlign::SpaceBetween;
    let out = flow(&c, &[it(20.0, 10.0); 3]);
    ck(&out, &[(5.0, 5.0, 20.0, 10.0), (90.0, 5.0, 20.0, 10.0), (175.0, 5.0, 20.0, 10.0)], 200.0, 100.0);
}

#[test]
fn worked_example_05_column_stretch() {
    let mut c = col(Some(100.0), Some(200.0));
    c.gap = 10.0;
    c.cross_align = CrossAlign::Stretch;
    let out = flow(&c, &[it(30.0, 20.0), it(50.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 100.0, 20.0), (0.0, 30.0, 100.0, 20.0)], 100.0, 200.0);
}

#[test]
fn worked_example_06_one_main_fill_item() {
    let mut c = row(Some(100.0), Some(50.0));
    c.gap = 10.0;
    let out = flow(&c, &[it(20.0, 20.0), fw(0.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 20.0, 20.0), (30.0, 0.0, 70.0, 20.0)], 100.0, 50.0);
}

#[test]
fn worked_example_07_two_main_fill_items() {
    let mut c = row(Some(200.0), Some(40.0));
    c.gap = 10.0;
    let out = flow(&c, &[it(20.0, 20.0), fw(0.0, 20.0), fw(0.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 20.0, 20.0), (30.0, 0.0, 80.0, 20.0), (120.0, 0.0, 80.0, 20.0)], 200.0, 40.0);
}

#[test]
fn worked_example_08_row_hug_hug() {
    let mut c = row(None, None);
    c.padding = [1.0, 2.0, 3.0, 4.0];
    c.gap = 10.0;
    let out = flow(&c, &[it(20.0, 10.0), it(30.0, 15.0)]);
    ck(&out, &[(4.0, 1.0, 20.0, 10.0), (34.0, 1.0, 30.0, 15.0)], 66.0, 19.0);
}

#[test]
fn worked_example_09_column_hug_hug() {
    let mut c = col(None, None);
    c.padding = [1.0, 2.0, 3.0, 4.0];
    c.gap = 5.0;
    let out = flow(&c, &[it(20.0, 10.0), it(30.0, 15.0)]);
    ck(&out, &[(4.0, 1.0, 20.0, 10.0), (4.0, 16.0, 30.0, 15.0)], 36.0, 34.0);
}

#[test]
fn worked_example_10_negative_free_space() {
    let mut c = row(Some(100.0), Some(20.0));
    c.gap = 10.0;
    let out = flow(&c, &[it(60.0, 20.0), fw(60.0, 20.0)]);
    ck(&out, &[(0.0, 0.0, 60.0, 20.0), (70.0, 0.0, 60.0, 20.0)], 100.0, 20.0);
}

#[test]
fn worked_example_11_cross_fill_with_center() {
    // Row w 100 h 60, pad 0, gap 0, Center/Center, one fill_height 40x20.
    // main free = 100 - 40 = 60, Center -> x = 30; cross fill -> height 60, y = 0.
    let mut c = row(Some(100.0), Some(60.0));
    c.main_align = MainAlign::Center;
    c.cross_align = CrossAlign::Center;
    let out = flow(&c, &[fh(40.0, 20.0)]);
    ck(&out, &[(30.0, 0.0, 40.0, 60.0)], 100.0, 60.0);
}

#[test]
fn worked_example_12_wrapped_row_hug_cross() {
    let mut c = row(Some(100.0), None);
    c.gap = 10.0;
    c.wrap = true;
    let out = flow(&c, &[it(40.0, 20.0); 5]);
    ck(
        &out,
        &[(0.0, 0.0, 40.0, 20.0), (50.0, 0.0, 40.0, 20.0), (0.0, 30.0, 40.0, 20.0), (50.0, 30.0, 40.0, 20.0), (0.0, 60.0, 40.0, 20.0)],
        100.0,
        80.0,
    );
}

#[test]
fn worked_example_13_no_items() {
    let mut c = row(None, None);
    c.padding = [5.0; 4];
    c.gap = 10.0;
    let out = flow(&c, &[]);
    ck(&out, &[], 10.0, 10.0);
}

#[test]
fn worked_example_14_nan_everywhere() {
    let mut c = row(None, None);
    c.padding = [f64::NAN, -1.0, f64::INFINITY, 2.0];
    c.gap = f64::NAN;
    let out = flow(&c, &[it(f64::NAN, -5.0)]);
    ck(&out, &[(2.0, 0.0, 0.0, 0.0)], 2.0, 0.0);
}

#[test]
fn worked_example_15_space_between_single_item() {
    let mut c = row(Some(100.0), Some(20.0));
    c.gap = 10.0;
    c.main_align = MainAlign::SpaceBetween;
    let out = flow(&c, &[it(20.0, 10.0)]);
    ck(&out, &[(0.0, 0.0, 20.0, 10.0)], 100.0, 20.0);
}

#[test]
fn worked_example_16_column_end_center() {
    let mut c = col(Some(50.0), Some(100.0));
    c.padding = [10.0; 4];
    c.gap = 10.0;
    c.main_align = MainAlign::End;
    c.cross_align = CrossAlign::Center;
    let out = flow(&c, &[it(20.0, 10.0), it(20.0, 10.0)]);
    ck(&out, &[(15.0, 60.0, 20.0, 10.0), (15.0, 80.0, 20.0, 10.0)], 50.0, 100.0);
}

#[test]
fn never_panics_on_nan_infinite_negative_and_empty_input() {
    let mut c = row(Some(f64::NAN), Some(f64::NEG_INFINITY));
    c.padding = [f64::NAN, f64::INFINITY, -3.0, f64::NEG_INFINITY];
    c.gap = f64::INFINITY;
    c.wrap = true;
    c.main_align = MainAlign::SpaceBetween;
    c.cross_align = CrossAlign::Stretch;
    let items = [it(f64::NAN, f64::INFINITY), it(-1.0, f64::NAN), fw(f64::INFINITY, -2.0), fh(0.0, 0.0)];
    let out = flow(&c, &items);
    assert_eq!(out.items.len(), items.len());
    let empty = flow(&c, &[]);
    assert_eq!(empty.items.len(), 0);
    let mut d = col(None, None);
    d.wrap = true;
    d.gap = f64::NAN;
    let out = flow(&d, &[it(f64::NAN, f64::NAN)]);
    assert_eq!(out.items.len(), 1);
    assert!(out.width >= 0.0 && out.height >= 0.0);
}
