//! L1: the stack document model.
//!
//! A [`Stack`] is an ordered list of [`Card`]s; each card sits on one [`Background`] (a master
//! layout whose widgets appear on every card that uses it, as deckcraft's masters and layouts do
//! for slides). Cards and backgrounds hold trees of [`Widget`]s. Every object can carry a
//! [`Logic`] card: event scripts, visual action rules and reactive property formulas.
//!
//! Pure data: maps are `BTreeMap` and lists keep their order, so serialising the same stack always
//! gives the same `stack.json`. Ids come from one counter on the stack, never from randomness.

pub mod ask;
pub mod components;
pub mod connection;
pub mod fonts;
mod ids;
pub mod library;
mod logic;
pub mod note;
pub mod pins;
mod plan;
pub mod roles;
pub mod screen;
pub mod shape;
pub mod sheet;
pub mod source;
mod stack;
pub mod style;
pub mod tokens;
mod value;
pub mod variants;
pub mod watch;
pub mod words;
mod widget;
pub mod window;

pub use connection::{Connection, Manner};
pub use ids::{BackgroundId, CardId, ComponentId, SectionId, TokenId, WidgetId};
pub use logic::{Action, CardRef, Logic, ObjectRef, Rule};
pub use note::Note;
pub use plan::{Plan, Silence};
pub use sheet::{Item, Lead, Sketched, Thing};
pub use source::DataSource;
pub use stack::{Background, Card, FORMAT_VERSION, Owner, Problem, Section, Stack, Transition, TransitionKind};
pub use style::{Gradient, Paint, Shadow, Stop, StrokeLayer};
pub use value::Value;
pub use widget::{
    AutoLayout, CrossAlign, LayoutMode, MainAlign, Role, Sizing, Span, Style, TextAlign, Widget, WidgetKind, line_ends, line_through, normal_degrees,
    pieces,
};

pub use window::{Edge, Window, WindowKind};

pub use hs_geom::{Color, Insets, Point, Rect, Size};
