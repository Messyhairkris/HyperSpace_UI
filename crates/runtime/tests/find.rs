//! The Crew's hidden tests for hs_runtime::find (Gordon, as the PA), kept with the module.
#![allow(clippy::useless_vec, clippy::assertions_on_constants)]

use hs_runtime::find::{Entry, Hit, NO_FIT, find, fit, one_slip, words};

fn entry(name: &str, group: &str, also: &[&str]) -> Entry {
    Entry { name: name.to_string(), group: group.to_string(), also: also.iter().map(|s| s.to_string()).collect() }
}

fn entries() -> Vec<Entry> {
    vec![
        entry("Go to card", "Cards", &["jump", "open", "navigate"]),
        entry("Play sound", "Sound", &["audio", "music", "noise"]),
        entry("Stop sound", "Sound", &["silence", "mute", "quiet"]),
        entry("Show message", "Words", &["alert", "popup"]),
        entry("Set a value", "Values", &["change", "store", "assign"]),
        entry("Show or hide", "Looks", &["visible", "hidden", "toggle"]),
        entry("Wait", "Timing", &["delay", "pause", "sleep"]),
        entry("Send message", "Words", &["post", "announce", "report"]),
        entry("Café İdle", "Timing", &["pause"]),
    ]
}

fn hit(index: usize, score: u32, marks: &[(usize, usize)]) -> Hit {
    Hit { index, score, marks: marks.to_vec() }
}

fn check(got: Vec<Hit>, want: Vec<Hit>) {
    assert!(got == want, "got {:?}, want {:?}", got, want);
}

#[test]
fn rule_w1_words_go_to_card() {
    let got = words("Go to card");
    assert!(got == vec![(0, "go".to_string()), (3, "to".to_string()), (6, "card".to_string()),]);
}

#[test]
fn rule_w1_words_offsets_multibyte_and_lowercase() {
    let got = words("  Café-İdle 42!");
    assert!(got == vec![(2, "café".to_string()), (8, "i\u{307}dle".to_string()), (14, "42".to_string()),]);
}

#[test]
fn rule_w1_words_empty_and_separators() {
    assert!(words("").is_empty());
    assert!(words("   !?-_,. ").is_empty());
    let got = words("a_b");
    assert!(got == vec![(0, "a".to_string()), (2, "b".to_string())]);
}

#[test]
fn rule_s1_one_changed() {
    assert!(one_slip("sond", "send"));
    assert!(one_slip("ab", "ac"));
    assert!(one_slip("é", "e"));
    assert!(!one_slip("abc", "xyz"));
}

#[test]
fn rule_s1_one_added() {
    assert!(one_slip("sond", "sound"));
    assert!(one_slip("", "a"));
    assert!(one_slip("car", "card"));
    assert!(one_slip("abc", "xabc"));
    assert!(!one_slip("car", "carton"));
}

#[test]
fn rule_s1_one_left_out() {
    assert!(one_slip("sound", "sond"));
    assert!(one_slip("a", ""));
    assert!(one_slip("card", "car"));
    assert!(!one_slip("card", "can"));
    assert!(!one_slip("é", "e\u{301}"));
}

#[test]
fn rule_s1_neighbours_swapped() {
    assert!(one_slip("vlaue", "value"));
    assert!(one_slip("ab", "ba"));
    assert!(one_slip("aab", "aba"));
    assert!(!one_slip("abcd", "cdab"));
}

#[test]
fn rule_s1_equal_is_not_a_slip() {
    assert!(!one_slip("sound", "sound"));
    assert!(!one_slip("", ""));
    assert!(!one_slip("aa", "aa"));
}

#[test]
fn rule_f0_name_word_equals() {
    let e = entries();
    assert!(fit("go", &e[0]) == 0);
    assert!(fit("sound", &e[1]) == 0);
}

#[test]
fn rule_f1_name_word_starts_with() {
    let e = entries();
    assert!(fit("ca", &e[0]) == 1);
    assert!(fit("sh", &e[3]) == 1);
}

#[test]
fn rule_f2_also_word_equals() {
    let e = entries();
    assert!(fit("jump", &e[0]) == 2);
    assert!(fit("audio", &e[1]) == 2);
}

#[test]
fn rule_f3_also_word_starts_with() {
    let e = entries();
    assert!(fit("nav", &e[0]) == 3);
    assert!(fit("mus", &e[1]) == 3);
}

#[test]
fn rule_f4_name_word_contains() {
    let e = entries();
    assert!(fit("ound", &e[1]) == 4);
    assert!(fit("how", &e[3]) == 4);
}

#[test]
fn rule_f5_group_word_starts_with() {
    let e = entries();
    assert!(fit("cards", &e[0]) == 5);
    assert!(fit("values", &e[4]) == 5);
}

#[test]
fn rule_f6_name_one_slip_and_threshold() {
    let e = entries();
    assert!(fit("sond", &e[1]) == 6);
    assert!(fit("sund", &e[1]) == 6);
    assert!(fit("vlaue", &e[4]) == 6);
    assert!(fit("opn", &e[0]) == NO_FIT);
    let n_plus = vec![entry("Abcxdef", "G", &[])];
    assert!(fit("abcde", &n_plus[0]) == 6);
    let n_minus = vec![entry("Abcdxy", "G", &[])];
    assert!(fit("abcde", &n_minus[0]) == 6);
}

#[test]
fn rule_f7_also_one_slip() {
    let e = entries();
    assert!(fit("opem", &e[0]) == 7);
    assert!(fit("audoi", &e[1]) == 7);
    assert!(fit("navigate", &e[0]) == 2);
}

#[test]
fn rule_fit_first_match_wins() {
    let e = entries();
    assert!(fit("sound", &e[1]) == 0);
    assert!(fit("jump", &e[0]) == 2);
    assert!(fit("nav", &e[0]) == 3);
    assert!(fit("cards", &e[0]) == 5);
    assert!(fit("ch", &e[4]) == 3);
    assert!(fit("xyz", &e[0]) == NO_FIT);
}

#[test]
fn rule_n1_blank_returns_every_entry() {
    let e = entries();
    let want: Vec<Hit> = (0..e.len()).map(|i| Hit { index: i, score: 0, marks: vec![] }).collect();
    check(find(&e, ""), want.clone());
    check(find(&e, "   "), want.clone());
    check(find(&e, " !!! "), want);
}

#[test]
fn rule_n1_every_typed_word_must_fit() {
    let e = entries();
    check(find(&e, "show zzz"), vec![]);
    assert!(find(&e, "show").len() == 2);
}

#[test]
fn rule_n1_repeated_typed_word_counts_each_time() {
    let e = entries();
    check(find(&e, "ca ca"), vec![hit(8, 2, &[(0, 2)]), hit(0, 2, &[(6, 8)])]);
}

#[test]
fn rule_n1_order_score_prefix_length_input() {
    let e = entries();
    check(
        find(&e, "s"),
        vec![
            hit(2, 1, &[(0, 1)]),
            hit(4, 1, &[(0, 1)]),
            hit(3, 1, &[(0, 1)]),
            hit(5, 1, &[(0, 1)]),
            hit(7, 1, &[(0, 1)]),
            hit(1, 1, &[(5, 6)]),
            hit(6, 3, &[]),
        ],
    );
}

#[test]
fn rule_n1_empty_entries() {
    assert!(find(&[], "go").is_empty());
    assert!(find(&[], "").is_empty());
}

#[test]
fn rule_m1_only_rules_0_1_4_mark() {
    let e = entries();
    check(find(&e, "jump"), vec![hit(0, 2, &[])]);
    check(find(&e, "nav"), vec![hit(0, 3, &[])]);
    check(find(&e, "cards"), vec![hit(0, 5, &[])]);
    let opem = vec![entry("Go to card", "Cards", &["jump", "open", "navigate"])];
    check(find(&opem, "opem"), vec![hit(0, 7, &[])]);
}

#[test]
fn rule_m1_first_word_and_first_place() {
    let e = vec![entry("Message message", "G", &[])];
    check(find(&e, "sage"), vec![hit(0, 4, &[(3, 7)])]);
    let e2 = vec![entry("Show show", "G", &[])];
    check(find(&e2, "show"), vec![hit(0, 0, &[(0, 4)])]);
    let e3 = vec![entry("banana band", "G", &[])];
    check(find(&e3, "ana"), vec![hit(0, 4, &[(1, 4)])]);
}

#[test]
fn rule_m1_ranges_join_when_touching_or_overlapping() {
    let e = vec![entry("Foobar", "G", &[])];
    check(find(&e, "foo oob"), vec![hit(0, 5, &[(0, 4)])]);
    check(find(&e, "foo bar"), vec![hit(0, 5, &[(0, 6)])]);
    let e2 = vec![entry("Fooxbar", "G", &[])];
    check(find(&e2, "foo bar"), vec![hit(0, 5, &[(0, 3), (4, 7)])]);
}

#[test]
fn rule_m1_lowercase_byte_length_change_marks_whole_word() {
    let e = entries();
    check(find(&e, "i"), vec![hit(8, 1, &[(6, 11)]), hit(6, 4, &[(2, 3)]), hit(5, 4, &[(9, 10)])]);
    let e2 = vec![entry("İİ", "G", &[])];
    check(find(&e2, "i"), vec![hit(0, 1, &[(0, 4)])]);
}

#[test]
fn no_panic_and_marks_stay_on_char_boundaries() {
    let mut e = entries();
    e.push(entry("", "", &[]));
    e.push(entry("  \t\n ", "---", &["", "  "]));
    e.push(entry("İİ", "G", &["\u{130}"]));
    e.push(entry("e\u{301}e\u{301}", "é", &["éé"]));
    e.push(entry("Kİİ", "G", &[]));
    let queries = [
        "",
        "   ",
        "go",
        "İ",
        "i",
        "i\u{307}",
        "e",
        "e\u{301}",
        "é",
        "K",
        "ki",
        "kii",
        "G",
        "g",
        "---",
        "!",
        "a b c",
        "sound sound",
        "zzzzzzzzzz",
        "İİ İİ",
        "😀",
        "😀 go",
        "abcdefghijklmnopqrstuvwxyz",
    ];
    for q in queries {
        let hits = find(&e, q);
        for h in &hits {
            assert!(h.index < e.len());
            let name = &e[h.index].name;
            let mut prev: Option<usize> = None;
            for &(s, en) in &h.marks {
                assert!(s <= en, "range {}..{} reversed for {:?}", s, en, q);
                assert!(en <= name.len(), "range {}..{} outside {:?}", s, en, name);
                assert!(name.is_char_boundary(s), "start {} not boundary in {:?}", s, name);
                assert!(name.is_char_boundary(en), "end {} not boundary in {:?}", en, name);
                if let Some(p) = prev {
                    assert!(p < s, "ranges not joined or sorted for {:?}", q);
                }
                prev = Some(en);
            }
        }
    }
}

#[test]
fn no_panic_odd_inputs() {
    let e = entries();
    let long = "a".repeat(300);
    let odd = "aİb\u{301}🎉\u{200d}x";
    let five = "a".repeat(5);
    assert!(find(&e, long.as_str()).is_empty());
    let _ = find(&e, odd);
    let weird = vec![entry("", "", &[""]), entry("----", "...", &["!!!"]), entry("🎉🎉", "😀", &["🎉"]), entry("\u{301}\u{301}", "é", &["e\u{301}"])];
    for q in ["", "!", "🎉", "\u{301}", "e\u{301}", "é", five.as_str()] {
        let _ = find(&weird, q);
    }
    let e0 = entry("", "", &[]);
    assert!(fit("", &e0) == NO_FIT);
    assert!(fit("anything", &e0) == NO_FIT);
    assert!(!one_slip("", ""));
    assert!(one_slip("", "x"));
}

#[test]
fn worked_01_words_go_to_card() {
    let got = words("Go to card");
    assert!(got == vec![(0, "go".to_string()), (3, "to".to_string()), (6, "card".to_string()),]);
}

#[test]
fn worked_02_words_offsets_multibyte_lowercase() {
    let got = words("  Café-İdle 42!");
    assert!(got == vec![(2, "café".to_string()), (8, "i\u{307}dle".to_string()), (14, "42".to_string()),]);
}

#[test]
fn worked_03_one_slip_changed() {
    assert!(one_slip("sond", "send"));
}

#[test]
fn worked_04_one_slip_added() {
    assert!(one_slip("sond", "sound"));
}

#[test]
fn worked_05_one_slip_left_out() {
    assert!(one_slip("sound", "sond"));
}

#[test]
fn worked_06_one_slip_swapped() {
    assert!(one_slip("vlaue", "value"));
}

#[test]
fn worked_07_one_slip_equal_false() {
    assert!(!one_slip("sound", "sound"));
}

#[test]
fn worked_08_one_slip_unrelated_false() {
    assert!(!one_slip("abc", "xyz"));
}

#[test]
fn worked_09_fit_f0() {
    let e = entries();
    assert!(fit("go", &e[0]) == 0);
}

#[test]
fn worked_10_fit_f1() {
    let e = entries();
    assert!(fit("ca", &e[0]) == 1);
}

#[test]
fn worked_11_fit_f2() {
    let e = entries();
    assert!(fit("jump", &e[0]) == 2);
}

#[test]
fn worked_12_fit_f3() {
    let e = entries();
    assert!(fit("nav", &e[0]) == 3);
}

#[test]
fn worked_13_fit_f4() {
    let e = entries();
    assert!(fit("ound", &e[1]) == 4);
}

#[test]
fn worked_14_fit_f5() {
    let e = entries();
    assert!(fit("cards", &e[0]) == 5);
}

#[test]
fn worked_15_fit_f6() {
    let e = entries();
    assert!(fit("sond", &e[1]) == 6);
}

#[test]
fn worked_16_fit_f7() {
    let e = entries();
    assert!(fit("opem", &e[0]) == 7);
}

#[test]
fn worked_17_fit_no_fit() {
    let e = entries();
    assert!(fit("xyz", &e[0]) == NO_FIT);
    assert!(NO_FIT == 1000);
}

#[test]
fn worked_18_fit_short_three_chars_no_slip() {
    let e = entries();
    assert!(fit("opn", &e[0]) == NO_FIT);
}

#[test]
fn worked_19_find_empty_string() {
    let e = entries();
    check(
        find(&e, ""),
        vec![
            hit(0, 0, &[]),
            hit(1, 0, &[]),
            hit(2, 0, &[]),
            hit(3, 0, &[]),
            hit(4, 0, &[]),
            hit(5, 0, &[]),
            hit(6, 0, &[]),
            hit(7, 0, &[]),
            hit(8, 0, &[]),
        ],
    );
}

#[test]
fn worked_20_find_spaces() {
    let e = entries();
    check(
        find(&e, "   "),
        vec![
            hit(0, 0, &[]),
            hit(1, 0, &[]),
            hit(2, 0, &[]),
            hit(3, 0, &[]),
            hit(4, 0, &[]),
            hit(5, 0, &[]),
            hit(6, 0, &[]),
            hit(7, 0, &[]),
            hit(8, 0, &[]),
        ],
    );
}

#[test]
fn worked_21_find_go() {
    let e = entries();
    check(find(&e, "go"), vec![hit(0, 0, &[(0, 2)])]);
}

#[test]
fn worked_22_find_upper_case_go() {
    let e = entries();
    check(find(&e, "GO"), vec![hit(0, 0, &[(0, 2)])]);
}

#[test]
fn worked_23_find_sound() {
    let e = entries();
    check(find(&e, "sound"), vec![hit(1, 0, &[(5, 10)]), hit(2, 0, &[(5, 10)])]);
}

#[test]
fn worked_24_find_show_mes() {
    let e = entries();
    check(find(&e, "show mes"), vec![hit(3, 1, &[(0, 4), (5, 8)])]);
}

#[test]
fn worked_25_find_jump() {
    let e = entries();
    check(find(&e, "jump"), vec![hit(0, 2, &[])]);
}

#[test]
fn worked_26_find_nav() {
    let e = entries();
    check(find(&e, "nav"), vec![hit(0, 3, &[])]);
}

#[test]
fn worked_27_find_ound() {
    let e = entries();
    check(find(&e, "ound"), vec![hit(1, 4, &[(6, 10)]), hit(2, 4, &[(6, 10)])]);
}

#[test]
fn worked_28_find_cards() {
    let e = entries();
    check(find(&e, "cards"), vec![hit(0, 5, &[])]);
}

#[test]
fn worked_29_find_sond() {
    let e = entries();
    check(find(&e, "sond"), vec![hit(1, 6, &[]), hit(2, 6, &[]), hit(7, 6, &[])]);
}

#[test]
fn worked_30_find_vlaue() {
    let e = entries();
    check(find(&e, "vlaue"), vec![hit(4, 6, &[])]);
}

#[test]
fn worked_31_find_xyz() {
    let e = entries();
    check(find(&e, "xyz"), vec![]);
}

#[test]
fn worked_32_find_i_accent_whole_word_mark() {
    let e = entries();
    check(find(&e, "i"), vec![hit(8, 1, &[(6, 11)]), hit(6, 4, &[(2, 3)]), hit(5, 4, &[(9, 10)])]);
}

#[test]
fn worked_33_find_s_order_tie_breaks() {
    let e = entries();
    check(
        find(&e, "s"),
        vec![
            hit(2, 1, &[(0, 1)]),
            hit(4, 1, &[(0, 1)]),
            hit(3, 1, &[(0, 1)]),
            hit(5, 1, &[(0, 1)]),
            hit(7, 1, &[(0, 1)]),
            hit(1, 1, &[(5, 6)]),
            hit(6, 3, &[]),
        ],
    );
}

#[test]
fn worked_34_find_ca_ca_repeated_word() {
    let e = entries();
    check(find(&e, "ca ca"), vec![hit(8, 2, &[(0, 2)]), hit(0, 2, &[(6, 8)])]);
}

#[test]
fn worked_35_find_empty_entries_go() {
    check(find(&[], "go"), vec![]);
}

#[test]
fn worked_36_find_empty_entries_blank() {
    check(find(&[], ""), vec![]);
}
