#![allow(clippy::approx_constant)] // 3.14 is round(3.14159, 2), not pi
//! Integration tests for `hs_runtime::formula`, written from the contract alone.

use hs_runtime::formula::{FormulaError, MAX_DEPTH, MAX_LEN, Val, evaluate, references, to_text};

fn none(_: &str) -> Option<Val> {
    None
}

// Owns its pairs, so the returned closure borrows nothing and needs no lifetime.
fn lookup(pairs: &[(&str, Val)]) -> impl Fn(&str) -> Option<Val> {
    let owned: Vec<(String, Val)> = pairs.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect();
    move |name: &str| owned.iter().find(|(k, _)| k.as_str() == name).map(|(_, v)| v.clone())
}

fn expect_err(src: &str, at: usize, message: &str) {
    let got = evaluate(src, &none);
    assert_eq!(got, Err(FormulaError { at, message: message.to_string() }));
}

fn expect_err_refs(src: &str, at: usize, message: &str) {
    let got = references(src);
    assert_eq!(got, Err(FormulaError { at, message: message.to_string() }));
}

fn nested(n: usize) -> String {
    let mut s = String::new();
    for _ in 0..n {
        s.push('(');
    }
    s.push('1');
    for _ in 0..n {
        s.push(')');
    }
    s
}

// ---- Rules A1-A36 -------------------------------------------------------

#[test]
fn rule_a1_source_limit() {
    expect_err(&"1".repeat(MAX_LEN + 1), 0, "formula too long");
    // Exactly MAX_LEN is not too long: 10_000 digits parse to infinity -> A26.
    expect_err(&"1".repeat(MAX_LEN), 0, "not a finite number");
}

#[test]
fn rule_a2_whitespace() {
    assert_eq!(evaluate("  1\t+\t2  ", &none), Ok(Val::Num(3.0)));
    assert_eq!(evaluate("\t= 1", &none), Ok(Val::Num(1.0)));
}

#[test]
fn rule_a3_empty() {
    expect_err("", 0, "empty formula");
    expect_err("   ", 3, "empty formula");
    expect_err("=", 1, "empty formula");
    expect_err("=  ", 3, "empty formula");
    expect_err("\t", 1, "empty formula");
}

#[test]
fn rule_a4_numbers() {
    assert_eq!(evaluate("12", &none), Ok(Val::Num(12.0)));
    assert_eq!(evaluate("1.5", &none), Ok(Val::Num(1.5)));
    assert_eq!(evaluate(".5", &none), Ok(Val::Num(0.5)));
    assert_eq!(evaluate("5.", &none), Ok(Val::Num(5.0)));
    // No exponent: `1e3` is 1 then the name e3 -> trailing input (A15).
    expect_err("1e3", 1, "unexpected e3");
}

#[test]
fn rule_a5_strings() {
    assert_eq!(evaluate("\"say \"\"hi\"\"\"", &none), Ok(Val::Text("say \"hi\"".into())));
    assert_eq!(evaluate("\"\"", &none), Ok(Val::Text(String::new())));
    expect_err("\"abc", 0, "unterminated string");
    expect_err("1 + \"abc", 4, "unterminated string");
}

#[test]
fn rule_a6_names_and_keywords() {
    let lk = lookup(&[("count", Val::Num(3.0)), ("a_1", Val::Num(7.0))]);
    assert_eq!(evaluate("COUNT", &lk), Ok(Val::Num(3.0)));
    assert_eq!(evaluate("A_1", &lk), Ok(Val::Num(7.0)));
    assert_eq!(evaluate("True", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("FALSE", &none), Ok(Val::Bool(false)));
}

#[test]
fn rule_a7_operators() {
    assert_eq!(evaluate("1 <> 2", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("1 <= 2", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("1 >= 2", &none), Ok(Val::Bool(false)));
    assert_eq!(evaluate("1 < 2", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("1 > 2", &none), Ok(Val::Bool(false)));
}

#[test]
fn rule_a8_unknown_character() {
    expect_err("1 + .", 4, "unexpected .");
    expect_err("@", 0, "unexpected @");
    expect_err("1 $ 2", 2, "unexpected $");
}

#[test]
fn rule_a9_unexpected_token_exact_text() {
    expect_err("1 1.50", 2, "unexpected 1.50");
    expect_err("1 \"x\"", 2, "unexpected \"x\"");
    expect_err("1 foo", 2, "unexpected foo");
    expect_err("1 + + 2", 4, "unexpected +");
}

#[test]
fn rule_a10_precedence() {
    assert_eq!(evaluate("2 + 3 * 4", &none), Ok(Val::Num(14.0)));
    assert_eq!(evaluate("(2 + 3) * 4", &none), Ok(Val::Num(20.0)));
    assert_eq!(evaluate("2 * 3 + 4", &none), Ok(Val::Num(10.0)));
    // `&` binds looser than `+`: (1 + 2) & 3.
    assert_eq!(evaluate("1 + 2 & 3", &none), Ok(Val::Text("33".into())));
}

#[test]
fn rule_a11_pow_and_unary_minus() {
    assert_eq!(evaluate("2 ^ 3 ^ 2", &none), Ok(Val::Num(512.0)));
    assert_eq!(evaluate("2 ^ -3", &none), Ok(Val::Num(0.125)));
    assert_eq!(evaluate("-2 ^ 2", &none), Ok(Val::Num(-4.0)));
}

#[test]
fn rule_a12_not_binds_looser_than_comparison() {
    let lk = lookup(&[("a", Val::Num(1.0)), ("b", Val::Num(2.0))]);
    assert_eq!(evaluate("not a = b", &lk), Ok(Val::Bool(true)));
    assert_eq!(evaluate("not 1 = 1", &none), Ok(Val::Bool(false)));
}

#[test]
fn rule_a13_leading_equals() {
    assert_eq!(evaluate("= 1 + 2", &none), Ok(Val::Num(3.0)));
    assert_eq!(evaluate("=1", &none), Ok(Val::Num(1.0)));
    assert_eq!(evaluate("1 = 2", &none), Ok(Val::Bool(false)));
}

#[test]
fn rule_a14_depth() {
    assert_eq!(evaluate(&nested(MAX_DEPTH), &none), Ok(Val::Num(1.0)));
    expect_err(&nested(MAX_DEPTH + 1), MAX_DEPTH, "formula too deeply nested");
    let unary = format!("{}1", "-".repeat(MAX_DEPTH + 1));
    expect_err(&unary, MAX_DEPTH, "formula too deeply nested");
}

#[test]
fn rule_a15_trailing_input() {
    expect_err("1 2", 2, "unexpected 2");
    expect_err("1 + 2 3", 6, "unexpected 3");
}

#[test]
fn rule_a16_unexpected_end() {
    expect_err("1 +", 3, "unexpected end of formula");
    expect_err("(", 1, "unexpected end of formula");
    expect_err("1 + (", 5, "unexpected end of formula");
}

#[test]
fn rule_a17_numeric_reading() {
    assert_eq!(evaluate("true + 1", &none), Ok(Val::Num(2.0)));
    assert_eq!(evaluate("false + 1", &none), Ok(Val::Num(1.0)));
    assert_eq!(evaluate("\" 42 \" + 0", &none), Ok(Val::Num(42.0)));
    assert_eq!(evaluate("\"1e3\" * 1", &none), Ok(Val::Num(1000.0)));
}

#[test]
fn rule_a18_not_a_number() {
    expect_err("\"a\" + 1", 0, "not a number: \"a\"");
    expect_err("\"  X  \" + 1", 0, "not a number: \"  X  \"");
    expect_err("1 + \"b\"", 4, "not a number: \"b\"");
}

#[test]
fn rule_a19_concatenation() {
    assert_eq!(evaluate("1 & 2", &none), Ok(Val::Text("12".into())));
    assert_eq!(evaluate("\"a\" & 1", &none), Ok(Val::Text("a1".into())));
    assert_eq!(evaluate("true & false", &none), Ok(Val::Text("truefalse".into())));
    assert_eq!(evaluate("1.5 & \"\"", &none), Ok(Val::Text("1.5".into())));
}

#[test]
fn rule_a20_comparison() {
    assert_eq!(evaluate("\"10\" > \"9\"", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("\"apple\" < \"Banana\"", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("1 = \"1\"", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("\"abc\" = \"ABC\"", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("\"abc\" <> \"ABC\"", &none), Ok(Val::Bool(false)));
    // NaN compares false, and `<>` with NaN is true.
    assert_eq!(evaluate("((-1) ^ 0.5) = 1", &none), Ok(Val::Bool(false)));
    assert_eq!(evaluate("((-1) ^ 0.5) <> 1", &none), Ok(Val::Bool(true)));
}

#[test]
fn rule_a21_truthiness() {
    assert_eq!(evaluate("if(\"TRUE\", 1, 2)", &none), Ok(Val::Num(1.0)));
    assert_eq!(evaluate("if(\" 2 \", 1, 2)", &none), Ok(Val::Num(1.0)));
    assert_eq!(evaluate("if(\"0\", 1, 2)", &none), Ok(Val::Num(2.0)));
    assert_eq!(evaluate("if(\"abc\", 1, 2)", &none), Ok(Val::Num(2.0)));
    assert_eq!(evaluate("if(0, 1, 2)", &none), Ok(Val::Num(2.0)));
    assert_eq!(evaluate("if(3, 1, 2)", &none), Ok(Val::Num(1.0)));
}

#[test]
fn rule_a22_and_or() {
    assert_eq!(evaluate("true and false", &none), Ok(Val::Bool(false)));
    assert_eq!(evaluate("true or false", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("1 and 2", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("0 or 0", &none), Ok(Val::Bool(false)));
    // Both sides are always evaluated, left then right.
    expect_err("false and (1/0)", 12, "division by zero");
    expect_err("true or missing", 8, "unknown name: missing");
}

#[test]
fn rule_a23_not() {
    assert_eq!(evaluate("not true", &none), Ok(Val::Bool(false)));
    assert_eq!(evaluate("not 0", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("not \"abc\"", &none), Ok(Val::Bool(true)));
    assert_eq!(evaluate("not 1", &none), Ok(Val::Bool(false)));
}

#[test]
fn rule_a24_zero_divisor() {
    expect_err("1/0", 1, "division by zero");
    expect_err("1 mod 0", 2, "division by zero");
    expect_err("1 / -0.0", 2, "division by zero");
    // Operands are converted (A18) before the zero check.
    expect_err("\"a\" / 0", 0, "not a number: \"a\"");
    expect_err("1 / \"b\"", 4, "not a number: \"b\"");
}

#[test]
fn rule_a25_mod_and_pow() {
    assert_eq!(evaluate("-7 mod 3", &none), Ok(Val::Num(-1.0)));
    assert_eq!(evaluate("7 mod -3", &none), Ok(Val::Num(1.0)));
    assert_eq!(evaluate("2 ^ 10", &none), Ok(Val::Num(1024.0)));
    let got = evaluate("2 ^ 0.5", &none);
    assert!(matches!(got, Ok(Val::Num(n)) if (n - std::f64::consts::SQRT_2).abs() < 1e-12));
}

#[test]
fn rule_a26_finite_result() {
    expect_err("10 ^ 400", 0, "not a finite number");
    expect_err("(-1) ^ 0.5", 0, "not a finite number");
    // The check is on the final value only.
    assert_eq!(evaluate("if(true, 1, 10 ^ 400)", &none), Ok(Val::Num(1.0)));
}

#[test]
fn rule_a27_to_text() {
    assert_eq!(to_text(&Val::Text("x".into())), "x");
    assert_eq!(to_text(&Val::Bool(true)), "true");
    assert_eq!(to_text(&Val::Bool(false)), "false");
    assert_eq!(to_text(&Val::Num(0.0)), "0");
    assert_eq!(to_text(&Val::Num(-0.0)), "0");
    assert_eq!(to_text(&Val::Num(f64::NAN)), "NaN");
    assert_eq!(to_text(&Val::Num(f64::INFINITY)), "inf");
    assert_eq!(to_text(&Val::Num(f64::NEG_INFINITY)), "-inf");
    assert_eq!(to_text(&Val::Num(3.0)), "3");
    assert_eq!(to_text(&Val::Num(1.5)), "1.5");
}

#[test]
fn rule_a28_names() {
    expect_err("missing + 1", 0, "unknown name: missing");
    expect_err("1 + Missing", 4, "unknown name: missing");
    // A name followed by `(` is a call, never a lookup.
    expect_err("foo(1)", 0, "unknown function: foo");
}

#[test]
fn rule_a29_functions_and_arity() {
    expect_err("round()", 0, "round takes 1 or 2 arguments");
    expect_err("round(1, 2, 3)", 0, "round takes 1 or 2 arguments");
    expect_err("abs()", 0, "abs takes 1 arguments");
    expect_err("min()", 0, "min takes at least 1 argument");
    expect_err("foo(1)", 0, "unknown function: foo");
    // The count is checked before any argument is evaluated.
    expect_err("abs(1/0, 2)", 0, "abs takes 1 arguments");
}

#[test]
fn rule_a30_round() {
    assert_eq!(evaluate("round(2.5)", &none), Ok(Val::Num(3.0)));
    assert_eq!(evaluate("round(-2.5)", &none), Ok(Val::Num(-3.0)));
    assert_eq!(evaluate("round(7.456, 2)", &none), Ok(Val::Num(7.46)));
    assert_eq!(evaluate("round(3.14159, 2)", &none), Ok(Val::Num(3.14)));
    assert_eq!(evaluate("round(1.5, 0)", &none), Ok(Val::Num(2.0)));
}

#[test]
fn rule_a31_round_places() {
    let msg = "round: places must be an integer from 0 to 10";
    expect_err("round(1.5, -1)", 11, msg);
    expect_err("round(1.5, 11)", 11, msg);
    expect_err("round(1.5, 1.5)", 11, msg);
    assert_eq!(evaluate("round(1.5, 2.0)", &none), Ok(Val::Num(1.5)));
}

#[test]
fn rule_a32_abs_min_max_sum_avg() {
    assert_eq!(evaluate("abs(-3)", &none), Ok(Val::Num(3.0)));
    assert_eq!(evaluate("abs(\"-5\")", &none), Ok(Val::Num(5.0)));
    assert_eq!(evaluate("min(3, 1, 2)", &none), Ok(Val::Num(1.0)));
    assert_eq!(evaluate("max(3, 1, 2)", &none), Ok(Val::Num(3.0)));
    assert_eq!(evaluate("sum(1, 2, 3)", &none), Ok(Val::Num(6.0)));
    assert_eq!(evaluate("avg(1, 2, 3, 4)", &none), Ok(Val::Num(2.5)));
}

#[test]
fn rule_a33_len_upper_lower_trim() {
    assert_eq!(evaluate("len(\"hello\")", &none), Ok(Val::Num(5.0)));
    assert_eq!(evaluate("len(123)", &none), Ok(Val::Num(3.0)));
    assert_eq!(evaluate("upper(\"aBc\")", &none), Ok(Val::Text("ABC".into())));
    assert_eq!(evaluate("lower(\"aBc\")", &none), Ok(Val::Text("abc".into())));
    assert_eq!(evaluate("trim(\"  x  \")", &none), Ok(Val::Text("x".into())));
}

#[test]
fn rule_a34_if() {
    assert_eq!(evaluate("if(true, 1, 1/0)", &none), Ok(Val::Num(1.0)));
    assert_eq!(evaluate("if(false, 1/0, 2)", &none), Ok(Val::Num(2.0)));
    assert_eq!(evaluate("if(1, \"a\", \"b\")", &none), Ok(Val::Text("a".into())));
}

#[test]
fn rule_a35_evaluation_order() {
    expect_err("missing1 + missing2", 0, "unknown name: missing1");
    expect_err("(1/0) + missing", 2, "division by zero");
    expect_err("missing + (1/0)", 0, "unknown name: missing");
}

#[test]
fn rule_a36_references() {
    assert_eq!(references("= A * b + a"), Ok(vec!["a".to_string(), "b".to_string()]));
    assert_eq!(references("round(x)"), Ok(vec!["x".to_string()]));
    assert_eq!(references("if(c, a, b)"), Ok(vec!["c".to_string(), "a".to_string(), "b".to_string()]));
    // No evaluation: division by zero and unknown functions are not errors.
    assert_eq!(references("1/0"), Ok(Vec::new()));
    assert_eq!(references("foo(x)"), Ok(vec!["x".to_string()]));
    expect_err_refs("", 0, "empty formula");
    expect_err_refs("1 +", 3, "unexpected end of formula");
}

// ---- Worked examples W1-W31 --------------------------------------------

#[test]
fn worked_w1_count_times_price() {
    let lk = lookup(&[("count", Val::Num(3.0)), ("price", Val::Num(2.5))]);
    assert_eq!(evaluate("= count * price", &lk), Ok(Val::Num(7.5)));
}

#[test]
fn worked_w2_total_text() {
    assert_eq!(evaluate("=\"Total: \" & round(7.456, 2)", &none), Ok(Val::Text("Total: 7.46".into())));
}

#[test]
fn worked_w3_precedence() {
    assert_eq!(evaluate("2 + 3 * 4", &none), Ok(Val::Num(14.0)));
}

#[test]
fn worked_w4_parentheses() {
    assert_eq!(evaluate("(2 + 3) * 4", &none), Ok(Val::Num(20.0)));
}

#[test]
fn worked_w5_pow_right_assoc() {
    assert_eq!(evaluate("2 ^ 3 ^ 2", &none), Ok(Val::Num(512.0)));
}

#[test]
fn worked_w6_unary_minus_below_pow() {
    assert_eq!(evaluate("-2 ^ 2", &none), Ok(Val::Num(-4.0)));
}

#[test]
fn worked_w7_mod() {
    assert_eq!(evaluate("7 mod 3", &none), Ok(Val::Num(1.0)));
}

#[test]
fn worked_w8_mod_negative_dividend() {
    assert_eq!(evaluate("-7 mod 3", &none), Ok(Val::Num(-1.0)));
}

#[test]
fn worked_w9_numeric_string_compare() {
    assert_eq!(evaluate("\"10\" > \"9\"", &none), Ok(Val::Bool(true)));
}

#[test]
fn worked_w10_text_compare_case_insensitive() {
    assert_eq!(evaluate("\"apple\" < \"Banana\"", &none), Ok(Val::Bool(true)));
}

#[test]
fn worked_w11_division_by_zero() {
    expect_err("1/0", 1, "division by zero");
}

#[test]
fn worked_w12_if_in_stock() {
    let lk = lookup(&[("qty", Val::Num(5.0))]);
    assert_eq!(evaluate("if(qty > 0, \"in stock\", \"sold out\")", &lk), Ok(Val::Text("in stock".into())));
}

#[test]
fn worked_w13_if_sold_out() {
    let lk = lookup(&[("qty", Val::Num(0.0))]);
    assert_eq!(evaluate("if(qty > 0, \"in stock\", \"sold out\")", &lk), Ok(Val::Text("sold out".into())));
}

#[test]
fn worked_w14_if_skips_other_branch() {
    assert_eq!(evaluate("if(true, 1, 1/0)", &none), Ok(Val::Num(1.0)));
}

#[test]
fn worked_w15_round_half_away() {
    assert_eq!(evaluate("round(2.5)", &none), Ok(Val::Num(3.0)));
}

#[test]
fn worked_w16_round_negative_half_away() {
    assert_eq!(evaluate("round(-2.5)", &none), Ok(Val::Num(-3.0)));
}

#[test]
fn worked_w17_text_plus_number() {
    expect_err("\"a\" + 1", 0, "not a number: \"a\"");
}

#[test]
fn worked_w18_unknown_name() {
    expect_err("missing + 1", 0, "unknown name: missing");
}

#[test]
fn worked_w19_references_order() {
    assert_eq!(references("= A * b + a"), Ok(vec!["a".to_string(), "b".to_string()]));
}

#[test]
fn worked_w20_references_call() {
    assert_eq!(references("round(x)"), Ok(vec!["x".to_string()]));
}

#[test]
fn worked_w21_depth_64_ok() {
    assert_eq!(evaluate(&nested(64), &none), Ok(Val::Num(1.0)));
}

#[test]
fn worked_w22_depth_65_err() {
    expect_err(&nested(65), 64, "formula too deeply nested");
}

#[test]
fn worked_w23_doubled_quotes() {
    assert_eq!(evaluate("\"say \"\"hi\"\"\"", &none), Ok(Val::Text("say \"hi\"".into())));
}

#[test]
fn worked_w24_concat_numbers() {
    assert_eq!(evaluate("1 & 2", &none), Ok(Val::Text("12".into())));
}

#[test]
fn worked_w25_and_not() {
    assert_eq!(evaluate("true and not false", &none), Ok(Val::Bool(true)));
}

#[test]
fn worked_w26_round_two_places() {
    assert_eq!(evaluate("round(7.456, 2)", &none), Ok(Val::Num(7.46)));
}

#[test]
fn worked_w27_len_hello() {
    assert_eq!(evaluate("len(\"hello\")", &none), Ok(Val::Num(5.0)));
}

#[test]
fn worked_w28_min_three() {
    assert_eq!(evaluate("min(3, 1, 2)", &none), Ok(Val::Num(1.0)));
}

#[test]
fn worked_w29_overflow_to_infinity() {
    // x = 1e308, so x * 2 is infinite -> A26 at 0. Needs the lookup, not `none`.
    let lk = lookup(&[("x", Val::Num(1e308))]);
    let got = evaluate("x * 2", &lk);
    assert_eq!(got, Err(FormulaError { at: 0, message: "not a finite number".to_string() }));
}

#[test]
fn worked_w30_to_text_negative_zero() {
    assert_eq!(to_text(&Val::Num(-0.0)), "0");
}

#[test]
fn worked_w31_to_text_infinity() {
    assert_eq!(to_text(&Val::Num(f64::INFINITY)), "inf");
}

// ---- Odd inputs that must return, never panic --------------------------

#[test]
fn odd_inputs_never_panic() {
    let odd = [
        "",
        " ",
        "=",
        "==",
        "()",
        "(",
        ")",
        "1 +",
        "+ 1",
        "1 ** 2",
        "1 // 2",
        "1 ^",
        "^ 2",
        "not",
        "and",
        "or",
        "mod",
        "1 mod",
        "\"",
        "\"\"\"",
        "1 &",
        "& 1",
        "if(",
        "if()",
        "if(1)",
        "if(1, 2)",
        "round(1, 2, 3, 4)",
        "min()",
        "sum()",
        "avg()",
        "len()",
        "upper()",
        "trim()",
        "1e",
        ".",
        "..",
        "1..2",
        "1,2",
        "1 2 3",
        "((((((((((1))))))))))",
        "not not not not 1",
        "-----1",
        "1 + @",
        "0 ^ -1",
        "(-1) ^ 0.5",
        "10 ^ 400",
        "1 / 0",
        "0 / 0",
        "1 mod 0",
        "round(1.5, 100)",
        "round(1.5, -100)",
        "round(1.5, 1e400)",
        "x",
        "x(1)",
        "1 = 1 = 1",
        "true and true and true",
        "1 < 2 < 3",
        "if(true, if(true, 1, 2), 3)",
    ];
    for src in odd {
        let _ = evaluate(src, &none);
        let _ = references(src);
    }
    let values = [
        Val::Num(f64::NAN),
        Val::Num(f64::INFINITY),
        Val::Num(f64::NEG_INFINITY),
        Val::Num(-0.0),
        Val::Num(1e308),
        Val::Text(String::new()),
        Val::Text("  ".into()),
        Val::Text("NaN".into()),
        Val::Text("inf".into()),
        Val::Bool(true),
        Val::Bool(false),
    ];
    for v in &values {
        let _ = to_text(v);
    }
    // Landing note: the pairs get a name so they outlive `lk` under edition 2024's temporary rules.
    let pairs = [("x", Val::Num(f64::NAN)), ("y", Val::Num(f64::INFINITY)), ("t", Val::Text("  ".into()))];
    let lk = lookup(&pairs);
    for src in ["x + 1", "y * 2", "t + 1", "x = x", "x <> x", "if(x, 1, 2)", "len(t)"] {
        let _ = evaluate(src, &lk);
    }
}
