//! Integration tests for HyperSpace's stable formula recalculation order.

use hs_runtime::recalc::{Cycle, affected, order};

fn formulas(spec: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    spec.iter().map(|(name, references)| ((*name).to_string(), references.iter().map(|name| (*name).to_string()).collect())).collect()
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn rule_a1_names_compare_case_insensitively_and_keep_first_spelling() {
    let data = formulas(&[("Total", &["base"]), ("base", &[]), ("OTHER", &["TOTAL"])]);
    assert_eq!(order(&data), Ok(strings(&["base", "Total", "OTHER"])));
    assert_eq!(affected(&data, &strings(&["tOtAl"])), strings(&["OTHER"]));
}

#[test]
fn rule_a2_later_duplicate_is_ignored_whole() {
    let data = formulas(&[("First", &[]), ("first", &["first", "missing"]), ("last", &["FIRST"])]);
    assert_eq!(order(&data), Ok(strings(&["First", "last"])));
    assert_eq!(affected(&data, &strings(&["first"])), strings(&["last"]));
    assert_eq!(affected(&data, &strings(&["missing"])), strings(&[]));
}

#[test]
fn rule_a3_inputs_self_references_and_repeated_references() {
    let data = formulas(&[("a", &["x", "x", "X"]), ("b", &[])]);
    assert_eq!(order(&data), Ok(strings(&["a", "b"])));
    assert_eq!(affected(&data, &strings(&["x"])), strings(&["a"]));

    let self_cycle = formulas(&[("loop", &["LOOP"])]);
    assert_eq!(order(&self_cycle), Err(Cycle { names: strings(&["loop"]) }));
}

#[test]
fn rule_a4_every_formula_follows_the_formulas_it_reads() {
    let data = formulas(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]);
    assert_eq!(order(&data), Ok(strings(&["a", "b", "c"])));
}

#[test]
fn rule_a5_earliest_free_formula_goes_first_at_every_step() {
    let data = formulas(&[("c", &["b"]), ("b", &["a"]), ("a", &[]), ("d", &[])]);
    // Place a, then b becomes free and precedes d; c then precedes d too.
    assert_eq!(order(&data), Ok(strings(&["a", "b", "c", "d"])));
}

#[test]
fn rule_a6_success_returns_all_formulas_and_empty_input_succeeds() {
    assert_eq!(order(&[]), Ok(strings(&[])));
    let data = formulas(&[("one", &[]), ("two", &["one"])]);
    assert_eq!(order(&data), Ok(strings(&["one", "two"])));
}

#[test]
fn rule_a7_cycle_lists_cycle_and_readers_but_not_their_inputs() {
    let data = formulas(&[("before", &[]), ("a", &["b", "before"]), ("b", &["a"]), ("after", &["a"]), ("side", &[])]);
    assert_eq!(order(&data), Err(Cycle { names: strings(&["a", "b", "after"]) }));
}

#[test]
fn rule_a8_affected_is_the_transitive_closure_in_stable_order() {
    let data = formulas(&[("d", &[]), ("b", &["a"]), ("a", &["x"]), ("c", &["b"]), ("unrelated", &["y"])]);
    assert_eq!(affected(&data, &strings(&["x"])), strings(&["a", "b", "c"]));
}

#[test]
fn rule_a9_changed_formula_does_not_rerun_merely_because_it_is_named() {
    let data = formulas(&[("a", &["x"]), ("b", &["a"]), ("c", &["y"])]);
    assert_eq!(affected(&data, &strings(&["a"])), strings(&["b"]));
    assert_eq!(affected(&data, &strings(&["a", "x"])), strings(&["a", "b"]));
    assert_eq!(affected(&data, &strings(&["c"])), strings(&[]));
}

#[test]
fn rule_a10_affected_drops_cycles_and_keeps_the_stable_order() {
    let data = formulas(&[("hub", &[]), ("a", &["b"]), ("b", &["a"]), ("tail", &["a"]), ("target", &["Hub"]), ("later", &["target"])]);
    assert_eq!(affected(&data, &strings(&["HUB"])), strings(&["target", "later"]));
}

#[test]
fn rule_a11_odd_empty_nan_infinity_unknown_and_unicode_names_never_panic() {
    assert_eq!(order(&[]), Ok(strings(&[])));
    assert_eq!(affected(&[], &strings(&["anything"])), strings(&[]));
    assert_eq!(affected(&formulas(&[("a", &[])]), &[]), strings(&[]));

    let data =
        formulas(&[("", &["missing"]), ("\u{3a3}", &[]), ("\u{3c3}", &["NaN"]), ("\u{221e}", &["", "", "NaN", "inf"]), (" finale ", &["\u{221e}"])]);
    assert_eq!(order(&data), Ok(strings(&["", "\u{3a3}", "\u{221e}", " finale "])));
    // The duplicate lowercase sigma is ignored; infinity and its reader are affected by NaN.
    assert_eq!(affected(&data, &strings(&["NAN"])), strings(&["\u{221e}", " finale "]));

    let numeric_words = formulas(&[("NaN", &["infinity"]), ("infinity", &[])]);
    assert_eq!(order(&numeric_words), Ok(strings(&["infinity", "NaN"])));
}

#[test]
fn worked_example_01_empty_order() {
    assert_eq!(order(&[]), Ok(strings(&[])));
}

#[test]
fn worked_example_02_reversed_chain() {
    let data = formulas(&[("c", &["b"]), ("b", &["a"])]);
    assert_eq!(order(&data), Ok(strings(&["b", "c"])));
}

#[test]
fn worked_example_03_three_formula_chain() {
    let data = formulas(&[("a", &[]), ("b", &["a"]), ("c", &["b"])]);
    assert_eq!(order(&data), Ok(strings(&["a", "b", "c"])));
}

#[test]
fn worked_example_04_diamond() {
    let data = formulas(&[("base", &["x"]), ("left", &["base"]), ("right", &["base"]), ("top", &["left", "right"])]);
    assert_eq!(order(&data), Ok(strings(&["base", "left", "right", "top"])));
}

#[test]
fn worked_example_05_independent_formulas_keep_input_order() {
    let data = formulas(&[("a", &[]), ("b", &[]), ("c", &[])]);
    assert_eq!(order(&data), Ok(strings(&["a", "b", "c"])));
}

#[test]
fn worked_example_06_self_cycle() {
    let data = formulas(&[("loop", &["loop"])]);
    assert_eq!(order(&data), Err(Cycle { names: strings(&["loop"]) }));
}

#[test]
fn worked_example_07_cycle_and_its_reader() {
    let data = formulas(&[("a", &["b"]), ("b", &["a"]), ("c", &["a"]), ("d", &[])]);
    assert_eq!(order(&data), Err(Cycle { names: strings(&["a", "b", "c"]) }));
}

#[test]
fn worked_example_08_duplicate_name_keeps_first() {
    let data = formulas(&[("Total", &["x"]), ("total", &["y"])]);
    assert_eq!(order(&data), Ok(strings(&["Total"])));
}

#[test]
fn worked_example_09_case_insensitive_reference_and_duplicate() {
    let data = formulas(&[("sub", &[]), ("total", &["SUB"]), ("TOTAL", &["x"])]);
    assert_eq!(order(&data), Ok(strings(&["sub", "total"])));
}

#[test]
fn worked_example_10_unknown_references_are_inputs() {
    let data = formulas(&[("a", &["x", "y"]), ("b", &[])]);
    assert_eq!(order(&data), Ok(strings(&["a", "b"])));
}

#[test]
fn worked_example_11_repeated_references_count_once() {
    let data = formulas(&[("a", &["x", "x", "x"]), ("b", &[])]);
    assert_eq!(order(&data), Ok(strings(&["a", "b"])));
}

#[test]
fn worked_example_12_affected_input_closure() {
    let data = formulas(&[("a", &["x"]), ("b", &["a"]), ("c", &["y"])]);
    assert_eq!(affected(&data, &strings(&["x"])), strings(&["a", "b"]));
}

#[test]
fn worked_example_13_changed_formula_only_causes_readers_to_rerun() {
    let data = formulas(&[("a", &["x"]), ("b", &["a"]), ("c", &["y"])]);
    assert_eq!(affected(&data, &strings(&["a"])), strings(&["b"]));
}

#[test]
fn worked_example_14_unread_changed_name_affects_nothing() {
    let data = formulas(&[("a", &["x"]), ("b", &["a"]), ("c", &["y"])]);
    assert_eq!(affected(&data, &strings(&["zzz"])), strings(&[]));
}

#[test]
fn worked_example_15_affected_uses_global_stable_order() {
    let data = formulas(&[("d", &[]), ("b", &["a"]), ("a", &["x"]), ("c", &["b"])]);
    assert_eq!(affected(&data, &strings(&["x"])), strings(&["a", "b", "c"]));
}

#[test]
fn worked_example_16_affected_excludes_cycle_formulas() {
    let data = formulas(&[("a", &["b"]), ("b", &["a"]), ("c", &["x"])]);
    assert_eq!(affected(&data, &strings(&["x"])), strings(&["c"]));
}

#[test]
fn worked_example_17_changed_name_matches_formula_case_insensitively() {
    let data = formulas(&[("total", &["Sub"]), ("sub", &[])]);
    assert_eq!(affected(&data, &strings(&["SUB"])), strings(&["total"]));
}

#[test]
fn worked_example_18_empty_changed_list_affects_nothing() {
    let data = formulas(&[("a", &[])]);
    assert_eq!(affected(&data, &[]), strings(&[]));
}
