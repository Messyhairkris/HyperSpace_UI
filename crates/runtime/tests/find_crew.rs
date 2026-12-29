//! Tests for hs_runtime::find written from its contract alone (Deepak, of the Crew).
#![allow(clippy::float_cmp)]

use hs_runtime::find::{Entry, Hit, NO_FIT, find, fit, one_slip, words};

fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "Go to card".to_string(),
            group: "Cards".to_string(),
            also: vec!["jump".to_string(), "open".to_string(), "navigate".to_string()],
        },
        Entry {
            name: "Play sound".to_string(),
            group: "Sound".to_string(),
            also: vec!["audio".to_string(), "music".to_string(), "noise".to_string()],
        },
        Entry {
            name: "Stop sound".to_string(),
            group: "Sound".to_string(),
            also: vec!["silence".to_string(), "mute".to_string(), "quiet".to_string()],
        },
        Entry { name: "Show message".to_string(), group: "Words".to_string(), also: vec!["alert".to_string(), "popup".to_string()] },
        Entry {
            name: "Set a value".to_string(),
            group: "Values".to_string(),
            also: vec!["change".to_string(), "store".to_string(), "assign".to_string()],
        },
        Entry {
            name: "Show or hide".to_string(),
            group: "Looks".to_string(),
            also: vec!["visible".to_string(), "hidden".to_string(), "toggle".to_string()],
        },
        Entry { name: "Wait".to_string(), group: "Timing".to_string(), also: vec!["delay".to_string(), "pause".to_string(), "sleep".to_string()] },
        Entry {
            name: "Send message".to_string(),
            group: "Words".to_string(),
            also: vec!["post".to_string(), "announce".to_string(), "report".to_string()],
        },
        Entry { name: "Caf\u{e9} \u{130}dle".to_string(), group: "Timing".to_string(), also: vec!["pause".to_string()] },
    ]
}

fn blank_hits(n: usize) -> Vec<Hit> {
    (0..n).map(|i| Hit { index: i, score: 0, marks: vec![] }).collect()
}

// ---------- W1 ----------

#[test]
fn w1_words_splits_runs_row1() {
    assert_eq!(words("Go to card"), vec![(0, "go".to_string()), (3, "to".to_string()), (6, "card".to_string())]);
}

#[test]
fn w1_words_multibyte_offsets_row2() {
    // "  Caf\u{e9}-\u{130}dle 42!": e-acute and dotted I are 2 bytes each, so the
    // runs start at 2, 8 and 14.
    assert_eq!(words("  Caf\u{e9}-\u{130}dle 42!"), vec![(2, "caf\u{e9}".to_string()), (8, "i\u{307}dle".to_string()), (14, "42".to_string()),]);
}

#[test]
fn w1_words_no_alphanumeric_gives_empty() {
    assert_eq!(words(""), vec![]);
    assert_eq!(words("   "), vec![]);
    assert_eq!(words("!?,.-"), vec![]);
}

#[test]
fn w1_words_drops_separators_and_keeps_digits() {
    assert_eq!(words("a_b9--C"), vec![(0, "a".to_string()), (2, "b9".to_string()), (6, "c".to_string())]);
}

// ---------- S1 ----------

#[test]
fn s1_one_char_changed_row3() {
    assert!(one_slip("sond", "send"));
}

#[test]
fn s1_one_char_added_row4() {
    assert!(one_slip("sond", "sound"));
}

#[test]
fn s1_one_char_left_out_row5() {
    assert!(one_slip("sound", "sond"));
}

#[test]
fn s1_neighbours_swapped_row6() {
    assert!(one_slip("vlaue", "value"));
}

#[test]
fn s1_equal_words_never_slip_row7() {
    assert!(!one_slip("sound", "sound"));
    assert!(!one_slip("", ""));
    assert!(!one_slip("a", "a"));
}

#[test]
fn s1_two_changes_is_false_row8() {
    assert!(!one_slip("abc", "xyz"));
    assert!(!one_slip("abc", "abcdd"));
    assert!(!one_slip("abcd", "ab"));
}

#[test]
fn s1_works_on_chars_not_bytes() {
    // e-acute is 2 bytes but one char: changing it is one slip.
    assert!(one_slip("caf\u{e9}", "cafe"));
    // Dotted I (2 bytes) vs "i" (1 byte) is one char changed, not a byte edit.
    assert!(one_slip("\u{130}", "i"));
    // Swapping two multi-byte neighbours is one slip.
    assert!(one_slip("\u{e9}\u{e0}", "\u{e0}\u{e9}"));
}

// ---------- F0-F7 ----------

#[test]
fn f0_name_word_equals_row9() {
    let e = entries();
    assert_eq!(fit("go", &e[0]), 0);
}

#[test]
fn f1_name_word_starts_with_row10() {
    let e = entries();
    assert_eq!(fit("ca", &e[0]), 1);
}

#[test]
fn f2_also_word_equals_row11() {
    let e = entries();
    assert_eq!(fit("jump", &e[0]), 2);
}

#[test]
fn f3_also_word_starts_with_row12() {
    let e = entries();
    assert_eq!(fit("nav", &e[0]), 3);
}

#[test]
fn f4_name_word_contains_row13() {
    let e = entries();
    assert_eq!(fit("ound", &e[1]), 4);
}

#[test]
fn f5_group_word_starts_with_row14() {
    let e = entries();
    assert_eq!(fit("cards", &e[0]), 5);
}

#[test]
fn f6_name_word_one_slip_row15() {
    let e = entries();
    assert_eq!(fit("sond", &e[1]), 6);
}

#[test]
fn f7_also_word_one_slip_row16() {
    let e = entries();
    assert_eq!(fit("opem", &e[0]), 7);
}

#[test]
fn fit_no_fit_row17() {
    let e = entries();
    assert_eq!(fit("xyz", &e[0]), NO_FIT);
    assert_eq!(NO_FIT, 1000);
}

#[test]
fn f6_needs_four_chars_row18() {
    let e = entries();
    // "opn" is 3 chars, so F6 cannot fire even though it is one slip from "open".
    assert_eq!(fit("opn", &e[0]), NO_FIT);
}

#[test]
fn fit_first_matching_rule_wins() {
    let e = entries();
    // "sound" equals a name word (F0) of E1, so F0 wins over F4/F6.
    assert_eq!(fit("sound", &e[1]), 0);
    // "s" starts a name word (F1) of E2, so F1 wins over F4.
    assert_eq!(fit("s", &e[2]), 1);
    // "pause" equals an also word (F2) of E6, so F2 wins over F3.
    assert_eq!(fit("pause", &e[6]), 2);
    // "pau" starts an also word (F3) of E6, so F3 wins over F5.
    assert_eq!(fit("pau", &e[6]), 3);
    // "tim" starts the group word "timing" (F5) of E6.
    assert_eq!(fit("tim", &e[6]), 5);
}

#[test]
fn f6_accepts_prefix_of_name_word_one_char_longer() {
    let e = entries();
    // "sounds" is 6 chars; n = 5 gives "sound", one slip from "sounds" (added 's').
    assert_eq!(fit("sounds", &e[1]), 6);
}

// ---------- N1 ----------

#[test]
fn n1_blank_empty_returns_all_in_order_row19() {
    let e = entries();
    assert_eq!(find(&e, ""), blank_hits(9));
}

#[test]
fn n1_blank_whitespace_returns_all_in_order_row20() {
    let e = entries();
    assert_eq!(find(&e, "   "), blank_hits(9));
}

#[test]
fn n1_single_word_row21() {
    let e = entries();
    assert_eq!(find(&e, "go"), vec![Hit { index: 0, score: 0, marks: vec![(0, 2)] }]);
}

#[test]
fn n1_typed_is_lowercased_row22() {
    let e = entries();
    assert_eq!(find(&e, "GO"), vec![Hit { index: 0, score: 0, marks: vec![(0, 2)] }]);
}

#[test]
fn n1_two_entries_same_score_row23() {
    let e = entries();
    assert_eq!(find(&e, "sound"), vec![Hit { index: 1, score: 0, marks: vec![(5, 10)] }, Hit { index: 2, score: 0, marks: vec![(5, 10)] },]);
}

#[test]
fn n1_two_words_scores_sum_row24() {
    let e = entries();
    assert_eq!(find(&e, "show mes"), vec![Hit { index: 3, score: 1, marks: vec![(0, 4), (5, 8)] }]);
}

#[test]
fn n1_also_word_equal_row25() {
    let e = entries();
    assert_eq!(find(&e, "jump"), vec![Hit { index: 0, score: 2, marks: vec![] }]);
}

#[test]
fn n1_also_word_prefix_row26() {
    let e = entries();
    assert_eq!(find(&e, "nav"), vec![Hit { index: 0, score: 3, marks: vec![] }]);
}

#[test]
fn n1_name_word_contains_row27() {
    let e = entries();
    assert_eq!(find(&e, "ound"), vec![Hit { index: 1, score: 4, marks: vec![(6, 10)] }, Hit { index: 2, score: 4, marks: vec![(6, 10)] },]);
}

#[test]
fn n1_group_word_prefix_row28() {
    let e = entries();
    assert_eq!(find(&e, "cards"), vec![Hit { index: 0, score: 5, marks: vec![] }]);
}

#[test]
fn n1_one_slip_row29() {
    let e = entries();
    assert_eq!(
        find(&e, "sond"),
        vec![Hit { index: 1, score: 6, marks: vec![] }, Hit { index: 2, score: 6, marks: vec![] }, Hit { index: 7, score: 6, marks: vec![] },]
    );
}

#[test]
fn n1_swap_slip_row30() {
    let e = entries();
    assert_eq!(find(&e, "vlaue"), vec![Hit { index: 4, score: 6, marks: vec![] }]);
}

#[test]
fn n1_no_match_is_empty_row31() {
    let e = entries();
    assert_eq!(find(&e, "xyz"), vec![]);
}

#[test]
fn n1_ranking_row32() {
    let e = entries();
    assert_eq!(
        find(&e, "i"),
        vec![
            Hit { index: 8, score: 1, marks: vec![(6, 11)] },
            Hit { index: 6, score: 4, marks: vec![(2, 3)] },
            Hit { index: 5, score: 4, marks: vec![(9, 10)] },
        ]
    );
}

#[test]
fn n1_ranking_row33() {
    let e = entries();
    assert_eq!(
        find(&e, "s"),
        vec![
            Hit { index: 2, score: 1, marks: vec![(0, 1)] },
            Hit { index: 4, score: 1, marks: vec![(0, 1)] },
            Hit { index: 3, score: 1, marks: vec![(0, 1)] },
            Hit { index: 5, score: 1, marks: vec![(0, 1)] },
            Hit { index: 7, score: 1, marks: vec![(0, 1)] },
            Hit { index: 1, score: 1, marks: vec![(5, 6)] },
            Hit { index: 6, score: 3, marks: vec![] },
        ]
    );
}

#[test]
fn n1_repeated_word_counted_twice_row34() {
    let e = entries();
    assert_eq!(find(&e, "ca ca"), vec![Hit { index: 8, score: 2, marks: vec![(0, 2)] }, Hit { index: 0, score: 2, marks: vec![(6, 8)] },]);
}

#[test]
fn n1_empty_entries_row35() {
    assert_eq!(find(&[], "go"), vec![]);
}

#[test]
fn n1_empty_entries_blank_row36() {
    assert_eq!(find(&[], ""), vec![]);
}

#[test]
fn n1_rejected_entry_has_no_effect() {
    let e = entries();
    // "go xyz": E0 fits "go" but not "xyz", so E0 is rejected entirely.
    assert_eq!(find(&e, "go xyz"), vec![]);
}

// ---------- M1 ----------

#[test]
fn m1_marks_whole_word_when_lowercase_changes_length() {
    let e = entries();
    // E8's name word "\u{130}dle" is 5 raw bytes but 6 bytes lower-cased, so the
    // whole original word at bytes 6..11 is marked.
    assert_eq!(
        find(&e, "i"),
        vec![
            Hit { index: 8, score: 1, marks: vec![(6, 11)] },
            Hit { index: 6, score: 4, marks: vec![(2, 3)] },
            Hit { index: 5, score: 4, marks: vec![(9, 10)] },
        ]
    );
}

#[test]
fn m1_marks_join_touching_and_overlapping_ranges() {
    let list = vec![Entry { name: "abcde".to_string(), group: String::new(), also: vec![] }];
    // "ab" is F1 -> (0, 2); "bc" is F4 -> first occurrence at (1, 3); they overlap,
    // so the joined range is (0, 3). Score 1 + 4 = 5.
    assert_eq!(find(&list, "ab bc"), vec![Hit { index: 0, score: 5, marks: vec![(0, 3)] }]);
}

#[test]
fn m1_marks_sorted_by_start_then_end() {
    let list = vec![Entry { name: "one two".to_string(), group: String::new(), also: vec![] }];
    // "two" is F0 -> (4, 7); "one" is F0 -> (0, 3); output sorted by start.
    assert_eq!(find(&list, "two one"), vec![Hit { index: 0, score: 0, marks: vec![(0, 3), (4, 7)] }]);
}

#[test]
fn m1_no_marks_for_f2_f3_f5_f6_f7() {
    let e = entries();
    // F2 (also equals), F3 (also prefix), F5 (group prefix), F6/F7 (slips) add nothing.
    assert_eq!(find(&e, "jump"), vec![Hit { index: 0, score: 2, marks: vec![] }]);
    assert_eq!(find(&e, "nav"), vec![Hit { index: 0, score: 3, marks: vec![] }]);
    assert_eq!(find(&e, "cards"), vec![Hit { index: 0, score: 5, marks: vec![] }]);
    assert_eq!(find(&e, "vlaue"), vec![Hit { index: 4, score: 6, marks: vec![] }]);
}

// ---------- robustness ----------

#[test]
fn odd_inputs_never_panic() {
    let e = entries();
    let long = "a".repeat(300);
    let typed_cases = [
        "",
        " ",
        "!!!",
        "\u{e9}",
        "\u{130}",
        "i\u{307}",
        "e\u{301}",
        "\u{65e5}\u{672c}\u{8a9e}",
        "a b c",
        "  go  ",
        "GO TO CARD",
        long.as_str(),
        "NaN",
        "inf",
        "-inf",
        "0",
        "42",
    ];
    for t in typed_cases {
        let _ = words(t);
        let _ = one_slip(t, "sound");
        let _ = one_slip("sound", t);
        let _ = one_slip(t, t);
        let _ = find(&e, t);
        for entry in &e {
            let _ = fit(t, entry);
        }
    }
    assert_eq!(find(&e, "!!!"), blank_hits(9));
    assert_eq!(find(&[], "!!!"), vec![]);
}

#[test]
fn empty_name_and_empty_group_never_panic() {
    let list = vec![
        Entry { name: String::new(), group: String::new(), also: vec![] },
        Entry { name: "---".to_string(), group: "!!!".to_string(), also: vec![String::new(), "  ".to_string()] },
    ];
    assert_eq!(find(&list, "go"), vec![]);
    assert_eq!(find(&list, ""), blank_hits(2));
    assert_eq!(fit("go", &list[0]), NO_FIT);
    assert_eq!(fit("go", &list[1]), NO_FIT);
}

#[test]
fn marks_never_cut_inside_a_character() {
    let e = entries();
    let typed_cases = ["i", "s", "ca ca", "caf\u{e9}", "\u{130}", "\u{e9}", "i\u{307}", "sound", "xyz", "a b c"];
    for t in typed_cases {
        for hit in find(&e, t) {
            let name = &e[hit.index].name;
            for (start, end) in hit.marks {
                assert!(start <= end, "range {start}..{end} is reversed");
                assert!(end <= name.len(), "range {start}..{end} past end of {name:?}");
                assert!(name.is_char_boundary(start), "start {start} inside a char");
                assert!(name.is_char_boundary(end), "end {end} inside a char");
            }
        }
    }
}
