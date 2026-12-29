#![allow(clippy::panic)] // the hidden tests as Gordon wrote them
use hs_runtime::formula::{FormulaError, MAX_DEPTH, MAX_LEN, Val, evaluate, references, to_text};

fn eval_with(src: &str, pairs: &[(&str, Val)]) -> Result<Val, FormulaError> {
    evaluate(src, &|name: &str| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| value.clone()))
}

fn eval(src: &str) -> Result<Val, FormulaError> {
    eval_with(src, &[])
}

fn err(src: &str) -> FormulaError {
    match eval(src) {
        Ok(value) => panic!("expected an error, got {value:?}"),
        Err(error) => error,
    }
}

fn num(n: f64) -> Val {
    Val::Num(n)
}

fn text(s: &str) -> Val {
    Val::Text(s.to_string())
}

#[test]
fn a01_too_long() {
    let src = "1".repeat(MAX_LEN + 1);
    let e = err(&src);
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "formula too long");
}

#[test]
fn a01_length_limit_is_bytes() {
    let src = format!("1{}", " ".repeat(MAX_LEN - 1));
    assert_eq!(eval(&src), Ok(num(1.0)));
}

#[test]
fn a02_whitespace_and_leading_equals() {
    assert_eq!(eval("  =  1\t+\t2  "), Ok(num(3.0)));
}

#[test]
fn a03_empty_formula() {
    let e = err("");
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "empty formula");
}

#[test]
fn a03_just_equals() {
    let e = err("  =  ");
    assert_eq!(e.at, 5);
    assert_eq!(e.message, "empty formula");
}

#[test]
fn a04_number_forms() {
    assert_eq!(eval(".5"), Ok(num(0.5)));
    assert_eq!(eval("5."), Ok(num(5.0)));
    assert_eq!(eval("12.25"), Ok(num(12.25)));
}

#[test]
fn a04_no_exponent_or_sign_in_literals() {
    let e = err("1e3");
    assert_eq!(e.at, 1);
    assert_eq!(e.message, "unexpected e3");
    let e = err("+1");
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "unexpected +");
}

#[test]
fn a05_string_escape() {
    assert_eq!(eval("\"say \"\"hi\"\"\""), Ok(text("say \"hi\"")));
}

#[test]
fn a05_unterminated_string() {
    let e = err("\"abc");
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "unterminated string");
}

#[test]
fn a06_keywords_are_case_insensitive() {
    assert_eq!(eval("TRUE AND NOT FALSE"), Ok(Val::Bool(true)));
    assert_eq!(eval("7 MOD 4"), Ok(num(3.0)));
}

#[test]
fn a07_two_char_operators() {
    assert_eq!(eval("1<=2"), Ok(Val::Bool(true)));
    assert_eq!(eval("1<>2"), Ok(Val::Bool(true)));
    assert_eq!(eval("2>=2"), Ok(Val::Bool(true)));
}

#[test]
fn a08_unknown_character() {
    let e = err("1 @ 2");
    assert_eq!(e.at, 2);
    assert_eq!(e.message, "unexpected @");
}

#[test]
fn a09_unexpected_token_text() {
    let e = err("1 2.50");
    assert_eq!(e.at, 2);
    assert_eq!(e.message, "unexpected 2.50");
    let e = err("1 \"x\"");
    assert_eq!(e.message, "unexpected \"x\"");
}

#[test]
fn a10_precedence_or_and_not_cmp() {
    assert_eq!(eval("1 + 1 = 2 and 3 > 2"), Ok(Val::Bool(true)));
    assert_eq!(eval("false or true and false"), Ok(Val::Bool(false)));
}

#[test]
fn a11_pow_right_associative() {
    assert_eq!(eval("2 ^ 3 ^ 2"), Ok(num(512.0)));
}

#[test]
fn a11_unary_minus_below_pow() {
    assert_eq!(eval("-2 ^ 2"), Ok(num(-4.0)));
    assert_eq!(eval("(-2) ^ 2"), Ok(num(4.0)));
    assert_eq!(eval("2 ^ -1"), Ok(num(0.5)));
}

#[test]
fn a12_not_below_comparison() {
    assert_eq!(eval("not 1 = 2"), Ok(Val::Bool(true)));
}

#[test]
fn a13_leading_equals_is_a_marker() {
    assert_eq!(eval("=1 = 1"), Ok(Val::Bool(true)));
}

#[test]
fn a14_depth_limit_parens_ok() {
    let src = format!("{}1{}", "(".repeat(MAX_DEPTH), ")".repeat(MAX_DEPTH));
    assert_eq!(eval(&src), Ok(num(1.0)));
}

#[test]
fn a14_depth_limit_parens_fail() {
    let src = format!("{}1{}", "(".repeat(MAX_DEPTH + 1), ")".repeat(MAX_DEPTH + 1));
    let e = err(&src);
    assert_eq!(e.at, MAX_DEPTH);
    assert_eq!(e.message, "formula too deeply nested");
}

#[test]
fn a14_depth_limit_unary_fail() {
    let src = format!("{}1", "-".repeat(MAX_DEPTH + 1));
    let e = err(&src);
    assert_eq!(e.at, MAX_DEPTH);
    assert_eq!(e.message, "formula too deeply nested");
}

#[test]
fn a14_depth_limit_not_and_calls() {
    let src = format!("{}true", "not ".repeat(MAX_DEPTH + 1));
    let e = err(&src);
    assert_eq!(e.message, "formula too deeply nested");
    let src = format!("{}1{}", "round(".repeat(MAX_DEPTH + 1), ")".repeat(MAX_DEPTH + 1));
    let e = err(&src);
    assert_eq!(e.message, "formula too deeply nested");
}

#[test]
fn a15_trailing_input() {
    let e = err("1 2");
    assert_eq!(e.at, 2);
    assert_eq!(e.message, "unexpected 2");
}

#[test]
fn a16_unexpected_end() {
    let e = err("1 +");
    assert_eq!(e.at, 3);
    assert_eq!(e.message, "unexpected end of formula");
    let e = err("(1");
    assert_eq!(e.at, 2);
    assert_eq!(e.message, "unexpected end of formula");
}

#[test]
fn a17_bool_and_text_arithmetic() {
    assert_eq!(eval("true + 2"), Ok(num(3.0)));
    assert_eq!(eval("\" 5 \" * 2"), Ok(num(10.0)));
    assert_eq!(eval("-false"), Ok(num(0.0)));
}

#[test]
fn a18_not_a_number() {
    let e = err("\"a\" + 1");
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "not a number: \"a\"");
}

#[test]
fn a18_not_a_number_right_operand() {
    let e = err("1 + \"zz\"");
    assert_eq!(e.at, 4);
    assert_eq!(e.message, "not a number: \"zz\"");
}

#[test]
fn a19_concat() {
    assert_eq!(eval("1 & 2"), Ok(text("12")));
    assert_eq!(eval("\"a\" & true"), Ok(text("atrue")));
}

#[test]
fn a20_numeric_comparison() {
    assert_eq!(eval("\"10\" > \"9\""), Ok(Val::Bool(true)));
    assert_eq!(eval("\"10\" = 10"), Ok(Val::Bool(true)));
    assert_eq!(eval("true = 1"), Ok(Val::Bool(true)));
}

#[test]
fn a20_text_comparison_is_case_insensitive() {
    assert_eq!(eval("\"apple\" < \"Banana\""), Ok(Val::Bool(true)));
    assert_eq!(eval("\"ABC\" = \"abc\""), Ok(Val::Bool(true)));
}

#[test]
fn a21_truthiness() {
    assert_eq!(eval("not 0"), Ok(Val::Bool(true)));
    assert_eq!(eval("not \"false\""), Ok(Val::Bool(true)));
    assert_eq!(eval("not \"TRUE\""), Ok(Val::Bool(false)));
    assert_eq!(eval("not \"2\""), Ok(Val::Bool(false)));
}

#[test]
fn a22_and_or_evaluate_both_sides() {
    let e = err("false and (1/0)");
    assert_eq!(e.message, "division by zero");
    let e = err("true or (1/0)");
    assert_eq!(e.message, "division by zero");
}

#[test]
fn a23_not_result() {
    assert_eq!(eval("not true"), Ok(Val::Bool(false)));
}

#[test]
fn a24_division_by_zero() {
    let e = err("1/0");
    assert_eq!(e.at, 1);
    assert_eq!(e.message, "division by zero");
}

#[test]
fn a24_mod_by_zero() {
    let e = err("1 mod 0");
    assert_eq!(e.at, 2);
    assert_eq!(e.message, "division by zero");
}

#[test]
fn a25_mod_sign_of_dividend() {
    assert_eq!(eval("7 mod 3"), Ok(num(1.0)));
    assert_eq!(eval("-7 mod 3"), Ok(num(-1.0)));
    assert_eq!(eval("7 mod -3"), Ok(num(1.0)));
}

#[test]
fn a26_non_finite_result() {
    match eval_with("x * 2", &[("x", num(1e308))]) {
        Ok(value) => panic!("expected an error, got {value:?}"),
        Err(e) => {
            assert_eq!(e.at, 0);
            assert_eq!(e.message, "not a finite number");
        }
    }
}

#[test]
fn a27_to_text_values() {
    assert_eq!(to_text(&num(3.0)), "3");
    assert_eq!(to_text(&num(-0.0)), "0");
    assert_eq!(to_text(&num(2.5)), "2.5");
    assert_eq!(to_text(&Val::Bool(false)), "false");
    assert_eq!(to_text(&text("as is")), "as is");
}

#[test]
fn a27_to_text_non_finite() {
    assert_eq!(to_text(&num(f64::NAN)), "NaN");
    assert_eq!(to_text(&num(f64::INFINITY)), "inf");
    assert_eq!(to_text(&num(f64::NEG_INFINITY)), "-inf");
}

#[test]
fn a28_unknown_name_lowercased() {
    let e = err("Missing + 1");
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "unknown name: missing");
}

#[test]
fn a29_arity_messages() {
    assert_eq!(err("abs()").message, "abs takes 1 arguments");
    assert_eq!(err("if(1, 2)").message, "if takes 3 arguments");
    assert_eq!(err("round()").message, "round takes 1 or 2 arguments");
    assert_eq!(err("round(1, 2, 3)").message, "round takes 1 or 2 arguments");
    assert_eq!(err("min()").message, "min takes at least 1 argument");
}

#[test]
fn a29_arity_checked_before_evaluation() {
    let e = err("abs(1/0, 2)");
    assert_eq!(e.message, "abs takes 1 arguments");
}

#[test]
fn a30_round_half_away_from_zero() {
    assert_eq!(eval("round(2.5)"), Ok(num(3.0)));
    assert_eq!(eval("round(-2.5)"), Ok(num(-3.0)));
    assert_eq!(eval("round(1.5)"), Ok(num(2.0)));
}

#[test]
fn a31_round_places_validation() {
    let e = err("round(1.5, 11)");
    assert_eq!(e.message, "round: places must be an integer from 0 to 10");
    let e = err("round(1.5, 2.5)");
    assert_eq!(e.message, "round: places must be an integer from 0 to 10");
    let e = err("round(1.5, -1)");
    assert_eq!(e.message, "round: places must be an integer from 0 to 10");
}

#[test]
fn a32_abs_min_max_sum_avg() {
    assert_eq!(eval("abs(-7)"), Ok(num(7.0)));
    assert_eq!(eval("min(3, 1, 2)"), Ok(num(1.0)));
    assert_eq!(eval("max(3, 1, 2)"), Ok(num(3.0)));
    assert_eq!(eval("sum(1, 2, 3.5)"), Ok(num(6.5)));
    assert_eq!(eval("avg(2, 4)"), Ok(num(3.0)));
}

#[test]
fn a33_text_functions() {
    assert_eq!(eval("len(\"hello\")"), Ok(num(5.0)));
    assert_eq!(eval("upper(\"aB\")"), Ok(text("AB")));
    assert_eq!(eval("lower(\"aB\")"), Ok(text("ab")));
    assert_eq!(eval("trim(\"  x  \")"), Ok(text("x")));
}

#[test]
fn a34_if_is_lazy() {
    assert_eq!(eval("if(true, 1, 1/0)"), Ok(num(1.0)));
    assert_eq!(eval("if(false, missing, 2)"), Ok(num(2.0)));
    assert_eq!(eval("if(0, \"a\", \"b\")"), Ok(text("b")));
}

#[test]
fn a34_if_does_not_look_up_untaken_branch() {
    let result = evaluate("if(true, a, b)", &|name| {
        if name == "a" { Some(num(1.0)) } else { panic!("looked up {name}") }
    });
    assert_eq!(result, Ok(num(1.0)));
}

#[test]
fn a35_unknown_function() {
    let e = err("nope(1)");
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "unknown function: nope");
}

#[test]
fn a36_references_dedup_and_order() {
    assert_eq!(references("= A * b + a"), Ok(vec!["a".to_string(), "b".to_string()]));
}

#[test]
fn a36_references_excludes_function_names() {
    assert_eq!(references("round(x)"), Ok(vec!["x".to_string()]));
}

#[test]
fn a36_references_includes_if_branches() {
    assert_eq!(references("if(c, a, b)"), Ok(vec!["c".to_string(), "a".to_string(), "b".to_string()]));
}

#[test]
fn a36_references_does_not_check_functions() {
    assert_eq!(references("abs(1, 2)"), Ok(Vec::new()));
    assert_eq!(references("nope(x)"), Ok(vec!["x".to_string()]));
}

#[test]
fn a36_references_reports_parse_errors() {
    match references("1 +") {
        Ok(values) => panic!("expected an error, got {values:?}"),
        Err(e) => assert_eq!(e.message, "unexpected end of formula"),
    }
}

#[test]
fn w_arithmetic_examples() {
    assert_eq!(eval_with("= count * price", &[("count", num(3.0)), ("price", num(2.5))]), Ok(num(7.5)));
    assert_eq!(eval("2 + 3 * 4"), Ok(num(14.0)));
    assert_eq!(eval("(2 + 3) * 4"), Ok(num(20.0)));
    assert_eq!(eval("2 ^ 3 ^ 2"), Ok(num(512.0)));
    assert_eq!(eval("-2 ^ 2"), Ok(num(-4.0)));
    assert_eq!(eval("7 mod 3"), Ok(num(1.0)));
    assert_eq!(eval("-7 mod 3"), Ok(num(-1.0)));
}

#[test]
fn w_text_examples() {
    assert_eq!(eval("=\"Total: \" & round(7.456, 2)"), Ok(text("Total: 7.46")));
    assert_eq!(eval("\"say \"\"hi\"\"\""), Ok(text("say \"hi\"")));
    assert_eq!(eval("1 & 2"), Ok(text("12")));
}

#[test]
fn w_comparison_examples() {
    assert_eq!(eval("\"10\" > \"9\""), Ok(Val::Bool(true)));
    assert_eq!(eval("\"apple\" < \"Banana\""), Ok(Val::Bool(true)));
}

#[test]
fn w_error_examples() {
    let e = err("1/0");
    assert_eq!(e.at, 1);
    assert_eq!(e.message, "division by zero");

    let e = err("\"a\" + 1");
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "not a number: \"a\"");

    let e = err("missing + 1");
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "unknown name: missing");

    match eval_with("x * 2", &[("x", num(1e308))]) {
        Ok(value) => panic!("expected an error, got {value:?}"),
        Err(e) => {
            assert_eq!(e.at, 0);
            assert_eq!(e.message, "not a finite number");
        }
    }
}

#[test]
fn w_if_examples() {
    let src = "if(qty > 0, \"in stock\", \"sold out\")";
    assert_eq!(eval_with(src, &[("qty", num(5.0))]), Ok(text("in stock")));
    assert_eq!(eval_with(src, &[("qty", num(0.0))]), Ok(text("sold out")));
    assert_eq!(eval("if(true, 1, 1/0)"), Ok(num(1.0)));
}

#[test]
fn w_round_examples() {
    assert_eq!(eval("round(2.5)"), Ok(num(3.0)));
    assert_eq!(eval("round(-2.5)"), Ok(num(-3.0)));
    assert_eq!(eval("round(7.456, 2)"), Ok(num(7.46)));
}

#[test]
fn w_function_examples() {
    assert_eq!(eval("len(\"hello\")"), Ok(num(5.0)));
    assert_eq!(eval("min(3, 1, 2)"), Ok(num(1.0)));
    assert_eq!(eval("true and not false"), Ok(Val::Bool(true)));
}

#[test]
fn w_reference_examples() {
    assert_eq!(references("= A * b + a"), Ok(vec!["a".to_string(), "b".to_string()]));
    assert_eq!(references("round(x)"), Ok(vec!["x".to_string()]));
}

#[test]
fn w_depth_examples() {
    let ok = format!("{}1{}", "(".repeat(MAX_DEPTH), ")".repeat(MAX_DEPTH));
    assert_eq!(eval(&ok), Ok(num(1.0)));
    let deep = format!("{}1{}", "(".repeat(MAX_DEPTH + 1), ")".repeat(MAX_DEPTH + 1));
    let e = err(&deep);
    assert_eq!(e.at, 64);
    assert_eq!(e.message, "formula too deeply nested");
}

#[test]
fn w_to_text_examples() {
    assert_eq!(to_text(&num(-0.0)), "0");
    assert_eq!(to_text(&num(f64::INFINITY)), "inf");
}

#[test]
fn no_panic_on_odd_input() {
    let sources = [
        "",
        " ",
        "=",
        "= ",
        "(",
        ")",
        "()",
        "\"",
        "\"\"\"",
        "1..2",
        "@",
        "not",
        "1 +",
        "round(",
        "round(1,",
        "if(1,2,3,4)",
        "1e3",
        "0/0",
        "1,,2",
        "1 2 3",
        "(((((",
        "\u{00e9}",
        "1 \u{00e9}",
        "'x'",
        "a..b",
        "..",
        "1.",
        ".",
        ",",
        "&",
        "1 &",
        "true false",
        "if(true)",
        "round(1, -1)",
        "round(1, 99)",
        "1/0.0",
    ];
    for src in sources {
        let _ = evaluate(src, &|_| None);
        let _ = references(src);
        let _ = to_text(&num(f64::NAN));
        let _ = to_text(&text(src));
        let _ = to_text(&Val::Bool(false));
    }
}

#[test]
fn no_panic_on_odd_lookup_values() {
    let values = [num(f64::NAN), num(f64::INFINITY), num(-0.0), text(""), text("abc"), Val::Bool(true)];
    let sources = ["x", "x + 1", "x & \"\"", "if(x, 1, 2)", "x = x", "round(x)", "len(x)"];
    for value in &values {
        let value = value.clone();
        for src in sources {
            let _ = evaluate(src, &|name| {
                if name == "x" { Some(value.clone()) } else { None }
            });
        }
    }
}
