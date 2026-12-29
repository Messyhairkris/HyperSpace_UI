//! Claude's test for the gap the mutation run found in the Crew's `english` module: rule A4 says
//! a property may be one quoted string whose quotes are removed, and no test quoted one, so
//! changing the slice that strips them survived.

use hs_runtime::english::{Act, parse};

#[test]
fn a_quoted_property_loses_its_quotes() {
    let rule = parse("When the card opens, set the \"text\" of Total to 5").unwrap();
    assert_eq!(rule.actions, vec![Act::Set { object: "Total".into(), property: "text".into(), value: "5".into() }]);
    let rule = parse("When the card opens, set \"text color\" of \"Big Total\" to \"dark red\"").unwrap();
    assert_eq!(rule.actions, vec![Act::Set { object: "Big Total".into(), property: "text color".into(), value: "dark red".into() }]);
}
