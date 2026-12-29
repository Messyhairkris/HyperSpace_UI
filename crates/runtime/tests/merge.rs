//! The Crew's hidden tests for hs_runtime::merge (Gordon, as the PA), kept with the module.
#![allow(clippy::float_cmp)]

use hs_runtime::merge::{Filled, Piece, fill, pieces, places, same_name};

fn words_piece(text: &str) -> Piece {
    Piece::Words(text.to_string())
}

fn place_piece(name: &str, otherwise: Option<&str>) -> Piece {
    Piece::Place { name: name.to_string(), otherwise: otherwise.map(|s| s.to_string()) }
}

fn filled(text: &str, missing: &[&str], empty: &[&str]) -> Filled {
    Filled { text: text.to_string(), missing: missing.iter().map(|s| s.to_string()).collect(), empty: empty.iter().map(|s| s.to_string()).collect() }
}

#[test]
fn a1_pieces_valid_place_and_otherwise() {
    assert_eq!(pieces("Hi {{ Name | x }}!"), vec![words_piece("Hi "), place_piece("Name", Some("x")), words_piece("!"),]);
}

#[test]
fn a1_pieces_first_pipe_and_empty_otherwise() {
    assert_eq!(pieces("{{ Name | a|b }}"), vec![place_piece("Name", Some("a|b"))]);
    assert_eq!(pieces("{{Name|}}"), vec![place_piece("Name", Some(""))]);
}

#[test]
fn a1_pieces_original_case_and_no_pipe() {
    assert_eq!(pieces("{{First name}}"), vec![place_piece("First name", None)]);
}

#[test]
fn a2_pieces_blank_and_linebreak_are_words() {
    assert_eq!(pieces("x {{}} y"), vec![words_piece("x {{}} y")]);
    assert_eq!(pieces("{{|x}}"), vec![words_piece("{{|x}}")]);
    assert_eq!(pieces("x {{ \n }} y"), vec![words_piece("x {{ \n }} y")]);
}

#[test]
fn a2_pieces_nested_looks_at_inner() {
    assert_eq!(pieces("{{a {{Name}}"), vec![words_piece("{{a "), place_piece("Name", None)]);
    assert_eq!(pieces("{{{{Name}}}}"), vec![words_piece("{{"), place_piece("Name", None), words_piece("}}"),]);
}

#[test]
fn a2_pieces_unclosed_is_words() {
    assert_eq!(pieces("Hello {{Name"), vec![words_piece("Hello {{Name")]);
    assert_eq!(pieces("{{a {{Name"), vec![words_piece("{{a {{Name")]);
}

#[test]
fn a2_pieces_single_braces_inside_name() {
    assert_eq!(pieces("{{a}b}}"), vec![place_piece("a}b", None)]);
}

#[test]
fn a3_pieces_escape_backslash_removed() {
    assert_eq!(pieces("a\\{{Name}}b"), vec![words_piece("a{{Name}}b")]);
}

#[test]
fn a3_pieces_double_backslash_keeps_first() {
    assert_eq!(pieces("\\\\{{Name}}"), vec![words_piece("\\{{Name}}")]);
}

#[test]
fn a4_pieces_empty_and_word_coalescing() {
    assert!(pieces("").is_empty());
    assert_eq!(pieces("a b"), vec![words_piece("a b")]);
}

#[test]
fn a4_pieces_adjacent_places_no_empty_words() {
    assert_eq!(pieces("{{A}}{{B}}"), vec![place_piece("A", None), place_piece("B", None)]);
}

#[test]
fn a5_same_name_separators_and_case() {
    assert!(same_name("First Name", "first_name"));
    assert!(same_name("FIRST-NAME", "First Name"));
    assert!(same_name(" first_name ", "First   Name"));
}

#[test]
fn a5_same_name_accents_and_runs() {
    assert!(same_name("  ÉLODIE  ", "élodie"));
    assert!(same_name("a__b--c   d", "A B C D"));
}

#[test]
fn a5_same_name_blank_never_equal() {
    assert!(!same_name("", ""));
    assert!(!same_name("   ", "\t"));
    assert!(!same_name("_", "_"));
    assert!(!same_name("_", "-"));
    assert!(!same_name("__", " -- "));
}

#[test]
fn a6_places_first_spelling_order_dedup() {
    assert_eq!(places(&["{{First name}} and {{first_name}}", "{{Last}} {{FIRST NAME}}"]), vec!["First name".to_string(), "Last".to_string()]);
}

#[test]
fn a6_places_ignores_nonplaces_and_empty_slice() {
    assert!(places(&[]).is_empty());
    assert_eq!(places(&["{{}} \\{{Escaped}} {{Real|fallback}}"]), vec!["Real".to_string()]);
}

#[test]
fn a7_fill_trims_value_and_value_braces_are_literal() {
    assert_eq!(fill("{{X}}", &["x"], &["  a {{Y}}  "]), filled("a {{Y}}", &[], &[]));
}

#[test]
fn a7_fill_short_and_long_rows() {
    assert_eq!(fill("{{First}} {{Last}}", &["first", "last"], &["Ada"]), filled("Ada ", &[], &["Last"]));
    assert_eq!(fill("{{A}}", &["a"], &[" 1 ", "extra"]), filled("1", &[], &[]));
}

#[test]
fn a7_fill_first_duplicate_column_wins_even_if_blank() {
    assert_eq!(fill("x {{Name}}", &["name", "NAME"], &["  ", "Second"]), filled("x ", &[], &["Name"]));
}

#[test]
fn a8_fill_fallback_covers_missing_and_blank() {
    assert_eq!(fill("{{A|d}}{{B|d}}", &["a"], &[" "]), filled("dd", &[], &[]));
}

#[test]
fn a8_fill_empty_fallback_no_report() {
    assert_eq!(fill("x {{Name|}} y", &["name"], &[""]), filled("x  y", &[], &[]));
}

#[test]
fn a8_fill_fallback_trim_and_internal_pipe() {
    assert_eq!(fill("{{Name|  a|b  }}", &[], &[]), filled("a|b", &[], &[]));
}

#[test]
fn a8_fill_missing_vs_empty() {
    assert_eq!(fill("{{A}} / {{B}}", &["a"], &[""]), filled(" / ", &["B"], &["A"]));
}

#[test]
fn a9_fill_reports_dedup_order_and_spelling() {
    assert_eq!(fill("{{First name}} {{first_name}} {{Last}}\n{{last}}", &[], &[]), filled("", &["First name", "Last"], &[]));
}

#[test]
fn a9_fill_empty_reports_dedup_order() {
    assert_eq!(fill("{{First name}} {{first_name}} {{Last}}", &["first_name", "last"], &["", " "]), filled("", &[], &["First name", "Last"]));
}

#[test]
fn a9_fill_first_reported_spelling_after_fallback() {
    assert_eq!(fill("x {{First_Name|friend}} {{first name}}", &["first_name"], &[""]), filled("x friend ", &[], &["first name"]));
}

#[test]
fn a10_fill_line_drop_whitespace_and_all_empty() {
    assert_eq!(fill("  {{A}} \t {{B}}  ", &["a", "b"], &["", ""]), filled("", &[], &["A", "B"]));
}

#[test]
fn a10_fill_line_stays_when_one_place_writes() {
    assert_eq!(fill("{{A}} {{B}}", &["a", "b"], &["", "Bob"]), filled(" Bob", &[], &["A"]));
}

#[test]
fn a10_fill_line_without_places_stays_blank_or_not() {
    assert_eq!(fill("   \n\nx\n", &[], &[]), filled("   \n\nx\n", &[], &[]));
}

#[test]
fn a10_fill_empty_fallback_counts_as_wrote_nothing() {
    assert_eq!(fill("{{A|}}\nB", &["a"], &[""]), filled("B", &[], &[]));
}

#[test]
fn a11_fill_drop_first_line() {
    assert_eq!(fill("{{A}}\nB\nC", &["a"], &[""]), filled("B\nC", &[], &["A"]));
}

#[test]
fn a11_fill_drop_last_line() {
    assert_eq!(fill("A\n{{B}}", &["b"], &[""]), filled("A", &[], &["B"]));
}

#[test]
fn a11_fill_drop_multiple_trailing_lines() {
    assert_eq!(fill("A\n{{B}}\n{{C}}", &["b", "c"], &["", ""]), filled("A", &[], &["B", "C"]));
}

#[test]
fn a11_fill_all_lines_dropped() {
    assert_eq!(fill("{{A}}\n{{B}}", &["a", "b"], &["", ""]), filled("", &[], &["A", "B"]));
}

#[test]
fn a11_fill_crlf_breaks_preserved() {
    assert_eq!(fill("A\r\n{{B}}\r\nC", &["b"], &[""]), filled("A\r\nC", &[], &["B"]));
    assert_eq!(fill("A\r\n{{B}}", &["b"], &[""]), filled("A", &[], &["B"]));
}

#[test]
fn a11_fill_blank_lines_between_drops() {
    assert_eq!(fill("A\n\n{{B}}\nC", &["b"], &[""]), filled("A\n\nC", &[], &["B"]));
}

#[test]
fn a12_fill_escaped_braces_no_place_stays() {
    assert_eq!(fill("\\{{Name}}", &[], &[]), filled("{{Name}}", &[], &[]));
}

#[test]
fn a12_fill_invalid_braces_and_missing_inner_stays() {
    assert_eq!(fill("{{}}\n{{a {{Name}}", &[], &[]), filled("{{}}\n{{a ", &["Name"], &[]));
}

#[test]
fn api_derives_default_and_clone() {
    let word = words_piece("x");
    assert_eq!(word.clone(), word);
    let place = place_piece("Name", Some("x"));
    assert_eq!(place.clone(), place);
    assert_eq!(Filled::default(), filled("", &[], &[]));
    assert!(format!("{:?}", word).contains("Words"));
}

#[test]
fn never_panics_odd_texts() {
    let weird = ["", "{{", "}}", "{{{{", "}}}}", "\\", "\\{{", "{{|\n}}", "{{é|名}}", "\r\n", "{{a|b|c}}", "{{{}}}", "é{{名}}", "\0{{A}}\0"];
    for text in weird {
        let _ = pieces(text);
        let _ = places(&[text]);
        let _ = fill(text, &[], &[]);
        let _ = fill(text, &["é", "名"], &["Élodie"]);
        let _ = same_name(text, "x-y");
    }
}

#[test]
fn never_panics_empty_columns_and_rows() {
    assert_eq!(fill("", &[], &[]), filled("", &[], &[]));
    assert_eq!(fill("{{A}}", &[], &[]), filled("", &["A"], &[]));
    assert_eq!(fill("{{A}}", &["a", "a"], &[]), filled("", &[], &["A"]));
    assert_eq!(fill("{{A}}", &["", "  "], &["x"]), filled("", &["A"], &[]));
}

#[test]
fn worked_example_01() {
    assert_eq!(fill("Dear {{First name}},", &["first_name"], &["Ada"]), filled("Dear Ada,", &[], &[]));
}

#[test]
fn worked_example_02() {
    assert_eq!(fill("Dear {{First name|friend}},", &["first_name"], &["  "]), filled("Dear friend,", &[], &[]));
}

#[test]
fn worked_example_03() {
    assert_eq!(fill("Dear {{First name|friend}},", &["last_name"], &["Lovelace"]), filled("Dear friend,", &[], &[]));
}

#[test]
fn worked_example_04() {
    assert_eq!(fill("Hi {{First name}}", &["last_name"], &["Lovelace"]), filled("Hi ", &["First name"], &[]));
}

#[test]
fn worked_example_05() {
    assert_eq!(fill("Hi {{First name}}", &["first_name"], &["  "]), filled("Hi ", &[], &["First name"]));
}

#[test]
fn worked_example_06() {
    assert_eq!(fill("{{Name|}}", &["name"], &[""]), filled("", &[], &[]));
}

#[test]
fn worked_example_07() {
    assert_eq!(fill("Ada\n{{Street}}\nParis", &["street"], &[""]), filled("Ada\nParis", &[], &["Street"]));
}

#[test]
fn worked_example_08() {
    assert_eq!(fill("Ada\n{{Street}}\n{{City}}", &["street", "city"], &["1 Main", ""]), filled("Ada\n1 Main", &[], &["City"]));
}

#[test]
fn worked_example_09() {
    assert_eq!(fill("Apt {{Unit}}", &["unit"], &[""]), filled("Apt ", &[], &["Unit"]));
}

#[test]
fn worked_example_10() {
    assert_eq!(fill("Ada\n\nParis", &[], &[]), filled("Ada\n\nParis", &[], &[]));
}

#[test]
fn worked_example_11() {
    assert_eq!(fill("\\{{Name}}", &["name"], &["Ada"]), filled("{{Name}}", &[], &[]));
}

#[test]
fn worked_example_12() {
    assert_eq!(fill("Hello {{Name", &["name"], &["Ada"]), filled("Hello {{Name", &[], &[]));
}

#[test]
fn worked_example_13() {
    assert_eq!(fill("x {{}} y", &["name"], &["Ada"]), filled("x {{}} y", &[], &[]));
}

#[test]
fn worked_example_14() {
    assert_eq!(fill("{{a {{Name}}", &["name"], &["Ada"]), filled("{{a Ada", &[], &[]));
}

#[test]
fn worked_example_15() {
    assert_eq!(fill("{{Greeting}}", &["greeting"], &["Hello {{Name}}"]), filled("Hello {{Name}}", &[], &[]));
}

#[test]
fn worked_example_16() {
    assert_eq!(fill("{{First}} {{Last}}", &["first", "last"], &["Ada"]), filled("Ada ", &[], &["Last"]));
}

#[test]
fn worked_example_17() {
    assert_eq!(fill("{{Name}}", &["name", "NAME"], &["First", "Second"]), filled("First", &[], &[]));
}

#[test]
fn worked_example_18() {
    assert_eq!(fill("Cher {{Prénom}}", &["prénom"], &["Élodie"]), filled("Cher Élodie", &[], &[]));
}

#[test]
fn worked_example_19() {
    assert_eq!(pieces("Hi {{Name|x}}!"), vec![words_piece("Hi "), place_piece("Name", Some("x")), words_piece("!"),]);
}

#[test]
fn worked_example_20() {
    assert_eq!(pieces("a\\{{b}}c"), vec![words_piece("a{{b}}c")]);
}

#[test]
fn worked_example_21() {
    assert!(same_name(" First_Name ", "FIRST name"));
}

#[test]
fn worked_example_22() {
    assert!(!same_name("", "   "));
}

#[test]
fn worked_example_23() {
    assert_eq!(places(&["{{First name}} and {{first_name}}", "{{Last}} {{FIRST NAME}}"]), vec!["First name".to_string(), "Last".to_string()]);
}

#[test]
fn worked_example_24() {
    assert_eq!(fill("A\r\n{{X}}\r\nB", &["x"], &[""]), filled("A\r\nB", &[], &["X"]));
}

#[test]
fn worked_example_25() {
    assert_eq!(fill("{{A}} {{B}}", &["a", "b"], &["", ""]), filled("", &[], &["A", "B"]));
}

#[test]
fn worked_example_26() {
    assert_eq!(fill("{{First name}} {{first_name}} {{Last}}", &[], &[]), filled("", &["First name", "Last"], &[]));
}

#[test]
fn worked_example_27() {
    assert_eq!(fill("Ada\n{{B}}\n{{C}}", &["b", "c"], &["", ""]), filled("Ada", &[], &["B", "C"]));
}
