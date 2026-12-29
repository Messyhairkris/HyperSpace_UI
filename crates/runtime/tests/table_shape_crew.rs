//! Tests for hs_runtime::table_shape written from its contract alone (Qwen, of the Crew).
#![allow(clippy::float_cmp)]

use hs_runtime::table_shape::{Column, Kind, date, day_first, names, number, shape, yes_no};

fn row(cells: &[&str]) -> Vec<String> {
    cells.iter().map(|s| (*s).to_string()).collect()
}

fn col(name: &str, kind: Kind, filled: usize, odd: &[usize]) -> Column {
    Column { name: name.to_string(), kind, filled, odd: odd.to_vec() }
}

#[test]
fn rule_a1_number_sign_and_parentheses() {
    assert_eq!(number("(12)"), Some(-12.0));
    assert_eq!(number("( $ 5 )"), Some(-5.0));
    assert_eq!(number("  (12)  "), Some(-12.0));
    assert_eq!(number("+5"), Some(5.0));
    assert_eq!(number("-5"), Some(-5.0));
}

#[test]
fn rule_a1_number_zero_never_negative() {
    assert_eq!(number("-0"), Some(0.0));
    assert!(!number("-0").unwrap().is_sign_negative());
    assert_eq!(number("0"), Some(0.0));
    assert!(!number("0").unwrap().is_sign_negative());
}

#[test]
fn rule_a2_number_currency_and_percent() {
    assert_eq!(number("$ 5"), Some(5.0));
    assert_eq!(number("5 \u{20AC}"), Some(5.0));
    assert_eq!(number("\u{A3}1,234.50"), Some(1234.5));
    assert_eq!(number("12.5%"), Some(0.125));
    assert_eq!(number("50%"), Some(0.5));
    assert_eq!(number("5 %"), Some(0.05));
}

#[test]
fn rule_a2_number_currency_both_sides_none() {
    assert_eq!(number("$5$"), None);
    assert_eq!(number("\u{20AC}5\u{20AC}"), None);
    assert_eq!(number("$5%"), Some(0.05));
}

#[test]
fn rule_a3_number_allowed_text() {
    assert_eq!(number(""), None);
    assert_eq!(number("   "), None);
    assert_eq!(number("abc"), None);
    assert_eq!(number("1e5"), None);
    assert_eq!(number("12a"), None);
    assert_eq!(number("1 000"), Some(1000.0));
    assert_eq!(number("1\u{A0}000"), None);
}

#[test]
fn rule_a4_number_grouping_space_apostrophe() {
    assert_eq!(number("1 000 000"), Some(1000000.0));
    assert_eq!(number("1'234.5"), Some(1234.5));
    assert_eq!(number("1'234'567"), Some(1234567.0));
    assert_eq!(number("1 23 456"), None);
    assert_eq!(number("1 234'567"), None);
    assert_eq!(number("1 234.5 6"), None);
}

#[test]
fn rule_a5_number_comma_and_dot() {
    assert_eq!(number("1,234.50"), Some(1234.5));
    assert_eq!(number("1.234,50"), Some(1234.5));
    assert_eq!(number("1,234"), Some(1234.0));
    assert_eq!(number("1,5"), Some(1.5));
    assert_eq!(number("1.234"), Some(1.234));
    assert_eq!(number("1,2345"), Some(1.2345));
    assert_eq!(number("0,5"), Some(0.5));
    assert_eq!(number("1,23,456"), None);
    assert_eq!(number("1.234.567"), Some(1234567.0));
    assert_eq!(number("1,234.5.6"), None);
}

#[test]
fn rule_a6_number_leading_zero() {
    assert_eq!(number("007"), None);
    assert_eq!(number("00"), None);
    assert_eq!(number("0"), Some(0.0));
    assert_eq!(number("0.5"), Some(0.5));
    assert_eq!(number("01"), None);
    assert_eq!(number("01,234"), None);
}

#[test]
fn rule_a7_number_value() {
    assert_eq!(number("-1.234,5"), Some(-1234.5));
    assert_eq!(number("($ 1,000)"), Some(-1000.0));
    assert_eq!(number("1,000%"), Some(10.0));
}

#[test]
fn rule_b1_yes_no() {
    assert_eq!(yes_no("Yes"), Some(true));
    assert_eq!(yes_no(" NO "), Some(false));
    assert_eq!(yes_no("1"), None);
    assert_eq!(yes_no("y"), Some(true));
    assert_eq!(yes_no("N"), Some(false));
    assert_eq!(yes_no("true"), Some(true));
    assert_eq!(yes_no("False"), Some(false));
    assert_eq!(yes_no("0"), None);
    assert_eq!(yes_no("maybe"), None);
    assert_eq!(yes_no(""), None);
}

#[test]
fn rule_c1_date_shape() {
    assert_eq!(date("2026-12/28", false), None);
    assert_eq!(date("2026.12.28", false), None);
    assert_eq!(date("2026-1-2", false), Some((2026, 1, 2)));
    assert_eq!(date("2026-12-280", false), None);
    assert_eq!(date("2026-12-28x", false), None);
    assert_eq!(date(" 2026-12-28 ", false), Some((2026, 12, 28)));
}

#[test]
fn rule_c2_date_year_first() {
    assert_eq!(date("2026-12-28", false), Some((2026, 12, 28)));
    assert_eq!(date("2026/12/28", false), Some((2026, 12, 28)));
    assert_eq!(date("2026.12.28", false), None);
    assert_eq!(date("2026-13-01", false), None);
}

#[test]
fn rule_c3_date_dots() {
    assert_eq!(date("28.12.2026", false), Some((2026, 12, 28)));
    assert_eq!(date("03.04.2026", true), Some((2026, 4, 3)));
    assert_eq!(date("03.04.2026", false), Some((2026, 4, 3)));
}

#[test]
fn rule_c4_date_slash_dash() {
    assert_eq!(date("28/12/2026", false), Some((2026, 12, 28)));
    assert_eq!(date("28-12-2026", true), Some((2026, 12, 28)));
    assert_eq!(date("03/04/2026", true), Some((2026, 4, 3)));
    assert_eq!(date("03/04/2026", false), Some((2026, 3, 4)));
    assert_eq!(date("03/25/2026", false), Some((2026, 3, 25)));
    assert_eq!(date("13/14/2026", false), None);
    assert_eq!(date("13/04/2026", true), Some((2026, 4, 13)));
    assert_eq!(date("13/14/26", false), None);
}

#[test]
fn rule_c5_date_time() {
    assert_eq!(date("2026-12-28T13:45:30.5Z", false), Some((2026, 12, 28)));
    assert_eq!(date("2026-12-28 13:45", false), Some((2026, 12, 28)));
    assert_eq!(date("2026-12-28 13:4", false), None);
    assert_eq!(date("2026-12-28t13:45", false), None);
    assert_eq!(date("2026-12-28 13:45:30", false), Some((2026, 12, 28)));
    assert_eq!(date("2026-12-28 13:45:30.123", false), Some((2026, 12, 28)));
}

#[test]
fn rule_c6_date_validity() {
    assert_eq!(date("29.02.2024", false), Some((2024, 2, 29)));
    assert_eq!(date("29.02.2023", false), None);
    assert_eq!(date("2000-02-29", false), Some((2000, 2, 29)));
    assert_eq!(date("1900-02-29", false), None);
    assert_eq!(date("0000-01-01", false), None);
    assert_eq!(date("2026-04-31", false), None);
    assert_eq!(date("2026-02-28", false), Some((2026, 2, 28)));
}

#[test]
fn rule_d1_names_normalization() {
    assert_eq!(names(&["  First   Name ", "Amount", ""]), vec!["First Name", "Amount", "Column 3"]);
    assert_eq!(names(&["", ""]), vec!["Column 1", "Column 2"]);
    assert_eq!(names(&["Column 1", ""]), vec!["Column 1", "Column 2"]);
    assert_eq!(names(&[]), Vec::<String>::new());
    assert_eq!(names(&["a\tb\n c"]), vec!["a b c"]);
}

#[test]
fn rule_d2_names_uniqueness() {
    assert_eq!(names(&["Name", "name", "NAME"]), vec!["Name", "name 2", "NAME 3"]);
    assert_eq!(names(&["A", "A", "A 2"]), vec!["A", "A 2", "A 2 2"]);
    assert_eq!(names(&["A 2", "A", "A 2"]), vec!["A 2", "A", "A 2 2"]);
}

#[test]
fn rule_e1_shape_width_and_cells() {
    let got = shape(&[row(&["A", "B", "C"]), row(&["1"]), row(&["2", "3"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("A", Kind::Whole, 2, &[]), col("B", Kind::Whole, 1, &[]), col("C", Kind::Empty, 0, &[]),]);
}

#[test]
fn rule_e1_shape_short_rows_blank_cells() {
    let got = shape(&[row(&["A", "B"]), row(&["1", "2"]), row(&["3"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("A", Kind::Whole, 2, &[]), col("B", Kind::Whole, 1, &[])]);
}

#[test]
fn rule_e2_shape_heading_search() {
    let got = shape(&[row(&["No", "Item"]), row(&["1", "Nut"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("No", Kind::Whole, 1, &[]), col("Item", Kind::Words, 1, &[])]);
}

#[test]
fn rule_e2_shape_heading_search_yes_no_row() {
    let got = shape(&[row(&["no", "y"]), row(&["yes", "n"])]);
    assert_eq!(got.heading, None);
    assert_eq!(got.first, 0);
    assert_eq!(got.columns, vec![col("Column 1", Kind::YesNo, 2, &[]), col("Column 2", Kind::YesNo, 2, &[]),]);
}

#[test]
fn rule_e2_shape_heading_search_title_skip() {
    let got = shape(&[
        row(&["Quarterly Report", ""]),
        row(&["", ""]),
        row(&["Region", "Code", "Total"]),
        row(&["North", "007", "10.5"]),
        row(&["South", "012", "20.0"]),
        row(&["", "", ""]),
    ]);
    assert_eq!(got.heading, Some(2));
    assert_eq!(got.first, 3);
    assert_eq!(got.columns, vec![col("Region", Kind::Words, 2, &[]), col("Code", Kind::Words, 2, &[]), col("Total", Kind::Number, 2, &[]),]);
}

#[test]
fn rule_e2_shape_heading_search_no_heading() {
    let got = shape(&[row(&["Ann", "5"]), row(&["Bob", "7"])]);
    assert_eq!(got.heading, None);
    assert_eq!(got.first, 0);
    assert_eq!(got.columns, vec![col("Column 1", Kind::Words, 2, &[]), col("Column 2", Kind::Whole, 2, &[]),]);
}

#[test]
fn rule_e3_shape_column_names() {
    let got = shape(&[row(&["Name", "Amount"]), row(&["Ann", "12.5"]), row(&["Bob", "3"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("Name", Kind::Words, 2, &[]), col("Amount", Kind::Number, 2, &[]),]);
}

#[test]
fn rule_e4_shape_data_rows_and_filled() {
    let mut rows: Vec<Vec<String>> = vec![row(&["Value"])];
    for i in 1..=19 {
        rows.push(row(&[i.to_string().as_str()]));
    }
    rows.push(row(&["1.5"]));
    rows.push(row(&["n/a"]));
    let got = shape(&rows);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("Value", Kind::Number, 21, &[21])]);
}

#[test]
fn rule_e4_shape_blank_rows_not_counted() {
    let got = shape(&[row(&["A"]), row(&["1"]), row(&[""]), row(&["2"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("A", Kind::Whole, 2, &[])]);
}

#[test]
fn rule_e5_shape_column_day_first() {
    let got = shape(&[row(&["When"]), row(&["03/04/2026"]), row(&["28/12/2026"]), row(&["31/12/2026"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("When", Kind::Date, 3, &[])]);
    let got2 = shape(&[row(&["When"]), row(&["03/04/2026"]), row(&["04/05/2026"])]);
    assert_eq!(got2.heading, Some(0));
    assert_eq!(got2.first, 1);
    assert_eq!(got2.columns, vec![col("When", Kind::Date, 2, &[])]);
}

#[test]
fn rule_e6_shape_kind_order_threshold() {
    let got = shape(&[row(&["Postcode"]), row(&["01234"]), row(&["02345"]), row(&["007"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("Postcode", Kind::Words, 3, &[])]);
}

#[test]
fn rule_e6_shape_kind_threshold_nine_in_ten() {
    let mut rows: Vec<Vec<String>> = vec![row(&["V"]), row(&["1.5"])];
    for i in 2..=9 {
        rows.push(row(&[i.to_string().as_str()]));
    }
    rows.push(row(&["x"]));
    let got = shape(&rows);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("V", Kind::Number, 10, &[10])]);
}

#[test]
fn rule_e6_shape_kind_threshold_eight_in_ten() {
    let mut rows: Vec<Vec<String>> = vec![row(&["V"]), row(&["1.5"])];
    for i in 2..=8 {
        rows.push(row(&[i.to_string().as_str()]));
    }
    rows.push(row(&["x"]));
    rows.push(row(&["y"]));
    let got = shape(&rows);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("V", Kind::Words, 10, &[])]);
}

#[test]
fn rule_e6_shape_kind_order_yes_no_date_number() {
    let got = shape(&[row(&["A", "B", "C"]), row(&["yes", "2026-12-28", "12.5"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("A", Kind::YesNo, 1, &[]), col("B", Kind::Date, 1, &[]), col("C", Kind::Number, 1, &[]),]);
}

#[test]
fn rule_e7_shape_whole_and_words() {
    let got = shape(&[row(&["Name", "Note"]), row(&["Ann", ""]), row(&["Bob", ""])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("Name", Kind::Words, 2, &[]), col("Note", Kind::Empty, 0, &[])]);
}

#[test]
fn rule_e7_shape_whole_vs_number() {
    let got = shape(&[row(&["A", "B"]), row(&["1", "1.5"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("A", Kind::Whole, 1, &[]), col("B", Kind::Number, 1, &[])]);
}

#[test]
fn rule_e7_shape_whole_percent_is_number() {
    let got = shape(&[row(&["A"]), row(&["50%"])]);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns, vec![col("A", Kind::Number, 1, &[])]);
}

#[test]
fn rule_e8_no_panics() {
    let got = shape(&[]);
    assert_eq!(got.heading, None);
    assert_eq!(got.first, 0);
    assert_eq!(got.columns, Vec::<Column>::new());
    assert_eq!(number("NaN"), None);
    assert_eq!(number("inf"), None);
    assert_eq!(number("-Infinity"), None);
    assert!(number("1234567890123456789012345678901234567890").is_some());
    assert_eq!(yes_no("NaN"), None);
    assert_eq!(date("NaN", false), None);
    assert_eq!(date("NaN", true), None);
    assert_eq!(names(&[]), Vec::<String>::new());
    assert_eq!(number("1\u{A0}000"), None);
    let got2 = shape(&[row(&["N\u{E9}ame"]), row(&["h\u{E9}llo"])]);
    assert_eq!(got2.heading, Some(0));
    assert_eq!(got2.first, 1);
    assert_eq!(got2.columns, vec![col("N\u{E9}ame", Kind::Words, 1, &[])]);
}

#[test]
fn rule_e8_no_panics_odd_lengths() {
    let got = shape(&[row(&["A"]), row(&["B", "C", "D"])]);
    assert_eq!(got.heading, Some(1));
    assert_eq!(got.first, 2);
    assert_eq!(got.columns, vec![col("B", Kind::Empty, 0, &[]), col("C", Kind::Empty, 0, &[]), col("D", Kind::Empty, 0, &[]),]);
    assert_eq!(number("()"), None);
    assert_eq!(number("("), None);
    assert_eq!(number(")"), None);
    assert_eq!(date("", false), None);
    assert_eq!(yes_no("   "), None);
}

// Added on landing: what a change to the module could have broken without a test noticing.

#[test]
fn the_twelfth_can_be_the_month_or_the_day() {
    assert_eq!(date("12/05/2026", false), Some((2026, 12, 5)));
    assert_eq!(date("12/05/2026", true), Some((2026, 5, 12)));
    assert_eq!(date("05/12/2026", false), Some((2026, 5, 12)));
    assert_eq!(date("05/12/2026", true), Some((2026, 12, 5)));
}

#[test]
fn a_time_has_two_digits_for_the_seconds() {
    assert_eq!(date("2026-12-28 13:45:3", false), None);
    assert_eq!(date("2026-12-28 13:45:", false), None);
}

#[test]
fn one_date_settles_the_order_for_its_column() {
    assert!(day_first(&["03/04/2026", "28/12/2026"]));
    assert!(day_first(&[" 28-12-2026 13:45 "]));
    assert!(!day_first(&["03/04/2026", "12/05/2026"]));
    assert!(!day_first(&["03/25/2026"]));
    assert!(!day_first(&["28.12.2026", "2026-12-28", "31/02/2026", "28/12", "words", ""]));
}

#[test]
fn a_date_is_one_either_way_round() {
    for (a, b) in (0..100).flat_map(|a| (0..100).map(move |b| (a, b))) {
        let text = format!("{a}/{b}/2026");
        assert_eq!(date(&text, true).is_some(), date(&text, false).is_some(), "{text}");
    }
}
