//! L4: what runs when a stack is browsed.
//!
//! - [`message`]: HyperTalk-style message passing. A message goes to its target, then up the
//!   hierarchy (widget, enclosing groups, the current card, its background, the stack) until a
//!   handler takes it without passing it on.
//! - [`host`]: the outside world (files, archives, SQLite, HTTP, audio) as a [`host::Host`] trait
//!   behind [`host::Permissions`]. The desktop app implements it; tests and untrusted stacks use
//!   [`host::DenyAll`]. Nothing here touches the machine.
//! - [`secrets`]: where a person's keys and passwords are kept, apart from every stack.
//! - [`tick`]: the fixed-timestep clock behind `on tick dt` for games.
//! - [`recalc`]: the order formulas rerun in, and which rerun when names change (Crew module).
//! - [`script_lex`] and [`script`]: the HyperTalk-style script language, tokens to handlers. The
//!   engine (L5) runs them, because running them changes the stack.
//! - [`find`], [`merge`] and [`table_shape`]: for steps 4 and 6 of the workspace plan (Crew modules): the
//!   search in the logic list, a card filled in for each row of a table, and what a table holds.

pub mod calls;
pub mod english;
pub mod find;
pub mod formula;
pub mod grants;
pub mod host;
pub mod merge;
pub mod message;
pub mod recalc;
pub mod script;
pub mod script_lex;
pub mod secrets;
pub mod shortcut;
pub mod table_shape;
pub mod tick;

pub use host::{Capability, DenyAll, Host, HostError, Permissions};
pub use message::{Target, is_event, is_key_message, is_program_message, key_name, message_path, same_message};
pub use tick::FixedStep;
