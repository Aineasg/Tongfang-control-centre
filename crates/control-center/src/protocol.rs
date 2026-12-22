//! What goes over the service's socket: one JSON object per line.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::messages::{Cmd, EcRequest};

const SOCKET_NAME: &str = "control-center.sock";

#[derive(Serialize, Deserialize)]
pub enum Request {
    /// Send this connection the service's state from now on; for the window.
    Window,
    /// The window drew a frame, so it is on screen.
    Drawn,
    /// Send this connection the status line whenever it changes.
    Watch,
    Command(Cmd),
    Ec(EcRequest),
}

/// The answer to a command from a connection that is not a window.
#[derive(Serialize, Deserialize)]
pub struct Reply {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl From<Result<(), String>> for Reply {
    fn from(result: Result<(), String>) -> Self {
        Reply { ok: result.is_ok(), error: result.err() }
    }
}

/// In the user's own runtime folder; `None` without one.
pub fn socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|folder| PathBuf::from(folder).join(SOCKET_NAME))
}
