//! L5: the editing engine every front end drives.
//!
//! Every change to a stack is a registered command (`spec!(id, label, params, history, run)`,
//! the figcraft pattern), run through [`Session::execute`]. Menus, the toolbar, keyboard
//! shortcuts, the Message Box, the JSON control channel ([`control`]), `stack-cli` and the MCP
//! server all dispatch the same ids, so whatever a person can do, an agent can do, and every edit
//! is one undo step.

pub mod asks;
pub mod brief;
pub mod calls;
pub mod cmd;
pub mod control;
pub mod deeds;
pub mod fonts;
pub mod library;
pub mod looks;
pub mod map;
pub mod programs;
pub mod script;
mod session;
pub mod shortcuts;
pub mod told;
pub mod tryout;
pub mod written;

pub use cmd::browse::{wants_keys, wants_ticks};
pub use cmd::clock::{Question, finish_waits, next_due, question, settled};
pub use cmd::widget::CLIPBOARD_TAG;
pub use cmd::{CommandSpec, RunFn, all_commands, find_command};
pub use session::{HostFactory, Mode, Output, Painter, Reader, Session, Show, TRACE_LIMIT, TraceLine};

/// Why a command failed. The session is unchanged after an error.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("unknown command `{0}` (session.commands lists them)")]
    UnknownCommand(String),
    #[error("{cmd}: {msg}")]
    BadParams { cmd: &'static str, msg: String },
    #[error("not found: {0}")]
    NotFound(String),
    #[error("refused: {0}")]
    Refused(String),
    /// Failed, and the stack's own error rule has dealt with it ([`cmd::failures`]): an app need
    /// not say it a second time.
    #[error("{0}")]
    Told(Box<EngineError>),
    #[error(transparent)]
    Format(#[from] hs_format::FormatError),
}

impl EngineError {
    /// Why, to go after other words: without the "refused:" in front.
    pub fn reason(&self) -> String {
        match self {
            EngineError::Refused(why) => why.clone(),
            EngineError::Told(e) => e.reason(),
            other => other.to_string(),
        }
    }

    /// Whether the stack's own error rule has dealt with it.
    pub fn was_told(&self) -> bool {
        matches!(self, EngineError::Told(_))
    }
}

pub type Result<T> = std::result::Result<T, EngineError>;
