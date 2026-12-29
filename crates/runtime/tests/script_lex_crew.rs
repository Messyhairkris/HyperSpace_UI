//! Integration tests for the event-script tokenizer contract.

use hs_runtime::script_lex::{LexError, MAX_LEN, Tok, Token, lex};

fn token(tok: Tok, start: usize, end: usize, line: usize) -> Token {
    Token { tok, start, end, line }
}

fn word(text: &str, start: usize, end: usize, line: usize) -> Token {
    token(Tok::Word(text.to_string()), start, end, line)
}

fn number(value: f64, start: usize, end: usize, line: usize) -> Token {
    token(Tok::Number(value), start, end, line)
}

fn text(value: &str, start: usize, end: usize, line: usize) -> Token {
    token(Tok::Text(value.to_string()), start, end, line)
}

fn operator(value: &str, start: usize, end: usize, line: usize) -> Token {
    token(Tok::Op(value.to_string()), start, end, line)
}

fn newline(start: usize, end: usize, line: usize) -> Token {
    token(Tok::Newline, start, end, line)
}

fn error(line: usize, at: usize, message: &str) -> LexError {
    LexError { line, at, message: message.to_string() }
}

#[test]
fn rule_a1_length_limit_is_in_bytes_and_exact_limit_is_allowed() {
    let exactly_max = " ".repeat(MAX_LEN);
    assert_eq!(lex(&exactly_max), Ok(vec![]));

    let over_max = "a".repeat(MAX_LEN + 1);
    assert_eq!(lex(&over_max), Err(error(1, 0, "script too long")));
}

#[test]
fn rule_a2_byte_offsets_and_physical_lines_cover_crlf_cr_and_utf8() {
    let source = "_a\r\n\"\u{00e9}\"\rZ";
    assert_eq!(
        lex(source),
        Ok(vec![word("_a", 0, 2, 1), newline(2, 4, 1), text("\u{00e9}", 4, 8, 2), newline(8, 9, 2), word("Z", 9, 10, 3), newline(10, 10, 3),])
    );
}

#[test]
fn rule_a3_spaces_and_tabs_separate_tokens_without_output() {
    assert_eq!(lex(" \tput\t x  "), Ok(vec![word("put", 2, 5, 1), word("x", 7, 8, 1), newline(10, 10, 1),]));
}

#[test]
fn rule_a4_blank_and_comment_only_lines_emit_no_newline() {
    assert_eq!(lex("a\n\n \t\r\n--c\rb"), Ok(vec![word("a", 0, 1, 1), newline(1, 2, 1), word("b", 11, 12, 5), newline(12, 12, 5),]));
}

#[test]
fn rule_a5_comments_hide_the_rest_of_the_line_but_not_its_line_end() {
    assert_eq!(
        lex("- --x\na-b--c"),
        Ok(vec![operator("-", 0, 1, 1), newline(5, 6, 1), word("a", 6, 7, 2), operator("-", 7, 8, 2), word("b", 8, 9, 2), newline(12, 12, 2),])
    );
}

#[test]
fn rule_a6_continuations_drop_markers_comments_and_line_ends() {
    assert_eq!(lex("a\\ \t--c\r\nb\u{00ac}"), Ok(vec![word("a", 0, 1, 1), word("b", 9, 10, 2), newline(12, 12, 2),]));
    assert_eq!(lex("\\"), Ok(vec![]));
    assert_eq!(lex("\u{00ac}"), Ok(vec![]));
}

#[test]
fn rule_a7_words_preserve_case_and_allow_underscores_and_digits() {
    assert_eq!(lex("A_z09 foo2 _"), Ok(vec![word("A_z09", 0, 5, 1), word("foo2", 6, 10, 1), word("_", 11, 12, 1), newline(12, 12, 1),]));
}

#[test]
fn rule_a8_accepts_digit_runs_decimals_and_leading_dot_numbers() {
    assert_eq!(lex("12 3.25 .5"), Ok(vec![number(12.0, 0, 2, 1), number(3.25, 3, 7, 1), number(0.5, 8, 10, 1), newline(10, 10, 1),]));
}

#[test]
fn rule_a8_rejects_bad_numbers_and_a_dot_after_a_complete_number() {
    assert_eq!(lex("1e3"), Err(error(1, 0, "bad number: 1e3")));
    assert_eq!(lex(".5x"), Err(error(1, 0, "bad number: .5x")));
    assert_eq!(lex("12."), Err(error(1, 2, "unexpected character: .")));
}

#[test]
fn rule_a8_non_finite_and_nan_like_inputs_never_panic() {
    assert_eq!(lex("NaN inf infinity"), Ok(vec![word("NaN", 0, 3, 1), word("inf", 4, 7, 1), word("infinity", 8, 16, 1), newline(16, 16, 1),]));

    // A large digit run is still A8 syntax; parsing its value yields infinity.
    let source = "9".repeat(400);
    assert_eq!(lex(&source), Ok(vec![number(f64::INFINITY, 0, 400, 1), newline(400, 400, 1),]));
}

#[test]
fn rule_a9_matches_two_character_operators_before_single_characters() {
    for symbol in ["+", "-", "*", "/", "^", "&", "=", "<", ">", "(", ")", ",", ":"] {
        assert_eq!(lex(symbol), Ok(vec![operator(symbol, 0, 1, 1), newline(1, 1, 1),]));
    }

    for symbol in ["<=", ">=", "<>", "!="] {
        assert_eq!(lex(symbol), Ok(vec![operator(symbol, 0, 2, 1), newline(2, 2, 1),]));
    }

    assert_eq!(lex("=="), Ok(vec![operator("=", 0, 1, 1), operator("=", 1, 2, 1), newline(2, 2, 1),]));
    assert_eq!(lex("<<"), Ok(vec![operator("<", 0, 1, 1), operator("<", 1, 2, 1), newline(2, 2, 1),]));
    assert_eq!(lex("=<"), Ok(vec![operator("=", 0, 1, 1), operator("<", 1, 2, 1), newline(2, 2, 1),]));
}

#[test]
fn rule_a10_unexpected_characters_report_one_whole_character() {
    assert_eq!(lex("!"), Err(error(1, 0, "unexpected character: !")));
    assert_eq!(lex("."), Err(error(1, 0, "unexpected character: .")));
    assert_eq!(lex("\\ x"), Err(error(1, 0, "unexpected character: \\")));
    assert_eq!(lex("\u{00ac}x"), Err(error(1, 0, "unexpected character: \u{00ac}")));
    assert_eq!(lex("x\u{00e9}"), Err(error(1, 1, "unexpected character: \u{00e9}")));
}

#[test]
fn rule_a11_text_has_no_escapes_and_must_close_on_the_same_line() {
    assert_eq!(lex("\"a--\\b\" \"\""), Ok(vec![text("a--\\b", 0, 7, 1), text("", 8, 10, 1), newline(10, 10, 1),]));
    assert_eq!(lex("ok\n\"abc"), Err(error(2, 3, "unterminated string")));
}

#[test]
fn rule_a12_stops_at_the_first_error_without_partial_tokens() {
    assert_eq!(lex("ok 12ab !"), Err(error(1, 3, "bad number: 12ab")));
    assert_eq!(lex("! 12ab"), Err(error(1, 0, "unexpected character: !")));
}

#[test]
fn rule_a12_empty_lone_marker_and_comment_inputs_never_panic() {
    for source in ["", "\n", "\r", "\r\n", "--", "\\", "\u{00ac}", "\\\n", "\u{00ac} --x"] {
        assert_eq!(lex(source), Ok(vec![]), "source: {source:?}");
    }
    assert_eq!(lex("\""), Err(error(1, 0, "unterminated string")));
}

#[test]
fn example_e01_rule_a4_put_one_into_x() {
    assert_eq!(
        lex("put 1 into x"),
        Ok(vec![word("put", 0, 3, 1), number(1.0, 4, 5, 1), word("into", 6, 10, 1), word("x", 11, 12, 1), newline(12, 12, 1),])
    );
}

#[test]
fn example_e02_rule_a4_blank_and_comment_lines() {
    assert_eq!(
        lex("on mouseUp\n\n-- start\nend mouseUp"),
        Ok(vec![
            word("on", 0, 2, 1),
            word("mouseUp", 3, 10, 1),
            newline(10, 11, 1),
            word("end", 21, 24, 4),
            word("mouseUp", 25, 32, 4),
            newline(32, 32, 4),
        ])
    );
}

#[test]
fn example_e03_rule_a2_crlf_newline_span() {
    assert_eq!(lex("a\r\nb"), Ok(vec![word("a", 0, 1, 1), newline(1, 3, 1), word("b", 3, 4, 2), newline(4, 4, 2),]));
}

#[test]
fn example_e04_rule_a2_lone_cr_newline_span() {
    assert_eq!(lex("a\rb"), Ok(vec![word("a", 0, 1, 1), newline(1, 2, 1), word("b", 2, 3, 2), newline(3, 3, 2),]));
}

#[test]
fn example_e05_rule_a6_backslash_continuation() {
    assert_eq!(
        lex("put 1 \\\ninto x"),
        Ok(vec![word("put", 0, 3, 1), number(1.0, 4, 5, 1), word("into", 8, 12, 2), word("x", 13, 14, 2), newline(14, 14, 2),])
    );
}

#[test]
fn example_e06_rule_a6_not_sign_continuation_with_comment() {
    assert_eq!(
        lex("put 1 \u{00ac} -- keep\ninto x"),
        Ok(vec![word("put", 0, 3, 1), number(1.0, 4, 5, 1), word("into", 17, 21, 2), word("x", 22, 23, 2), newline(23, 23, 2),])
    );
}

#[test]
fn example_e07_rule_a5_comment_hides_trailing_word() {
    assert_eq!(lex("a--b"), Ok(vec![word("a", 0, 1, 1), newline(4, 4, 1)]));
}

#[test]
fn example_e08_rule_a11_empty_text() {
    assert_eq!(lex("\"\""), Ok(vec![text("", 0, 2, 1), newline(2, 2, 1)]));
}

#[test]
fn example_e09_rule_a11_multibyte_text_and_span() {
    assert_eq!(lex("\"h\u{00e9}llo\""), Ok(vec![text("h\u{00e9}llo", 0, 8, 1), newline(8, 8, 1)]));
}

#[test]
fn example_e10_rule_a8_leading_dot_number() {
    assert_eq!(lex(".5"), Ok(vec![number(0.5, 0, 2, 1), newline(2, 2, 1)]));
}

#[test]
fn example_e11_rule_a8_integer_number() {
    assert_eq!(lex("12"), Ok(vec![number(12.0, 0, 2, 1), newline(2, 2, 1)]));
}

#[test]
fn example_e12_rule_a8_decimal_number() {
    assert_eq!(lex("3.25"), Ok(vec![number(3.25, 0, 4, 1), newline(4, 4, 1)]));
}

#[test]
fn example_e13_rule_a8_bad_number_with_letters() {
    assert_eq!(lex("12ab"), Err(error(1, 0, "bad number: 12ab")));
}

#[test]
fn example_e14_rule_a8_bad_number_with_repeated_dots() {
    assert_eq!(lex("1.2.3"), Err(error(1, 0, "bad number: 1.2.3")));
}

#[test]
fn example_e15_rule_a9_not_equal_angle_operator() {
    assert_eq!(lex("<>"), Ok(vec![operator("<>", 0, 2, 1), newline(2, 2, 1)]));
}

#[test]
fn example_e16_rule_a9_bang_equal_operator() {
    assert_eq!(lex("!="), Ok(vec![operator("!=", 0, 2, 1), newline(2, 2, 1)]));
}

#[test]
fn example_e17_rule_a9_less_or_equal_operator() {
    assert_eq!(lex("<="), Ok(vec![operator("<=", 0, 2, 1), newline(2, 2, 1)]));
}

#[test]
fn example_e18_rule_a9_separated_operators_do_not_combine() {
    assert_eq!(lex("< ="), Ok(vec![operator("<", 0, 1, 1), operator("=", 2, 3, 1), newline(3, 3, 1),]));
}

#[test]
fn example_e19_rule_a10_non_ascii_operator_is_unexpected() {
    assert_eq!(lex("x\u{2260}y"), Err(error(1, 1, "unexpected character: \u{2260}")));
}

#[test]
fn example_e20_rule_a11_unterminated_string_stops_before_later_lines() {
    assert_eq!(lex("\"abc\nput 1"), Err(error(1, 0, "unterminated string")));
}

#[test]
fn example_e21_rule_a4_empty_source_has_no_tokens() {
    assert_eq!(lex(""), Ok(vec![]));
}

#[test]
fn example_e22_rule_a4_whitespace_and_comment_only_source_has_no_tokens() {
    assert_eq!(lex("  \t\n-- hi\n  "), Ok(vec![]));
}

#[test]
fn example_e23_rule_a1_one_byte_over_limit_is_too_long() {
    let source = "a".repeat(100_001);
    assert_eq!(lex(&source), Err(error(1, 0, "script too long")));
}

#[test]
fn example_e24_rule_a9_double_ampersand_is_two_operators() {
    assert_eq!(lex("&&"), Ok(vec![operator("&", 0, 1, 1), operator("&", 1, 2, 1), newline(2, 2, 1),]));
}

#[test]
fn example_e25_rule_a12_full_statement_tokens_in_source_order() {
    assert_eq!(
        lex("put count * price into field \"total\""),
        Ok(vec![
            word("put", 0, 3, 1),
            word("count", 4, 9, 1),
            operator("*", 10, 11, 1),
            word("price", 12, 17, 1),
            word("into", 18, 22, 1),
            word("field", 23, 28, 1),
            text("total", 29, 36, 1),
            newline(36, 36, 1),
        ])
    );
}
