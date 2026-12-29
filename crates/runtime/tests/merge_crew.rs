//! Tests for hs_runtime::merge written from its contract alone (Kimi, of the Crew).
#![allow(clippy::float_cmp)]

use hs_runtime::merge::{Filled, Piece, fill, pieces, places, same_name};

fn filled(text: &str, missing: &[&str], empty: &[&str]) -> Filled {
    Filled {
        text: text.to_string(),
        missing: missing.iter().map(|name| (*name).to_string()).collect(),
        empty: empty.iter().map(|name| (*name).to_string()).collect(),
    }
}

#[test]
fn rule_a1_valid_places_split_name_and_fallback() {
    assert_eq!(
        pieces("Hi {{ Name |  x | y  }}!"),
        vec![
            Piece::Words("Hi ".to_string()),
            Piece::Place { name: "Name".to_string(), otherwise: Some("x | y".to_string()) },
            Piece::Words("!".to_string()),
        ]
    );
    assert_eq!(pieces("{{Name|}}"), vec![Piece::Place { name: "Name".to_string(), otherwise: Some(String::new()) }]);
    assert_eq!(pieces("{{ First Name }}"), vec![Piece::Place { name: "First Name".to_string(), otherwise: None }]);
}

#[test]
fn rule_a2_invalid_candidates_remain_literal_words() {
    assert_eq!(pieces("{{a\nb}}"), vec![Piece::Words("{{a\nb}}".to_string())]);
    assert_eq!(pieces("{{}}"), vec![Piece::Words("{{}}".to_string())]);
    assert_eq!(pieces("{{Name"), vec![Piece::Words("{{Name".to_string())]);
    assert_eq!(pieces("{{a {{Name}}"), vec![Piece::Words("{{a ".to_string()), Piece::Place { name: "Name".to_string(), otherwise: None },]);
    assert_eq!(pieces("{{Na}}me}}"), vec![Piece::Place { name: "Na".to_string(), otherwise: None }, Piece::Words("me}}".to_string()),]);
    assert_eq!(pieces("a { b } c"), vec![Piece::Words("a { b } c".to_string())]);
}

#[test]
fn rule_a3_escaped_opening_consumes_only_one_backslash() {
    assert_eq!(pieces(r"a\{{b}}c"), vec![Piece::Words("a{{b}}c".to_string())]);
    assert_eq!(pieces(r"\\{{x}}"), vec![Piece::Words(r"\{{x}}".to_string())]);
}

#[test]
fn rule_a4_adjacent_words_merge_and_empty_words_are_absent() {
    assert_eq!(pieces(""), Vec::<Piece>::new());
    assert_eq!(pieces(r"a\{{b}}{{}}c"), vec![Piece::Words("a{{b}}{{}}c".to_string())]);
    assert_eq!(
        pieces("a{{X}}b"),
        vec![Piece::Words("a".to_string()), Piece::Place { name: "X".to_string(), otherwise: None }, Piece::Words("b".to_string()),]
    );
}

#[test]
fn rule_a5_same_name_normalizes_case_separators_and_blanks() {
    assert!(same_name("\tFirst__Name--", "FIRST name"));
    assert!(same_name("first\u{a0}name", "FIRST_NAME"));
    assert!(same_name("PR\u{c9}NOM", "pr\u{e9}nom"));
    assert!(!same_name("First Name", "First  Middle  Name"));
    assert!(!same_name("", ""));
    assert!(!same_name("_ - \t", "   "));
    assert!(!same_name("", "name"));
}

#[test]
fn rule_a6_places_keep_first_spelling_and_ignore_duplicates() {
    assert_eq!(
        places(&["{{First name}} and {{first_name}}", r"\{{Escaped}} {{First-name}} {{Last}} {{LAST}}",]),
        vec!["First name".to_string(), "Last".to_string()]
    );
}

#[test]
fn rule_a7_fill_uses_first_matching_column_and_trims_value() {
    assert_eq!(fill("{{Name}}", &["other", " NAME ", "name"], &["ignored", "  Ada  ", "later"]), filled("Ada", &[], &[]));
    assert_eq!(fill("{{Greeting}}", &["greeting"], &["Hello {{Name}}"]), filled("Hello {{Name}}", &[], &[]));
    assert_eq!(fill("{{A}}", &["a"], &[]), filled("", &[], &["A"]));
}

#[test]
fn rule_a8_fallback_suppresses_reports_and_missing_is_distinct_from_empty() {
    assert_eq!(fill("{{Missing|fallback}}", &[], &[]), filled("fallback", &[], &[]));
    assert_eq!(fill("{{Missing|}}", &[], &[]), filled("", &[], &[]));
    assert_eq!(fill("{{Missing}}", &[], &[]), filled("", &["Missing"], &[]));
    assert_eq!(fill("{{Present}}", &["present"], &[" \t "]), filled("", &[], &["Present"]));
}

#[test]
fn rule_a9_reports_are_ordered_unique_and_keep_first_spelling() {
    assert_eq!(
        fill("{{First name}}\n{{first_name}}\n{{Last}}\n{{City}}\n{{last}}", &["city"], &[""]),
        filled("", &["First name", "Last"], &["City"])
    );
}

#[test]
fn rule_a10_line_is_left_out_only_when_all_conditions_hold() {
    assert_eq!(
        fill("  {{A|}}  \n \t\nx {{B}}\n{{C}} {{D}}\n{{E|}}", &["a", "b", "c", "d", "e"], &["", "", "", "", ""]),
        filled(" \t\nx ", &[], &["B", "C", "D"])
    );
}

#[test]
fn rule_a11_output_keeps_original_breaks_only_between_kept_lines() {
    assert_eq!(fill("{{A}}\nB\n{{C}}", &["a", "c"], &["", "x"]), filled("B\nx", &[], &["A"]));
    assert_eq!(fill("A\n{{X}}\nB\n", &["x"], &[""]), filled("A\nB\n", &[], &["X"]));
    assert_eq!(fill("{{A}}", &["a"], &[""]), filled("", &[], &["A"]));
}

#[test]
fn rule_a12_lines_without_valid_places_always_stay() {
    assert_eq!(fill("\n\\{{Name}}\n{{}}\n", &[], &[]), filled("\n{{Name}}\n{{}}\n", &[], &[]));
}

#[test]
fn worked_example_01_matching_column_fills_value() {
    assert_eq!(fill("Dear {{First name}},", &["first_name"], &["Ada"]), filled("Dear Ada,", &[], &[]));
}

#[test]
fn worked_example_02_blank_value_uses_fallback() {
    assert_eq!(fill("Dear {{First name|friend}},", &["first_name"], &["  "]), filled("Dear friend,", &[], &[]));
}

#[test]
fn worked_example_03_missing_column_also_uses_fallback() {
    assert_eq!(fill("Dear {{First name|friend}},", &["last_name"], &["Lovelace"]), filled("Dear friend,", &[], &[]));
}

#[test]
fn worked_example_04_missing_column_is_reported() {
    assert_eq!(fill("Hi {{First name}}", &["last_name"], &["Lovelace"]), filled("Hi ", &["First name"], &[]));
}

#[test]
fn worked_example_05_blank_cell_is_reported_empty() {
    assert_eq!(fill("Hi {{First name}}", &["first_name"], &["  "]), filled("Hi ", &[], &["First name"]));
}

#[test]
fn worked_example_06_empty_fallback_writes_nothing_without_report() {
    assert_eq!(fill("{{Name|}}", &["name"], &[""]), filled("", &[], &[]));
}

#[test]
fn worked_example_07_left_out_middle_line_loses_its_break() {
    assert_eq!(fill("Ada\n{{Street}}\nParis", &["street"], &[""]), filled("Ada\nParis", &[], &["Street"]));
}

#[test]
fn worked_example_08_left_out_last_line_loses_preceding_break() {
    assert_eq!(fill("Ada\n{{Street}}\n{{City}}", &["street", "city"], &["1 Main", ""]), filled("Ada\n1 Main", &[], &["City"]));
}

#[test]
fn worked_example_09_nonempty_words_keep_a_line() {
    assert_eq!(fill("Apt {{Unit}}", &["unit"], &[""]), filled("Apt ", &[], &["Unit"]));
}

#[test]
fn worked_example_10_blank_line_without_places_stays() {
    assert_eq!(fill("Ada\n\nParis", &[], &[]), filled("Ada\n\nParis", &[], &[]));
}

#[test]
fn worked_example_11_escape_makes_braces_literal() {
    assert_eq!(fill("\\{{Name}}", &["name"], &["Ada"]), filled("{{Name}}", &[], &[]));
}

#[test]
fn worked_example_12_unclosed_place_stays_literal() {
    assert_eq!(fill("Hello {{Name", &["name"], &["Ada"]), filled("Hello {{Name", &[], &[]));
}

#[test]
fn worked_example_13_empty_place_name_is_invalid() {
    assert_eq!(fill("x {{}} y", &["name"], &["Ada"]), filled("x {{}} y", &[], &[]));
}

#[test]
fn worked_example_14_inner_opening_is_examined_after_invalid_candidate() {
    assert_eq!(fill("{{a {{Name}}", &["name"], &["Ada"]), filled("{{a Ada", &[], &[]));
}

#[test]
fn worked_example_15_braces_in_value_are_verbatim() {
    assert_eq!(fill("{{Greeting}}", &["greeting"], &["Hello {{Name}}"]), filled("Hello {{Name}}", &[], &[]));
}

#[test]
fn worked_example_16_short_row_has_blank_cells() {
    assert_eq!(fill("{{First}} {{Last}}", &["first", "last"], &["Ada"]), filled("Ada ", &[], &["Last"]));
}

#[test]
fn worked_example_17_first_same_name_column_wins() {
    assert_eq!(fill("{{Name}}", &["name", "NAME"], &["First", "Second"]), filled("First", &[], &[]));
}

#[test]
fn worked_example_18_non_ascii_names_and_values_work() {
    assert_eq!(fill("Cher {{Pr\u{e9}nom}}", &["pr\u{e9}nom"], &["\u{c9}lodie"]), filled("Cher \u{c9}lodie", &[], &[]));
}

#[test]
fn worked_example_19_pieces_have_exact_words_and_fallback() {
    assert_eq!(
        pieces("Hi {{Name|x}}!"),
        vec![
            Piece::Words("Hi ".to_string()),
            Piece::Place { name: "Name".to_string(), otherwise: Some("x".to_string()) },
            Piece::Words("!".to_string()),
        ]
    );
}

#[test]
fn worked_example_20_escape_merges_into_one_words_piece() {
    assert_eq!(pieces(r"a\{{b}}c"), vec![Piece::Words("a{{b}}c".to_string())]);
}

#[test]
fn worked_example_21_same_name_matches_normalized_names() {
    assert!(same_name(" First_Name ", "FIRST name"));
}

#[test]
fn worked_example_22_blank_names_do_not_match_each_other() {
    assert!(!same_name("", "   "));
}

#[test]
fn worked_example_23_places_are_unique_in_first_met_order() {
    assert_eq!(places(&["{{First name}} and {{first_name}}", "{{Last}} {{FIRST NAME}}",]), vec!["First name".to_string(), "Last".to_string()]);
}

#[test]
fn worked_example_24_crlf_break_is_preserved_between_kept_lines() {
    assert_eq!(fill("A\r\n{{X}}\r\nB", &["x"], &[""]), filled("A\r\nB", &[], &["X"]));
}

#[test]
fn worked_example_25_all_empty_place_line_is_left_out() {
    assert_eq!(fill("{{A}} {{B}}", &["a", "b"], &["", ""]), filled("", &[], &["A", "B"]));
}

#[test]
fn worked_example_26_missing_reports_are_unique_and_ordered() {
    assert_eq!(fill("{{First name}} {{first_name}} {{Last}}", &[], &[]), filled("", &["First name", "Last"], &[]));
}

#[test]
fn worked_example_27_reports_include_every_left_out_line() {
    assert_eq!(fill("Ada\n{{B}}\n{{C}}", &["b", "c"], &["", ""]), filled("Ada", &[], &["B", "C"]));
}

#[test]
fn rule_no_panics_on_nan_infinities_empty_lists_and_malformed_braces() {
    assert_eq!(pieces(""), Vec::<Piece>::new());
    assert_eq!(places(&[]), Vec::<String>::new());
    assert_eq!(fill("", &[], &[]), filled("", &[], &[]));
    assert_eq!(fill("NaN + inf + -inf", &[], &[]), filled("NaN + inf + -inf", &[], &[]));
    assert_eq!(fill("NaN {{value}}", &["value"], &["inf"]), filled("NaN inf", &[], &[]));
    assert_eq!(pieces("{{"), vec![Piece::Words("{{".to_string())]);
    assert_eq!(pieces("}}"), vec![Piece::Words("}}".to_string())]);
    assert_eq!(pieces("{{\n}}"), vec![Piece::Words("{{\n}}".to_string())]);
    assert_eq!(fill("\u{1f4a5}{{x|\u{1f525}}}\rRest", &[], &[]), filled("\u{1f4a5}\u{1f525}\rRest", &[], &[]));
}
