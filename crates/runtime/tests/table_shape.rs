//! The Crew's hidden tests for hs_runtime::table_shape (Gordon, as the PA), kept with the module.
#![allow(clippy::float_cmp)]

use hs_runtime::table_shape::{Column, Kind, Shape, date, names, number, shape, yes_no};

fn table(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter().map(|row| row.iter().map(|cell| cell.to_string()).collect()).collect()
}

fn col(name: &str, kind: Kind, filled: usize, odd: Vec<usize>) -> Column {
    Column { name: name.to_string(), kind, filled, odd }
}

#[test]
fn a1_parentheses_negative() {
    assert_eq!(number("(12)"), Some(-12.0));
    assert_eq!(number("( $ 5 )"), Some(-5.0));
    assert_eq!(number("(12.5%)"), Some(-0.125));
    assert_eq!(number("()"), None);
}

#[test]
fn a1_leading_sign() {
    assert_eq!(number("+5"), Some(5.0));
    assert_eq!(number("-5"), Some(-5.0));
    assert_eq!(number("+$5"), Some(5.0));
    assert_eq!(number("-$ 5"), Some(-5.0));
    assert_eq!(number("-(5)"), None);
}

#[test]
fn a1_negative_zero_is_positive_zero() {
    let z = number("-0").unwrap();
    assert_eq!(z, 0.0);
    assert!(z.is_sign_positive());
    let z = number("(0)").unwrap();
    assert!(z.is_sign_positive());
}

#[test]
fn a2_leading_currency() {
    assert_eq!(number("$ 5"), Some(5.0));
    assert_eq!(number("\u{20AC}5"), Some(5.0));
    assert_eq!(number("\u{A3}1,234.50"), Some(1234.5));
}

#[test]
fn a2_trailing_currency() {
    assert_eq!(number("5 \u{20AC}"), Some(5.0));
    assert_eq!(number("5$"), Some(5.0));
    assert_eq!(number("5 \u{A3}"), Some(5.0));
    assert_eq!(number("5 \u{20AC}%"), Some(0.05));
}

#[test]
fn a2_currency_both_sides_is_none() {
    assert_eq!(number("$5$"), None);
    assert_eq!(number("$5\u{20AC}"), None);
}

#[test]
fn a2_percent_divides_by_100() {
    assert_eq!(number("12.5%"), Some(0.125));
    assert_eq!(number("50 %"), Some(0.5));
    assert_eq!(number("0%"), Some(0.0));
    assert_eq!(number("%"), None);
}

#[test]
fn a3_rejects_letters_and_exponents() {
    assert_eq!(number("abc"), None);
    assert_eq!(number("1e5"), None);
    assert_eq!(number("12x"), None);
    assert_eq!(number("E5"), None);
}

#[test]
fn a3_rejects_empty_and_odd_text() {
    assert_eq!(number(""), None);
    assert_eq!(number("   "), None);
    assert_eq!(number(","), None);
    assert_eq!(number("."), None);
    assert_eq!(number("1 234 567 890"), Some(1234567890.0));
}

#[test]
fn a4_space_grouping() {
    assert_eq!(number("1 000 000"), Some(1000000.0));
    assert_eq!(number("1 234,5"), Some(1234.5));
    assert_eq!(number("1 234,567"), Some(1234.567));
    assert_eq!(number("1 2345"), None);
}

#[test]
fn a4_apostrophe_grouping() {
    assert_eq!(number("1'234.5"), Some(1234.5));
    assert_eq!(number("1'234'567"), Some(1234567.0));
    assert_eq!(number("1'23'456"), None);
    assert_eq!(number("1'234 567"), None);
}

#[test]
fn a4_mixed_group_marks_none() {
    assert_eq!(number("1,234 567"), None);
    assert_eq!(number("1.234 567"), None);
    assert_eq!(number("1,234.56 789"), None);
}

#[test]
fn a5_both_comma_and_dot_last_is_decimal() {
    assert_eq!(number("1,234.50"), Some(1234.5));
    assert_eq!(number("1.234,50"), Some(1234.5));
    assert_eq!(number("1,234,567.89"), Some(1234567.89));
    assert_eq!(number("1.234.567,89"), Some(1234567.89));
    assert_eq!(number("1,234.5.6"), None);
}

#[test]
fn a5_single_comma_group_or_decimal() {
    assert_eq!(number("1,234"), Some(1234.0));
    assert_eq!(number("12,345"), Some(12345.0));
    assert_eq!(number("123,456"), Some(123456.0));
    assert_eq!(number("1,5"), Some(1.5));
    assert_eq!(number("1,2345"), Some(1.2345));
    assert_eq!(number("1234,567"), Some(1234.567));
    assert_eq!(number("0,123"), Some(0.123));
    assert_eq!(number("1,23"), Some(1.23));
}

#[test]
fn a5_single_dot_is_decimal() {
    assert_eq!(number("1.234"), Some(1.234));
    assert_eq!(number("0.5"), Some(0.5));
    assert_eq!(number("1234.567"), Some(1234.567));
    assert_eq!(number("1."), None);
    assert_eq!(number(".5"), None);
}

#[test]
fn a5_repeated_same_mark_groups_thousands() {
    assert_eq!(number("1,234,567"), Some(1234567.0));
    assert_eq!(number("1.234.567"), Some(1234567.0));
    assert_eq!(number("12.345.678"), Some(12345678.0));
}

#[test]
fn a5_bad_groups_are_none() {
    assert_eq!(number("1,23,456"), None);
    assert_eq!(number("1.23.456"), None);
    assert_eq!(number("1234,567,890"), None);
    assert_eq!(number("1,234,56"), None);
}

#[test]
fn a6_leading_zero_codes_are_none() {
    assert_eq!(number("007"), None);
    assert_eq!(number("01234"), None);
    assert_eq!(number("00"), None);
    assert_eq!(number("00.5"), None);
    assert_eq!(number("0"), Some(0.0));
    assert_eq!(number("0.5"), Some(0.5));
    assert_eq!(number("0,5"), Some(0.5));
}

#[test]
fn a7_value_ignores_separators() {
    assert_eq!(number("-1.234,5"), Some(-1234.5));
    assert_eq!(number("+1 234.5"), Some(1234.5));
}

#[test]
fn b1_yes_words() {
    assert_eq!(yes_no("Yes"), Some(true));
    assert_eq!(yes_no("TRUE"), Some(true));
    assert_eq!(yes_no("y"), Some(true));
    assert_eq!(yes_no("  yes  "), Some(true));
}

#[test]
fn b1_no_words() {
    assert_eq!(yes_no(" NO "), Some(false));
    assert_eq!(yes_no("false"), Some(false));
    assert_eq!(yes_no("n"), Some(false));
    assert_eq!(yes_no("False"), Some(false));
}

#[test]
fn b1_nothing_else() {
    assert_eq!(yes_no("1"), None);
    assert_eq!(yes_no("0"), None);
    assert_eq!(yes_no("maybe"), None);
    assert_eq!(yes_no(""), None);
    assert_eq!(yes_no("ye"), None);
    assert_eq!(yes_no("yesno"), None);
}

#[test]
fn c1_rejects_odd_shapes() {
    assert_eq!(date("", false), None);
    assert_eq!(date("2026-12", false), None);
    assert_eq!(date("2026-12-28-1", false), None);
    assert_eq!(date("2026-12/28", false), None);
    assert_eq!(date("28/12-2026", false), None);
    assert_eq!(date("20261228", false), None);
    assert_eq!(date("26-12-26", false), None);
    assert_eq!(date("2026.12.28", false), None);
}

#[test]
fn c2_year_first() {
    assert_eq!(date("2026-12-28", false), Some((2026, 12, 28)));
    assert_eq!(date("2026/12/28", false), Some((2026, 12, 28)));
    assert_eq!(date("2026-1-2", true), Some((2026, 1, 2)));
    assert_eq!(date("2026/1/2", false), Some((2026, 1, 2)));
}

#[test]
fn c3_dots_day_first_always() {
    assert_eq!(date("28.12.2026", false), Some((2026, 12, 28)));
    assert_eq!(date("28.12.2026", true), Some((2026, 12, 28)));
    assert_eq!(date("03.04.2026", false), Some((2026, 4, 3)));
    assert_eq!(date("03.04.2026", true), Some((2026, 4, 3)));
}

#[test]
fn c4_day_first_flag_both_ways() {
    assert_eq!(date("03/04/2026", true), Some((2026, 4, 3)));
    assert_eq!(date("03/04/2026", false), Some((2026, 3, 4)));
    assert_eq!(date("03-04-2026", true), Some((2026, 4, 3)));
    assert_eq!(date("03-04-2026", false), Some((2026, 3, 4)));
}

#[test]
fn c4_part_above_12_is_day() {
    assert_eq!(date("28/12/2026", false), Some((2026, 12, 28)));
    assert_eq!(date("28-12-2026", true), Some((2026, 12, 28)));
    assert_eq!(date("03/25/2026", false), Some((2026, 3, 25)));
    assert_eq!(date("13/14/2026", false), None);
    assert_eq!(date("13/14/2026", true), None);
}

#[test]
fn c5_time_is_ignored_when_valid() {
    assert_eq!(date("2026-12-28T13:45:30.5Z", false), Some((2026, 12, 28)));
    assert_eq!(date("2026-12-28 13:45", false), Some((2026, 12, 28)));
    assert_eq!(date("2026-12-28T1:05:09Z", false), Some((2026, 12, 28)));
    assert_eq!(date("28.12.2026 23:59:59.999", false), Some((2026, 12, 28)));
    assert_eq!(date("2026-12-28T25:99", false), Some((2026, 12, 28)));
}

#[test]
fn c5_bad_time_is_none() {
    assert_eq!(date("2026-12-28 13:4", false), None);
    assert_eq!(date("2026-12-28 13", false), None);
    assert_eq!(date("2026-12-28 13:45.5", false), None);
    assert_eq!(date("2026-12-28T13:45:30.", false), None);
    assert_eq!(date("2026-12-28T13:45:30z", false), None);
    assert_eq!(date("2026-12-28  13:45", false), None);
    assert_eq!(date("2026-12-28T", false), None);
}

#[test]
fn c6_leap_year_gregorian_rule() {
    assert_eq!(date("29.02.2024", false), Some((2024, 2, 29)));
    assert_eq!(date("29.02.2023", false), None);
    assert_eq!(date("2000-02-29", false), Some((2000, 2, 29)));
    assert_eq!(date("1900-02-29", false), None);
    assert_eq!(date("29.02.2100", false), None);
}

#[test]
fn c6_invalid_year_month_day() {
    assert_eq!(date("0000-01-01", false), None);
    assert_eq!(date("0001-01-01", false), Some((1, 1, 1)));
    assert_eq!(date("2026-13-01", false), None);
    assert_eq!(date("2026-00-10", false), None);
    assert_eq!(date("2026-01-00", false), None);
    assert_eq!(date("31.04.2026", false), None);
    assert_eq!(date("30.04.2026", false), Some((2026, 4, 30)));
}

#[test]
fn c1_trims_and_year_is_four_digits() {
    assert_eq!(date("  2026-12-28  ", false), Some((2026, 12, 28)));
    assert_eq!(date("999-12-28", false), None);
    assert_eq!(date("10000-01-01", false), None);
}

#[test]
fn d1_names_trim_and_collapse_whitespace() {
    assert_eq!(names(&["  First   Name ", "Amount", ""]), vec!["First Name", "Amount", "Column 3"]);
    assert_eq!(names(&["a\tb", "a  b"]), vec!["a b", "a b 2"]);
}

#[test]
fn d1_names_blank_place_numbers() {
    assert_eq!(names(&["", ""]), vec!["Column 1", "Column 2"]);
    assert_eq!(names(&["Column 1", ""]), vec!["Column 1", "Column 2"]);
    assert_eq!(names(&["", "  ", "\t"]), vec!["Column 1", "Column 2", "Column 3"]);
}

#[test]
fn d2_names_case_insensitive_doubles() {
    assert_eq!(names(&["Name", "name", "NAME"]), vec!["Name", "name 2", "NAME 3"]);
    assert_eq!(names(&["Qty", " qty "]), vec!["Qty", "qty 2"]);
}

#[test]
fn d2_names_a_a_a2_worked() {
    assert_eq!(names(&["A", "A", "A 2"]), vec!["A", "A 2", "A 2 2"]);
}

#[test]
fn d2_names_blank_collides_with_named() {
    assert_eq!(names(&["Column 2", "", ""]), vec!["Column 2", "Column 2 2", "Column 3"]);
}

#[test]
fn d1_names_empty_input() {
    let empty: Vec<String> = names(&[]);
    assert!(empty.is_empty());
}

#[test]
fn e1_e2_plain_table_with_heading() {
    let rows = table(&[&["Name", "Amount"], &["Ann", "12.5"], &["Bob", "3"]]);
    assert_eq!(
        shape(&rows),
        Shape { heading: Some(0), first: 1, columns: vec![col("Name", Kind::Words, 2, vec![]), col("Amount", Kind::Number, 2, vec![]),] }
    );
}

#[test]
fn e2_title_and_blank_row_above_heading() {
    let rows = table(&[
        &["Quarterly Report", ""],
        &["", ""],
        &["Region", "Code", "Total"],
        &["North", "007", "10.5"],
        &["South", "012", "20.0"],
        &["", "", ""],
    ]);
    assert_eq!(
        shape(&rows),
        Shape {
            heading: Some(2),
            first: 3,
            columns: vec![col("Region", Kind::Words, 2, vec![]), col("Code", Kind::Words, 2, vec![]), col("Total", Kind::Number, 2, vec![]),],
        }
    );
}

#[test]
fn e2_no_heading_when_first_row_is_data() {
    let rows = table(&[&["Ann", "5"], &["Bob", "7"]]);
    assert_eq!(
        shape(&rows),
        Shape { heading: None, first: 0, columns: vec![col("Column 1", Kind::Words, 2, vec![]), col("Column 2", Kind::Whole, 2, vec![]),] }
    );
}

#[test]
fn e6_column_of_20_numbers_and_one_na() {
    let mut raw: Vec<Vec<String>> = vec![vec!["Value".to_string()]];
    for n in 1..=19 {
        raw.push(vec![n.to_string()]);
    }
    raw.push(vec!["1.5".to_string()]);
    raw.push(vec!["n/a".to_string()]);
    assert_eq!(shape(&raw), Shape { heading: Some(0), first: 1, columns: vec![col("Value", Kind::Number, 21, vec![21])] });
}

#[test]
fn e6_postcodes_with_leading_zeros_are_words() {
    let rows = table(&[&["Postcode"], &["01234"], &["02345"], &["007"]]);
    assert_eq!(shape(&rows), Shape { heading: Some(0), first: 1, columns: vec![col("Postcode", Kind::Words, 3, vec![])] });
}

#[test]
fn e4_empty_column() {
    let rows = table(&[&["Name", "Note"], &["Ann", ""], &["Bob", ""]]);
    assert_eq!(
        shape(&rows),
        Shape { heading: Some(0), first: 1, columns: vec![col("Name", Kind::Words, 2, vec![]), col("Note", Kind::Empty, 0, vec![]),] }
    );
}

#[test]
fn e1_short_rows_have_blank_cells() {
    let rows = table(&[&["A", "B", "C"], &["1"], &["2", "3"]]);
    assert_eq!(
        shape(&rows),
        Shape {
            heading: Some(0),
            first: 1,
            columns: vec![col("A", Kind::Whole, 2, vec![]), col("B", Kind::Whole, 1, vec![]), col("C", Kind::Empty, 0, vec![]),],
        }
    );
}

#[test]
fn e8_no_rows_at_all() {
    let rows: Vec<Vec<String>> = Vec::new();
    assert_eq!(shape(&rows), Shape { heading: None, first: 0, columns: vec![] });
}

#[test]
fn e6_yes_no_column() {
    let rows = table(&[&["Flag"], &["yes"], &["no"], &["true"]]);
    assert_eq!(shape(&rows), Shape { heading: Some(0), first: 1, columns: vec![col("Flag", Kind::YesNo, 3, vec![])] });
}

#[test]
fn e5_date_column_sets_day_first() {
    let rows = table(&[&["When"], &["03/04/2026"], &["28/12/2026"], &["31/12/2026"]]);
    assert_eq!(shape(&rows), Shape { heading: Some(0), first: 1, columns: vec![col("When", Kind::Date, 3, vec![])] });
}

#[test]
fn e3_column_names_from_heading_row() {
    let rows = table(&[&[" name ", "name", ""], &["a", "b", "c"]]);
    assert_eq!(
        shape(&rows),
        Shape {
            heading: Some(0),
            first: 1,
            columns: vec![col("name", Kind::Words, 1, vec![]), col("name 2", Kind::Words, 1, vec![]), col("Column 3", Kind::Words, 1, vec![]),],
        }
    );
}

#[test]
fn e2_no_candidate_in_first_ten_rows() {
    let mut raw: Vec<Vec<String>> = vec![vec![String::new(), String::new()]; 10];
    raw.push(vec!["A".to_string(), "B".to_string()]);
    raw.push(vec!["x".to_string(), "1".to_string()]);
    let got = shape(&raw);
    assert_eq!(got.heading, None);
    assert_eq!(got.first, 12);
    assert_eq!(got.columns.len(), 2);
    assert_eq!(got.columns[0].kind, Kind::Empty);
    assert_eq!(got.columns[1].kind, Kind::Empty);
}

#[test]
fn e6_threshold_nine_of_ten_matches() {
    let mut raw: Vec<Vec<String>> = vec![vec!["Flag".to_string()]];
    for _ in 0..9 {
        raw.push(vec!["yes".to_string()]);
    }
    raw.push(vec!["maybe".to_string()]);
    assert_eq!(shape(&raw), Shape { heading: Some(0), first: 1, columns: vec![col("Flag", Kind::YesNo, 10, vec![10])] });
}

#[test]
fn e6_threshold_below_nine_of_ten_is_words() {
    let mut raw: Vec<Vec<String>> = vec![vec!["Flag".to_string()]];
    for _ in 0..8 {
        raw.push(vec!["yes".to_string()]);
    }
    raw.push(vec!["maybe".to_string()]);
    raw.push(vec!["perhaps".to_string()]);
    let got = shape(&raw);
    assert_eq!(got.columns[0].kind, Kind::Words);
    assert_eq!(got.columns[0].filled, 10);
    assert!(got.columns[0].odd.is_empty());
}

#[test]
fn e7_whole_requires_no_fraction_and_no_percent() {
    let rows = table(&[&["Num"], &["1"], &["2"], &["3"]]);
    assert_eq!(shape(&rows).columns[0].kind, Kind::Whole);
    let rows = table(&[&["Num"], &["1"], &["2"], &["3.5"]]);
    assert_eq!(shape(&rows).columns[0].kind, Kind::Number);
    let rows = table(&[&["Num"], &["100%"], &["200%"], &["300%"]]);
    assert_eq!(shape(&rows).columns[0].kind, Kind::Number);
    let rows = table(&[&["Num"], &["1.0"], &["2.0"], &["3.0"]]);
    assert_eq!(shape(&rows).columns[0].kind, Kind::Whole);
}

#[test]
fn e6_date_column_odd_row() {
    let mut raw: Vec<Vec<String>> = vec![vec!["When".to_string()]];
    for d in 1..=9 {
        raw.push(vec![format!("2026-01-0{}", d)]);
    }
    raw.push(vec!["n/a".to_string()]);
    let got = shape(&raw);
    assert_eq!(got.columns[0].kind, Kind::Date);
    assert_eq!(got.columns[0].filled, 10);
    assert_eq!(got.columns[0].odd, vec![10]);
}

#[test]
fn e2_heading_test_treats_yes_no_and_date_as_data() {
    let rows = table(&[&["yes", "no"], &["alpha", "beta"]]);
    let got = shape(&rows);
    assert_eq!(got.heading, None);
    assert_eq!(got.first, 0);
    let rows = table(&[&["2026-01-01", "name"], &["alpha", "beta"]]);
    let got = shape(&rows);
    assert_eq!(got.heading, None);
    assert_eq!(got.first, 0);
}

#[test]
fn e2_single_filled_title_row_is_skipped() {
    let rows = table(&[&["2026-01-01", ""], &["Name", "Value"], &["a", "1"]]);
    let got = shape(&rows);
    assert_eq!(got.heading, Some(1));
    assert_eq!(got.first, 2);
    assert_eq!(got.columns[0].name, "Name");
    assert_eq!(got.columns[1].name, "Value");
}

#[test]
fn e2_single_filled_row_kept_when_width_is_one() {
    let rows = table(&[&["12"], &["34"]]);
    let got = shape(&rows);
    assert_eq!(got.heading, None);
    assert_eq!(got.first, 0);
    assert_eq!(got.columns[0].kind, Kind::Whole);
    assert_eq!(got.columns[0].filled, 2);
}

#[test]
fn e2_width_one_word_is_heading() {
    let rows = table(&[&["Name"], &["Ann"], &["Bob"]]);
    let got = shape(&rows);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns[0].name, "Name");
    assert_eq!(got.columns[0].kind, Kind::Words);
    assert_eq!(got.columns[0].filled, 2);
}

#[test]
fn e4_blank_rows_are_not_counted() {
    let rows = table(&[&["Name", "Score"], &["Ann", "5"], &["", ""], &["  ", " "], &["Bob", ""]]);
    let got = shape(&rows);
    assert_eq!(got.heading, Some(0));
    assert_eq!(got.first, 1);
    assert_eq!(got.columns[0], col("Name", Kind::Words, 2, vec![]));
    assert_eq!(got.columns[1], col("Score", Kind::Whole, 1, vec![]));
}

#[test]
fn e7_words_have_no_odd() {
    let rows = table(&[&["Mixed"], &["1"], &["2"], &["three"]]);
    let got = shape(&rows);
    assert_eq!(got.columns[0].kind, Kind::Words);
    assert_eq!(got.columns[0].filled, 3);
    assert!(got.columns[0].odd.is_empty());
}

#[test]
fn e2_all_blank_rows_have_no_heading_or_data() {
    let rows = table(&[&["", ""], &["  ", " "]]);
    let got = shape(&rows);
    assert_eq!(got.heading, None);
    assert_eq!(got.first, 2);
    assert_eq!(got.columns, vec![col("Column 1", Kind::Empty, 0, vec![]), col("Column 2", Kind::Empty, 0, vec![]),]);
}

#[test]
fn e8_row_with_no_cells() {
    let rows: Vec<Vec<String>> = vec![vec![]];
    assert_eq!(shape(&rows), Shape { heading: None, first: 1, columns: vec![] });
}

#[test]
fn e8_never_panics_on_odd_number_text() {
    let samples = [
        "",
        " ",
        "(",
        ")",
        "()",
        "((",
        "--",
        "++",
        "$",
        "\u{20AC}",
        "\u{A3}",
        "%",
        "%%",
        ".",
        ",",
        "'",
        "''",
        "1..2",
        "1,,2",
        "1 2 3 4",
        "\u{0661}\u{0662}",
        "\u{1F600}",
        "NaN",
        "inf",
        "-inf",
        "1e309",
        "1,234.5.6",
        "1'234 567",
    ];
    for s in samples {
        let _ = number(s);
        let _ = number(&format!(" {} ", s));
    }
}

#[test]
fn e8_never_panics_on_odd_date_text() {
    let samples = [
        "",
        " ",
        "T",
        "2026",
        "2026-",
        "-12-28",
        "2026-12-28T",
        "2026-12-28  ",
        "999999999999999999999999-12-28",
        "2026-12-28T99:99:99.999999Z",
        "\u{0662}\u{0660}\u{0662}\u{0666}-12-28",
        "2026/12/28/1",
        "1.2",
        "a-b-c",
        "2026-12-28T1:",
        "::",
        "2026-12-28 1:2",
        "2026-12-28T1:02:03.Z",
        "2026-12-28T1:02:03..4",
    ];
    for s in samples {
        let _ = date(s, false);
        let _ = date(s, true);
    }
}

#[test]
fn e8_never_panics_on_odd_names_and_shape() {
    let _ = names(&["", " ", "\t\n", "a", "A", "a 2", "\u{1F600}", "\u{00DF}", "SS"]);
    let rows = vec![
        vec![],
        vec![String::new()],
        vec!["".to_string(), "\u{1F600}".to_string()],
        vec!["9999999999999999999999999999999999999999999999999999999".to_string()],
    ];
    let _ = shape(&rows);
    let _ = shape(&[]);
}

#[test]
fn e8_huge_numbers_do_not_panic() {
    let huge = format!("1{}", "0".repeat(400));
    let _ = number(&huge);
    let _ = number(&format!("{}%", huge));
    let _ = number(&format!("({})", huge));
    let rows = vec![vec!["Num".to_string()], vec![huge], vec!["1".to_string()]];
    let got = shape(&rows);
    assert_eq!(got.columns.len(), 1);
}

#[test]
fn e2_no_y_and_n_can_name_a_column() {
    for head in [["No", "Item"], ["X", "Y"], ["n", "Mean"], ["Item", "NO"]] {
        let got = shape(&table(&[&head, &["1", "2"], &["3", "4"]]));
        assert_eq!((got.heading, got.first), (Some(0), 1), "{head:?}");
        assert_eq!(got.columns[0].name, head[0]);
    }
}

#[test]
fn e2_only_yes_and_no_or_a_long_answer_is_data() {
    for row in [["no", "y"], ["Item", "yes"], ["No", "TRUE"], ["No", "5"], ["No", "2026-01-01"]] {
        let got = shape(&table(&[&row, &["a", "b"]]));
        assert_eq!((got.heading, got.first), (None, 0), "{row:?}");
    }
}

#[test]
fn e2_worked_rows_no_and_yes_no() {
    assert_eq!(
        shape(&table(&[&["No", "Item"], &["1", "Nut"]])).columns,
        vec![col("No", Kind::Whole, 1, vec![]), col("Item", Kind::Words, 1, vec![])]
    );
    assert_eq!(
        shape(&table(&[&["no", "y"], &["yes", "n"]])).columns,
        vec![col("Column 1", Kind::YesNo, 2, vec![]), col("Column 2", Kind::YesNo, 2, vec![])]
    );
}
