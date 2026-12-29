//! Libraries: a stack whose components and tokens other stacks use.
//!
//! The library's own stack says which version of it this is ([`Release`], the newest last). A stack
//! that uses it remembers, for every part it took, what that part was then ([`Taken`]): so it can
//! tell what the library has changed since from what was changed here, and never overwrites the
//! second without being asked.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::WidgetId;

/// A version of a stack as a library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    /// 1 for the first.
    pub version: u32,
    /// What is new in it, for the people whose stacks use it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// When it was made, in seconds since 1970.
    pub at: f64,
    /// The fingerprint of all its parts then: another one now means they changed since.
    pub mark: String,
}

/// A library this stack uses.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    /// What it is called here; its components say it too ([`crate::components::Component::library`]).
    pub name: String,
    /// Its file, from this stack's folder (`../shared/kit.stack`), or from the person's own
    /// (`~/kits/kit.stack`).
    pub file: String,
    /// The version last taken from; `None` when it had none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    /// The fingerprint of all its parts when something was last taken.
    pub mark: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<Taken>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<Taken>,
    /// The pictures and sounds that came with its components: the fingerprint of each.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub media: BTreeMap<String, String>,
}

/// A component or a token taken from a library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Taken {
    /// What the library calls it, or did then.
    pub name: String,
    /// Its id in the library.
    pub from: u64,
    /// Its id here.
    pub here: u64,
    /// The library's fingerprint of it when it was taken.
    pub theirs: String,
    /// This stack's, when it was not the same (a picture of this stack's own in place of the
    /// library's, say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ours: Option<String>,
    /// For a component: the widget here of each widget of the library's main, so that what an
    /// instance changed in a part stays with that part, wherever the library moves it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<WidgetId, WidgetId>,
}

#[cfg(test)]
mod tests {
    use super::{Library, Release, Taken};
    use crate::{Stack, WidgetId};

    #[test]
    fn a_library_is_written_readably_and_left_out_when_there_is_none() {
        let mut s = Stack::new("App");
        let plain = serde_json::to_value(&s).unwrap();
        assert!(plain.get("libraries").is_none() && plain.get("releases").is_none());
        s.releases.push(Release { version: 1, note: String::new(), at: 5.0, mark: "ab".into() });
        s.libraries.push(Library {
            name: "Kit".into(),
            file: "kit.stack".into(),
            components: vec![Taken {
                name: "Button".into(),
                from: 4,
                here: 9,
                theirs: "cd".into(),
                parts: [(WidgetId(3), WidgetId(8))].into(),
                ..Taken::default()
            }],
            ..Library::default()
        });
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["releases"], serde_json::json!([{"version": 1, "at": 5.0, "mark": "ab"}]));
        assert_eq!(
            v["libraries"][0]["components"][0],
            serde_json::json!({"name": "Button", "from": 4, "here": 9, "theirs": "cd", "parts": {"3": 8}})
        );
        assert_eq!(serde_json::from_value::<Stack>(v).unwrap(), s);
    }
}
