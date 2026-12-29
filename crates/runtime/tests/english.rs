//! Gordon's hidden tests for the `english` contract (crew/hidden_tests/hyperspace/hidden_hs_english.rs).
#![allow(clippy::panic)]

use hs_runtime::english::{Act, Card, NotUnderstood, Rule, parse};

fn ok(sentence: &str) -> Rule {
    match parse(sentence) {
        Ok(rule) => rule,
        Err(e) => panic!("expected Ok for {:?}, got Err at {}: {}", sentence, e.at, e.message),
    }
}

fn bad(sentence: &str) -> NotUnderstood {
    match parse(sentence) {
        Ok(rule) => panic!("expected Err for {:?}, got {:?}", sentence, rule),
        Err(e) => e,
    }
}

fn rule(event: &str, object: Option<&str>, actions: Vec<Act>) -> Rule {
    Rule { event: event.to_string(), object: object.map(|s| s.to_string()), actions }
}

fn go(card: Card) -> Act {
    Act::GoTo(card)
}

fn named(name: &str) -> Card {
    Card::Named(name.to_string())
}

fn set(object: &str, property: &str, value: &str) -> Act {
    Act::Set { object: object.to_string(), property: property.to_string(), value: value.to_string() }
}

fn show(name: &str) -> Act {
    Act::Show(name.to_string())
}

fn hide(name: &str) -> Act {
    Act::Hide(name.to_string())
}

fn sound(name: &str) -> Act {
    Act::PlaySound(name.to_string())
}

// ---- N: normalising -------------------------------------------------------

#[test]
fn n1_words_match_case_insensitively_and_keep_their_spelling() {
    assert_eq!(ok("WHEN THE NEXT BUTTON IS CLICKED, BEEP"), rule("mouseUp", Some("NEXT"), vec![Act::Beep]));
}

#[test]
fn n1_bare_names_keep_the_sentence_spelling() {
    assert_eq!(ok("when the buyNow button is clicked, beep"), rule("mouseUp", Some("buyNow"), vec![Act::Beep]));
}

#[test]
fn n2_runs_of_spaces_are_one_separator() {
    assert_eq!(ok("When   the  Next   button is clicked,   go   to the next card"), rule("mouseUp", Some("Next"), vec![go(Card::Next)]));
}

#[test]
fn n3_one_trailing_period_is_ignored() {
    assert_eq!(ok("When the card opens, beep."), rule("openCard", None, vec![Act::Beep]));
}

#[test]
fn n3_one_trailing_bang_is_ignored() {
    assert_eq!(ok("Every frame, beep!"), rule("tick", None, vec![Act::Beep]));
}

#[test]
fn n3_only_one_trailing_character_is_dropped() {
    assert_eq!(bad("When the card opens, beep..").message, "did not understand \"beep.\"");
}

#[test]
fn n4_offsets_are_bytes_not_characters() {
    let s = "When the \"Caf\u{e9}\" button is clicked, zzz";
    let e = bad(s);
    assert_eq!(e.at, 36);
    assert_eq!(&s[..e.at], "When the \"Caf\u{e9}\" button is clicked, ");
    assert_eq!(e.message, "did not understand \"zzz\"");
}

#[test]
fn n5_a_quoted_name_drops_its_quotes() {
    assert_eq!(ok("When the \"Buy now\" button is clicked, beep"), rule("mouseUp", Some("Buy now"), vec![Act::Beep]));
}

#[test]
fn n5_a_quoted_name_keeps_its_inner_spaces() {
    assert_eq!(ok("When the \"  Big  Spinner  \" image is tapped, beep"), rule("mouseUp", Some("  Big  Spinner  "), vec![Act::Beep]));
}

#[test]
fn n6_a_kind_word_after_a_name_is_dropped() {
    assert_eq!(ok("When the card opens, show the Spinner image"), rule("openCard", None, vec![show("Spinner")]));
}

// ---- S: sentence shape ----------------------------------------------------

#[test]
fn s1_then_replaces_the_comma() {
    assert_eq!(ok("When the card closes then beep"), rule("closeCard", None, vec![Act::Beep]));
}

#[test]
fn s1_comma_then_is_still_one_separator() {
    assert_eq!(ok("When the card closes, then beep"), rule("closeCard", None, vec![Act::Beep]));
}

#[test]
fn s2_and_joins_actions() {
    assert_eq!(ok("When the card opens, show the Title and hide the Spinner"), rule("openCard", None, vec![show("Title"), hide("Spinner")]));
}

#[test]
fn s2_then_joins_actions() {
    assert_eq!(ok("When the card opens, show the Title then hide the Spinner"), rule("openCard", None, vec![show("Title"), hide("Spinner")]));
}

#[test]
fn s2_empty_actions_between_separators_are_ignored() {
    assert_eq!(ok("When the card opens, , beep"), rule("openCard", None, vec![Act::Beep]));
    assert_eq!(ok("When the card opens, beep,"), rule("openCard", None, vec![Act::Beep]));
}

#[test]
fn s2_a_separator_inside_a_quoted_value_is_not_a_separator() {
    assert_eq!(ok("When the card opens, set the text of T to \"Rock and Roll\""), rule("openCard", None, vec![set("T", "text", "Rock and Roll")]));
}

// ---- T: triggers ----------------------------------------------------------

#[test]
fn t1_every_tick() {
    assert_eq!(ok("every tick, beep"), rule("tick", None, vec![Act::Beep]));
}

#[test]
fn t1_every_frame() {
    assert_eq!(ok("Every frame, beep"), rule("tick", None, vec![Act::Beep]));
}

#[test]
fn t1_on_every_tick() {
    assert_eq!(ok("on every tick, go to the first card"), rule("tick", None, vec![go(Card::First)]));
}

#[test]
fn t1_on_every_frame() {
    assert_eq!(ok("On every frame, beep"), rule("tick", None, vec![Act::Beep]));
}

#[test]
fn t2_when_the_card_opens() {
    assert_eq!(ok("When the card opens, beep"), rule("openCard", None, vec![Act::Beep]));
}

#[test]
fn t2_when_the_card_is_opened() {
    assert_eq!(ok("When the card is opened, beep"), rule("openCard", None, vec![Act::Beep]));
}

#[test]
fn t2_when_the_card_appears() {
    assert_eq!(ok("When the card appears, beep"), rule("openCard", None, vec![Act::Beep]));
}

#[test]
fn t3_when_the_card_closes() {
    assert_eq!(ok("When the card closes, beep"), rule("closeCard", None, vec![Act::Beep]));
}

#[test]
fn t3_when_the_card_is_closed() {
    assert_eq!(ok("When the card is closed, beep"), rule("closeCard", None, vec![Act::Beep]));
}

#[test]
fn t4_change_with_a_kind_word() {
    assert_eq!(ok("When the Volume slider changes, beep"), rule("change", Some("Volume"), vec![Act::Beep]));
}

#[test]
fn t4_change_without_the() {
    assert_eq!(ok("When Slider changes, beep"), rule("change", Some("Slider"), vec![Act::Beep]));
}

#[test]
fn t5_mouse_up_clicked() {
    assert_eq!(ok("When the Next button is clicked, beep"), rule("mouseUp", Some("Next"), vec![Act::Beep]));
}

#[test]
fn t5_mouse_up_pressed() {
    assert_eq!(ok("When the Go button is pressed, beep"), rule("mouseUp", Some("Go"), vec![Act::Beep]));
}

#[test]
fn t5_mouse_up_tapped_with_a_quoted_name() {
    assert_eq!(ok("When the \"Done\" checkbox is tapped, beep"), rule("mouseUp", Some("Done"), vec![Act::Beep]));
}

#[test]
fn t5_a_kind_word_is_not_a_trigger_word() {
    assert_eq!(bad("When the Go button clicked, beep").message, "expected a trigger such as \"When the Next button is clicked\"");
}

#[test]
fn t6_the_card_is_a_name_when_it_is_clicked() {
    assert_eq!(ok("When the card is clicked, beep"), rule("mouseUp", Some("card"), vec![Act::Beep]));
}

// ---- A: actions -----------------------------------------------------------

#[test]
fn a1_every_card_keyword() {
    assert_eq!(
        ok("When the card opens, go to the next card, go to the previous card, go to the first card and go to the last card"),
        rule("openCard", None, vec![go(Card::Next), go(Card::Previous), go(Card::First), go(Card::Last)])
    );
}

#[test]
fn a1_the_is_optional() {
    assert_eq!(ok("When the card opens, go to first card"), rule("openCard", None, vec![go(Card::First)]));
}

#[test]
fn a2_go_to_a_named_card() {
    assert_eq!(ok("When the card opens, go to card Prizes"), rule("openCard", None, vec![go(named("Prizes"))]));
}

#[test]
fn a2_go_to_a_quoted_card() {
    assert_eq!(ok("When the card opens, go to card \"Prize card\""), rule("openCard", None, vec![go(named("Prize card"))]));
}

#[test]
fn a3_go_back() {
    assert_eq!(ok("When the card opens, go back"), rule("openCard", None, vec![go(Card::Previous)]));
}

#[test]
fn a4_set_a_quoted_value() {
    assert_eq!(ok("When the card opens, set the text of Total to \"0\""), rule("openCard", None, vec![set("Total", "text", "0")]));
}

#[test]
fn a4_set_a_plain_value() {
    assert_eq!(ok("When the card opens, set the label of me to Done"), rule("openCard", None, vec![set("me", "label", "Done")]));
}

#[test]
fn a4_set_a_value_of_several_words() {
    assert_eq!(ok("When the card opens, set the title of Note to Hello there"), rule("openCard", None, vec![set("Note", "title", "Hello there")]));
}

#[test]
fn a5_show_with_a_kind_word() {
    assert_eq!(ok("When the card opens, show the Spinner image"), rule("openCard", None, vec![show("Spinner")]));
}

#[test]
fn a6_hide_with_a_kind_word() {
    assert_eq!(ok("When the card opens, hide the \"Big Spinner\" image"), rule("openCard", None, vec![hide("Big Spinner")]));
}

#[test]
fn a7_play_the_sound() {
    assert_eq!(ok("When the card opens, play the sound Chime"), rule("openCard", None, vec![sound("Chime")]));
}

#[test]
fn a7_play_sound_without_the() {
    assert_eq!(ok("When the card opens, play sound Chime"), rule("openCard", None, vec![sound("Chime")]));
}

#[test]
fn a7_play_the_name() {
    assert_eq!(ok("When the card opens, play the Chime"), rule("openCard", None, vec![sound("Chime")]));
}

#[test]
fn a7_play_a_bare_name() {
    assert_eq!(ok("When the card opens, play Chime"), rule("openCard", None, vec![sound("Chime")]));
}

#[test]
fn a8_beep() {
    assert_eq!(ok("When the card opens, beep"), rule("openCard", None, vec![Act::Beep]));
}

#[test]
fn a9_a_value_stops_at_the_next_separator() {
    assert_eq!(bad("When the card opens, set the text of T to Rock and Roll").message, "did not understand \"Roll\"");
}

#[test]
fn a10_a_leftover_word_fails_the_action() {
    assert_eq!(bad("When the card opens, go to the next card now").message, "did not understand \"go to the next card now\"");
}

// ---- E: errors ------------------------------------------------------------

#[test]
fn e1_empty_sentence() {
    assert_eq!(bad(""), NotUnderstood { at: 0, message: "nothing to understand".to_string() });
}

#[test]
fn e1_blank_sentence() {
    assert_eq!(bad("  \t \n "), NotUnderstood { at: 0, message: "nothing to understand".to_string() });
}

#[test]
fn e2_unclosed_quote() {
    let e = bad("When the \"Buy now button is clicked, beep");
    assert_eq!(e.at, 9);
    assert_eq!(e.message, "unclosed quote");
}

#[test]
fn e2_unclosed_quote_beats_no_trigger() {
    let e = bad("\"oops");
    assert_eq!(e.at, 0);
    assert_eq!(e.message, "unclosed quote");
}

#[test]
fn e3_no_trigger() {
    assert_eq!(bad("Do the thing"), NotUnderstood { at: 0, message: "expected a trigger such as \"When the Next button is clicked\"".to_string() });
}

#[test]
fn e4_a_trigger_without_a_separator() {
    let e = bad("When the Next button is clicked go to the next card");
    assert_eq!(e.at, 31);
    assert_eq!(e.message, "expected a comma after the trigger");
}

#[test]
fn e4_a_trigger_at_the_end_of_the_sentence() {
    let e = bad("When the Next button is clicked");
    assert_eq!(e.at, 31);
    assert_eq!(e.message, "expected a comma after the trigger");
}

#[test]
fn e5_no_action_after_the_separator() {
    let e = bad("When the Next button is clicked,");
    assert_eq!(e.at, 32);
    assert_eq!(e.message, "expected an action");
}

#[test]
fn e5_only_separators_after_the_trigger() {
    let e = bad("When the card opens, and");
    assert_eq!(e.at, 21);
    assert_eq!(e.message, "expected an action");
}

#[test]
fn e6_an_unknown_action() {
    let e = bad("When the Next button is clicked, jump");
    assert_eq!(e.at, 33);
    assert_eq!(e.message, "did not understand \"jump\"");
}

#[test]
fn e6_an_unknown_action_keeps_its_words() {
    let e = bad("When the card opens, vanish now");
    assert_eq!(e.at, 21);
    assert_eq!(e.message, "did not understand \"vanish now\"");
}

#[test]
fn e7_the_first_failing_action_is_reported() {
    assert_eq!(bad("When the card opens, jump, fly").message, "did not understand \"jump\"");
}

// ---- no panic -------------------------------------------------------------

#[test]
fn never_panics_on_odd_input() {
    let inputs = [
        "",
        " ",
        "\t\n",
        ",",
        ",,,",
        "\"",
        "\"\"",
        "\"\"\"",
        "then",
        "and",
        "when",
        "when the",
        "when the card",
        "when the card opens",
        "every",
        "on",
        "on every",
        "go",
        "set",
        "show",
        "hide",
        "play",
        "beep,",
        "When the card opens,",
        "When the card opens,,",
        "When the card opens, ,",
        "When the card opens, \"",
        "When the card opens, \"a\"",
        "\u{416}\u{416}",
        "\u{65e5}\u{672c}\u{8a9e}",
        "\u{1f600}",
        "When the \"\u{1f600}\" button is clicked, beep",
        "When the \"\u{65e5}\u{672c}\u{8a9e}\" field changes, set the text of \u{540d}\u{524d} to \u{3053}\u{3093}\u{306b}\u{3061}\u{306f}",
        "When the card opens, go to card \"\"",
        "When the button is clicked, beep",
        "When the \"not closed changes, beep",
        "When the card opens, set the of to",
        "When the card opens, set the text of to X",
        "When the card opens, go to the",
        "When the card opens, go",
        "When the card opens, play",
        "When the card opens, show",
    ];
    for s in inputs {
        match parse(s) {
            Ok(rule) => assert!(!rule.event.is_empty()),
            Err(e) => assert!(!e.message.is_empty()),
        }
    }
}

// ---- the worked-examples table, one test per row --------------------------

#[test]
fn ex01_the_next_button_go_to_the_next_card() {
    assert_eq!(ok("When the Next button is clicked, go to the next card"), rule("mouseUp", Some("Next"), vec![go(Card::Next)]));
}

#[test]
fn ex02_hide_the_spinner_and_play_the_chime() {
    assert_eq!(ok("When the card opens, hide the Spinner and play the sound Chime"), rule("openCard", None, vec![hide("Spinner"), sound("Chime")]));
}

#[test]
fn ex03_a_quoted_multi_word_name() {
    assert_eq!(ok("When the \"Buy now\" button is clicked, beep"), rule("mouseUp", Some("Buy now"), vec![Act::Beep]));
}

#[test]
fn ex04_then_in_place_of_the_comma() {
    assert_eq!(ok("When the card closes then beep"), rule("closeCard", None, vec![Act::Beep]));
}

#[test]
fn ex05_three_actions_with_commas_and_and() {
    assert_eq!(
        ok("When the card opens, show the Title, hide the Spinner and play the sound Chime"),
        rule("openCard", None, vec![show("Title"), hide("Spinner"), sound("Chime")])
    );
}

#[test]
fn ex06_every_card_keyword() {
    assert_eq!(
        ok("When the card opens, go to the next card, go to the previous card, go to the first card and go to the last card"),
        rule("openCard", None, vec![go(Card::Next), go(Card::Previous), go(Card::First), go(Card::Last)])
    );
}

#[test]
fn ex07_every_frame_beep() {
    assert_eq!(ok("Every frame, beep"), rule("tick", None, vec![Act::Beep]));
}

#[test]
fn ex08_on_every_tick_go_to_the_first_card() {
    assert_eq!(ok("On every tick, go to the first card"), rule("tick", None, vec![go(Card::First)]));
}

#[test]
fn ex09_change_then_set_the_value() {
    assert_eq!(ok("When the Slider changes, set the value of me to 50"), rule("change", Some("Slider"), vec![set("me", "value", "50")]));
}

#[test]
fn ex10_change_with_a_kind_word() {
    assert_eq!(ok("When the Name field changes, beep"), rule("change", Some("Name"), vec![Act::Beep]));
}

#[test]
fn ex11_quoted_name_with_pressed() {
    assert_eq!(ok("When the \"Buy now\" image is pressed, beep"), rule("mouseUp", Some("Buy now"), vec![Act::Beep]));
}

#[test]
fn ex12_kind_word_with_tapped() {
    assert_eq!(ok("When the Go checkbox is tapped, beep"), rule("mouseUp", Some("Go"), vec![Act::Beep]));
}

#[test]
fn ex13_the_card_is_opened() {
    assert_eq!(ok("When the card is opened, beep"), rule("openCard", None, vec![Act::Beep]));
}

#[test]
fn ex14_the_card_is_closed() {
    assert_eq!(ok("When the card is closed, beep"), rule("closeCard", None, vec![Act::Beep]));
}

#[test]
fn ex15_the_card_appears() {
    assert_eq!(ok("When the card appears, beep"), rule("openCard", None, vec![Act::Beep]));
}

#[test]
fn ex16_go_back() {
    assert_eq!(ok("When the card opens, go back"), rule("openCard", None, vec![go(Card::Previous)]));
}

#[test]
fn ex17_go_to_a_named_card() {
    assert_eq!(ok("When the card opens, go to card Prizes"), rule("openCard", None, vec![go(named("Prizes"))]));
}

#[test]
fn ex18_go_to_a_quoted_card_name() {
    assert_eq!(ok("When the card opens, go to card \"Prize card\""), rule("openCard", None, vec![go(named("Prize card"))]));
}

#[test]
fn ex19_set_a_quoted_zero() {
    assert_eq!(ok("When the card opens, set the text of Total to \"0\""), rule("openCard", None, vec![set("Total", "text", "0")]));
}

#[test]
fn ex20_set_the_label_of_me() {
    assert_eq!(ok("When the card opens, set the label of me to Done"), rule("openCard", None, vec![set("me", "label", "Done")]));
}

#[test]
fn ex21_show_with_a_kind_word() {
    assert_eq!(ok("When the card opens, show the Spinner image"), rule("openCard", None, vec![show("Spinner")]));
}

#[test]
fn ex22_hide_a_quoted_name_with_a_kind_word() {
    assert_eq!(ok("When the card opens, hide the \"Big Spinner\" image"), rule("openCard", None, vec![hide("Big Spinner")]));
}

#[test]
fn ex23_upper_case_and_extra_spaces() {
    assert_eq!(ok("WHEN  the  Next BUTTON  is CLICKED ,  GO to the next CARD"), rule("mouseUp", Some("Next"), vec![go(Card::Next)]));
}

#[test]
fn ex24_play_the_chime() {
    assert_eq!(ok("When the card opens, play the Chime"), rule("openCard", None, vec![sound("Chime")]));
}

#[test]
fn ex25_play_sound_chime() {
    assert_eq!(ok("When the card opens, play sound Chime"), rule("openCard", None, vec![sound("Chime")]));
}

#[test]
fn ex26_a_trailing_period_is_ignored() {
    assert_eq!(ok("When the card opens, beep."), rule("openCard", None, vec![Act::Beep]));
}

#[test]
fn ex27_a_trailing_bang_is_ignored() {
    assert_eq!(ok("Every tick, beep!"), rule("tick", None, vec![Act::Beep]));
}

#[test]
fn ex28_empty_sentence() {
    assert_eq!(bad(""), NotUnderstood { at: 0, message: "nothing to understand".to_string() });
}

#[test]
fn ex29_spaces_only() {
    assert_eq!(bad("   "), NotUnderstood { at: 0, message: "nothing to understand".to_string() });
}

#[test]
fn ex30_no_trigger_recognised() {
    assert_eq!(bad("Do the thing"), NotUnderstood { at: 0, message: "expected a trigger such as \"When the Next button is clicked\"".to_string() });
}

#[test]
fn ex31_no_comma_after_the_trigger() {
    let e = bad("When the Next button is clicked go to the next card");
    assert_eq!(e.at, 31);
    assert_eq!(e.message, "expected a comma after the trigger");
}

#[test]
fn ex32_no_action_after_the_comma() {
    let e = bad("When the Next button is clicked,");
    assert_eq!(e.at, 32);
    assert_eq!(e.message, "expected an action");
}

#[test]
fn ex33_an_action_outside_the_grammar() {
    let e = bad("When the Next button is clicked, jump");
    assert_eq!(e.at, 33);
    assert_eq!(e.message, "did not understand \"jump\"");
}

#[test]
fn ex34_an_action_of_two_words_outside_the_grammar() {
    let e = bad("When the card opens, vanish now");
    assert_eq!(e.at, 21);
    assert_eq!(e.message, "did not understand \"vanish now\"");
}

#[test]
fn ex35_an_unclosed_quote() {
    let e = bad("When the \"Buy now button is clicked, beep");
    assert_eq!(e.at, 9);
    assert_eq!(e.message, "unclosed quote");
}
