use hs_runtime::script_lex::{LexError, MAX_LEN, Tok, Token, lex};

// Hidden integration tests for hs_runtime::script_lex (contract hs_script_lex.md).

fn w(text: &str, start: usize, end: usize, line: usize) -> Token {
    Token { tok: Tok::Word(text.to_string()), start, end, line }
}

fn n(value: f64, start: usize, end: usize, line: usize) -> Token {
    Token { tok: Tok::Number(value), start, end, line }
}

fn t(text: &str, start: usize, end: usize, line: usize) -> Token {
    Token { tok: Tok::Text(text.to_string()), start, end, line }
}

fn o(text: &str, start: usize, end: usize, line: usize) -> Token {
    Token { tok: Tok::Op(text.to_string()), start, end, line }
}

fn nl(start: usize, end: usize, line: usize) -> Token {
    Token { tok: Tok::Newline, start, end, line }
}

fn err(line: usize, at: usize, message: &str) -> LexError {
    LexError { line, at, message: message.to_string() }
}

// A1 Length.

#[test]
fn a1_too_long_is_rejected_before_anything() {
    let source = "a".repeat(MAX_LEN + 1);
    assert_eq!(lex(&source).unwrap_err(), err(1, 0, "script too long"));
}

#[test]
fn a1_exactly_max_len_is_allowed() {
    let source = " ".repeat(MAX_LEN);
    assert_eq!(lex(&source).unwrap(), Vec::new());
}

// A2 Offsets and lines.

#[test]
fn a2_crlf_is_one_line_end_with_a_two_byte_span() {
    assert_eq!(lex("a\r\nb").unwrap(), vec![w("a", 0, 1, 1), nl(1, 3, 1), w("b", 3, 4, 2), nl(4, 4, 2)]);
}

#[test]
fn a2_lone_cr_is_one_line_end() {
    assert_eq!(lex("a\rb").unwrap(), vec![w("a", 0, 1, 1), nl(1, 2, 1), w("b", 2, 3, 2), nl(3, 3, 2)]);
}

#[test]
fn a2_final_newline_has_an_empty_span_at_source_len() {
    assert_eq!(lex("put").unwrap(), vec![w("put", 0, 3, 1), nl(3, 3, 1)]);
}

// A3 Spaces and tabs.

#[test]
fn a3_spaces_and_tabs_are_dropped() {
    assert_eq!(lex(" \tput\t 1 \t").unwrap(), vec![w("put", 2, 5, 1), n(1.0, 7, 8, 1), nl(10, 10, 1)]);
}

// A4 Newline.

#[test]
fn a4_blank_and_comment_lines_produce_nothing() {
    assert_eq!(
        lex("on mouseUp\n\n-- start\nend mouseUp").unwrap(),
        vec![w("on", 0, 2, 1), w("mouseUp", 3, 10, 1), nl(10, 11, 1), w("end", 21, 24, 4), w("mouseUp", 25, 32, 4), nl(32, 32, 4),]
    );
}

#[test]
fn a4_no_token_means_no_newline() {
    assert_eq!(lex("\n\n \t\n-- c\n\n").unwrap(), Vec::new());
}

// A5 Comments.

#[test]
fn a5_comment_hides_the_rest_of_the_line() {
    assert_eq!(lex("a--b").unwrap(), vec![w("a", 0, 1, 1), nl(4, 4, 1)]);
}

#[test]
fn a5_comment_keeps_the_line_end() {
    assert_eq!(lex("a -- b\nc").unwrap(), vec![w("a", 0, 1, 1), nl(6, 7, 1), w("c", 7, 8, 2), nl(8, 8, 2)]);
}

#[test]
fn a5_comment_marker_needs_two_dashes() {
    assert_eq!(lex("- -").unwrap(), vec![o("-", 0, 1, 1), o("-", 2, 3, 1), nl(3, 3, 1)]);
}

// A6 Continuations.

#[test]
fn a6_backslash_continuation_joins_the_next_line() {
    assert_eq!(lex("put 1 \\\ninto x").unwrap(), vec![w("put", 0, 3, 1), n(1.0, 4, 5, 1), w("into", 8, 12, 2), w("x", 13, 14, 2), nl(14, 14, 2),]);
}

#[test]
fn a6_not_sign_continuation_with_a_comment_joins_the_next_line() {
    assert_eq!(
        lex("put 1 \u{00ac} -- keep\ninto x").unwrap(),
        vec![w("put", 0, 3, 1), n(1.0, 4, 5, 1), w("into", 17, 21, 2), w("x", 22, 23, 2), nl(23, 23, 2),]
    );
}

#[test]
fn a6_continuation_at_end_of_source_is_dropped() {
    assert_eq!(lex("put 1 \\").unwrap(), vec![w("put", 0, 3, 1), n(1.0, 4, 5, 1), nl(7, 7, 1)]);
}

#[test]
fn a6_continuation_swallows_the_only_line_end() {
    assert_eq!(lex("a \\\n").unwrap(), vec![w("a", 0, 1, 1)]);
}

#[test]
fn a6_backslash_not_followed_by_space_or_end_is_unexpected() {
    assert_eq!(lex("\\x").unwrap_err(), err(1, 0, "unexpected character: \\"));
}

#[test]
fn a6_not_sign_not_a_continuation_is_unexpected() {
    assert_eq!(lex("\u{00ac}x").unwrap_err(), err(1, 0, "unexpected character: ¬"));
}

// A7 Words.

#[test]
fn a7_word_keeps_case() {
    assert_eq!(lex("HelloWorld").unwrap(), vec![w("HelloWorld", 0, 10, 1), nl(10, 10, 1)]);
}

#[test]
fn a7_word_takes_letters_digits_and_underscore() {
    assert_eq!(lex("_x1y").unwrap(), vec![w("_x1y", 0, 4, 1), nl(4, 4, 1)]);
}

// A8 Numbers.

#[test]
fn a8_number_leading_dot() {
    assert_eq!(lex(".5").unwrap(), vec![n(0.5, 0, 2, 1), nl(2, 2, 1)]);
}

#[test]
fn a8_number_integer() {
    assert_eq!(lex("12").unwrap(), vec![n(12.0, 0, 2, 1), nl(2, 2, 1)]);
}

#[test]
fn a8_number_decimal() {
    assert_eq!(lex("3.25").unwrap(), vec![n(3.25, 0, 4, 1), nl(4, 4, 1)]);
}

#[test]
fn a8_bad_number_with_letters() {
    assert_eq!(lex("12ab").unwrap_err(), err(1, 0, "bad number: 12ab"));
}

#[test]
fn a8_bad_number_with_second_dot() {
    assert_eq!(lex("1.2.3").unwrap_err(), err(1, 0, "bad number: 1.2.3"));
}

#[test]
fn a8_bad_number_with_underscore() {
    assert_eq!(lex("12_").unwrap_err(), err(1, 0, "bad number: 12_"));
}

#[test]
fn a8_bad_number_with_exponent_form() {
    assert_eq!(lex("1e3").unwrap_err(), err(1, 0, "bad number: 1e3"));
}

#[test]
fn a8_trailing_dot_is_not_part_of_a_number() {
    assert_eq!(lex("12.").unwrap_err(), err(1, 2, "unexpected character: ."));
}

#[test]
fn a8_number_value_is_an_f64() {
    let tokens = lex(".25").unwrap();
    assert_eq!(tokens[0].tok, Tok::Number(0.25));
}

// A9 Operators.

#[test]
fn a9_two_character_operators_match_longest_first() {
    assert_eq!(lex("<= >= <> !=").unwrap(), vec![o("<=", 0, 2, 1), o(">=", 3, 5, 1), o("<>", 6, 8, 1), o("!=", 9, 11, 1), nl(11, 11, 1),]);
}

#[test]
fn a9_single_character_operators() {
    assert_eq!(
        lex("+ - * / ^ & = ( ) , :").unwrap(),
        vec![
            o("+", 0, 1, 1),
            o("-", 2, 3, 1),
            o("*", 4, 5, 1),
            o("/", 6, 7, 1),
            o("^", 8, 9, 1),
            o("&", 10, 11, 1),
            o("=", 12, 13, 1),
            o("(", 14, 15, 1),
            o(")", 16, 17, 1),
            o(",", 18, 19, 1),
            o(":", 20, 21, 1),
            nl(21, 21, 1),
        ]
    );
}

#[test]
fn a9_angle_brackets_alone_are_one_character_each() {
    assert_eq!(lex("< >").unwrap(), vec![o("<", 0, 1, 1), o(">", 2, 3, 1), nl(3, 3, 1)]);
}

#[test]
fn a9_two_ampersands_are_two_tokens() {
    assert_eq!(lex("&&").unwrap(), vec![o("&", 0, 1, 1), o("&", 1, 2, 1), nl(2, 2, 1)]);
}

// A10 Unexpected characters.

#[test]
fn a10_unexpected_non_ascii_character() {
    assert_eq!(lex("x\u{2260}y").unwrap_err(), err(1, 1, "unexpected character: ≠"));
}

#[test]
fn a10_unexpected_ascii_character() {
    assert_eq!(lex("$").unwrap_err(), err(1, 0, "unexpected character: $"));
}

#[test]
fn a10_exclamation_without_equals_is_unexpected() {
    assert_eq!(lex("!x").unwrap_err(), err(1, 0, "unexpected character: !"));
}

#[test]
fn a10_first_error_in_source_order_wins() {
    assert_eq!(lex("$ 12ab").unwrap_err(), err(1, 0, "unexpected character: $"));
}

// A11 Text.

#[test]
fn a11_text_may_be_empty() {
    assert_eq!(lex("\"\"").unwrap(), vec![t("", 0, 2, 1), nl(2, 2, 1)]);
}

#[test]
fn a11_text_spans_count_utf8_bytes() {
    assert_eq!(lex("\"héllo\"").unwrap(), vec![t("héllo", 0, 8, 1), nl(8, 8, 1)]);
}

#[test]
fn a11_text_keeps_dashes_and_backslashes() {
    assert_eq!(lex("\"a--b\\c\"").unwrap(), vec![t("a--b\\c", 0, 8, 1), nl(8, 8, 1)]);
}

#[test]
fn a11_unterminated_string_at_the_end_of_a_line_is_an_error() {
    assert_eq!(lex("\"abc\nput 1").unwrap_err(), err(1, 0, "unterminated string"));
}

// A12 Errors and order.

#[test]
fn a12_spans_slice_the_source() {
    let source = "put \"héllo\" into x";
    let tokens = lex(source).unwrap();
    for token in &tokens {
        assert!(token.start <= token.end);
        assert!(token.end <= source.len());
        let slice = &source[token.start..token.end];
        assert!(slice.len() == token.end - token.start);
    }
}

#[test]
fn a12_error_line_is_the_physical_line() {
    assert_eq!(lex("a\n12ab").unwrap_err(), err(2, 2, "bad number: 12ab"));
}

// Worked-example rows not already checked by a rule test above.

#[test]
fn e01_put_into_x() {
    assert_eq!(lex("put 1 into x").unwrap(), vec![w("put", 0, 3, 1), n(1.0, 4, 5, 1), w("into", 6, 10, 1), w("x", 11, 12, 1), nl(12, 12, 1),]);
}

#[test]
fn e18_less_space_equals_is_two_tokens() {
    assert_eq!(lex("< =").unwrap(), vec![o("<", 0, 1, 1), o("=", 2, 3, 1), nl(3, 3, 1)]);
}

#[test]
fn e21_empty_source_has_no_tokens() {
    assert_eq!(lex("").unwrap(), Vec::new());
}

#[test]
fn e22_only_spaces_and_comments_has_no_tokens() {
    assert_eq!(lex("  \t\n-- hi\n  ").unwrap(), Vec::new());
}

#[test]
fn e25_expression_line() {
    assert_eq!(
        lex("put count * price into field \"total\"").unwrap(),
        vec![
            w("put", 0, 3, 1),
            w("count", 4, 9, 1),
            o("*", 10, 11, 1),
            w("price", 12, 17, 1),
            w("into", 18, 22, 1),
            w("field", 23, 28, 1),
            t("total", 29, 36, 1),
            nl(36, 36, 1),
        ]
    );
}

#[test]
fn never_panics_on_odd_input() {
    let odd = ["", "\u{0}", "é", "¬", "\\", "\"", "12.", "--", "\r", "\r\n", "a\tb", "1e3", "12..", "\u{1F600}", "\\ --", "\"a\rb\""];
    for source in odd {
        let _ = lex(source);
    }
    assert!(lex("").is_ok());
}
