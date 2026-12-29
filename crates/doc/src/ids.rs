//! Typed object ids. All of a stack's ids come from its one counter (`Stack::next_id`), so an id is
//! unique across cards, backgrounds, widgets and sections.

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident, $prefix:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "-{}"), self.0)
            }
        }
    };
}

id_type!(
    /// A card's id.
    CardId,
    "card"
);
id_type!(
    /// A background's id.
    BackgroundId,
    "bg"
);
id_type!(
    /// A widget's id, unique across the whole stack.
    WidgetId,
    "widget"
);
id_type!(
    /// A card-sorter section's id.
    SectionId,
    "section"
);
id_type!(
    /// A design token's id: what a widget's binding and another token's alias point at, so both
    /// survive the token being renamed.
    TokenId,
    "token"
);
id_type!(
    /// A component's id: what its instances point at.
    ComponentId,
    "component"
);
