//! Integration tests for `hs_runtime::english`, written from the contract alone.

use hs_runtime::english::{Act, Card, NotUnderstood, Rule, parse};

const TRIG: &str = "expected a trigger such as \"When the Next button is clicked\"";

fn r(event: &str, object: Option<&str>, actions: Vec<Act>) -> Rule {
    Rule { event: event.to_string(), object: object.map(|s| s.to_string()), actions }
}

fn e(at: usize, message: &str) -> NotUnderstood {
    NotUnderstood { at, message: message.to_string() }
}

fn s(object: &str, property: &str, value: &str) -> Act {
    Act::Set { object: object.to_string(), property: property.to_string(), value: value.to_string() }
}

fn n(name: &str) -> Card {
    Card::Named(name.to_string())
}

fn sh(x: &str) -> Act {
    Act::Show(x.to_string())
}

fn hd(x: &str) -> Act {
    Act::Hide(x.to_string())
}

fn ps(x: &str) -> Act {
    Act::PlaySound(x.to_string())
}

// ------------------------------------------------------------------ N: normalising

#[test]
fn rule_n1_words_are_ascii_case_insensitive() {
    assert_eq!(parse("WHEN the Next BUTTON is CLICKED, BEEP").unwrap(), r("mouseUp", Some("Next"), vec![Act::Beep]));
    // Returned text keeps the sentence's spelling.
    assert_eq!(parse("When the myButton button is clicked, beep").unwrap(), r("mouseUp", Some("myButton"), vec![Act::Beep]));
}

#[test]
fn rule_n2_whitespace_runs_are_one_separator() {
    assert_eq!(parse("When   the\tcard  opens,\n  beep").unwrap(), r("openCard", None, vec![Act::Beep]));
}

#[test]
fn rule_n3_one_final_dot_or_bang_is_dropped() {
    let w = r("openCard", None, vec![Act::Beep]);
    assert_eq!(parse("When the card opens, beep.").unwrap(), w);
    assert_eq!(parse("When the card opens, beep!").unwrap(), w);
    assert_eq!(parse("When the card opens, beep.  ").unwrap(), w);
    // Only one is dropped, so `card..` keeps a dot in the name.
    assert_eq!(parse("When the card opens, go to card card..").unwrap(), r("openCard", None, vec![Act::GoTo(n("card."))]));
}

#[test]
fn rule_n4_offsets_are_byte_offsets() {
    // The quoted name is U+00E9, two bytes, so `jump` starts at byte 33.
    assert_eq!(parse("When the \"\u{e9}\" button is clicked, jump").unwrap_err(), e(33, "did not understand \"jump\""));
    assert_eq!(parse("When the \"\u{e9}\" button is clicked, \"jump").unwrap_err(), e(33, "unclosed quote"));
}

#[test]
fn rule_n5_quoted_names_lose_their_quotes() {
    assert_eq!(parse("When the \"Buy now\" button is clicked, beep").unwrap(), r("mouseUp", Some("Buy now"), vec![Act::Beep]));
    assert_eq!(parse("When the card opens, go to card \"Prize card\"").unwrap(), r("openCard", None, vec![Act::GoTo(n("Prize card"))]));
}

#[test]
fn rule_n6_kind_words_are_dropped_from_the_name() {
    assert_eq!(parse("When the Name field changes, beep").unwrap(), r("change", Some("Name"), vec![Act::Beep]));
    assert_eq!(parse("When the card opens, show the Spinner image").unwrap(), r("openCard", None, vec![sh("Spinner")]));
    assert_eq!(parse("When the card opens, hide the \"Big Spinner\" image").unwrap(), r("openCard", None, vec![hd("Big Spinner")]));
}

// ------------------------------------------------------------------ S: shape

#[test]
fn rule_s1_trigger_separators_are_equivalent() {
    let w = r("openCard", None, vec![Act::Beep]);
    assert_eq!(parse("When the card opens, beep").unwrap(), w);
    assert_eq!(parse("When the card opens then beep").unwrap(), w);
    assert_eq!(parse("When the card opens, then beep").unwrap(), w);
    assert_eq!(parse("When the card opens, and beep").unwrap(), w);
}

#[test]
fn rule_s2_action_separators_and_empty_actions() {
    assert_eq!(
        parse("When the card opens, show the Title, hide the Spinner and play the sound Chime").unwrap(),
        r("openCard", None, vec![sh("Title"), hd("Spinner"), ps("Chime")])
    );
    assert_eq!(parse("When the card opens, , beep").unwrap(), r("openCard", None, vec![Act::Beep]));
    assert_eq!(parse("When the card opens, beep,").unwrap(), r("openCard", None, vec![Act::Beep]));
}

#[test]
fn rule_s3_at_least_one_action_is_required() {
    assert_eq!(parse("When the card opens,").unwrap_err(), e(20, "expected an action"));
}

// ------------------------------------------------------------------ T: triggers

#[test]
fn rule_t1_tick_triggers() {
    let w = r("tick", None, vec![Act::Beep]);
    assert_eq!(parse("every tick, beep").unwrap(), w);
    assert_eq!(parse("every frame, beep").unwrap(), w);
    assert_eq!(parse("on every tick, beep").unwrap(), w);
    assert_eq!(parse("on every frame, beep").unwrap(), w);
}

#[test]
fn rule_t2_open_card_triggers() {
    let w = r("openCard", None, vec![Act::Beep]);
    assert_eq!(parse("when the card opens, beep").unwrap(), w);
    assert_eq!(parse("when the card is opened, beep").unwrap(), w);
    assert_eq!(parse("when the card appears, beep").unwrap(), w);
}

#[test]
fn rule_t3_close_card_triggers() {
    let w = r("closeCard", None, vec![Act::Beep]);
    assert_eq!(parse("when the card closes, beep").unwrap(), w);
    assert_eq!(parse("when the card is closed, beep").unwrap(), w);
}

#[test]
fn rule_t4_change_trigger() {
    assert_eq!(parse("when the Slider changes, beep").unwrap(), r("change", Some("Slider"), vec![Act::Beep]));
    assert_eq!(parse("when Slider changes, beep").unwrap(), r("change", Some("Slider"), vec![Act::Beep]));
    assert_eq!(parse("when the Name field changes, beep").unwrap(), r("change", Some("Name"), vec![Act::Beep]));
}

#[test]
fn rule_t5_mouse_up_trigger_needs_is() {
    let w = r("mouseUp", Some("Go"), vec![Act::Beep]);
    assert_eq!(parse("when the Go button is clicked, beep").unwrap(), w);
    assert_eq!(parse("when the Go button is pressed, beep").unwrap(), w);
    assert_eq!(parse("when the Go button is tapped, beep").unwrap(), w);
    assert_eq!(parse("when Go is clicked, beep").unwrap(), r("mouseUp", Some("Go"), vec![Act::Beep]));
    // `is` is required, so this is not a trigger at all.
    assert_eq!(parse("when the Go button clicked, beep").unwrap_err(), e(0, TRIG));
}

#[test]
fn rule_t6_trigger_order_and_end() {
    // T2 matches `When the card opens` (19 bytes); `now` ends the trigger.
    assert_eq!(parse("When the card opens now, beep").unwrap_err(), e(19, "expected a comma after the trigger"));
    // T5 matches `When the Go button is clicked` (29 bytes).
    assert_eq!(parse("When the Go button is clicked now, beep").unwrap_err(), e(29, "expected a comma after the trigger"));
    // T2 does not match, so T4 wins with the name `card`.
    assert_eq!(parse("When the card changes, beep").unwrap(), r("change", Some("card"), vec![Act::Beep]));
}

// ------------------------------------------------------------------ A: actions

#[test]
fn rule_a1_go_to_named_cards() {
    let w = |c: Card| r("openCard", None, vec![Act::GoTo(c)]);
    assert_eq!(parse("When the card opens, go to the next card").unwrap(), w(Card::Next));
    assert_eq!(parse("When the card opens, go to next card").unwrap(), w(Card::Next));
    assert_eq!(parse("When the card opens, go to the previous card").unwrap(), w(Card::Previous));
    assert_eq!(parse("When the card opens, go to the first card").unwrap(), w(Card::First));
    assert_eq!(parse("When the card opens, go to the last card").unwrap(), w(Card::Last));
}

#[test]
fn rule_a2_go_to_card_name() {
    assert_eq!(parse("When the card opens, go to card Prizes").unwrap(), r("openCard", None, vec![Act::GoTo(n("Prizes"))]));
    assert_eq!(parse("When the card opens, go to card \"Prize card\"").unwrap(), r("openCard", None, vec![Act::GoTo(n("Prize card"))]));
}

#[test]
fn rule_a3_go_back() {
    assert_eq!(parse("When the card opens, go back").unwrap(), r("openCard", None, vec![Act::GoTo(Card::Previous)]));
}

#[test]
fn rule_a4_set_property_of_object_to_value() {
    assert_eq!(parse("When the Slider changes, set the value of me to 50").unwrap(), r("change", Some("Slider"), vec![s("me", "value", "50")]));
    assert_eq!(parse("When the card opens, set the label of me to Done").unwrap(), r("openCard", None, vec![s("me", "label", "Done")]));
    // `the` is optional on both sides.
    assert_eq!(parse("When the card opens, set text of Total to Done").unwrap(), r("openCard", None, vec![s("Total", "text", "Done")]));
}

#[test]
fn rule_a5_show() {
    assert_eq!(parse("When the card opens, show the Spinner").unwrap(), r("openCard", None, vec![sh("Spinner")]));
    assert_eq!(parse("When the card opens, show the Spinner image").unwrap(), r("openCard", None, vec![sh("Spinner")]));
}

#[test]
fn rule_a6_hide() {
    assert_eq!(parse("When the card opens, hide the Spinner").unwrap(), r("openCard", None, vec![hd("Spinner")]));
    assert_eq!(parse("When the card opens, hide the \"Big Spinner\" image").unwrap(), r("openCard", None, vec![hd("Big Spinner")]));
}

#[test]
fn rule_a7_play_sound_forms() {
    let w = r("openCard", None, vec![ps("Chime")]);
    assert_eq!(parse("When the card opens, play Chime").unwrap(), w);
    assert_eq!(parse("When the card opens, play the Chime").unwrap(), w);
    assert_eq!(parse("When the card opens, play sound Chime").unwrap(), w);
    assert_eq!(parse("When the card opens, play the sound Chime").unwrap(), w);
}

#[test]
fn rule_a8_beep_takes_nothing_else() {
    assert_eq!(parse("When the card opens, beep").unwrap(), r("openCard", None, vec![Act::Beep]));
    assert_eq!(parse("When the card opens, beep now").unwrap_err(), e(21, "did not understand \"beep now\""));
}

#[test]
fn rule_a9_value_is_the_rest_of_the_action() {
    // Inner spaces of the value are kept.
    assert_eq!(parse("When the card opens, set the text of T to Hello World").unwrap(), r("openCard", None, vec![s("T", "text", "Hello World")]));
    // Exactly one quoted string: the value is the text inside the quotes.
    assert_eq!(parse("When the card opens, set the text of Total to \"0\"").unwrap(), r("openCard", None, vec![s("Total", "text", "0")]));
    // `and` is a separator, so the value stops at `Rock` and `Roll` is a bad action.
    assert_eq!(parse("When the card opens, set the text of T to Rock and Roll").unwrap_err(), e(51, "did not understand \"Roll\""));
}

#[test]
fn rule_a9_values_stay_strings() {
    let w = |v: &str| r("openCard", None, vec![s("T", "text", v)]);
    assert_eq!(parse("When the card opens, set the text of T to NaN").unwrap(), w("NaN"));
    assert_eq!(parse("When the card opens, set the text of T to inf").unwrap(), w("inf"));
    assert_eq!(parse("When the card opens, set the text of T to -inf").unwrap(), w("-inf"));
    assert_eq!(parse("When the card opens, set the text of T to 1e400").unwrap(), w("1e400"));
    assert_eq!(parse("When the card opens, set the text of T to 0.0").unwrap(), w("0.0"));
}

#[test]
fn rule_a10_actions_must_match_completely() {
    assert_eq!(parse("When the card opens, go to the next card now").unwrap_err(), e(21, "did not understand \"go to the next card now\""));
    assert_eq!(parse("When the card opens, show the Spinner image").unwrap(), r("openCard", None, vec![sh("Spinner")]));
}

// ------------------------------------------------------------------ E: errors

#[test]
fn rule_e1_empty_sentence() {
    assert_eq!(parse("").unwrap_err(), e(0, "nothing to understand"));
    assert_eq!(parse("   ").unwrap_err(), e(0, "nothing to understand"));
    assert_eq!(parse(" \t\n ").unwrap_err(), e(0, "nothing to understand"));
}

#[test]
fn rule_e2_unclosed_quote() {
    assert_eq!(parse("When the card opens, \"beep").unwrap_err(), e(21, "unclosed quote"));
    // E2 is checked before E3.
    assert_eq!(parse("\"Do the thing").unwrap_err(), e(0, "unclosed quote"));
}

#[test]
fn rule_e3_no_trigger() {
    assert_eq!(parse("Do the thing").unwrap_err(), e(0, TRIG));
    // `tap` is not a trigger.
    assert_eq!(parse("tap the Go button, beep").unwrap_err(), e(0, TRIG));
}

#[test]
fn rule_e4_missing_separator_after_trigger() {
    assert_eq!(parse("When the card opens beep").unwrap_err(), e(19, "expected a comma after the trigger"));
    // The sentence ending right after the trigger is E4 too.
    assert_eq!(parse("When the card opens").unwrap_err(), e(19, "expected a comma after the trigger"));
}

#[test]
fn rule_e5_no_action_after_separator() {
    assert_eq!(parse("When the card opens,").unwrap_err(), e(20, "expected an action"));
    // Only separators left: the first token after the separator is the `,` at 21.
    assert_eq!(parse("When the card opens, ,").unwrap_err(), e(21, "expected an action"));
}

#[test]
fn rule_e6_unknown_action_reports_its_text() {
    assert_eq!(parse("When the card opens, jump").unwrap_err(), e(21, "did not understand \"jump\""));
    // Inner spacing is kept in the reported text.
    assert_eq!(parse("When the card opens, jump   over").unwrap_err(), e(21, "did not understand \"jump   over\""));
    // Actions are tried left to right: the first failing one is reported.
    assert_eq!(parse("When the card opens, beep, jump").unwrap_err(), e(27, "did not understand \"jump\""));
}

#[test]
fn rule_e7_error_order() {
    // E1 first.
    assert_eq!(parse("  ").unwrap_err(), e(0, "nothing to understand"));
    // E2 before E3.
    assert_eq!(parse("\"Do the thing").unwrap_err(), e(0, "unclosed quote"));
    // E2 before E6.
    assert_eq!(parse("When the card opens, jump \"x").unwrap_err(), e(26, "unclosed quote"));
    // E4 before E5.
    assert_eq!(parse("When the card opens beep").unwrap_err(), e(19, "expected a comma after the trigger"));
}

// ------------------------------------------------------------------ worked examples

#[test]
fn example_rows_1_to_4() {
    assert_eq!(parse("When the Next button is clicked, go to the next card").unwrap(), r("mouseUp", Some("Next"), vec![Act::GoTo(Card::Next)]));
    assert_eq!(
        parse("When the card opens, hide the Spinner and play the sound Chime").unwrap(),
        r("openCard", None, vec![hd("Spinner"), ps("Chime")])
    );
    assert_eq!(parse("When the \"Buy now\" button is clicked, beep").unwrap(), r("mouseUp", Some("Buy now"), vec![Act::Beep]));
    assert_eq!(parse("When the card closes then beep").unwrap(), r("closeCard", None, vec![Act::Beep]));
}

#[test]
fn example_rows_5_to_8() {
    assert_eq!(
        parse("When the card opens, show the Title, hide the Spinner and play the sound Chime").unwrap(),
        r("openCard", None, vec![sh("Title"), hd("Spinner"), ps("Chime")])
    );
    let six = "When the card opens, go to the next card, go to the previous card, \
               go to the first card and go to the last card";
    assert_eq!(
        parse(six).unwrap(),
        r("openCard", None, vec![Act::GoTo(Card::Next), Act::GoTo(Card::Previous), Act::GoTo(Card::First), Act::GoTo(Card::Last),])
    );
    assert_eq!(parse("Every frame, beep").unwrap(), r("tick", None, vec![Act::Beep]));
    assert_eq!(parse("On every tick, go to the first card").unwrap(), r("tick", None, vec![Act::GoTo(Card::First)]));
}

#[test]
fn example_rows_9_to_15() {
    assert_eq!(parse("When the Slider changes, set the value of me to 50").unwrap(), r("change", Some("Slider"), vec![s("me", "value", "50")]));
    assert_eq!(parse("When the Name field changes, beep").unwrap(), r("change", Some("Name"), vec![Act::Beep]));
    assert_eq!(parse("When the \"Buy now\" image is pressed, beep").unwrap(), r("mouseUp", Some("Buy now"), vec![Act::Beep]));
    assert_eq!(parse("When the Go checkbox is tapped, beep").unwrap(), r("mouseUp", Some("Go"), vec![Act::Beep]));
    assert_eq!(parse("When the card is opened, beep").unwrap(), r("openCard", None, vec![Act::Beep]));
    assert_eq!(parse("When the card is closed, beep").unwrap(), r("closeCard", None, vec![Act::Beep]));
    assert_eq!(parse("When the card appears, beep").unwrap(), r("openCard", None, vec![Act::Beep]));
}

#[test]
fn example_rows_16_to_23() {
    assert_eq!(parse("When the card opens, go back").unwrap(), r("openCard", None, vec![Act::GoTo(Card::Previous)]));
    assert_eq!(parse("When the card opens, go to card Prizes").unwrap(), r("openCard", None, vec![Act::GoTo(n("Prizes"))]));
    assert_eq!(parse("When the card opens, go to card \"Prize card\"").unwrap(), r("openCard", None, vec![Act::GoTo(n("Prize card"))]));
    assert_eq!(parse("When the card opens, set the text of Total to \"0\"").unwrap(), r("openCard", None, vec![s("Total", "text", "0")]));
    assert_eq!(parse("When the card opens, set the label of me to Done").unwrap(), r("openCard", None, vec![s("me", "label", "Done")]));
    assert_eq!(parse("When the card opens, show the Spinner image").unwrap(), r("openCard", None, vec![sh("Spinner")]));
    assert_eq!(parse("When the card opens, hide the \"Big Spinner\" image").unwrap(), r("openCard", None, vec![hd("Big Spinner")]));
    assert_eq!(parse("WHEN  the  Next BUTTON  is CLICKED ,  GO to the next CARD").unwrap(), r("mouseUp", Some("Next"), vec![Act::GoTo(Card::Next)]));
}

#[test]
fn example_rows_24_to_30() {
    assert_eq!(parse("When the card opens, play the Chime").unwrap(), r("openCard", None, vec![ps("Chime")]));
    assert_eq!(parse("When the card opens, play sound Chime").unwrap(), r("openCard", None, vec![ps("Chime")]));
    assert_eq!(parse("When the card opens, beep.").unwrap(), r("openCard", None, vec![Act::Beep]));
    assert_eq!(parse("Every tick, beep!").unwrap(), r("tick", None, vec![Act::Beep]));
    assert_eq!(parse("").unwrap_err(), e(0, "nothing to understand"));
    assert_eq!(parse("   ").unwrap_err(), e(0, "nothing to understand"));
    assert_eq!(parse("Do the thing").unwrap_err(), e(0, TRIG));
}

// ------------------------------------------------------------------ no panics

#[test]
fn rule_no_panic_on_odd_input() {
    let cases = [
        "",
        " ",
        "\t\n",
        "\"",
        "\"\"",
        ",",
        ",,,",
        "then",
        "and",
        "\u{e9}",
        "\u{65e5}\u{672c}\u{8a9e}",
        "When the card opens,",
        "When the card opens, ,",
        "When the card opens, \"",
        "When the \"\" button is clicked, beep",
        "When the \u{65e5}\u{672c}\u{8a9e} button is clicked, beep",
        "When the card opens, set the text of T to NaN",
        "When the card opens, set the text of T to inf",
        "When the card opens, set the text of T to -inf",
        "When the card opens, set the text of T to 1e400",
        "When the card opens, set the text of T to \"\"",
        "When the card opens, go to card \"\"",
        "When the card opens, show the \"\"",
        "When the card opens, play the sound",
        "When the card opens, set the of to",
        "When the card opens, beep beep beep",
        "When the card opens, go to the next card now",
        "When the card opens, , , , beep , ,",
        "When the card opens, set the text of T to \"a b\"",
        "When the card opens, set the text of T to a  b",
        "When the card opens, set the text of T to \"a\" \"b\"",
    ];
    for c in cases {
        let _ = parse(c);
    }
    // S3 always demands an action, so this is never Ok.
    assert!(parse("When the card opens,").is_err());
}
